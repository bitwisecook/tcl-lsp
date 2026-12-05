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

//! Expression-level shimmer detection (S100).
//!
//! `[expr]` arithmetic operators require numeric operands; string
//! comparison operators (`eq`, `ne`, `lt`, `le`, `gt`, `ge`) require
//! string values.  Using a value of the wrong type in an expression
//! forces a silent intrep conversion:
//!
//! - A `String` variable in an arithmetic binary op (`+`, `-`, `*`, …)
//!   → `String → Int/Double` shimmer.
//! - An `Int` or `Double` variable in a string comparison op (`eq`, `ne`,
//!   `lt`, `le`, `gt`, `ge`) → `Int/Double → String` shimmer.
//!
//! This pass walks every [`Statement::AssignExpr`] and
//! [`Statement::ExprEval`] in every SCCP-executable block and recurses
//! into the expression AST looking for such mismatches.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_lexer::Span;
use tcl_registry::TclType;

use tcl_analysis::sccp::cfg_order;
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::Statement;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_lowering::ssa::{SsaFunction, Symbol, ValueKey};
use tcl_model::types::{TypeKind, TypeLattice};
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
use tcl_values::lattice::LatticeValue;

use super::ShimmerWarning;
use super::hints::is_free_first_conversion;

/// Find expression-level shimmer warnings for a function.
///
/// Covers two expression sites:
/// 1. **`AssignExpr` / `ExprEval` statements** — `set x [expr {…}]` and
///    standalone `expr {…}`.
/// 2. **`Terminator::Branch` conditions** — the predicate of every
///    `if`/`while`/`for` construct.  Variable versions are resolved from
///    the retained actual source reference, including changes performed by
///    an earlier substitution in the same expression.
#[must_use]
pub(crate) fn find_expr_shimmers_with_context(
    cfg: &CfgFunction,
    commit_ctx: &super::commit::CommitCtx<'_>,
    (executable_blocks, in_force): (
        &HashSet<BlockId>,
        &HashMap<(BlockId, ValueKey), TypeLattice>,
    ),
    facts: &super::ShimmerFacts,
) -> Vec<ShimmerWarning> {
    let super::commit::CommitCtx {
        registry: _,
        context,
        ssa,
        source: _,
        types,
        values,
        folded,
    } = *commit_ctx;
    let mut out = Vec::new();
    let loop_blocks = &facts.loop_blocks;

    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };
        // An expr-operator shimmer inside a loop body re-converts the operand
        // every iteration (S101); outside a loop it is one-time (S100).
        let in_loop = loop_blocks.contains(cfg.block_name(block_id));
        // Per-block de-duplication keyed on (statement span, variable): several
        // operands of the same statement that name the same variable emit one
        // warning, not one per operand.
        let mut seen: HashSet<(Span, String)> = HashSet::new();
        // The committed-intrep walker replays the commit transfer in step with
        // this walk, so each expr's operands see the state just before it.
        let mut commit_walker = facts.commit.walker(commit_ctx, block_id);
        let block_types = super::BlockTypes::at(types, in_force, block_id);

        // 1. SSA statements: AssignExpr and ExprEval.
        for (index, ss) in ssa_block.statements.iter().enumerate() {
            match &ss.statement {
                Statement::AssignExpr {
                    expr,
                    span,
                    expr_base,
                    ..
                }
                | Statement::ExprEval {
                    expr,
                    span,
                    expr_base,
                    ..
                } => {
                    let mut ctx = ExprShimmerCtx {
                        types: block_types,
                        values,
                        source: tcl_lowering::ssa::SsaSourceView::at_statement(
                            ssa, block_id, index,
                        ),
                        folded,
                        commit: &commit_walker,
                        stmt_span: *span,
                        expr_base: *expr_base,
                        executed_source: None,
                        in_loop,
                        seen: &mut seen,
                        out: &mut out,
                    };
                    collect_expr_shimmers(&mut ctx, expr, 0);
                }
                // An `[expr …]` written inside another command's word, such as
                // `puts [expr {$d % 2}]`. The lowerer turns a *statement* `expr`
                // into the node above but leaves a nested one as opaque
                // argument text,
                // so it is lifted and parsed here (see [`tcl_binding::word_subst`]).
                // Operands retain the nested expression's original source base
                // and each read's actual place/version snapshot.
                //
                // Both statement kinds that carry substitutable words are
                // lifted, for the reason the arm exists at all: the outer
                // command decides nothing about what Tcl evaluates inside a
                // word, so `set r [list [expr {0 in $x}]]` runs the same
                // expression as `puts [list [expr {0 in $x}]]`. Only the
                // Lifting only the `Call` half would leave the assignment
                // spelling reporting nothing. A `set x [expr {…}]` whose
                // value word *is* the substitution never reaches here — the
                // lowerer already made it the `AssignExpr` above — so the two
                // arms cannot both report the same expression.
                Statement::Call { tokens, .. } | Statement::AssignValue { tokens, .. } => {
                    let mut expressions = context.lifted_expressions(tokens.as_ref());
                    if matches!(ss.statement, Statement::Call { .. })
                        && let Some(tokens) = tokens
                        && let Some(expression) = context.expression(tokens, ss.statement.span())
                    {
                        expressions.push(expression);
                    }
                    for lifted in expressions {
                        let mut ctx = ExprShimmerCtx {
                            types: block_types,
                            values,
                            source: tcl_lowering::ssa::SsaSourceView::at_statement(
                                ssa, block_id, index,
                            ),
                            folded,
                            commit: &commit_walker,
                            // The substitution's own extent, so the report
                            // points at `[expr …]` rather than the whole
                            // enclosing command.
                            stmt_span: lifted.span,
                            expr_base: lifted.expression_base,
                            executed_source: lifted.executed_source.as_ref(),
                            in_loop,
                            seen: &mut seen,
                            out: &mut out,
                        };
                        collect_expr_shimmers(&mut ctx, &lifted.expression, 0);
                    }
                }
                _ => {}
            }
            commit_walker.step(&ss.statement, &ss.uses);
        }

        // 2. Terminator expressions: an `if`/`while`/`for` predicate, and a
        //    `return [expr {…}]` value.
        collect_terminator_shimmers(
            &mut TerminatorWalk {
                cfg,
                ssa,
                types: block_types,
                values,
                folded,
                block_id,
                commit: &commit_walker,
                in_loop,
            },
            &mut seen,
            &mut out,
        );
    }

    out
}

