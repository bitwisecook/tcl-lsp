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

//! Thunking (loop-oscillation) detection (S102).
//!
//! A "thunk" occurs when a variable inside a loop alternates between two
//! intrep types on successive iterations, forcing a type conversion on
//! every pass through the loop.
//!
//! Detection strategy:
//!
//! 1. Find **loop headers** — blocks that are:
//!    - inside a cycle (`loop_body_blocks`), **and**
//!    - have at least one predecessor from *outside* the loop (entry edge), **and**
//!    - have at least one predecessor from *inside* the loop (back edge).
//!
//! 2. For each phi node at a loop header whose `TypeLattice` is
//!    `Shimmered`, the variable merges two different types at every
//!    iteration.  That is the thunking pattern.
//!
//! Diagnostic code:
//! - **S102**: variable oscillates between two intrep types across loop
//!   iterations.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_lexer::Span;
use tcl_registry::TclType;

use tcl_analysis::sccp::cfg_order;
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction};
use tcl_binding::command_binding::ir::Statement;
use tcl_lowering::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
use tcl_model::types::{TypeKind, TypeLattice, TypeShape};

use super::ThunkingWarning;
use super::graph::{build_successors, loop_body_blocks};
use super::span::{def_range_map, phi_span};
use tcl_model::types::type_name;

/// Invert a successor map into a predecessor map.
pub(super) fn build_predecessors(
    succs: &HashMap<String, Vec<String>>,
) -> HashMap<String, Vec<String>> {
    let mut preds: HashMap<String, Vec<String>> = HashMap::new();
    for (p, targets) in succs {
        for t in targets {
            preds.entry(t.clone()).or_default().push(p.clone());
        }
    }
    preds
}

/// Blocks of the natural loop with `header`: `{header}` plus every block that
/// reaches a back-edge source without passing through the header.  This is the
/// per-loop block set `build_loop_forest` provides for the S102 pass, so a
/// sibling loop's type effect on the same name never pollutes this loop's
/// oscillation check.
pub(super) fn natural_loop_blocks(
    header: &str,
    preds: &HashMap<String, Vec<String>>,
    loop_blocks: &HashSet<String>,
) -> HashSet<String> {
    let mut body: HashSet<String> = HashSet::new();
    body.insert(header.to_owned());
    let mut stack: Vec<String> = preds.get(header).map_or_default(|ps| {
        ps.iter()
            .filter(|p| loop_blocks.contains(*p))
            .cloned()
            .collect()
    });
    for s in &stack {
        body.insert(s.clone());
    }
    while let Some(n) = stack.pop() {
        if let Some(ps) = preds.get(&n) {
            for p in ps {
                if body.insert(p.clone()) {
                    stack.push(p.clone());
                }
            }
        }
    }
    body
}

/// SSA versions of each name defined by the empty literal (`set x {}` / `""`)
/// over the whole function — the typeless-empty reset, excluded from the
/// oscillation type sets.
pub(super) fn empty_value_versions(ssa: &SsaFunction) -> HashMap<Symbol, HashSet<Version>> {
    let mut out: HashMap<Symbol, HashSet<Version>> = HashMap::new();
    for sb in ssa.blocks.values() {
        for s in &sb.statements {
            let is_empty = matches!(
                &s.statement,
                Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. }
                    if value.is_empty()
            );
            if is_empty {
                for (&sym, &ver) in &s.defs {
                    out.entry(sym).or_default().insert(ver);
                }
            }
        }
    }
    out
}

/// Foreach-header blocks whose body is a single `break` — the destructure
/// idiom (`foreach {a b c} $l break`), a one-time multi-assign whose bindings
/// must not count as per-iteration loop-body types.  Detected by a
/// block-shape heuristic.
pub(super) fn destructure_foreach_blocks(cfg: &CfgFunction) -> HashSet<String> {
    let mut out = HashSet::new();
    for block in cfg.blocks.values() {
        if block.statements.len() == 1
            && let Statement::Call { command, .. } = &block.statements[0]
            && command == "break"
        {
            out.insert(block.name.clone());
        }
    }
    out
}

