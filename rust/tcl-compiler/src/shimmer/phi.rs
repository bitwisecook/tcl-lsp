// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phi-node shimmer detection (S101).
//!
//! When control flow merges two differently-typed versions of a variable,
//! the phi node that selects between them gets a `Shimmered` type-lattice
//! element.  At runtime Tcl will silently invalidate the intrep on the
//! first use after the merge — a hidden performance cost.
//!
//! Diagnostic code:
//! - **S101**: two paths that carry different intreps converge.
//!
//! Each warning includes the definition spans of the incoming versions as
//! "related" notes so the user can see both assignment sites.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_registry::TclType;
use tcl_registry::value_transfer::Existence;

use crate::cfg::{BlockId, Function as CfgFunction};
use crate::sccp::{SccpResult, cfg_order};
use crate::ssa::{Phi, SsaFunction, Symbol, ValueKey};
use crate::types::{TypeKind, TypeLattice, TypeShape};

use super::span::{def_range_map, phi_span};
pub(super) use super::thunking::observed_phis;
use super::thunking::{
    DefSpanLookup, Seeds, destructure_foreach_blocks, enclosing_loop_blocks, per_loop_body_types,
    per_loop_type_span, seed_versions,
};
use super::{ShimmerWarning, type_name};

/// Find phi-node shimmer warnings for a function.
///
/// Walks every phi node in every SCCP-executable block.  If the phi's
/// `TypeLattice` is `Shimmered`, the variable will require an intrep
/// conversion on the first use after the merge point.
/// Shared, read-only context threaded through the per-phi classifier.
struct PhiCtx<'a> {
    cfg: &'a CfgFunction,
    ssa: &'a SsaFunction,
    types: &'a HashMap<ValueKey, TypeLattice>,
    seeds: &'a Seeds,
    def_map: &'a HashMap<ValueKey, tcl_lexer::Span>,
    /// Destructure-foreach blocks excluded from in-loop def anchoring —
    /// see [`destructure_foreach_blocks`].
    destructure: &'a HashSet<String>,
    /// Array-base symbols excluded from shimmer reporting (FP-SH-13) — a
    /// conflated `arr(a)`/`arr(b)` phi merges independent elements.
    array_syms: &'a HashSet<Symbol>,
    /// The existence fact each version is established with — an arm on
    /// which the variable is unbound carries no representation.
    existence: &'a HashMap<ValueKey, Existence>,
    /// Phi values something reads ([`observed_phis`]).
    observed: &'a HashSet<ValueKey>,
    /// Every phi by the value it defines, with the block it sits in.
    phis: HashMap<ValueKey, (BlockId, &'a Phi)>,
    /// CFG edges SCCP proved executable.
    executable_edges: &'a HashSet<(BlockId, BlockId)>,
}

/// The loops a phi's block sits in: their blocks, and what each name is
/// defined as inside them.
struct LoopScope<'a> {
    blocks: &'a HashSet<String>,
    body_types: &'a HashMap<Symbol, HashSet<TclType>>,
}

/// The per-predecessor type evidence of one phi's incomings, split by
/// loop-body vs entry edges (seed literals excluded).
#[derive(Default)]
struct IncomingTypes {
    entry_types: HashSet<TclType>,
    body_types: HashSet<TclType>,
    nonempty_known: HashSet<TclType>,
    has_shimmered_incoming: bool,
}

/// The type evidence one incoming version brings to a merge, or `None` when
/// it brings none: version 0, an arm on which the variable is unbound
/// (`if {$c} {unset x}`, #2133), an untyped value or a seed literal, which
/// `from_loop` narrows to the empty one.
fn incoming_type<'a>(ctx: &PhiCtx<'a>, key: ValueKey, from_loop: bool) -> Option<&'a TypeLattice> {
    if key.1 == 0 || ctx.existence.get(&key) == Some(&Existence::Unbound) {
        return None;
    }
    let lattice = ctx.types.get(&key)?;
    let is_seed = if from_loop {
        ctx.seeds.holds_in_loop(key)
    } else {
        ctx.seeds.holds(key)
    };
    match lattice.kind() {
        TypeKind::Known if !is_seed => Some(lattice),
        TypeKind::Shimmered => Some(lattice),
        _ => None,
    }
}

