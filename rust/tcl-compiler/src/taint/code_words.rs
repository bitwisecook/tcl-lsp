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
//! Which words in braces a command runs. Tcl substitutes nothing in braces, so
//! `{puts [read $f]}` is as clean as any other constant for a command that
//! takes the word as text. One that evaluates it (`eval`, `subst`, a procedure
//! that hands it to `uplevel`) runs the `[read $f]`.

use std::borrow::Cow;
use std::collections::HashMap;

use tcl_registry::CommandRegistry;
use tcl_syntax::word_rules::whole_braced_word;

use super::{KnownProcs, TaintCtx};
use crate::cfg::Terminator;
use crate::compilation_unit::FunctionUnit;
use crate::expr_ast::ExprNode;
use crate::ir::Statement;
use crate::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, evaluated_command_substitutions,
    expression_command_substitutions, statement_command_words, text_command_substitutions,
};
use crate::taint_interproc::ProcTaintSummary;

/// Whether `word` holds something that Tcl would substitute outside braces.
fn has_substitution(word: &str) -> bool {
    word.contains(['$', '['])
}

fn is_expanded(word: &str) -> bool {
    word.starts_with("{*}")
}

/// `args` of a call to `command`, less the text of each word that
/// `is_braced` and that the call takes as it stands.
fn evaluated_args<'a>(
    command: &str,
    args: &'a [String],
    is_braced: impl Fn(usize) -> bool,
    ctx: TaintCtx<'_>,
) -> Cow<'a, [String]> {
    let mut evaluated = Cow::Borrowed(args);
    if args.iter().any(|word| is_expanded(word)) {
        return evaluated;
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    for (index, word) in args.iter().enumerate() {
        if has_substitution(word) && is_braced(index) && takes_as_text(command, &refs, index, ctx) {
            evaluated.to_mut()[index].clear();
        }
    }
    evaluated
}

/// [`evaluated_args`] of a command read from the text of a word, whose own
/// words keep their braces.
pub(crate) fn evaluated_text_args<'a>(
    command: &str,
    args: &'a [String],
    ctx: TaintCtx<'_>,
) -> Cow<'a, [String]> {
    let is_braced = |index: usize| whole_braced_word(&args[index]).is_some();
    evaluated_args(command, args, is_braced, ctx)
}

/// [`evaluated_args`] of a statement, whose words have lost theirs.
pub(crate) fn evaluated_statement_args<'a>(
    stmt: &Statement,
    args: &'a [String],
    ctx: TaintCtx<'_>,
) -> Cow<'a, [String]> {
    let (Statement::Call {
        command, tokens, ..
    }
    | Statement::Barrier {
        command, tokens, ..
    }) = stmt
    else {
        return Cow::Borrowed(args);
    };
    let is_braced = |index| {
        let tokens = tokens.as_ref();
        tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(index))
    };
    evaluated_args(command, args, is_braced, ctx)
}

fn takes_as_text(command: &str, args: &[&str], index: usize, ctx: TaintCtx<'_>) -> bool {
    let caller = ctx.caller_qname.unwrap_or("::top");
    let known = ctx.known_procs;
    let Some(target) = known.and_then(|known| known.resolve(command, caller)) else {
        // `makeFile` is `tcltest::makeFile` after an import.
        let imported = ctx
            .instance_classes
            .and_then(|classes| classes.imports.get(command));
        let command = imported.map_or(command, String::as_str);
        return ctx.registry.takes_braced_word_as_text(command, args, index);
    };
    match ctx.taint_summaries {
        Some(summaries) => summaries
            .get(&target)
            .is_some_and(|summary| !summary.runs_text),
        None => ctx
            .interproc
            .and_then(|analysis| analysis.procedures.get(&target))
            .is_some_and(|summary| {
                let returned = summary.return_passthrough_param.as_ref();
                returned.is_some() && summary.params.get(index) == returned
            }),
    }
}

/// Whether a procedure, or one it calls, may evaluate a value it is given.
pub(crate) fn runs_text(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    summaries: &HashMap<String, ProcTaintSummary>,
) -> bool {
    let known = KnownProcs::Summaries(summaries);
    let runs = |words: &[CommandWord]| {
        let Some((head, args)) = words.split_first() else {
            return false;
        };
        if head.substituted || words.iter().any(|word| word.expanded) {
            return true;
        }
        if let Some(target) = known.resolve(&head.text, &fu.ssa.name) {
            return summaries[&target].runs_text;
        }
        let refs: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
        let mut args = args.iter().enumerate();
        args.any(|(index, word)| {
            word.substituted && !registry.takes_braced_word_as_text(&head.text, &refs, index)
        })
    };
    let in_statement = |stmt: &Statement| {
        matches!(stmt, Statement::UpFrame { .. })
            || statement_command_words(stmt).is_some_and(|words| runs(&words))
    };
    fu.complexity_guarded
        || !fu.cfg.opaque_scripts.is_empty()
        || statements(fu).any(in_statement)
        || any_substituted(fu, registry, &|found| {
            found.opaque || found.all_commands().any(|words| runs(words))
        })
}

pub(super) fn statements(fu: &FunctionUnit) -> impl Iterator<Item = &Statement> {
    fu.cfg.blocks.values().flat_map(|block| &block.statements)
}

/// Whether `test` holds for the commands that a statement or an expression of
/// `fu` substitutes, or an expression can't be read.
pub(super) fn any_substituted(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    test: &dyn Fn(&EvaluatedCommandSubstitutions) -> bool,
) -> bool {
    let in_text =
        |text: &str| text.contains('[') && test(&text_command_substitutions(text, registry));
    let in_expr = |expr: &ExprNode| {
        let is_computed = matches!(expr, ExprNode::Raw { text } if text.contains('$'));
        is_computed || test(&expression_command_substitutions(expr, registry, None))
    };
    let in_statement = |stmt: &Statement| {
        matches!(stmt, Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. }
            if in_expr(expr))
            || test(&evaluated_command_substitutions(stmt, registry))
    };
    statements(fu).any(in_statement)
        || (fu.cfg.blocks.values()).any(|block| match &block.terminator {
            Some(Terminator::Return { value, expr, .. }) => {
                value.as_deref().is_some_and(in_text) || expr.as_ref().is_some_and(in_expr)
            }
            Some(Terminator::Branch { condition, .. }) => in_expr(condition),
            _ => false,
        })
}