/// Everything one block's terminator walk needs that is constant across it.
struct TerminatorWalk<'a> {
    cfg: &'a CfgFunction,
    ssa: &'a SsaFunction,
    /// The type lattice as the block reads it.
    types: super::BlockTypes<'a>,
    values: &'a HashMap<ValueKey, LatticeValue>,
    folded: &'a HashMap<ValueKey, tcl_analysis::value_transfer::FoldedType>,
    block_id: BlockId,
    /// The versions in scope when a terminator is evaluated — after every
    /// statement of its block has run.
    commit: &'a super::commit::CommitWalker<'a>,
    in_loop: bool,
}

/// Walk the expression a block's terminator evaluates, if it has one.
///
/// Both arms are expressions Tcl evaluates in this frame, so both are walked
/// on the same terms as a statement `expr`. Without the `return` arm,
/// `expr {$u0 * $dx}` as a statement is
/// walked while `return [expr {$u0 * $dx}]` is not, so the same expression
/// reported differently depending only on its position. The lowerer already
/// parses it onto `Terminator::Return::expr`, and leaves that `None` for the
/// braced `return {[expr …]}` that Tcl never evaluates, so reading it is both
/// free and exact.
fn collect_terminator_shimmers(
    walk: &mut TerminatorWalk<'_>,
    seen: &mut HashSet<(Span, String)>,
    out: &mut Vec<ShimmerWarning>,
) {
    let Some(terminator) = walk
        .cfg
        .blocks
        .get(&walk.block_id)
        .and_then(|b| b.terminator.as_ref())
    else {
        return;
    };
    // Both branches and returned expressions retain the parser's original
    // expression base, so positioned reads use their actual source extent.
    let (expr, span, expr_base) = match terminator {
        Terminator::Branch {
            condition,
            span,
            condition_base,
            ..
        } => (condition, *span, *condition_base),
        Terminator::Return {
            expr: Some(expr),
            span,
            expr_base,
            ..
        } => (expr, *span, *expr_base),
        _ => return,
    };
    let mut ctx = ExprShimmerCtx {
        types: walk.types,
        values: walk.values,
        source: tcl_lowering::ssa::SsaSourceView::at_terminator(walk.ssa, walk.block_id),
        folded: walk.folded,
        commit: walk.commit,
        stmt_span: span.unwrap_or_else(|| Span::new(0, 0)),
        expr_base,
        executed_source: None,
        in_loop: walk.in_loop,
        seen,
        out,
    };
    collect_expr_shimmers(&mut ctx, expr, 0);
}

