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

use tcl_analysis::sccp::{SccpResult, cfg_order};
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction};
use tcl_lowering::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
use tcl_model::types::{TypeKind, TypeLattice, TypeShape};

use super::ShimmerWarning;
use super::span::{def_range_map, phi_span};
use super::thunking::{
    DefSpanLookup, destructure_foreach_blocks, empty_value_versions, per_loop_body_types,
    per_loop_type_span,
};
use tcl_model::types::type_name;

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
    empty_by_name: &'a HashMap<Symbol, HashSet<Version>>,
    loop_blocks: &'a HashSet<String>,
    loop_body_types: &'a HashMap<Symbol, HashSet<TclType>>,
    def_map: &'a HashMap<ValueKey, tcl_lexer::Span>,
    /// Destructure-foreach blocks excluded from in-loop def anchoring —
    /// see [`destructure_foreach_blocks`].
    destructure: &'a HashSet<String>,
    /// The existence fact each version is established with — an arm on
    /// which the variable is unbound carries no representation.
    existence: &'a HashMap<ValueKey, Existence>,
}

/// The per-predecessor type evidence of one phi's incomings, split by
/// loop-body vs entry edges (empty-literal versions excluded).
#[derive(Default)]
struct IncomingTypes {
    entry_types: HashSet<TclType>,
    body_types: HashSet<TclType>,
    nonempty_known: HashSet<TclType>,
    has_shimmered_incoming: bool,
}

/// Classify each incoming version of `phi` as entry / loop-body evidence —
/// the shared preamble of the merge-shimmer verdict.
fn classify_incoming_types(ctx: &PhiCtx<'_>, phi: &Phi) -> IncomingTypes {
    let empty_vers = ctx.empty_by_name.get(&phi.name);
    let mut out = IncomingTypes::default();
    for (pred, &inc_ver) in &phi.incoming {
        if inc_ver == 0 {
            continue;
        }
        // An arm on which the variable is unbound (`if {$c} {unset x}`)
        // brings no intrep to the merge, whatever its definition is typed
        // (#2133).
        if ctx.existence.get(&(phi.name, inc_ver)) == Some(&Existence::Unbound) {
            continue;
        }
        let Some(inc_type) = ctx.types.get(&(phi.name, inc_ver)) else {
            continue;
        };
        if inc_type.kind() == TypeKind::Unknown {
            continue;
        }
        let is_empty = empty_vers.is_some_and(|s| s.contains(&inc_ver));
        if inc_type.kind() == TypeKind::Known && !is_empty {
            if let Some(t) = inc_type.tcl_type() {
                if ctx.loop_blocks.contains(ctx.cfg.block_name(*pred)) {
                    out.body_types.insert(t);
                } else {
                    out.entry_types.insert(t);
                }
                out.nonempty_known.insert(t);
            }
        } else if inc_type.kind() == TypeKind::Shimmered {
            out.has_shimmered_incoming = true;
        }
    }
    out
}

/// Decide whether one phi node is a genuine merge-point shimmer, returning
/// the warning when it is (the per-phi body of [`find_phi_shimmers`]).
fn classify_phi_shimmer(ctx: &PhiCtx<'_>, phi: &Phi, in_loop: bool) -> Option<ShimmerWarning> {
    // Aggregate root-refresh phis merge independent element writes. The
    // physical SSA owner distinguishes them from later scalar lifetimes.
    if ctx.ssa.is_array_root_refresh_version(phi.name, phi.version) {
        return None;
    }
    let lattice = ctx.types.get(&(phi.name, phi.version))?;
    if lattice.kind() != TypeKind::Shimmered {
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
    let incoming = classify_incoming_types(ctx, phi);
    let IncomingTypes {
        entry_types,
        body_types,
        nonempty_known,
        has_shimmered_incoming,
    } = incoming;
    if in_loop {
        let mut all_body = body_types;
        if let Some(pl) = ctx.loop_body_types.get(&phi.name) {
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
            empty_by_name: ctx.empty_by_name,
            def_map: ctx.def_map,
            destructure: ctx.destructure,
        };
        members
            .iter()
            .rev()
            .find_map(|&t| per_loop_type_span(&look, ctx.loop_blocks, phi.name, t))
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
) -> Vec<ShimmerWarning> {
    let executable_blocks: &HashSet<BlockId> = &sccp.executable_blocks;
    let def_map = def_range_map(ssa);
    let empty_by_name = empty_value_versions(ssa);
    let destructure = destructure_foreach_blocks(cfg);
    // The phi pass uses the *function-wide* loop-body type map (unlike the
    // per-loop S102 thunking pass), built from the whole loop-block set.
    let loop_body_types =
        per_loop_body_types("", loop_blocks, &destructure, ssa, types, &empty_by_name);
    let ctx = PhiCtx {
        cfg,
        ssa,
        types,
        empty_by_name: &empty_by_name,
        loop_blocks,
        loop_body_types: &loop_body_types,
        def_map: &def_map,
        destructure: &destructure,
        existence: &sccp.existence,
    };
    let mut out = Vec::new();

    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };
        let in_loop = loop_blocks.contains(cfg.block_name(block_id));

        for phi in &ssa_block.phis {
            if let Some(warning) = classify_phi_shimmer(&ctx, phi, in_loop) {
                out.push(warning);
            }
        }
    }

    out
}