/// Resolve a shimmered incoming through the phis that produced it to the
/// non-empty KNOWN types of its definitions, adding them to `out`. Returns
/// `false` when a definition is itself shimmered outside a phi, so the
/// incoming carries a conversion of its own.
///
/// A loop that conditionally appends to an empty accumulator
/// (`set ys {}`; `foreach … {if … {lappend ys …}}`) types its in-loop phis
/// `string/list` only because the empty literal flows round the back edge;
/// resolved, the loop-exit merge sees one list (#940).
fn resolve_shimmered_incoming(
    ctx: &PhiCtx<'_>,
    key: ValueKey,
    seen: &mut HashSet<ValueKey>,
    out: &mut HashSet<TclType>,
) -> bool {
    if !seen.insert(key) || ctx.existence.get(&key) == Some(&Existence::Unbound) {
        return true;
    }
    // A clobbered version is typed through its binding, as the type join
    // reads it.
    let typed = if ctx.types.contains_key(&key) {
        key
    } else {
        (key.0, ctx.ssa.binding_version(key.0, key.1))
    };
    let Some(lattice) = incoming_type(ctx, typed, false) else {
        return true;
    };
    if lattice.kind() == TypeKind::Known {
        out.extend(lattice.tcl_type());
        return true;
    }
    if let Some(&from) = ctx.seeds.copies.get(&key) {
        return resolve_shimmered_incoming(ctx, from, seen, out);
    }
    let Some(&(block, phi)) = ctx.phis.get(&key) else {
        return false;
    };
    phi.incoming
        .iter()
        .filter(|&(&pred, _)| ctx.executable_edges.contains(&(pred, block)))
        .all(|(_, &ver)| resolve_shimmered_incoming(ctx, (key.0, ver), seen, out))
}

/// Classify each incoming version of `phi` as entry / loop-body evidence —
/// the shared preamble of the merge-shimmer verdict. Only an out-of-loop
/// merge resolves a shimmered incoming through its phis.
fn classify_incoming_types(
    ctx: &PhiCtx<'_>,
    phi: &Phi,
    loop_blocks: &HashSet<String>,
    in_loop: bool,
) -> IncomingTypes {
    let mut out = IncomingTypes::default();
    let mut seen = HashSet::from([(phi.name, phi.version)]);
    for (pred, &inc_ver) in &phi.incoming {
        let from_loop = loop_blocks.contains(ctx.cfg.block_name(*pred));
        let Some(inc_type) = incoming_type(ctx, (phi.name, inc_ver), from_loop) else {
            continue;
        };
        if inc_type.kind() == TypeKind::Shimmered {
            if in_loop
                || !resolve_shimmered_incoming(
                    ctx,
                    (phi.name, inc_ver),
                    &mut seen,
                    &mut out.nonempty_known,
                )
            {
                out.has_shimmered_incoming = true;
            }
        } else if let Some(t) = inc_type.tcl_type() {
            if from_loop {
                out.body_types.insert(t);
            } else {
                out.entry_types.insert(t);
            }
            out.nonempty_known.insert(t);
        }
    }
    out
}