/// Read-only context + warning sinks threaded through one expr walk.
///
/// `source` / `stmt_span` / `in_loop` are constant for a single
/// `collect_expr_shimmers` recursion (they describe the statement whose expr
/// is being walked); `seen` / `out` accumulate de-duplicated warnings.
struct ExprShimmerCtx<'a> {
    /// The type lattice as the block reads it.
    types: super::BlockTypes<'a>,
    /// SCCP constant values, for the uncommitted-value ("pure string") check —
    /// a pure operand that is a valid instance of the required type converts for
    /// free, so it must not be flagged (see [`is_free_first_conversion`]).
    values: &'a HashMap<ValueKey, LatticeValue>,
    source: tcl_lowering::ssa::SsaSourceView<'a>,
    folded: &'a HashMap<ValueKey, tcl_analysis::value_transfer::FoldedType>,
    /// Committed-intrep state just before this statement ([`super::commit`]) —
    /// an operand whose value already committed a different intrep on every
    /// path genuinely re-represents here even when the lattice sees no
    /// mismatch.
    commit: &'a super::commit::CommitWalker<'a>,
    stmt_span: Span,
    /// Absolute source offset of the expression text's first byte, when it
    /// is a verbatim source slice (see [`tcl_binding::command_binding::ir::IfClause::condition_base`]).
    /// Maps AST leaf offsets to absolute operand spans; `None` falls back to
    /// anchoring at `stmt_span`.
    expr_base: Option<u32>,
    executed_source: Option<&'a tcl_binding::command_binding::ExecutedExpressionSource>,
    in_loop: bool,
    seen: &'a mut HashSet<(Span, String)>,
    out: &'a mut Vec<ShimmerWarning>,
}

impl ExprShimmerCtx<'_> {
    fn representation_cost(
        &self,
        node: &ExprNode,
        semantic: TclType,
        expected: TclType,
    ) -> Option<super::commit::RepresentationCost> {
        self.commit.cost_for_expression(
            self.source,
            node,
            super::commit::ExpressionCostOrigin {
                base: self.expr_base,
                executed: self.executed_source,
            },
            self.read_variable(node)?,
            semantic,
            expected,
        )
    }

    fn read_variable(&self, node: &ExprNode) -> Option<tcl_lowering::ssa::SsaReadReference> {
        if let Some(source) = self.executed_source {
            self.source.read_executed_expression_variable(node, source)
        } else {
            self.source.read_expression_variable(node, self.expr_base)
        }
    }

    /// The representation the evaluation that produced `(sym, ver)` states
    /// it constructed, when it says.
    fn representation(
        &self,
        sym: Symbol,
        ver: u32,
    ) -> tcl_registry::value_transfer::RepresentationEvidence {
        self.folded.get(&(sym, ver)).map_or(
            tcl_registry::value_transfer::RepresentationEvidence::Unknown,
            |folded| folded.representation,
        )
    }

    /// The span a shimmer on `node` anchors to: the operand's own source
    /// range when the expression text is verbatim-anchored (the leaf's
    /// mapped by the native variable extent owner), else the whole statement.
    fn operand_span(&self, node: &ExprNode) -> Span {
        if let Some(source) = self.executed_source {
            return source
                .variable_source(node)
                .map_or(self.stmt_span, |(_, source)| source.span);
        }
        if let Some(base) = self.expr_base
            && let Some(span) = node.variable_source_span(base, self.commit.config())
        {
            return span;
        }
        self.stmt_span
    }
}

