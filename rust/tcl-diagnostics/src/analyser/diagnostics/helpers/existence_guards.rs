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

//! The cells a branch condition guards (`info exists` and its kin) and the names a condition's own substitutions write.

use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;

/// Exact cell guarded by a condition and its dominated successor region.
pub(in super::super) type ExistenceGuard = (tcl_names::variable::VariableCellKey, BlockId);

/// Collect `(cell, guard_block)` pairs for every
/// `[info exists X]` / `[array exists X]` branch condition in `fu`.
/// A read of `var` in any block dominated by `guard_block` is guarded
/// (X provably exists).  A positive query guards the true target; a
/// `![info exists X]` query guards the false target. A conjunction guards its
/// true target by every conjunct, and a disjunction its false target by every
/// disjunct: `[info exists x] && B`, `![info exists x] || B`.
pub(in super::super) fn collect_existence_guards(
    fu: &tcl_unit::api::FunctionUnit,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
) -> Vec<ExistenceGuard> {
    use tcl_binding::command_binding::cfg::Terminator;
    let mut guards = Vec::new();
    let Some(metadata) = fu.invocation_metadata_context(registry) else {
        return guards;
    };
    if config.normalized() != fu.source_lexer_config().normalized() {
        return guards;
    }
    for (&condition_block, block) in &fu.cfg.blocks {
        if let Some(Terminator::Branch {
            condition,
            true_target,
            false_target,
            condition_base,
            ..
        }) = &block.terminator
        {
            let resolve = |condition: &tcl_syntax::expr::ExprNode| {
                if fu.ssa.point_contexts.is_some() {
                    condition_base.and_then(|base| {
                        let tokens = tcl_lowering::ssa::SsaSourceView::at_statement(
                            &fu.ssa,
                            condition_block,
                            usize::MAX,
                        )
                        .source_tokens()?;
                        let (query, context) =
                            tcl_binding::existence_query::in_expr_for_diagnostics_at_with_metadata_context(
                                condition,
                                base,
                                tokens,
                                registry,
                                config,
                                Some(metadata),
                            )?;
                        let place = tcl_binding::var_resolve::resolve_literal_place(
                            &query.var, &context, false, registry,
                        );
                        Some((query, tcl_binding::var_resolve::canonical_place_key(&place)?))
                    })
                } else {
                    fu.cfg
                        .source_tokens_at(condition_block, usize::MAX)
                        .filter(|tokens| {
                            tokens.source_binding().and_then(|binding| {
                                binding.original_source_advice_purpose(tokens, metadata, registry)
                            }) == Some(
                                tcl_binding::native::OriginalInvocationSourcePurpose::Logical,
                            )
                        })
                        .and_then(|_| {
                            tcl_binding::existence_query::in_expr_with_metadata_context(
                                condition,
                                registry,
                                config,
                                Some(metadata),
                            )
                        })
                        .and_then(|query| {
                            let symbol = fu
                                .ssa
                                .var_symbol_at_terminator(condition_block, &query.var)?;
                            Some((query, fu.ssa.cell_key(symbol)?.clone()))
                        })
                }
            };
            let resolve = |condition| {
                resolve(condition)
                    .or_else(|| spelled_query(fu, condition_block, condition, registry, config))
                    .or_else(|| {
                        two_way_query(fu, (condition_block, *condition_base), condition, registry)
                    })
            };
            for (edge, target) in [(true, *true_target), (false, *false_target)] {
                let mut atoms = Vec::new();
                bound_atoms(condition, edge, &mut atoms, 0);
                for (atom, value) in atoms {
                    if let Some((query, cell)) = resolve(atom)
                        && value != query.negated
                    {
                        guards.push((cell, target));
                    }
                }
            }
        }
    }
    guards
}

/// The query of a condition after `catch {unset x}`, whose lookup has two
/// outcomes and so no single cell.
fn two_way_query(
    fu: &tcl_unit::api::FunctionUnit,
    (block, base): (BlockId, Option<u32>),
    condition: &tcl_syntax::expr::ExprNode,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<(
    tcl_binding::existence_query::ExistenceQuery,
    tcl_names::variable::VariableCellKey,
)> {
    let tokens =
        tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, usize::MAX).source_tokens();
    let query = tcl_binding::existence_query::QueryReading::for_cfg(
        &fu.cfg,
        registry,
        fu.source_lexer_config(),
        tokens,
        base,
    )
    .for_diagnostics()
    .in_expr(condition)?;
    let symbol = fu.ssa.var_symbol(&query.var)?;
    Some((query, fu.ssa.cell_key(symbol)?.clone()))
}

