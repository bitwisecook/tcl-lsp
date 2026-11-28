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

//! Pattern-recognition optimiser pass.
//!
//! Entry points:
//!
//! - **`optimise_incr_idioms`** (`O114`) — rewrite
//!   `set x [expr {$x ± N}]` to `incr x N`.
//! - **`optimise_end_offset_indexes`** (`O128`) — rewrite length
//!   arithmetic index args to `end` / `end-N` (in [`super::end_offset`]).
//! - **`optimise_string_build_chains`** (`O104` / `O130`) — fold
//!   write-only `set`+`append`/`lappend` build chains into a single
//!   `set` (in [`super::chain_fold`]).
//! - **`optimise_multi_set_packing`** (`O119`) — detect three
//!   or more contiguous `set` commands with safe-literal
//!   values and emit a hint-only `O119` suggesting a
//!   `lassign {lit1 lit2 …} var1 var2 …` replacement
//!   (appropriate on Tcl 8.5 / 8.6; Tcl 9.0 prefers individual
//!   sets).
//!
//! O119 remains hint-only. O104/O130 now emit applied folds; the source
//! span allocation matches the canonical
//! `docs/generated/optimisation_codes.md` table.

use std::collections::HashSet;
use tcl_core_types::DiagCode;

use crate::compilation_unit::CompilationUnit;
use crate::ir::{Module, Script, Statement};
use crate::naming::normalise_var_name;

use super::helpers::literals::is_safe_word;
use super::helpers::spans::{original_statement_rewrite_span, statement_delete_rewrite_range};
use super::{Optimisation, PassContext};
use tcl_syntax::naming::is_static_variable_source_word;

/// Run the pattern-recognition pass.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    // O119 moves and deletes `set` statements, so a function with a
    // computed variable name (`set $name …`) abstains from packing —
    // the shared value-motion barrier. O114 (`set`/`expr`
    // → `incr`) rewrites a statement in place and stays on.
    let top_pack = !cu.top_level.dynamic_barrier_blocks_value_motion();
    walk_script(ctx, &cu.ir_module.top_level, &cu.ir_module, top_pack, 0);
    for (qname, proc) in &cu.ir_module.procedures {
        let fu = cu.procedures.get(qname);
        let pack = fu.is_some_and(|f| !f.dynamic_barrier_blocks_value_motion());
        walk_script(ctx, &proc.body, &cu.ir_module, pack, 0);
    }
    // O128 — end-offset index rewrites (its own segment-level walk over
    // the same source).
    super::end_offset::run(ctx, cu);
    // O104 / O130 — applied write-only build-chain folds (replaces the old
    // hint-only detector; owns its own per-function escape gate).
    super::chain_fold::run(ctx, cu);
}

/// `depth` is the nesting level of `script` — see
/// [`super::MAX_OPTIMISER_WALK_DEPTH`]. `pack` gates the O119 multi-`set`
/// packing (off for a function whose dynamic-name barrier blocks value
/// motion — see [`run`]).
fn walk_script(
    ctx: &mut PassContext<'_>,
    script: &Script,
    module: &Module,
    pack: bool,
    depth: u32,
) {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) || !script.is_authored_source() {
        return;
    }
    if pack {
        detect_multi_set_packing(ctx, script);
    }
    for stmt in &script.statements {
        walk_statement(ctx, script, stmt, module, pack, depth);
    }
}

/// Minimum number of `set`s to pack into a `lassign` / `foreach`.
const SET_PACK_MIN_GROUP: usize = 3;

/// O119 — pack three or more consecutive `set VAR LITERAL` statements
/// (distinct variables, safe literal values) into one `lassign` (Tcl
/// 8.5 / 8.6) or `foreach {…} {…} {break}` (8.4), retaining hints and paired suggestions until the
/// shared grouped-store proof closes completion, effects and object sharing. Skipped on Tcl 9.0, where individual
/// `set`s are faster. Handles only the strictly-consecutive case;
/// interspersed candidates are not reordered.
fn detect_multi_set_packing(ctx: &mut PassContext<'_>, script: &Script) {
    let stmts = &script.statements;

    let mut i = 0;
    while i < stmts.len() {
        // Gather a maximal run of consecutive static sets with distinct,
        // non-cross-event variables.
        let mut run: Vec<(usize, String, String)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut j = i;
        while j < stmts.len() {
            let Some((var_key, var_word, value)) = static_packing_set(&stmts[j]) else {
                break;
            };
            if ctx.cross_event_vars.contains(&var_key) || !seen.insert(var_key) {
                break;
            }
            run.push((j, var_word, value));
            j += 1;
        }
        if run.len() >= SET_PACK_MIN_GROUP
            && let Some(assessment) =
                super::store_packing::assess_grouped_store_rewrite(script, i, run.last().unwrap().0)
        {
            emit_set_pack(ctx, stmts, &run, assessment);
        }
        i = if j > i { j } else { i + 1 };
    }
}

/// Extract a packable static `set var literal` as `(var_key, var_word,
/// value)`. Handles both lowering shapes: an integer literal lowers to
/// `AssignConst`, other static literals to `AssignValue` (whose value word
/// must be a single static `Esc`/`Str` token with no back-substitution).
fn static_packing_set(stmt: &Statement) -> Option<(String, String, String)> {
    let (name, value) = match stmt {
        Statement::AssignConst { name, value, .. } => (name, value),
        Statement::AssignValue {
            name,
            value,
            value_needs_backsubst,
            tokens,
            ..
        } => {
            if *value_needs_backsubst {
                return None;
            }
            let tokens = tokens.as_ref()?;
            let kind = tokens.argv_kinds.get(2)?;
            if !tokens.single_token_word.get(2).copied().unwrap_or(false)
                || !matches!(kind, tcl_lexer::TokenType::Esc | tcl_lexer::TokenType::Str)
            {
                return None;
            }
            (name, value)
        }
        _ => return None,
    };
    if !is_static_variable_source_word(name) || !is_safe_word(value) {
        return None;
    }
    Some((
        normalise_var_name(name).to_owned(),
        name.clone(),
        value.clone(),
    ))
}