fn collect_expr_shimmers(ctx: &mut ExprShimmerCtx<'_>, node: &ExprNode, depth: u32) {
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, stop descending — a collector
    // that returns the shimmer warnings gathered so far is the safe fallback
    // (operands buried deeper than the cap go unflagged; never a crash).
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    match node {
        ExprNode::Binary {
            op, left, right, ..
        } => {
            // Recurse into children first.
            collect_expr_shimmers(ctx, left, depth + 1);
            collect_expr_shimmers(ctx, right, depth + 1);

            match op {
                // Arithmetic, bitwise, and shift operators are an unconditional
                // numeric context with NO string fallback: Tcl reads each
                // operand with `Tcl_GetNumberFromObj`, which on success installs
                // the numeric intrep in place (clobbering String/List/Dict/
                // ByteArray) and on failure raises — so on any path that
                // executes without error, the shimmer really happened.
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow => {
                    check_numeric_operand(ctx, left, *op, NumericContext::Arithmetic);
                    check_numeric_operand(ctx, right, *op, NumericContext::Arithmetic);
                }

                // The integer-only half of that set. `%`, the shifts and the
                // bitwise operators read their operands the same way but then
                // reject a `TCL_NUMBER_DOUBLE` outright, so their expectation
                // is `Int`, not the `Numeric` join — tclsh 8.6.16 / 9.0.4
                // verified for all six: `set d [expr {1.0 + 1.5}]` then
                // `expr {$d % 2}` raises `can't use floating-point value as
                // operand of "%"`, and likewise for `<<`, `>>`, `&`, `|`, `^`.
                // Lumping them in with the arithmetic operators made a
                // double operand look compatible once `Double` joined the
                // numeric class.
                BinOp::Mod
                | BinOp::LShift
                | BinOp::RShift
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor => {
                    check_numeric_operand(ctx, left, *op, NumericContext::Integer);
                    check_numeric_operand(ctx, right, *op, NumericContext::Integer);
                }

                // `&&`/`||` are a boolean context, not arithmetic
                // (`tclExecute.c` INST_LOR/INST_LAND use `TclGetBooleanFromObj`)
                // — but like arithmetic it has no string fallback: the operand's
                // intrep is replaced by a boolean/numeric one on success and the
                // command errors otherwise, so flagging a non-numeric intrep is
                // still sound. Only the wording and target type differ.
                BinOp::And | BinOp::Or => {
                    check_numeric_operand(ctx, left, *op, NumericContext::Boolean);
                    check_numeric_operand(ctx, right, *op, NumericContext::Boolean);
                }

                // `in`/`ni` convert the RIGHT operand to a list
                // (`TclListObjGetElements`) — a genuine intrep replacement for
                // a String/Dict/ByteArray value (tclsh-verified:
                // `expr {"b" in $L}` with a string-typed `$L` installs the
                // list intrep). The needle is read as a string (intrep kept).
                BinOp::In | BinOp::Ni => {
                    check_list_operand(ctx, right, *op);
                }

                // String comparison operators: operands should be String.
                // No rewrite to the numeric equivalent (eq→==, ne→!=, lt→<,
                // le→<=, gt→>, ge→>=) is ever offered — `eq`/`ne`/`lt`/…
                // always compare the operands' *string* representations,
                // never their numeric value, so the two families disagree
                // whenever the string forms don't sort/compare the same way
                // as the numbers they denote (`"10" lt "2"` is true
                // lexicographically but `10 < 2` is false; `"1.0" eq "1"` is
                // false but `1.0 == 1` is true). "Both operands are numeric"
                // does not make the rewrite safe, so only the informational
                // warning fires.
                BinOp::StrEq
                | BinOp::StrNe
                | BinOp::StrLt
                | BinOp::StrLe
                | BinOp::StrGt
                | BinOp::StrGe => {
                    check_string_operand(ctx, left, *op);
                    check_string_operand(ctx, right, *op);
                }

                // Everything else — notably the comparisons, both ordering
                // (`<`/`<=`/`>`/`>=`) and equality (`==`/`!=`) — is NOT
                // flagged. C Tcl probes each comparison operand with
                // `GetNumberFromObj` *without* generating a string rep and
                // falls back to a string comparison (both intreps kept) when
                // either operand is non-numeric; an operand's intrep is
                // replaced only when its OWN string happens to parse as a
                // number, which a static type cannot prove (verified on tclsh
                // 8.6: `expr {5 == $L}` with `$L` a list keeps the list
                // intrep; `expr {$s <= 5}` with `$s` = "hello" keeps
                // `string`). Flagging on "the sibling operand looks numeric"
                // was a verified false-positive class; the S102 flip-flop
                // detection still catches genuinely alternating intreps.
                _ => {}
            }
        }

        ExprNode::Unary { operand, .. } => {
            collect_expr_shimmers(ctx, operand, depth + 1);
        }

        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
            ..
        } => {
            collect_expr_shimmers(ctx, condition, depth + 1);
            collect_expr_shimmers(ctx, true_branch, depth + 1);
            collect_expr_shimmers(ctx, false_branch, depth + 1);
        }

        _ => {}
    }
}