/// The query an iRules event spells, which has no resolved lookup there. A
/// procedure runs only through `call`, so none takes the command's place.
fn spelled_query(
    fu: &tcl_unit::api::FunctionUnit,
    block: BlockId,
    condition: &tcl_syntax::expr::ExprNode,
    registry: tcl_registry::facts::FactView<'_>,
    config: tcl_lexer::LexerConfig,
) -> Option<(
    tcl_binding::existence_query::ExistenceQuery,
    tcl_names::variable::VariableCellKey,
)> {
    registry.profile().filter(|profile| profile.is_irules())?;
    let query = tcl_binding::existence_query::QueryReading::for_authored_text(registry, config)
        .in_expr(condition)?;
    let tokens = tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block, usize::MAX)
        .source_tokens()?;
    let context = &tokens.source_binding()?.variable_context;
    let place =
        tcl_binding::var_resolve::resolve_literal_place(&query.var, context, false, registry);
    Some((
        query,
        tcl_binding::var_resolve::canonical_place_key(&place)?,
    ))
}

/// The expression evaluated at `(block, index)`, and where its text starts.
pub(in super::super) fn expression_at(
    fu: &tcl_unit::api::FunctionUnit,
    (block, index): (BlockId, usize),
) -> Option<(&tcl_expr::ast::ExprNode, u32)> {
    use tcl_binding::command_binding::cfg::Terminator;
    use tcl_binding::command_binding::ir::Statement;
    let block = fu.cfg.blocks.get(&block)?;
    let (expr, base) = match (block.statements.get(index), block.terminator.as_ref()) {
        (
            Some(
                Statement::AssignExpr {
                    expr, expr_base, ..
                }
                | Statement::ExprEval {
                    expr, expr_base, ..
                },
            ),
            _,
        )
        | (
            None,
            Some(Terminator::Return {
                expr: Some(expr),
                expr_base,
                ..
            }),
        ) => (expr, expr_base),
        (
            None,
            Some(Terminator::Branch {
                condition,
                condition_base,
                ..
            }),
        ) => (condition, condition_base),
        _ => return None,
    };
    Some((expr, (*base)?))
}

/// An original read inside an expression can be guarded by an earlier operand,
/// as in `[info exists x] && $x`.
pub(in super::super) fn original_condition_read_is_guarded(
    fu: &tcl_unit::api::FunctionUnit,
    point: (BlockId, usize),
    span: tcl_lexer::Span,
    cell: &tcl_names::variable::VariableCellKey,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let Some((condition, base)) = expression_at(fu, point) else {
        return false;
    };
    let tokens =
        tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, point.0, point.1).source_tokens();
    let reading = tcl_analysis::condition_facts::ConditionReading {
        registry,
        config: fu.source_lexer_config(),
        policy: tcl_values::expr::FoldPolicy::from_registry(registry),
        trusted: &|_| false,
        existence: tcl_binding::existence_query::QueryReading::for_cfg(
            &fu.cfg,
            registry,
            fu.source_lexer_config(),
            tokens,
            Some(base),
        )
        .for_diagnostics(),
    };
    tcl_analysis::condition_facts::condition_read_guards(condition, base, reading)
        .iter()
        .any(|(read, guarded)| fu.abs_span(*read) == span && guarded == cell)
}

/// Names a branch condition's own `[…]` substitutions write: the `<cond>`
/// kill-set the CFG records ahead of the branch. C Tcl evaluates the
/// condition, and so every write it makes, before either arm runs.
#[derive(Default)]
pub(in super::super) struct ConditionWrites {
    /// `(name, true arm)` for a condition that is one bare substitution
    /// (`if {[regexp … m]}`): its arm runs only on a true result, which the
    /// writing commands (`regexp`, `scan`, `gets`, `catch`) give only after
    /// assigning their output variables.
    truthy: Vec<(String, BlockId)>,
    /// `(name, condition block)` for every condition substitution's write.
    written: Vec<(String, BlockId)>,
    /// `(name, condition block)` for what the text of a condition sets where
    /// the CFG records only that it ran a script, as it does for
    /// `if {[catch {gets $in x}]}` in a body with an `eval`.
    spelled: Vec<(String, BlockId)>,
}

impl ConditionWrites {
    /// Whether a possibly-missing read of `name` in `block` follows a
    /// condition that writes it: inside the true arm of a bare substitution
    /// condition, or after any condition write when the read is not a
    /// proved absence on every path (`may_be_defined`). A proved absence —
    /// a `regexp` that provably never matches — still reports.
    pub(in super::super) fn covers(
        &self,
        name: &str,
        ssa: &tcl_lowering::ssa::SsaFunction,
        block: BlockId,
        may_be_defined: bool,
    ) -> bool {
        let follows = |writes: &[(String, BlockId)]| {
            writes.iter().any(|(written, condition)| {
                written == name && block != *condition && block_dominated_by(ssa, block, *condition)
            })
        };
        self.truthy
            .iter()
            .any(|(written, arm)| written == name && block_dominated_by(ssa, block, *arm))
            || may_be_defined && follows(&self.written)
            || follows(&self.spelled)
    }
}

