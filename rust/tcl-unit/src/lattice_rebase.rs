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

//! Offset rebasing for a memoised [`FunctionUnit`]; the IR and CFG walks are
//! [`tcl_ir::rebase`]'s.
//!
//! The per-procedure lattice cache keys on a procedure's **body source** (not
//! its position), so a body that is unchanged but *shifted* (lines inserted
//! above it) is a cache hit.  The cached unit's CFG/SSA/SCCP spans are
//! absolute, though, so on such a hit we must shift every span by the
//! difference between the procedure's current definition offset and the offset
//! the cached unit was built at.  The result is then byte-identical to a
//! freshly-built unit at the new position.
//!
//! Only the span-carrying parts of a [`FunctionUnit`] are traversed (every
//! other lattice field — `types`/`taints`/`rendered_props`/`def_use`/
//! `memory_ssa`/SSA phis — is span-free): the CFG block statements +
//! terminators + loop-node spans + inlined-`eval` body spans, the SSA blocks'
//! cloned statements (read for positions by some emitters), and the SCCP
//! constant-branch, route-explanation, template-plan and selection spans.
//! `ExprNode` carries *relative* offsets anchored to a statement span we shift,
//! so it needs no rebasing — but the absolute `expr_base` / `condition_base`
//! anchors those offsets map through do.

use crate::compilation_unit::FunctionUnit;

/// Shift every absolute span in `fu` by `delta` bytes (signed).  A no-op for
/// `delta == 0`.
pub(crate) fn rebase_function_unit(fu: &mut FunctionUnit, delta: i64) {
    if delta == 0 {
        return;
    }
    fu.invalidate_semantic_values();
    tcl_ir::rebase::rebase_function(&mut fu.cfg, delta);
    fu.cfg.facts.rebase_offsets(delta);
    // SSA holds its own clones of the IR statements; some emitters read spans
    // from them (`stmt.statement.span()`), so rebase those too.
    for block in fu.ssa.blocks.values_mut() {
        for ssa_stmt in &mut block.statements {
            tcl_ir::rebase::rebase_statement(&mut ssa_stmt.statement, delta);
        }
    }
    if let Some(points) = &mut fu.ssa.point_contexts {
        points.rebase_source_tokens(delta);
    }
    for cb in &mut fu.sccp.constant_branches {
        tcl_ir::rebase::rebase_optional_span(&mut cb.span, delta);
    }
    for explanation in &mut fu.sccp.explanations {
        tcl_ir::rebase::rebase_span(&mut explanation.span, delta);
    }
    // A template plan's own spans are offsets into its word; only the
    // word's span is absolute.
    for record in &mut fu.sccp.template_plans {
        tcl_ir::rebase::rebase_span(&mut record.span, delta);
    }
    // A selection's statement span and every arm's pattern span.
    for record in &mut fu.sccp.selections {
        tcl_ir::rebase::rebase_span(&mut record.span, delta);
        for span in &mut record.arm_pattern_spans {
            tcl_ir::rebase::rebase_span(span, delta);
        }
    }
    // An enumerated loop's statement span.
    for record in &mut fu.sccp.loop_enumerations {
        tcl_ir::rebase::rebase_span(&mut record.span, delta);
    }
}