/// Decide whether one phi node is a genuine merge-point shimmer, returning
/// the warning when it is (the per-phi body of [`find_phi_shimmers`]).
fn classify_phi_shimmer(
    ctx: &PhiCtx<'_>,
    phi: &Phi,
    scope: Option<&LoopScope<'_>>,
) -> Option<ShimmerWarning> {
    let in_loop = scope.is_some();
    let no_loop = HashSet::new();
    let loop_blocks = scope.map_or(&no_loop, |scope| scope.blocks);
    // Skip an array base (FP-SH-13): the `(key)` suffix is stripped before
    // interning, so a phi over `arr` merges whatever different elements were
    // last written — not one variable's own two intreps.
    if ctx.array_syms.contains(&phi.name) {
        return None;
    }
    let lattice = ctx.types.get(&(phi.name, phi.version))?;
    if lattice.kind() != TypeKind::Shimmered || !ctx.observed.contains(&(phi.name, phi.version)) {
        return None;
    }
    // Every coarse type the union tracks, in canonical order. Two members is
    // the classic pair; three or more report every merging type rather than
    // collapsing to OVERDEFINED.
    let members: Vec<TclType> = {
        let mut coarse: Vec<TclType> = lattice.shapes().iter().map(TypeShape::coarse).collect();
        coarse.dedup();
        coarse
    };
    let (&from, &to) = (members.first()?, members.last()?);

    // Refine the SHIMMERED-phi verdict.
    // A loop-header phi is SHIMMERED on any entry-vs-body type change,
    // but the empty-accumulator promotion (`set r {}`; `lappend r …`)
    // and a branch merge whose only shimmer comes from an empty literal
    // are not real per-use intrep conversions.
    let incoming = classify_incoming_types(ctx, phi, loop_blocks, in_loop);
    let IncomingTypes {
        entry_types,
        body_types,
        nonempty_known,
        has_shimmered_incoming,
    } = incoming;
    if let Some(scope) = scope {
        let mut all_body = body_types;
        if let Some(pl) = scope.body_types.get(&phi.name) {
            all_body.extend(pl.iter().copied());
        }
        let oscillates =
            entry_types.intersection(&all_body).next().is_some() || all_body.len() >= 2;
        if !oscillates {
            return None;
        }
    } else if !has_shimmered_incoming && nonempty_known.len() <= 1 {
        return None;
    }

    // Anchor an in-loop merge on the loop-body statement that actually
    // produced one of the merging types, rather than on whichever incoming
    // def sorts earliest in the source — for an ordinary loop that is
    // always the pre-loop initialiser (`set sep ""` above the loop), not
    // the code the developer must change. Mirrors the S102 thunking pass's
    // `per_loop_type_span` preference; falls back to the whole-phi
    // heuristic when neither type traces to an in-loop def.
    let span = if in_loop {
        let look = DefSpanLookup {
            ssa: ctx.ssa,
            types: ctx.types,
            seeds: ctx.seeds,
            def_map: ctx.def_map,
            destructure: ctx.destructure,
        };
        members
            .iter()
            .rev()
            .find_map(|&t| per_loop_type_span(&look, loop_blocks, phi.name, t))
            .unwrap_or_else(|| phi_span(phi, ctx.ssa, ctx.def_map))
    } else {
        phi_span(phi, ctx.ssa, ctx.def_map)
    };
    let related: Vec<_> = phi
        .incoming
        .iter()
        .filter_map(|(pred_block, &ver)| {
            ctx.def_map.get(&(phi.name, ver)).copied().map(|sp| {
                (
                    sp,
                    format!("version from '{}'", ctx.cfg.block_name(*pred_block)),
                )
            })
        })
        .collect();

    // A merge inside a loop body re-shimmers every iteration (S101);
    // an out-of-loop branch merge is a one-time conversion (S100).
    let code = if in_loop {
        DiagCode::S101
    } else {
        DiagCode::S100
    };
    let var = ctx.ssa.var_name(phi.name);
    Some(ShimmerWarning {
        span,
        variable: var.to_owned(),
        from_type: from,
        to_type: to,
        command: "<phi>".to_owned(),
        in_loop,
        code,
        message: format!(
            "'{var}' merges {list} at control-flow join",
            list = join_type_names(&members),
        ),
        related,
    })
}