/// Reverse name → [`BlockId`] lookup for an [`SsaFunction`], built from its
/// own interned name table. Lets a name-keyed loop-block set index the
/// `BlockId`-keyed `ssa.blocks` map without a `&cfg::Function` on hand.
fn ssa_name_to_id(ssa: &SsaFunction) -> HashMap<&str, BlockId> {
    ssa.block_names()
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                name.as_str(),
                BlockId(u32::try_from(i).expect("SSA block count fits in u32")),
            )
        })
        .collect()
}

/// KNOWN, non-empty intreps each name is *defined as* inside the per-loop
/// blocks of `header` (destructure foreach blocks excluded).
pub(super) fn per_loop_body_types(
    header: &str,
    loop_block_set: &HashSet<String>,
    destructure: &HashSet<String>,
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    empty_by_name: &HashMap<Symbol, HashSet<Version>>,
) -> HashMap<Symbol, HashSet<TclType>> {
    let _ = header;
    let name_to_id = ssa_name_to_id(ssa);
    let mut out: HashMap<Symbol, HashSet<TclType>> = HashMap::new();
    for lbn in loop_block_set {
        if destructure.contains(lbn) {
            continue;
        }
        let Some(lssa) = name_to_id
            .get(lbn.as_str())
            .and_then(|id| ssa.blocks.get(id))
        else {
            continue;
        };
        for s in &lssa.statements {
            for (&sym, &ver) in &s.defs {
                if empty_by_name
                    .get(&sym)
                    .is_some_and(|set| set.contains(&ver))
                {
                    continue;
                }
                if let Some(t) = types.get(&(sym, ver))
                    && t.kind() == TypeKind::Known
                    && let Some(tt) = t.tcl_type()
                {
                    out.entry(sym).or_default().insert(tt);
                }
            }
        }
    }
    out
}

/// Synthetic array-root refreshes supplied by the SSA producer.
///
/// Distinct-array element stores refresh an aggregate root as a may-definition;
/// those joins mix independent element values and cannot prove oscillation of
/// one stored value. The shared owner records their physical root relationship.
/// Dictionary-value roots remain ordinary values and are not excluded.
pub(super) fn array_element_symbols(_cfg: &CfgFunction, ssa: &SsaFunction) -> HashSet<Symbol> {
    ssa.cell_symbols()
        .filter_map(|(symbol, _)| ssa.is_array_root_refresh_symbol(symbol).then_some(symbol))
        .collect()
}

/// True when some statement inside `loop_block_set` both reads and writes a
/// version of `sym` — a loop-carried self-reference (`set x [expr {$x+1}]`),
/// as opposed to a variable that is simply reset from independent literals
/// each pass (`set x "value"` / `set x [list 1 2]`, neither of which reads
/// `$x`). Only a self-referential variable can genuinely pay a per-iteration
/// re-conversion cost from a prior pass's value; a reset-only variable's
/// differing per-branch types are fresh objects with no shared state to
/// reinterpret, so they must not count as evidence of thunking.
fn loop_self_referential(ssa: &SsaFunction, loop_block_set: &HashSet<String>, sym: Symbol) -> bool {
    let name_to_id = ssa_name_to_id(ssa);
    loop_block_set.iter().any(|lbn| {
        name_to_id
            .get(lbn.as_str())
            .and_then(|id| ssa.blocks.get(id))
            .is_some_and(|block| {
                block
                    .statements
                    .iter()
                    .any(|s| s.defs.contains_key(&sym) && s.uses.contains_key(&sym))
            })
    })
}

