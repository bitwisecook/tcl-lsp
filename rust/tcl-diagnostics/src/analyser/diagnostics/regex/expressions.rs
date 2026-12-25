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
//! Literal patterns of the iRules `matches_regex` expression operator.

use tcl_cmd_core::regex::RegexFlags;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_lexer::{NativeWord, Span, WordKind};
use tcl_syntax::expr::OriginalSourceExpression;

use super::{LiteralSource, PatternSource, RegexUse, pattern_findings};
use crate::analyser::state::Analyser;

impl Analyser {
    /// E208, W303, W316, W318, W319 and rule advice over each literal
    /// `matches_regex` pattern of one braced expression operand, and rule
    /// advice over each math function it calls.
    pub(in crate::analyser) fn emit_braced_expression_findings(&mut self, word: &NativeWord) {
        if word.group().kind != WordKind::Braced || word.image().bytes() != self.source.as_bytes() {
            return;
        }
        let Ok(body) = word.content_span() else {
            return;
        };
        let Some(text) = self
            .source
            .get(body.as_range())
            .filter(|text| self.rules.is_some() || text.contains(BinOp::MatchesRegex.as_str()))
        else {
            return;
        };
        let Some(expression) = self
            .original_expression_parser_context()
            .and_then(|context| OriginalSourceExpression::capture(text, &context, word.config()))
        else {
            return;
        };
        let config = word.config();
        let rules = |site: &crate::rules::PatternSite<'_>| self.pattern_rule_findings(site);
        let mut found = Vec::new();
        for node in expression.root().evaluation_nodes() {
            if let ExprNode::Call {
                function, start, ..
            } = node
            {
                let start = body.start() + start;
                found.extend(self.math_function_findings(function, start));
            }
            let ExprNode::Binary { op, right, .. } = node else {
                continue;
            };
            let ExprNode::String { text, start, end } = right.as_ref() else {
                continue;
            };
            let Some(raw) = text.get(1..text.len().saturating_sub(1)) else {
                continue;
            };
            if *op != BinOp::MatchesRegex {
                continue;
            }
            let braced = text.starts_with('{');
            let Some(value) = tcl_lowering::word_values::recorded_word_value(raw, braced, &config)
            else {
                continue;
            };
            let whole = Span::new(body.start() + start, body.start() + end + 1);
            let edit = expression
                .binary_operator_span(node)
                .map(|operator| Span::new(body.start() + operator.start(), whole.end()));
            let literal = LiteralSource {
                value: &value,
                source: PatternSource::at(whole.start() + 1).project(raw, &value, braced, config),
                whole,
            };
            let use_site = RegexUse::Operator { edit };
            found.extend(
                pattern_findings(
                    &literal,
                    self.profile,
                    RegexFlags::default(),
                    use_site,
                    &rules,
                )
                .0,
            );
        }
        self.result.diagnostics.extend(found);
    }

    fn math_function_findings(
        &self,
        name: &str,
        start: u32,
    ) -> Vec<crate::analyser::types::Diagnostic> {
        let (Some(rules), Some(environment)) =
            (self.rules.as_deref(), self.result.resolved_input.as_ref())
        else {
            return Vec::new();
        };
        let Ok(length) = u32::try_from(name.len()) else {
            return Vec::new();
        };
        let call = crate::rules::MathFunctionCall {
            name,
            span: Span::new(start, start + length),
            event: self.current_event.as_deref(),
            library_versions: &self.library_versions,
            irule_module: self.irule_module,
        };
        rules
            .check_math_function(environment, &call)
            .into_iter()
            .map(crate::analyser::types::Diagnostic::from_rule)
            .collect()
    }

    /// What the registered site rules advise about one parsed pattern.
    pub(in crate::analyser) fn pattern_rule_findings(
        &self,
        site: &crate::rules::PatternSite<'_>,
    ) -> Vec<crate::analyser::types::Diagnostic> {
        let (Some(rules), Some(environment)) =
            (self.rules.as_deref(), self.result.resolved_input.as_ref())
        else {
            return Vec::new();
        };
        let site = crate::rules::PatternSite {
            event: self.current_event.as_deref(),
            ..*site
        };
        rules
            .check_pattern(environment, &site)
            .into_iter()
            .map(crate::analyser::types::Diagnostic::from_rule)
            .collect()
    }
}
