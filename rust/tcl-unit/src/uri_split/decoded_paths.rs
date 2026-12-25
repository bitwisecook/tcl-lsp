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

//! A route compared with a percent-decoded raw path.

use tcl_binding::command_binding::cfg::{BlockId, Terminator};
use tcl_binding::command_binding::ir::Statement;
use tcl_expr::ast::{BinOp, ExprNode, fixed_string_operand};
use tcl_lexer::Span;
use tcl_registry::facts::FactView;
use tcl_registry::value_transfer::NativeEvalId;
use tcl_source::words::WordExpr;

use super::path_queries::{is_scalar_store, is_unmoved, written_barrier};
use super::{Origin, TraceCtx, is_path_like, literal, with_trace_context};
use crate::compilation_unit::{CompilationUnit, FunctionUnit};

/// The command words of the raw path getters in `fu` whose decoded value a
/// whole braced condition compares with a literal route, in the document.
#[must_use]
pub fn find_decoded_path_comparisons(
    fu: &FunctionUnit,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Span> {
    with_trace_context(fu, cu, registry, dialect, |ctx| {
        let blocks = fu.sccp.executable_blocks.iter();
        let getters: Vec<Span> = blocks
            .filter_map(|&block| compared_getter(block, ctx))
            .map(|span| fu.abs_span(span))
            .collect();
        // A script built at run time can replace the decoder.
        let runs_only_written_code = || {
            cu.analysable_functions()
                .all(|function| written_barrier(function, ctx).is_clear())
        };
        if getters.is_empty() || runs_only_written_code() {
            getters
        } else {
            Vec::new()
        }
    })
    .unwrap_or_default()
}

fn compared_getter(block: BlockId, ctx: TraceCtx<'_>) -> Option<Span> {
    let Some(Terminator::Branch {
        condition,
        span: Some(span),
        condition_base,
        ..
    }) = &ctx.cfg.blocks.get(&block)?.terminator
    else {
        return None;
    };
    let ctx = TraceCtx {
        point: Some((block, usize::MAX)),
        ..ctx
    }
    .expression(*condition_base, *span);
    if !ctx.exact_operands || !ctx.evidence.commands_unmoved {
        return None;
    }
    let reparsed = match condition {
        ExprNode::Raw { text } => Some(ctx.parse_expression(text)?),
        _ => None,
    };
    match compared_operand(reparsed.as_ref().unwrap_or(condition))? {
        ExprNode::Command { text, start, end } => {
            let word = WordExpr::CommandSubstitution {
                spelling: text.clone(),
                source: tcl_source::words::SourceSite::source(ctx.operand_span(*start, *end)?),
            };
            decoded_getter(&word, ctx)
        }
        ExprNode::Var { text, .. } => {
            let name = tcl_analysis::value_shapes::whole_word_scalar_var_name(text, ctx.config)
                .filter(|name| ctx.evidence.is_private(name, ctx))?;
            stored_getter(name, block, ctx)
        }
        _ => None,
    }
}

/// The getter decoded by the store of `name` that ends the block.
fn stored_getter(name: &str, block: BlockId, ctx: TraceCtx<'_>) -> Option<Span> {
    let index = ctx
        .cfg
        .blocks
        .get(&block)?
        .statements
        .iter()
        .rposition(|statement| statement.synthetic_marker().is_none())?;
    let statement = &ctx.cfg.blocks.get(&block)?.statements[index];
    let ctx = TraceCtx {
        point: Some((block, index)),
        ..ctx
    };
    let (Statement::AssignValue { .. }, tokens) = (statement, statement.tokens()?) else {
        return None;
    };
    let [_, target, value] = tokens.words() else {
        return None;
    };
    (is_scalar_store(tokens, ctx) && literal(target) == Some(name))
        .then(|| decoded_getter(value, ctx))?
}

/// `[URI::decode [HTTP::path]]`.
fn decoded_getter(word: &WordExpr, ctx: TraceCtx<'_>) -> Option<Span> {
    if !matches!(word, WordExpr::CommandSubstitution { .. }) {
        return None;
    }
    let decoder = ctx.call(&ctx.nested_command(word)?)?;
    let [input @ WordExpr::CommandSubstitution { .. }] = decoder.words.as_slice() else {
        return None;
    };
    let getter = ctx.getter(input, Origin::Path)?;
    if decoder.route != Some(NativeEvalId::UriDecode)
        || !is_unmoved(ctx.evidence.cu, &decoder.command)
        || getter.normalised
    {
        return None;
    }
    Some(ctx.nested_command(input)?.words().first()?.source().span)
}

/// The operand an equality or prefix test compares with a literal route.
fn compared_operand(condition: &ExprNode) -> Option<&ExprNode> {
    let ExprNode::Binary { op, left, right } = condition else {
        return None;
    };
    match op {
        BinOp::StrEq | BinOp::StrNe | BinOp::StrEquals if is_route(left) => Some(right),
        BinOp::StrEq | BinOp::StrNe | BinOp::StrEquals | BinOp::StartsWith if is_route(right) => {
            Some(left)
        }
        _ => None,
    }
}

/// A path already in its canonical form.
fn is_route(operand: &ExprNode) -> bool {
    let ExprNode::String { text, .. } = operand else {
        return false;
    };
    fixed_string_operand(text).is_some_and(|path| {
        path.starts_with('/')
            && !path.contains("//")
            && !path.contains(['#', '%'])
            && !path.split('/').any(|segment| matches!(segment, "." | ".."))
            && is_path_like(path)
    })
}