/// The SSA/type/def-map inputs [`per_loop_type_span`] reads, bundled so the
/// lookup can be shared between the S102 thunking pass (via [`ThunkCtx`])
/// and the S101 phi pass (via its own `PhiCtx`) without either threading
/// the other's whole context.
pub(super) struct DefSpanLookup<'a> {
    pub(super) ssa: &'a SsaFunction,
    pub(super) types: &'a HashMap<ValueKey, TypeLattice>,
    pub(super) empty_by_name: &'a HashMap<Symbol, HashSet<Version>>,
    pub(super) def_map: &'a HashMap<ValueKey, Span>,
    pub(super) destructure: &'a HashSet<String>,
}

/// Best-effort in-loop span for a `(Symbol, TclType)` pair: the earliest def
/// of `sym` typed exactly `t` among `loop_block_set`'s own statements
/// (destructure-foreach blocks excluded, matching [`per_loop_body_types`]'s
/// exclusion). Lets the S102 warning anchor on the actual loop-body
/// statement that produced the surprising type, rather than on whichever
/// incoming def happens to sort earliest in the source — which for an
/// ordinary `while`/`for`/`foreach` is always the pre-loop initialiser, not
/// the oscillating code the developer needs to look at. `None` when no
/// in-loop def produced that type (the oscillation was detected purely from
/// the header phi's own direct incoming edges).
pub(super) fn per_loop_type_span(
    look: &DefSpanLookup<'_>,
    loop_block_set: &HashSet<String>,
    sym: Symbol,
    target: TclType,
) -> Option<Span> {
    let name_to_id = ssa_name_to_id(look.ssa);
    let mut best: Option<Span> = None;
    for lbn in loop_block_set {
        if look.destructure.contains(lbn) {
            continue;
        }
        let Some(lssa) = name_to_id
            .get(lbn.as_str())
            .and_then(|id| look.ssa.blocks.get(id))
        else {
            continue;
        };
        for s in &lssa.statements {
            let Some(&ver) = s.defs.get(&sym) else {
                continue;
            };
            if look
                .empty_by_name
                .get(&sym)
                .is_some_and(|set| set.contains(&ver))
            {
                continue;
            }
            let matches_target = look
                .types
                .get(&(sym, ver))
                .is_some_and(|t| t.kind() == TypeKind::Known && t.tcl_type() == Some(target));
            if !matches_target {
                continue;
            }
            let Some(&sp) = look.def_map.get(&(sym, ver)) else {
                continue;
            };
            best = Some(match best {
                Some(b) if (b.start(), b.end()) <= (sp.start(), sp.end()) => b,
                _ => sp,
            });
        }
    }
    best
}

impl<'a> ThunkCtx<'a> {
    /// The [`DefSpanLookup`] view of this context.
    fn def_span_lookup(&self) -> DefSpanLookup<'a> {
        DefSpanLookup {
            ssa: self.ssa,
            types: self.types,
            empty_by_name: self.empty_by_name,
            def_map: self.def_map,
            destructure: self.destructure,
        }
    }
}

/// Identify the loop-header blocks of `cfg` by name.
///
/// A loop header is on a cycle and has both an entry edge (predecessor
/// outside the loop) and a back edge (predecessor inside the loop, other
/// than self-loops).  The successor graph is name-keyed, so headers are
/// tracked by name too.
fn loop_header_names(
    cfg: &CfgFunction,
    loop_blocks: &HashSet<String>,
    succs: &HashMap<String, Vec<String>>,
) -> HashSet<String> {
    cfg.block_names()
        .iter()
        .filter(|bn| {
            if !loop_blocks.contains(bn.as_str()) {
                return false;
            }
            let has_entry = succs.iter().any(|(pred, targets)| {
                targets.iter().any(|t| t == *bn) && !loop_blocks.contains(pred)
            });
            let has_back = succs.iter().any(|(pred, targets)| {
                targets.iter().any(|t| t == *bn) && loop_blocks.contains(pred) && pred != *bn
            });
            has_entry && has_back
        })
        .cloned()
        .collect()
}

