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

//! W154/W155: an unparenthesised operand whose other grouping gives a different result.

use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_model::diagnostic::CodeFix;
use tcl_model::diagnostic::FixSafety;
use tcl_syntax::expr::precedence::HazardTier;

impl Analyser {
    /// W154/W155 on one expression operand. A braced word reaches the
    /// evaluator as written; a quoted or bare word does too when it has no
    /// substitution or backslash, since its value is then its source text.
    pub(in crate::analyser) fn emit_w154_precedence_hazards(
        &mut self,
        word: &tcl_lexer::NativeWord,
    ) {
        if word.image().bytes() != self.source.as_bytes() {
            return;
        }
        let Ok(body) = word.content_span() else {
            return;
        };
        let Some(text) = self.source.get(body.as_range()).map(str::to_owned) else {
            return;
        };
        if word.group().kind != tcl_lexer::WordKind::Braced && text.contains(['$', '[', '\\']) {
            return;
        }
        self.emit_precedence_hazards_in(&text, word.config(), Some(body.start()), body);
    }

    /// W154/W155 on an expression `expr` concatenates from several literal
    /// words (`expr 1 & 1 == 1`). The joined text is not source, so the
    /// whole argument span carries the diagnostic and no fix is offered.
    pub(in crate::analyser) fn emit_joined_precedence_hazards(
        &mut self,
        joined: &str,
        config: tcl_lexer::LexerConfig,
        span: tcl_lexer::Span,
    ) {
        self.emit_precedence_hazards_in(joined, config, None, span);
    }

    fn emit_precedence_hazards_in(
        &mut self,
        text: &str,
        config: tcl_lexer::LexerConfig,
        base: Option<u32>,
        fallback: tcl_lexer::Span,
    ) {
        let Some(context) = self.original_expression_parser_context() else {
            return;
        };
        let Some(expression) =
            tcl_syntax::expr::OriginalSourceExpression::capture(text, &context, config)
        else {
            return;
        };
        for hazard in expression.precedence_hazards() {
            let (code, severity) = match hazard.tier {
                HazardTier::Misreading => (DiagCode::W154, Severity::Warning),
                HazardTier::NonAssociative => (DiagCode::W155, Severity::Hint),
            };
            let message = format!(
                "{}, so this parses as `{}`; if you meant `{}`, add parentheses.",
                capitalise(&hazard.reason),
                hazard.as_parsed,
                hazard.likely_intended
            );
            let Some(base) = base else {
                self.result
                    .diagnostics
                    .push(Diagnostic::new(code, fallback, message, severity));
                continue;
            };
            let shift = |span: tcl_lexer::Span| {
                tcl_lexer::Span::new(span.start() + base, span.end() + base)
            };
            let extent = shift(hazard.extent);
            let fixes = vec![
                CodeFix {
                    span: extent,
                    new_text: hazard.as_parsed.clone(),
                    description: format!("Parenthesise as parsed: {}", hazard.as_parsed),
                    safety: FixSafety::SemanticsEquivalent,
                },
                CodeFix {
                    span: extent,
                    new_text: hazard.likely_intended.clone(),
                    description: format!("Regroup as {}", hazard.likely_intended),
                    safety: FixSafety::RequiresReview,
                },
            ];
            self.result.diagnostics.push(
                Diagnostic::new(code, shift(hazard.operator), message, severity).with_fixes(fixes),
            );
        }
    }
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
