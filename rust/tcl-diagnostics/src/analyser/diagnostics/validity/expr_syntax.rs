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
//! E209: a literal iRules expression that does not parse.

use tcl_core_types::DiagCode;
use tcl_syntax::expr::{ExprSyntaxError, parser::parse_expr_with_syntax_context};

use super::expr_operators::{contains_gated_word, gated_operator_assistance_context};
use crate::analyser::diagnostic_registry::OriginalDiagnosticInvocation;
use crate::analyser::diagnostics::regex::PatternSource;
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};

impl Analyser {
    /// E209 over the expression operands of one iRules command. `joined` says
    /// that the command joins all its operands into one expression.
    pub(in crate::analyser) fn emit_e209_expr_syntax(
        &mut self,
        original: &OriginalDiagnosticInvocation,
        operands: &[usize],
        joined: bool,
    ) {
        if !self.profile.is_irules() {
            return;
        }
        let written = original.with_source_literals();
        let original = written.as_ref().unwrap_or(original);
        if joined {
            self.emit_joined_expr_fault(original);
            return;
        }
        for &operand in operands {
            let (Some(word), Some(value)) = (original.word(operand), original.literal(operand))
            else {
                continue;
            };
            if let Some((message, range)) = self.expr_fault(value) {
                let span = PatternSource::of_word(word, value)
                    .and_then(|source| source.span(range))
                    .unwrap_or_else(|| word.span());
                self.result.diagnostics.push(fault(span, message));
            }
        }
    }

    fn emit_joined_expr_fault(&mut self, original: &OriginalDiagnosticInvocation) {
        let count = original.words().arguments().len();
        let mut expression = String::new();
        let mut starts = Vec::with_capacity(count);
        for operand in 0..count {
            let Some(value) = original.literal(operand) else {
                return;
            };
            if operand > 0 {
                expression.push(' ');
            }
            starts.push(expression.len());
            expression.push_str(value);
        }
        let Some((message, range)) = self.expr_fault(&expression) else {
            return;
        };
        let operand = starts.partition_point(|&start| start <= range.start) - 1;
        let (Some(word), Some(value)) = (original.word(operand), original.literal(operand)) else {
            return;
        };
        let start = starts[operand];
        let span = PatternSource::of_word(word, value)
            .and_then(|source| source.span(range.start - start..range.end - start))
            .unwrap_or_else(|| word.span());
        self.result.diagnostics.push(fault(span, message));
    }

    /// The first fault of `expression`, unless W003 already reports an operator
    /// that only another release accepts.
    pub(in crate::analyser) fn expr_fault(
        &self,
        expression: &str,
    ) -> Option<(String, std::ops::Range<usize>)> {
        let context = self.original_expression_parser_context()?;
        let fault = ExprSyntaxError::first_fault(expression, &context)?;
        let is_gated = contains_gated_word(expression)
            && !matches!(
                parse_expr_with_syntax_context(
                    expression,
                    &gated_operator_assistance_context(context)
                ),
                tcl_expr::ast::ExprNode::Raw { .. }
            );
        (!is_gated).then_some(fault)
    }
}

fn fault(span: tcl_lexer::Span, message: String) -> Diagnostic {
    Diagnostic::new(DiagCode::E209, span, message, Severity::Error)
}