/// Shared, read-only context for [`classify_thunking_phi`].
struct ThunkCtx<'a> {
    registry: tcl_registry::facts::FactView<'a>,
    cfg: &'a CfgFunction,
    ssa: &'a SsaFunction,
    types: &'a HashMap<ValueKey, TypeLattice>,
    empty_by_name: &'a HashMap<Symbol, HashSet<Version>>,
    loop_blocks: &'a HashSet<String>,
    def_map: &'a HashMap<ValueKey, Span>,
    destructure: &'a HashSet<String>,
    /// Names declared as scope aliases in this function (`global` /
    /// `variable` / `upvar` / `namespace upvar`) — the intra-iteration
    /// path abstains on them (alias-unsoundness, FP-SH-02/15).
    scope_aliases: &'a HashSet<String>,
}

/// Decide whether a loop-header phi genuinely thunks (oscillates between
/// two intreps each iteration), returning the warning when it does.
///
/// `per_loop` is the body-type map for *this* loop only, so sibling loops
/// do not pollute the oscillation check. `this_loop` is the same loop's raw
/// block-name set, needed (alongside `per_loop`) to anchor the warning's
/// span on an in-loop statement.
fn classify_thunking_phi(
    ctx: &ThunkCtx<'_>,
    source: tcl_lowering::ssa::SsaSourceView<'_>,
    phi: &Phi,
    this_loop: &HashSet<String>,
    per_loop: &HashMap<Symbol, HashSet<TclType>>,
) -> Option<ThunkingWarning> {
    if ctx.ssa.is_array_root_refresh_version(phi.name, phi.version) {
        return None;
    }
    let lattice = ctx.types.get(&(phi.name, phi.version))?;
    if lattice.kind() != TypeKind::Shimmered {
        // The header lattice only records oscillation that survives to the
        // loop-header phi (entry type ≠ body-exit type).  A body that
        // converts list→string→list *within one iteration* returns to the
        // entry type by the join, leaving the header `Known` — yet every
        // pass still pays both conversions (`lappend acc …; set acc
        // "$acc,"`).  Catch that shape from the body evidence instead.
        return classify_intra_iteration_thunk(ctx, source, phi, this_loop, per_loop);
    }
    // The canonical extremes of the union name the oscillation pair; a 3+
    // member union still reports its outermost pair here — the S102 message
    // is a two-type oscillation claim, and the incoming-type analysis below
    // drives the actual verdict.
    let (type_a, type_b) = lattice.shimmer_extremes()?;

    // A loop-header phi is SHIMMERED whenever the entry type differs
    // from the body-exit type — but that includes the *one-time*
    // promotion of an empty accumulator (`set r {}; foreach …
    // {lappend r …}`): STRING once, then LIST forever.  Genuine
    // thunking requires the body to re-introduce the entry type (so
    // the phi re-shimmers each pass) or to produce ≥2 conflicting
    // types itself.  Classify the phi's incomings (entry vs body) and
    // require oscillation.
    //
    // A self-referential variable (some loop statement both reads and
    // writes it — [`loop_self_referential`]) can carry oscillation through
    // an intermediate merge: `if {$n % 2} {set x [expr {$x+1}]} else {set x
    // [string range $x 0 end]}` reaches the header via a bottom-of-loop join
    // that is itself SHIMMERED, not KNOWN. For that case only, unpack the
    // join's own two constituent types as body evidence directly — a
    // non-self-referential variable (`set x "value"` / `set x [list 1 2]`,
    // neither reading `$x`) stays excluded: it creates a fresh, unrelated
    // value each pass, so two different per-branch types cost nothing extra
    // to "oscillate" between.
    let empty_vers = ctx.empty_by_name.get(&phi.name);
    let self_referential = loop_self_referential(ctx.ssa, this_loop, phi.name);
    let mut entry_types: HashSet<TclType> = HashSet::new();
    let mut body_types: HashSet<TclType> = HashSet::new();
    let mut has_body_incoming = false;
    for (pred, &inc_ver) in &phi.incoming {
        if inc_ver == 0 {
            continue;
        }
        let Some(inc_type) = ctx.types.get(&(phi.name, inc_ver)) else {
            continue;
        };
        let is_empty = empty_vers.is_some_and(|s| s.contains(&inc_ver));
        if ctx.loop_blocks.contains(ctx.cfg.block_name(*pred)) {
            if inc_type.kind() == TypeKind::Known && !is_empty {
                has_body_incoming = true;
                if let Some(t) = inc_type.tcl_type() {
                    body_types.insert(t);
                }
            } else if self_referential && inc_type.kind() == TypeKind::Shimmered {
                has_body_incoming = true;
                body_types.extend(inc_type.shapes().iter().map(TypeShape::coarse));
            }
        } else if inc_type.kind() == TypeKind::Known
            && !is_empty
            && let Some(t) = inc_type.tcl_type()
        {
            entry_types.insert(t);
        }
    }
    if !has_body_incoming {
        return None;
    }
    let mut all_body_types = body_types;
    if let Some(pl) = per_loop.get(&phi.name) {
        all_body_types.extend(pl.iter().copied());
    }
    // The unchanged arm of a conditional append carries the loop header's
    // empty seed in its type union, even though no statement restores it.
    if empty_vers.is_some_and(|empty| {
        let mut incoming = phi
            .incoming
            .iter()
            .filter(|(pred, _)| !this_loop.contains(ctx.cfg.block_name(**pred)))
            .peekable();
        incoming.peek().is_some() && incoming.all(|(_, version)| empty.contains(version))
    }) && per_loop
        .get(&phi.name)
        .is_some_and(|types| types.len() == 1 && types.contains(&TclType::List))
    {
        return None;
    }
    let oscillates =
        entry_types.intersection(&all_body_types).next().is_some() || all_body_types.len() >= 2;
    if !oscillates {
        return None;
    }

    // Anchor on the loop-body statement that actually produced one of the
    // two oscillating types, rather than on whichever incoming def sorts
    // earliest in the source — for an ordinary `while`/`for`/`foreach` that
    // is always the pre-loop initialiser, not the code the developer needs
    // to look at. Falls back to the whole-phi span only when neither type
    // traces to an in-loop def (e.g. the oscillation came purely from the
    // header's own two direct incoming edges).
    let span = [type_b, type_a]
        .into_iter()
        .find_map(|t| per_loop_type_span(&ctx.def_span_lookup(), this_loop, phi.name, t))
        .unwrap_or_else(|| phi_span(phi, ctx.ssa, ctx.def_map));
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

    let var = ctx.ssa.var_name(phi.name);
    Some(ThunkingWarning {
        span,
        variable: var.to_owned(),
        type_a,
        type_b,
        code: DiagCode::S102,
        message: format!(
            "'{var}' oscillates between {a} and {b} across \
             loop iterations (thunking)",
            a = type_name(type_a),
            b = type_name(type_b),
        ),
        related,
    })
}