/// Which no-string-fallback expr context a flagged operand sits in — decides
/// the diagnostic's wording and target type, not whether it fires.
#[derive(Clone, Copy)]
enum NumericContext {
    /// `+`/`-`/`*`/`/`/`**` — `Tcl_GetNumberFromObj`, intrep becomes
    /// Int/Double.
    Arithmetic,
    /// `%`/`<<`/`>>`/`&`/`|`/`^` — read the same way, but a double is then
    /// rejected rather than accepted, so the expectation is `Int`.
    Integer,
    /// `&&`/`||` — `TclGetBooleanFromObj`, intrep becomes Boolean (or numeric).
    Boolean,
}

/// Emit a shimmer if `node` is a variable reference with a non-numeric
/// type used in a numeric/boolean coercion context.  The code is S101 inside
/// a loop body (per-iteration conversion) and S100 outside one.
fn check_numeric_operand(
    ctx: &mut ExprShimmerCtx<'_>,
    node: &ExprNode,
    op: BinOp,
    context: NumericContext,
) {
    let ExprNode::Var { text, .. } = node else {
        return;
    };
    let base = tcl_syntax::naming::element_var_name(text);
    let Some(read) = ctx.read_variable(node) else {
        return;
    };
    let sym = read.symbol;
    let Some(ver) = read.version else {
        return;
    };
    if ver == 0 {
        return;
    }
    let lattice = ctx
        .types
        .get((sym, ver))
        .cloned()
        .unwrap_or_else(TypeLattice::unknown);
    if lattice.kind() != TypeKind::Known {
        return;
    }
    let Some(current) = lattice.tcl_type() else {
        return;
    };
    let (to_type, context_name) = match context {
        NumericContext::Arithmetic => (TclType::Numeric, "arithmetic expression"),
        NumericContext::Integer => (TclType::Int, "integer-only expression"),
        NumericContext::Boolean => (TclType::Boolean, "boolean context"),
    };
    let Some(cost) = ctx.representation_cost(node, current, to_type) else {
        return;
    };
    let current = cost.current;
    // A prior use that committed a non-numeric intrep on every path makes this
    // operand a genuine second conversion (`set v 5; llength $v; expr {$v+1}`
    // re-represents List → Numeric) — even where the lattice type is numeric.
    let commit_state = cost.commitment;
    // Otherwise only flag clearly non-numeric types (String, List, Dict,
    // ByteArray). A byte array in an arithmetic context is a textbook C Tcl
    // shimmer: Tcl has no numeric intrep of its own, so `Tcl_GetNumberFromObj`
    // falls back to parsing the byte array's *string* rep (each byte
    // relabelled as a Latin-1 code point) as a number and, on success,
    // replaces the cached byte-array intrep with Int/Double — exactly the same
    // in-place intrep clobber as the String/List/Dict cases, just via the
    // byte-array route.
    let lattice_flags = matches!(
        current,
        TclType::String | TclType::List | TclType::Dict | TclType::ByteArray
    );
    if !commit_state.must_pay(to_type) {
        if !lattice_flags {
            return;
        }
        // A pure (uncommitted) operand whose value is a valid number / boolean
        // converts for free: `set s [string trim true]; expr {$s && 1}` and a
        // numeric-valued string in arithmetic are not shimmers. A committed
        // List/Dict/ByteArray, or a pure string that is not a valid instance
        // (`set s hello; expr {$s + 1}`), still fires.
        if is_free_first_conversion(
            current,
            to_type,
            ctx.values.get(&(sym, ver)),
            ctx.representation(sym, ver),
            ctx.commit.numbers(),
            ctx.commit.word_rules(),
        ) {
            return;
        }
    }
    let (from, from_label) = super::committed_from_label(&commit_state, current, to_type);
    // De-duplicate per (statement span, variable) within the block.
    if !ctx.seen.insert((ctx.stmt_span, base.to_owned())) {
        return;
    }
    let code = if ctx.in_loop {
        DiagCode::S101
    } else {
        DiagCode::S100
    };
    ctx.out.push(ShimmerWarning {
        span: ctx.operand_span(node),
        variable: base.to_owned(),
        from_type: from,
        to_type,
        command: format!("expr:{op:?}"),
        in_loop: ctx.in_loop,
        code,
        message: format!(
            "variable '{base}' has {from_label} intrep used in {context_name} \
             (operand of '{op}')",
        ),
        related: Vec::new(),
    });
}