/// Render merged type names for the phi message: `"a and b"` for the pair,
/// `"a, b, and c"` for a wider union.
fn join_type_names(members: &[TclType]) -> String {
    let names: Vec<String> = members.iter().map(|&t| type_name(t)).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

#[must_use]
pub(crate) fn find_phi_shimmers(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    sccp: &SccpResult,
    loop_blocks: &HashSet<String>,
    observed: &HashSet<ValueKey>,
) -> Vec<ShimmerWarning> {
    let executable_blocks: &HashSet<BlockId> = &sccp.executable_blocks;
    let def_map = def_range_map(ssa);
    let seeds = seed_versions(ssa, types);
    let destructure = destructure_foreach_blocks(cfg);
    // A phi weighs only the loops it sits in, as the S102 thunking pass
    // does: a sibling loop that reuses the name (`for {set i 0} …` then
    // `foreach i $l …`) never carries its type around this loop's back edge.
    let enclosing = enclosing_loop_blocks(cfg, loop_blocks);
    let array_syms = super::thunking::array_element_symbols(ssa);
    let ctx = PhiCtx {
        cfg,
        ssa,
        types,
        seeds: &seeds,
        def_map: &def_map,
        destructure: &destructure,
        array_syms: &array_syms,
        existence: &sccp.existence,
        observed,
        phis: ssa
            .blocks
            .iter()
            .flat_map(|(&id, block)| block.phis.iter().map(move |phi| (id, phi)))
            .map(|(id, phi)| ((phi.name, phi.version), (id, phi)))
            .collect(),
        executable_edges: &sccp.executable_edges,
    };
    let mut out = Vec::new();

    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };
        let block_name = cfg.block_name(block_id);
        let scope_blocks = loop_blocks
            .contains(block_name)
            .then(|| enclosing.get(block_name).unwrap_or(loop_blocks));
        let body_types = scope_blocks
            .map(|blocks| per_loop_body_types("", blocks, &destructure, ssa, types, &seeds));
        let scope = scope_blocks
            .zip(body_types.as_ref())
            .map(|(blocks, body_types)| LoopScope { blocks, body_types });

        for phi in &ssa_block.phis {
            if let Some(warning) = classify_phi_shimmer(&ctx, phi, scope.as_ref()) {
                out.push(warning);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// Two branches both assign Int literals — phi has uniform type, no shimmer.
    #[test]
    fn no_phi_shimmer_for_uniform_int_type() {
        let cu = CompilationUnit::build_for(
            "if {1} { set x 1 } else { set x 2 }\nincr x",
            &registry(),
            false,
        );
        let fu = &cu.top_level;
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        // Both 1 and 2 are Int — no Shimmered phi expected.
        for w in &warnings {
            if w.command == "<phi>" {
                assert!(
                    !(w.from_type == tcl_registry::TclType::Int
                        && w.to_type == tcl_registry::TclType::Int),
                    "spurious Int/Int phi shimmer: {w:?}"
                );
            }
        }
    }

    /// The empty-accumulator promotion (`set r {}`; `foreach … {lappend r …}`)
    /// is a one-time STRING→LIST stabilisation, not a per-use shimmer — no S101.
    #[test]
    fn no_phi_shimmer_for_empty_accumulator() {
        let cu = CompilationUnit::build_for(
            "proc f {} { set r {}\n foreach x {1 2 3} { lappend r $x }\n return [llength $r] }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        assert!(
            !warnings.iter().any(|w| w.variable == "r"),
            "accumulator must not phi-shimmer: {warnings:?}"
        );
    }

    /// API smoke-test: function runs on empty source without panicking.
    #[test]
    fn phi_shimmers_empty_source() {
        let cu = CompilationUnit::build_for("", &registry(), false);
        let fu = &cu.top_level;
        let _ = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
    }

    /// Array elements collapse onto one SSA symbol, so a phi over `arr` merges
    /// whatever different elements each branch last wrote — not one variable's
    /// own two intreps (FP-SH-13). `if {$c} {set arr(n) 5} else {set arr(s)
    /// "hi"}` must not phi-shimmer `arr`.
    #[test]
    fn no_phi_shimmer_for_array_element_conflation() {
        let cu = CompilationUnit::build_for(
            "proc f {c} { if {$c} { set arr(n) 5 } else { set arr(s) \"hi\" }\n \
             return [string length $arr(n)] }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        assert!(
            !warnings.iter().any(|w| w.variable == "arr"),
            "array-element conflation must not phi-shimmer: {warnings:?}"
        );
    }

    /// TP control: a plain scalar Int/String merge still phi-shimmers — the
    /// array guard must not blanket-silence the phi pass.
    #[test]
    fn phi_shimmer_still_fires_for_scalar_control() {
        let cu = CompilationUnit::build_for(
            "set cond [gets stdin]\nif {$cond} { set y 1 } else { set y \"hi\" }\nputs $y",
            &registry(),
            false,
        );
        let fu = &cu.top_level;
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        assert!(
            warnings.iter().any(|w| w.variable == "y"),
            "plain scalar merge must still phi-shimmer: {warnings:?}"
        );
    }

    /// TP (range precision): an in-loop S101 merge anchors on the loop-body
    /// statement that produced one of the merging types, not on the pre-loop
    /// initialiser (`set v 5` above the loop) — mirroring the S102 thunking
    /// pass's `per_loop_type_span` preference.
    #[test]
    fn phi_shimmer_in_loop_anchors_on_in_loop_def() {
        let src = "set v 5\nforeach x {a b c} {\n  puts $v\n  if {$x eq \"b\"} { set v \"s\" } \
                   else { set v 7 }\n}\n";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = &cu.top_level;
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        let w = warnings
            .iter()
            .find(|w| w.variable == "v" && w.in_loop)
            .unwrap_or_else(|| panic!("expected in-loop phi shimmer for v: {warnings:?}"));
        let loop_start = src.find("foreach").unwrap();
        assert!(
            (w.span.start() as usize) >= loop_start,
            "S101 must anchor inside the loop (>= {loop_start}), got {:?} \
             (pre-loop initialiser anchor)",
            w.span
        );
        // Precisely: one of the two in-loop `set v …` statements.
        let set_s = src.find("set v \"s\"").unwrap();
        let set_7 = src.find("set v 7").unwrap();
        assert!(
            (w.span.start() as usize) == set_s || (w.span.start() as usize) == set_7,
            "anchor must be an in-loop def of the merging type, got {:?}",
            w.span
        );
    }

    /// FP guard: the in-loop preference must not disturb the out-of-loop
    /// S100 merge anchor (no loop, no in-loop defs — the phi heuristic
    /// stays).
    #[test]
    fn phi_shimmer_out_of_loop_anchor_unchanged() {
        let src = "set cond [gets stdin]\nif {$cond} { set x 1 } else { set x \"hi\" }\nputs $x";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = &cu.top_level;
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        let w = warnings
            .iter()
            .find(|w| w.variable == "x")
            .unwrap_or_else(|| panic!("expected phi shimmer for x: {warnings:?}"));
        // The earliest incoming def is `set x 1` — the existing anchor.
        let expected = src.find("set x 1").unwrap();
        assert_eq!(
            w.span.start() as usize,
            expected,
            "out-of-loop anchor must stay on the earliest incoming def"
        );
    }

    /// An if/else that assigns Int on one branch and String on the other
    /// produces an S100 warning at the phi merge point — the conversion is
    /// one-time (the merge is not inside a loop), so the code is S100, not
    /// the per-iteration S101.
    #[test]
    fn phi_shimmer_emitted_for_int_string_merge() {
        // Use [gets stdin] for the condition so SCCP cannot fold the branch;
        // both arms remain executable, and the phi merges Int and String.
        let cu = CompilationUnit::build_for(
            "set cond [gets stdin]\nif {$cond} { set x 1 } else { set x \"hello\" }\nputs $x",
            &registry(),
            false,
        );
        let fu = &cu.top_level;
        let warnings = find_phi_shimmers(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp,
            &crate::shimmer::graph::loop_body_blocks(&fu.cfg),
            &observed_phis(&fu.cfg, &fu.ssa, tcl_registry::default_registry()),
        );
        let merge = warnings.iter().find(|w| w.variable == "x");
        assert!(
            merge.is_some(),
            "expected a phi shimmer for Int/String merge of 'x', got: {warnings:?}"
        );
        let merge = merge.unwrap();
        assert_eq!(merge.code, DiagCode::S100, "out-of-loop merge must be S100");
        assert!(!merge.in_loop);
    }

    /// The merge-point shimmers `source`'s procedure `::p` reports for `x`,
    /// through the whole shimmer pass.
    fn shimmers_of_x(source: &str) -> Vec<ShimmerWarning> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        crate::shimmer::find_shimmer_warnings_for_cu(&cu, &registry())
            .into_iter()
            .filter(|w| w.variable == "x" && matches!(w.code, DiagCode::S100 | DiagCode::S101))
            .collect()
    }

    /// An arm that unsets the variable brings no representation to the
    /// merge (#2133): `set x 1; if {$c} {unset x}; puts $x` merges one
    /// intrep, the int, so no S100 — the kill is typed the lattice's bottom
    /// and its arm is unbound — and the read after the merge keeps its
    /// W210.
    #[test]
    fn s100_ignores_an_unset_arm() {
        let source = "proc p {c} {\n    set x 1\n    if {$c} {unset x}\n    puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        assert!(shimmers.is_empty(), "{shimmers:?}");
        let reported = crate::analyser::Analyser::new()
            .analyse(source, "tcl8.6")
            .diagnostics;
        assert!(
            reported
                .iter()
                .any(|d| d.code == DiagCode::W210 && d.message.contains("'x'")),
            "{reported:?}"
        );
    }

    /// Dropping the unbound arm leaves the bound ones to merge: a three-way
    /// `switch` whose arms set `x` to 1, set it to "hi" and unset it still
    /// reports S100 for the int and the string.
    #[test]
    fn s100_still_fires_between_the_bound_arms_of_a_three_way_switch() {
        let source = "proc p {v} {\n    switch -- $v {\n        a {set x 1}\n        \
                      b {set x \"hi\"}\n        default {unset -nocomplain x}\n    }\n    \
                      puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        let [merge] = shimmers.as_slice() else {
            panic!("one merge shimmer for x: {shimmers:?}");
        };
        assert_eq!(merge.code, DiagCode::S100);
        let mut merged = [merge.from_type, merge.to_type];
        merged.sort_by_key(|t| format!("{t:?}"));
        assert_eq!(merged, [TclType::Int, TclType::String]);
    }

    /// A conditionally appended empty accumulator (#940): the in-loop phis
    /// are `string/list` only through the empty literal, so the loop-exit
    /// merge is one list — no S100.
    #[test]
    fn no_s100_at_loop_exit_for_conditional_empty_accumulator() {
        let source = "proc p {c} {\n    set x {}\n    foreach i {1 2 3} {\n        \
                      if {$c} {lappend x $i}\n    }\n    puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        assert!(shimmers.is_empty(), "{shimmers:?}");
    }

    /// The loop-exit merge still reports an accumulator that starts as an
    /// int and conditionally becomes a list in the loop.
    #[test]
    fn s100_still_fires_at_loop_exit_for_int_and_list() {
        let source = "proc p {c} {\n    set x 1\n    foreach i {1 2 3} {\n        \
                      if {$c} {set x [list a b]}\n    }\n    puts [llength $x]\n}\n";
        let shimmers = shimmers_of_x(source);
        let [merge] = shimmers.as_slice() else {
            panic!("one merge shimmer for x: {shimmers:?}");
        };
        assert_eq!(merge.code, DiagCode::S100);
        let mut merged = [merge.from_type, merge.to_type];
        merged.sort_by_key(|t| format!("{t:?}"));
        assert_eq!(merged, [TclType::Int, TclType::List]);
    }

    /// An empty accumulator that the loop alternately appends to and
    /// overwrites with a string keeps its loop-exit S100.
    #[test]
    fn s100_still_fires_at_loop_exit_for_a_real_oscillation() {
        let source = "proc p {c n} {\n    set x {}\n    foreach i {1 2 3} {\n        \
                      if {$c} {lappend x $i} else {set x \"s$n\"}\n    }\n    \
                      puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        assert!(
            shimmers.iter().any(|w| w.code == DiagCode::S100),
            "{shimmers:?}"
        );
    }

    /// A shimmered join that feeds a second join without a loop still
    /// reports: the walk keeps the int and the string of the first.
    #[test]
    fn s100_still_fires_at_a_join_fed_by_a_shimmered_join() {
        let source = "proc p {a b} {\n    if {$a} {set x 1} else {set x \"h$b\"}\n    \
                      if {$b} {set x 2}\n    puts $x\n}\n";
        let shimmers = shimmers_of_x(source);
        assert!(
            shimmers.iter().any(|w| w.code == DiagCode::S100),
            "{shimmers:?}"
        );
    }
}