/// Decide whether a loop variable thunks *within* each iteration even
/// though its loop-header phi is not `Shimmered`: the body's own defs carry
/// two (or more) distinct KNOWN intreps for a self-referential variable, so
/// every pass re-converts between them — `lappend acc $x; set acc "$acc,"`
/// costs a string→list parse and a list→string regeneration per iteration
/// while the header phi sees a consistent string.
///
/// The self-reference requirement keeps fresh-per-pass variables (branch
/// arms assigning independent literals of different types) out: those have
/// no prior-pass value to reinterpret — the same evidence standard the
/// `Shimmered`-header path applies via [`loop_self_referential`].  Empty
/// initialiser versions and destructure-foreach blocks are already excluded
/// by [`per_loop_body_types`]; array-element symbols were excluded by the
/// caller.  Scope-aliased variables (`global` / `variable` / `upvar`
/// declarations — [`ThunkCtx::scope_aliases`]) abstain: their SSA version
/// chain does not correspond to a single local slot — the same
/// alias-unsoundness rationale as the FP-SH-02/15 guards.
fn classify_intra_iteration_thunk(
    ctx: &ThunkCtx<'_>,
    source: tcl_lowering::ssa::SsaSourceView<'_>,
    phi: &Phi,
    this_loop: &HashSet<String>,
    per_loop: &HashMap<Symbol, HashSet<TclType>>,
) -> Option<ThunkingWarning> {
    let body_types = per_loop.get(&phi.name)?;
    if body_types.len() < 2 {
        return None;
    }
    if source.externally_mutable_by(phi.name, ctx.scope_aliases, false, ctx.registry) != Some(false)
    {
        return None;
    }
    if !loop_self_referential(ctx.ssa, this_loop, phi.name) {
        return None;
    }
    // Deterministic pair selection: order by display name so the message
    // and anchor never depend on hash iteration order.
    let mut sorted: Vec<TclType> = body_types.iter().copied().collect();
    sorted.sort_by_key(|t| type_name(*t));
    let (type_a, type_b) = (sorted[0], sorted[1]);
    let span = [type_b, type_a]
        .into_iter()
        .find_map(|t| per_loop_type_span(&ctx.def_span_lookup(), this_loop, phi.name, t))
        .unwrap_or_else(|| phi_span(phi, ctx.ssa, ctx.def_map));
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
    let var = ctx.ssa.var_name(phi.name);
    Some(ThunkingWarning {
        span,
        variable: var.to_owned(),
        type_a,
        type_b,
        code: DiagCode::S102,
        message: format!(
            "'{var}' oscillates between {a} and {b} across \
             loop iterations (thunking)",
            a = type_name(type_a),
            b = type_name(type_b),
        ),
        related,
    })
}