/// Emit the O119 pack rewrite (over the last set) + deletions of the
/// earlier sets, sharing one group.
fn emit_set_pack(
    ctx: &mut PassContext<'_>,
    stmts: &[Statement],
    run: &[(usize, String, String)],
    assessment: super::store_packing::StorePackingAssessment,
) {
    let source = ctx.source;
    let Some(extents) = run
        .iter()
        .map(|(index, _, _)| original_statement_rewrite_span(ctx, stmts[*index].span()))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let group = ctx.alloc_group();
    let var_words = run
        .iter()
        .map(|(_, w, _)| w.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let value_words = run
        .iter()
        .map(|(_, _, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let (replacement, pack_msg, del_msg) =
        if assessment.target == super::store_packing::StorePackingTarget::Lassign {
            (
                format!("lassign {{{value_words}}} {var_words}"),
                "Pack set statements into lassign",
                "Remove packed set (moved to lassign)",
            )
        } else {
            (
                format!("foreach {{{var_words}}} {{{value_words}}} {{break}}"),
                "Pack set statements into foreach",
                "Remove packed set (moved to foreach)",
            )
        };

    let mut pack = Optimisation::new(
        DiagCode::O119,
        pack_msg,
        *extents.last().unwrap(),
        replacement,
    );
    pack.group = Some(group);
    pack.hint_only = true;
    pack.message.push_str(match assessment.decline {
        super::store_packing::StorePackingDecline::EnclosingResult => {
            "; final command result would change"
        }
        super::store_packing::StorePackingDecline::UnknownResultUse => {
            "; enclosing result use is unproved"
        }
        super::store_packing::StorePackingDecline::UnprovedOutputSchedule => {
            "; native store schedule equivalence is unproved"
        }
    });
    ctx.report(pack);

    for ((idx, _, _), full) in run[..run.len() - 1].iter().zip(extents.iter().copied()) {
        let next_start = stmts.get(idx + 1).map(|s| s.span().start() as usize);
        let mut del = Optimisation::new(
            DiagCode::O119,
            del_msg,
            statement_delete_rewrite_range(source, full, next_start),
            "",
        );
        del.group = Some(group);
        del.hint_only = true;
        ctx.report(del);
    }
}

fn walk_statement(
    ctx: &mut PassContext<'_>,
    script: &Script,
    stmt: &Statement,
    module: &Module,
    pack: bool,
    depth: u32,
) {
    match stmt {
        Statement::AssignExpr { span, .. }
        | Statement::AssignValue { span, .. }
        | Statement::Call { span, .. } => {
            if let Some(proof) = ctx.registry.and_then(|registry| {
                crate::increment_rewrite::assess_increment_rewrite(script, stmt, registry, module)
            }) {
                let Some(rewrite_span) = original_statement_rewrite_span(ctx, *span) else {
                    return;
                };
                let replacement = proof.replacement();
                ctx.report(Optimisation::new(
                    DiagCode::O114,
                    "Use incr instead of set/expr",
                    rewrite_span,
                    replacement,
                ));
            }
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                walk_script(ctx, &c.body, module, pack, depth + 1);
            }
            if let Some(b) = else_body {
                walk_script(ctx, b, module, pack, depth + 1);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            walk_script(ctx, init, module, pack, depth + 1);
            walk_script(ctx, next, module, pack, depth + 1);
            walk_script(ctx, body, module, pack, depth + 1);
        }
        Statement::While { body, .. }
        | Statement::Catch { body, .. }
        | Statement::Foreach { body, .. } => walk_script(ctx, body, module, pack, depth + 1),
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            walk_script(ctx, body, module, pack, depth + 1);
            for h in handlers {
                walk_script(ctx, &h.body, module, pack, depth + 1);
            }
            if let Some(fb) = finally_body {
                walk_script(ctx, fb, module, pack, depth + 1);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    walk_script(ctx, b, module, pack, depth + 1);
                }
            }
            if let Some(b) = default_body {
                walk_script(ctx, b, module, pack, depth + 1);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
fn var_matches(target: &str, candidate: &str) -> bool {
    crate::naming::normalise_var_name(&format!("${candidate}")) == target
}

#[cfg(test)]
fn format_incr(name: &str, amount: i64) -> String {
    if amount == 1 {
        format!("incr {name}")
    } else {
        format!("incr {name} {amount}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
            .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
    }

    fn run_pass(source: &str) -> Vec<Optimisation> {
        let registry = registry();
        let cu = CompilationUnit::build_for(source, &registry, false);
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let mut ctx = super::super::manager::build_pass_context(&cu, &registry, Some(profile));
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    // helpers

    #[test]
    fn var_matches_normalises_dollar_prefix() {
        assert!(var_matches("x", "x"));
        assert!(!var_matches("x", "y"));
    }

    #[test]
    fn format_incr_omits_amount_for_plus_one() {
        assert_eq!(format_incr("x", 1), "incr x");
        assert_eq!(format_incr("x", 5), "incr x 5");
        assert_eq!(format_incr("x", -3), "incr x -3");
    }
}
