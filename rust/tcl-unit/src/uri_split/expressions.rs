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

//! URI reads inside conditions and `expr` operands.

use std::collections::{HashMap, HashSet};

use tcl_expr::ast::{BinOp, ExprNode, UnaryOp, quoted_string_body};
use tcl_lexer::Span;
use tcl_lowering::ssa::{Symbol, Version};
use tcl_registry::value_transfer::NativeEvalId;
use tcl_values::expr::{ExpressionSuccess, FoldPolicy, ReachedOperands, walk_reached_operands};

use super::messages::Use;
use super::path_queries::{Incoming, OrderedReads, nested_path_queries, ordered_reads, path_query};
use super::patterns::classify_operand;
use super::{Finding, Origin, TraceCtx, UriGetter, decomposed_call, trace_getter};

/// The findings of `expr`, in evaluation order. `versions` are the values it
/// reads, when no other word of its command can change them.
pub(super) fn expression_findings(
    expr: &ExprNode,
    versions: Option<&HashMap<Symbol, Version>>,
    incoming: Option<Incoming<'_>>,
    ctx: TraceCtx<'_>,
) -> Vec<Finding> {
    let reads = versions.map_or_else(OrderedReads::default, |versions| {
        ordered_reads(expr, versions, incoming, ctx)
    });
    let mut reader = Reader {
        ctx,
        reachable: reads.reachable.as_ref(),
        out: Vec::new(),
    };
    walk_reached_operands(expr, FoldPolicy::from_registry(ctx.registry), &mut reader);
    let mut out = reader.out;
    out.extend(reads.saved);
    out
}

struct Reader<'a, 'r> {
    ctx: TraceCtx<'a>,
    /// The inline path queries that run, when an earlier read must fail.
    reachable: Option<&'r HashSet<Span>>,
    out: Vec<Finding>,
}

impl ReachedOperands for Reader<'_, '_> {
    fn enters(&mut self, node: &ExprNode) -> bool {
        !matches!(node, ExprNode::Binary { op, left, right }
            if self.is_separator_presence_test(*op, left, right))
    }

    fn reached(&mut self, node: &ExprNode) -> bool {
        match node {
            ExprNode::Binary { op, left, right } => {
                self.out.extend(self.comparison(*op, left, right));
                false
            }
            ExprNode::Command { text, start, end } => {
                self.command(text, *start, *end);
                false
            }
            ExprNode::Raw { text } => self.reparsed(text),
            _ => false,
        }
    }
}

impl Reader<'_, '_> {
    /// A condition lowered without its dialect keeps the iRules operators as
    /// raw text.
    fn reparsed(&mut self, text: &str) -> bool {
        let Some(parsed) = self.ctx.parse_expression(text) else {
            return false;
        };
        walk_reached_operands(&parsed, FoldPolicy::from_registry(self.ctx.registry), self)
            == ExpressionSuccess::NoValue
    }

    fn command(&mut self, text: &str, start: u32, end: u32) {
        let ctx = self.ctx;
        let Some(tokens) = ctx.expression_command(text, start, end) else {
            return;
        };
        let Some(call) = ctx.call(&tokens) else {
            return;
        };
        let direct = path_query(&call, ctx, None);
        if ctx.exact_operands && tcl_lexer::first_parse_cut(text, ctx.config).is_none() {
            let mut found: Vec<Finding> = direct.into_iter().collect();
            if found.is_empty() {
                nested_path_queries(&tokens, ctx, 0, &mut found);
            }
            self.out.extend(found.into_iter().filter(|finding| {
                self.reachable
                    .zip(finding.span)
                    .is_none_or(|(reachable, span)| reachable.contains(&span))
            }));
        } else {
            self.out.extend(direct);
        }
        if let Some((getter, usage, subject)) = decomposed_call(&tokens, &call, ctx) {
            // A direct getter in one of these calls is read by its own checks.
            let is_component = matches!(
                call.route,
                Some(NativeEvalId::UriQuery | NativeEvalId::RegexpMatch)
            );
            if is_component || getter.saved {
                self.out.push(Finding {
                    getter,
                    usage,
                    span: Some(subject),
                });
            }
        }
    }