pub(in super::super) fn collect_condition_writes(
    fu: &tcl_unit::api::FunctionUnit,
    set_names: impl Fn(&str) -> Vec<String>,
) -> ConditionWrites {
    use tcl_binding::command_binding::ir::{Statement, SyntheticMarker};
    let mut out = ConditionWrites::default();
    for (&block_id, block) in &fu.cfg.blocks {
        let Some(tcl_binding::command_binding::cfg::Terminator::Branch {
            condition,
            true_target,
            ..
        }) = &block.terminator
        else {
            continue;
        };
        let unread = block.statements.iter().any(|statement| {
            matches!(statement, Statement::Barrier { tokens: Some(tokens), .. }
                if tokens.synthetic == Some(SyntheticMarker::GlobalFrameScript))
        });
        if unread {
            let names = condition.command_texts().into_iter().flat_map(|text| {
                let text = text.strip_prefix('[').unwrap_or(&text);
                set_names(text.strip_suffix(']').unwrap_or(text))
            });
            out.spelled.extend(names.map(|name| (name, block_id)));
        }
        for tested in condition.vars_with_config(fu.source_lexer_config()) {
            let along = written_along_with(fu, &tested, block_id);
            out.written
                .extend(along.into_iter().map(|name| (name, block_id)));
        }
        for statement in &block.statements {
            let Statement::Call {
                defs,
                tokens: Some(tokens),
                ..
            } = statement
            else {
                continue;
            };
            if tokens.synthetic != Some(SyntheticMarker::Condition) {
                continue;
            }
            for name in defs {
                if matches!(condition, tcl_expr::ast::ExprNode::Command { .. }) {
                    out.truthy.push((name.clone(), *true_target));
                }
                out.written.push((name.clone(), block_id));
            }
        }
    }
    out
}

/// The other names a statement ahead of the branch in `block` writes where it
/// sets `tested`: `fd`, for `if {$rc}` after `set rc [catch {set fd [open $f]}]`.
fn written_along_with(
    fu: &tcl_unit::api::FunctionUnit,
    tested: &str,
    block: BlockId,
) -> Vec<String> {
    use tcl_binding::command_binding::ir::Statement;
    let ahead = |id: BlockId| block_dominated_by(&fu.ssa, block, id);
    let names = |statement: &Statement| match statement {
        Statement::Call { defs, .. } => defs.clone(),
        _ => tcl_lowering::ssa::defs_of(statement),
    };
    // What a command's substitutions write is a statement of its own, at the
    // command's span.
    let written_at = |statements: &[Statement], span| -> Vec<String> {
        statements
            .iter()
            .filter(|statement| statement.span() == span)
            .flat_map(names)
            .collect()
    };
    fu.cfg
        .blocks
        .iter()
        .filter(|(id, _)| ahead(**id))
        .flat_map(|(_, data)| {
            data.statements
                .iter()
                .filter(|statement| names(statement).iter().any(|name| name == tested))
                .flat_map(|statement| written_at(&data.statements, statement.span()))
        })
        .filter(|name| name != tested)
        .collect()
}

/// True when `block` is dominated by `dom` (walking the SSA immediate
/// dominator chain; a block dominates itself).
pub(in super::super) fn block_dominated_by(
    ssa: &tcl_lowering::ssa::SsaFunction,
    block: BlockId,
    dom: BlockId,
) -> bool {
    let mut cur = block;
    loop {
        if cur == dom {
            return true;
        }
        match ssa.idom.get(&cur) {
            Some(Some(parent)) => cur = *parent,
            _ => return false,
        }
    }
}

/// The query operands of `node` whose truth value the branch's `edge`
/// decides, each with that value: both operands of `&&` on its true edge and
/// of `||` on its false edge, through `!`. Nothing else is implied.
pub(in super::super) fn bound_atoms<'a>(
    node: &'a tcl_syntax::expr::ExprNode,
    edge: bool,
    out: &mut Vec<(&'a tcl_syntax::expr::ExprNode, bool)>,
    depth: u32,
) {
    use tcl_expr::ast::{BinOp, UnaryOp};
    use tcl_syntax::expr::ExprNode;
    if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    match node {
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => bound_atoms(operand, !edge, out, depth + 1),
        ExprNode::Binary { op, left, right }
            if (edge && matches!(op, BinOp::And | BinOp::WordAnd))
                || (!edge && matches!(op, BinOp::Or | BinOp::WordOr)) =>
        {
            bound_atoms(left, edge, out, depth + 1);
            bound_atoms(right, edge, out, depth + 1);
        }
        // `[info exists x] == 0`: of a comparison that says only what the value
        // is not, nothing is known of its truth.
        ExprNode::Binary {
            op: op @ (BinOp::Eq | BinOp::Ne),
            left,
            right,
        } => {
            let constant = |node: &ExprNode| match node {
                ExprNode::Literal { text, .. } if text == "0" => Some(false),
                ExprNode::Literal { text, .. } if text == "1" => Some(true),
                _ => None,
            };
            let equal = edge == (*op == BinOp::Eq);
            let bound = match (constant(left), constant(right)) {
                (Some(value), None) => Some((right, value)),
                (None, Some(value)) => Some((left, value)),
                _ => None,
            };
            if let Some((operand, value)) = bound.filter(|&(_, value)| equal || !value) {
                bound_atoms(operand, equal == value, out, depth + 1);
            }
        }
        ExprNode::Command { .. } => out.push((node, edge)),
        _ => {}
    }
}
