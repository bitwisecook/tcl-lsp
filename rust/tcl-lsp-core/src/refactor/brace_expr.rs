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

//! Brace an `expr` command's arguments — convert `expr "..."` or
//! `expr $a + $b` to the braced `expr {$a + $b}` form for safety and
//! performance.

use tcl_compiler::analyser::AnalysisResult;

use super::source_rewrite::{RewriteObligation, select};
use super::{RefactorEdit, Refactoring};
use crate::code_actions::ActionKind;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

/// Convert the `expr` command at `cursor` to braced form, or `None` when the
/// cursor is not on an `expr` command, the expr has no arguments, or it is
/// already braced.
///
/// The complete current analysis supplies the actual source grammar and
/// Registry. Original handler selection is independent of the permission to
/// change expression evaluation; an unavailable permission returns no edits.
#[must_use]
pub fn brace_expr(source: &str, cursor: u32, analysis: &AnalysisResult) -> Option<Refactoring> {
    let (cmd, obligation) = select(
        source,
        cursor,
        analysis,
        tcl_registry::hooks::LoweringHookId::Expr,
        RewriteObligation::ExpressionEvaluation,
    )?;

    // Need at least the command word plus one argument.
    if cmd.argv.len() < 2 {
        return None;
    }

    // Complete original words own the argument range, including variable
    // closers. Reporting token endpoints do not supply edit geometry.
    let walk = super::FrameWalk::new(source, analysis)?;
    let words = walk.native_words(source, &cmd)?;
    let raw_start = words.get(1)?.span().start();
    let raw_end = words.last()?.span().end();
    let raw = source.get(raw_start as usize..raw_end as usize)?;

    // Already braced — nothing to do.
    if raw.starts_with('{') && raw.ends_with('}') {
        return None;
    }

    if let Some(obligation) = obligation {
        let tokens = walk.tokens(source, &cmd);
        let permission = tokens.source_binding().and_then(|binding| {
            binding.original_literal_expression_bracing(&tokens, analysis.resolved_registry()?)
        });
        let Some(permission) = permission else {
            return Some(obligation.refusal("Brace expr for safety and performance"));
        };
        if !permission.matches_source(
            &tcl_lexer::SourceImage::document(source),
            analysis.body_lexer_config?,
        ) || !permission.matches_registry(analysis.resolved_registry()?)
        {
            return None;
        }
        let span = permission.original_operand().span();
        let proposal = Refactoring {
            title: "Brace expr for safety and performance".to_owned(),
            edits: vec![RefactorEdit {
                start: span.start(),
                end: span.end(),
                new_text: permission.replacement_source_word().to_owned(),
            }],
            kind: ActionKind::RefactorRewrite,
            data_group: None,
            disabled: None,
        };
        let operand = permission.original_operand();
        let value = String::from_utf8(tcl_syntax::word_rules::original_static_word_unicode_value(
            operand,
        )?)
        .ok()?;
        proposal.check_replacement(source, |spelling| {
            check_braced_word(spelling, &value, operand.config())
        })?;
        return Some(proposal);
    }

    // No source-advice or caller request can replace the independent issuer.
    // In particular, do not unwrap and rebrace Logical source text here.
    None
}

fn check_braced_word(spelling: &str, value: &str, config: tcl_lexer::LexerConfig) -> Option<()> {
    (spelling.starts_with('{')
        && tcl_syntax::word_rules::lexical_unicode_source_word_matches(spelling, value, config))
    .then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracing_recheck_refuses_a_different_value_or_interpolation() {
        let config = tcl_lexer::LexerConfig::default();
        assert!(check_braced_word("{1 + 2}", "1 + 2", config).is_some());
        assert!(check_braced_word("{1 + 3}", "1 + 2", config).is_none());
        assert!(check_braced_word("\"$x\"", "$x", config).is_none());
    }
}