    fn getter(&self, node: &ExprNode) -> Option<(UriGetter, Option<Span>)> {
        let ctx = self.ctx;
        match node {
            ExprNode::Command { text, start, end } => {
                let tokens = ctx.expression_command(text, *start, *end)?;
                let getter = ctx.call_getter(&ctx.call(&tokens)?, Origin::Uri)?;
                Some((getter, ctx.operand_span(*start, *end)))
            }
            ExprNode::Var { start, end, .. } => {
                let read = ctx
                    .source_view()?
                    .read_expression_variable(node, ctx.expression_base)?;
                let getter = trace_getter((read.symbol, read.version?), ctx, Origin::Uri)?;
                Some((getter.saved(), ctx.operand_span(*start, *end)))
            }
            _ => None,
        }
    }

    /// The text of an operand that needs no command. A matching operator
    /// receives its pattern with the escapes already read.
    fn literal(&self, node: &ExprNode, is_pattern: bool) -> Option<String> {
        let ctx = self.ctx;
        match node {
            ExprNode::String { text, .. } => {
                let quoted = quoted_string_body(text);
                let body = quoted.or_else(|| tcl_syntax::word_rules::whole_braced_word(text))?;
                let value = tcl_lowering::word_values::recorded_word_value(
                    body,
                    quoted.is_none(),
                    &ctx.config,
                )?;
                Some(if is_pattern {
                    value.into_owned()
                } else {
                    body.to_owned()
                })
            }
            ExprNode::Literal { text, .. } => Some(text.clone()),
            ExprNode::Var { .. } => {
                let read = ctx
                    .source_view()?
                    .read_expression_variable(node, ctx.expression_base)?;
                ctx.constant_text((read.symbol, read.version?))
            }
            _ => None,
        }
    }

    fn comparison(&self, op: BinOp, left: &ExprNode, right: &ExprNode) -> Option<Finding> {
        let is_pattern = matches!(
            op,
            BinOp::Matches | BinOp::MatchesGlob | BinOp::MatchesRegex
        );
        let find = |subject: &ExprNode, operand: &ExprNode| {
            let component = classify_operand(op, &self.literal(operand, is_pattern)?)?;
            let (getter, span) = self.getter(subject)?;
            Some(Finding {
                getter,
                usage: Use::Match(op.as_str().to_owned(), component),
                span,
            })
        };
        let is_symmetric = matches!(op, BinOp::StrEq | BinOp::StrEquals | BinOp::Eq);
        find(left, right).or_else(|| is_symmetric.then(|| find(right, left))?)
    }

    /// The URI keeps an explicit empty query's separator, which the query
    /// getter cannot tell from no query. A test for the separator's position
    /// is not a decomposition.
    fn is_separator_presence_test(&self, op: BinOp, left: &ExprNode, right: &ExprNode) -> bool {
        let (text, start, end, bound, op) = match (left, right) {
            (ExprNode::Command { text, start, end }, _) => (text, start, end, right, op),
            (_, ExprNode::Command { text, start, end }) => {
                let mirrored = match op {
                    BinOp::Lt => BinOp::Gt,
                    BinOp::Le => BinOp::Ge,
                    BinOp::Gt => BinOp::Lt,
                    BinOp::Ge => BinOp::Le,
                    other => other,
                };
                (text, start, end, left, mirrored)
            }
            _ => return false,
        };
        let tests_presence = match bound {
            ExprNode::Literal { text, .. } => text == "0" && matches!(op, BinOp::Lt | BinOp::Ge),
            ExprNode::Unary {
                op: UnaryOp::Neg,
                operand,
            } => {
                matches!(operand.as_ref(), ExprNode::Literal { text, .. } if text == "1")
                    && matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Le | BinOp::Gt)
            }
            _ => false,
        };
        tests_presence
            && self
                .ctx
                .expression_command(text, *start, *end)
                .and_then(|tokens| self.ctx.call(&tokens))
                .is_some_and(|call| {
                    call.route == Some(NativeEvalId::StringFirst)
                        && call.words.len() == 3
                        && self.ctx.operand_text(&call.words[1]).as_deref() == Some("?")
                })
    }
}