/// Thunking warnings for one function under the caller's value facts.
#[must_use]
pub(super) fn find_thunking_warnings_with_context<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    executable_blocks: &HashSet<BlockId>,
    context: super::ShimmerContext<'_>,
    extra_scope_aliases: Option<&HashSet<String, S>>,
) -> Vec<ThunkingWarning> {
    let registry = context.registry();
    let loop_blocks = loop_body_blocks(cfg);
    let succs = build_successors(cfg);
    let def_map = def_range_map(ssa);
    let mut out = Vec::new();

    let loop_headers = loop_header_names(cfg, &loop_blocks, &succs);
    let preds = build_predecessors(&succs);
    let empty_by_name = empty_value_versions(ssa);
    let destructure = destructure_foreach_blocks(cfg);
    // Alias-shaped names: explicit `global`/`variable`/`upvar` declarations
    // in this body, plus the caller-supplied implicit set (a method's
    // class-declared instance variables, which never appear as statements
    // in the method's own CFG).
    let mut scope_aliases = tcl_analysis::scope_aliases::scan_scope_aliases_with_metadata_context(
        cfg,
        registry,
        context.metadata(),
    );
    if let Some(extra) = extra_scope_aliases {
        scope_aliases.extend(extra.iter().cloned());
    }

    let ctx = ThunkCtx {
        registry,
        cfg,
        ssa,
        types,
        empty_by_name: &empty_by_name,
        loop_blocks: &loop_blocks,
        def_map: &def_map,
        destructure: &destructure,
        scope_aliases: &scope_aliases,
    };

    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let block_name = cfg.block_name(block_id);
        if !loop_headers.contains(block_name) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };

        // Per-loop body types for *this* loop only (sibling loops must not
        // pollute the oscillation check).
        let this_loop = natural_loop_blocks(block_name, &preds, &loop_blocks);
        let per_loop = per_loop_body_types(
            block_name,
            &this_loop,
            &destructure,
            ssa,
            types,
            &empty_by_name,
        );

        for phi in &ssa_block.phis {
            let source = if ssa_block.statements.is_empty() {
                tcl_lowering::ssa::SsaSourceView::at_terminator(ssa, block_id)
            } else {
                tcl_lowering::ssa::SsaSourceView::at_statement(ssa, block_id, 0)
            };
            if let Some(warning) = classify_thunking_phi(&ctx, source, phi, &this_loop, &per_loop) {
                out.push(warning);
            }
        }
    }

    out
}