/// Emit a shimmer for the RIGHT operand of `in`/`ni` when its type shows an
/// intrep that list conversion replaces (String/Dict/ByteArray → List). A
/// List-typed operand is already there; numeric intreps regenerate a string
/// then parse, which is the same replacement, but a single number is a
/// one-element list conversion so cheap it is not worth a warning.
fn check_list_operand(ctx: &mut ExprShimmerCtx<'_>, node: &ExprNode, op: BinOp) {
    let ExprNode::Var { text, .. } = node else {
        return;
    };
    let base = tcl_syntax::naming::element_var_name(text);
    let Some(read) = ctx.read_variable(node) else {
        return;
    };
    let sym = read.symbol;
    let Some(ver) = read.version else {
        return;
    };
    if ver == 0 {
        return;
    }
    let lattice = ctx
        .types
        .get((sym, ver))
        .cloned()
        .unwrap_or_else(TypeLattice::unknown);
    if lattice.kind() != TypeKind::Known {
        return;
    }
    let Some(current) = lattice.tcl_type() else {
        return;
    };
    let Some(cost) = ctx.representation_cost(node, current, TclType::List) else {
        return;
    };
    let current = cost.current;
    // A prior use that committed a non-list intrep on every path makes this
    // membership test a genuine second conversion (`expr {$v+1}` then
    // `expr {"b" in $v}` re-represents Numeric → List).
    let commit_state = cost.commitment;
    let lattice_flags = matches!(
        current,
        TclType::String | TclType::Dict | TclType::ByteArray
    );
    if !commit_state.must_pay(TclType::List) {
        if !lattice_flags {
            return;
        }
        // A pure string is a free first conversion to a list — `set hay [string
        // trim "a b c"]; expr {"b" in $hay}` parses it once, losslessly (oracle:
        // the value goes pure → list). Only a committed Dict/ByteArray genuinely
        // re-represents on the `in` list conversion.
        if is_free_first_conversion(
            current,
            TclType::List,
            ctx.values.get(&(sym, ver)),
            ctx.representation(sym, ver),
            ctx.commit.numbers(),
            ctx.commit.word_rules(),
        ) {
            return;
        }
    }
    let (from, from_label) = super::committed_from_label(&commit_state, current, TclType::List);
    if !ctx.seen.insert((ctx.stmt_span, base.to_owned())) {
        return;
    }
    let code = if ctx.in_loop {
        DiagCode::S101
    } else {
        DiagCode::S100
    };
    ctx.out.push(ShimmerWarning {
        span: ctx.stmt_span,
        variable: base.to_owned(),
        from_type: from,
        to_type: TclType::List,
        command: format!("expr:{op:?}"),
        in_loop: ctx.in_loop,
        code,
        message: format!(
            "variable '{var}' has {from_label} intrep converted to a list by \
             '{op_word}' membership",
            var = base,
            op_word = if matches!(op, BinOp::In) { "in" } else { "ni" },
        ),
        related: Vec::new(),
    });
}

/// Emit a shimmer if `node` is a numeric variable used in a string
/// comparison.  S101 inside a loop body, S100 outside one.
///
/// No `CodeFix` is ever attached: `eq`/`ne`/`lt`/`le`/`gt`/`ge` compare the
/// operands' string representations, never their numeric value, so no
/// rewrite to the numeric-equivalent operator is generally safe — see the
/// `BinOp::StrEq | …` match arm's doc comment in [`collect_expr_shimmers`].
fn check_string_operand(ctx: &mut ExprShimmerCtx<'_>, node: &ExprNode, op: BinOp) {
    let ExprNode::Var { text, .. } = node else {
        return;
    };
    let base = tcl_syntax::naming::element_var_name(text);
    let Some(read) = ctx.read_variable(node) else {
        return;
    };
    let sym = read.symbol;
    let Some(ver) = read.version else {
        return;
    };
    if ver == 0 {
        return;
    }
    let lattice = ctx
        .types
        .get((sym, ver))
        .cloned()
        .unwrap_or_else(TypeLattice::unknown);
    if lattice.kind() != TypeKind::Known {
        return;
    }
    let Some(current) = lattice.tcl_type() else {
        return;
    };
    let Some(cost) = ctx.representation_cost(node, current, TclType::String) else {
        return;
    };
    let current = cost.current;
    // A numeric variable in a string comparison does NOT lose its intrep —
    // `TclStringCmp` reads the string reps, which are generated once and
    // cached *alongside* the numeric intrep (dual-porting; tclsh-verified:
    // `set x 42; expr {$x eq "42"}` leaves `x` an int). So this is a
    // likely-intent hint (`eq` on numbers is usually a typo for `==`), not a
    // conversion cost: it stays S100 even inside a loop — the S101
    // "per-iteration cost" escalation would claim a cost that is paid at
    // most once — and the wording claims no representation change.
    if matches!(
        current,
        TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean
    ) {
        // De-duplicate per (statement span, variable) within the block.
        if !ctx.seen.insert((ctx.stmt_span, base.to_owned())) {
            return;
        }
        let numeric_op = numeric_equivalent(op);
        ctx.out.push(ShimmerWarning {
            span: ctx.operand_span(node),
            variable: base.to_owned(),
            from_type: current,
            to_type: TclType::String,
            command: format!("expr:{op:?}"),
            in_loop: ctx.in_loop,
            code: DiagCode::S100,
            message: format!(
                "numeric variable '{base}' compared as a string ('{op}') — the \
                 numeric intrep is kept (a string rep is cached alongside); if \
                 a numeric comparison was intended, use '{numeric_op}' instead"
            ),
            related: Vec::new(),
        });
    }
}

/// The numeric-comparison equivalent of a string-comparison `BinOp`, used
/// only for the diagnostic's hint text — not a suggestion that the rewrite
/// is behaviourally equivalent. Panics on any other variant — only ever
/// called with `BinOp::Str{Eq,Ne,Lt,Le,Gt,Ge}` from
/// [`check_string_operand`]'s single call site.
fn numeric_equivalent(op: BinOp) -> &'static str {
    match op {
        BinOp::StrEq => "==",
        BinOp::StrNe => "!=",
        BinOp::StrLt => "<",
        BinOp::StrLe => "<=",
        BinOp::StrGt => ">",
        BinOp::StrGe => ">=",
        _ => unreachable!("numeric_equivalent called with a non-string-comparison BinOp"),
    }
}
