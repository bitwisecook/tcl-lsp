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
//! IRULE2101: a regular expression in a high-frequency event that is costly
//! or that a string operator can replace.

use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::rules::{PatternMatcher, PatternSite};
use tcl_expr::ast::BinOp;
use tcl_lexer::Span;
use tcl_model::diagnostic::{CodeFix, Diagnostic, Producer};
use tcl_regex::{Anchor, LinearElement, Repetition, SyntaxFacts, SyntaxFeatureKind};

struct Advice {
    span: Span,
    text: String,
    fix: Option<CodeFix>,
}

impl Advice {
    fn at(span: Span, text: impl Into<String>) -> Self {
        Self {
            span,
            text: text.into(),
            fix: None,
        }
    }
}

pub(super) fn check(pattern: &PatternSite<'_>) -> Option<Diagnostic> {
    let event = pattern
        .event
        .filter(|event| super::irules_event_checks::is_hot_event(event))?;
    let Advice { span, text, fix } = costly_feature(pattern).or_else(|| literal_match(pattern))?;
    Some(
        Diagnostic::new(
            Producer::Analyser,
            DiagCode::Irule2101,
            span,
            format!("This regular expression runs in the high-frequency {event} event. {text}"),
            Severity::Hint,
        )
        .with_fixes(fix.into_iter().collect()),
    )
}

fn costly_feature(pattern: &PatternSite<'_>) -> Option<Advice> {
    let feature = pattern.facts.features.iter().find_map(|feature| {
        let text = match feature.kind {
            SyntaxFeatureKind::Backreference => "This backreference can increase matching work.",
            SyntaxFeatureKind::Lookahead => "This lookahead can increase matching work.",
            _ => return None,
        };
        Some(Advice::at((pattern.locate)(feature.span), text))
    });
    feature.or_else(|| {
        let risk = pattern.facts.repetition_risk()?;
        Some(Advice::at(
            (pattern.locate)(risk.span),
            "This ambiguous repetition can increase matching work.",
        ))
    })
}

fn literal_match(pattern: &PatternSite<'_>) -> Option<Advice> {
    if let PatternMatcher::Operator(edit) = pattern.matcher
        && let Some((text, fix)) = literal_comparison(pattern.facts, edit)
    {
        return Some(Advice {
            span: pattern.operand,
            text,
            fix,
        });
    }
    is_literal_match(pattern.facts).then(|| {
        Advice::at(
            pattern.operand,
            "Consider a string comparison if the call only needs a boolean result.",
        )
    })
}

fn is_literal_match(facts: &SyntaxFacts) -> bool {
    facts.linear_pattern().is_some_and(|elements| {
        elements
            .iter()
            .any(|element| matches!(element, LinearElement::Term(_)))
            && elements.iter().all(|element| match element {
                LinearElement::Anchor(Anchor::Bol | Anchor::Eol) => !facts.has_line_anchors(),
                LinearElement::Anchor(Anchor::Bos | Anchor::Eos) => true,
                LinearElement::Term(term) => {
                    term.repetition == Repetition::ONCE && term.single_character().is_some()
                }
                LinearElement::Anchor(_) => false,
            })
    })
}

fn literal_comparison(
    facts: &SyntaxFacts,
    edit: Option<Span>,
) -> Option<(String, Option<CodeFix>)> {
    let branch = facts.literal_predicate()?;
    let operator = match (branch.at_start, branch.at_end) {
        (true, true) => BinOp::StrEquals,
        (true, false) => BinOp::StartsWith,
        (false, true) => BinOp::EndsWith,
        (false, false) => BinOp::Contains,
    }
    .as_str();
    // A braced string keeps only plain printable text as written.
    let is_plain = !branch.text.contains(['{', '}', '\\'])
        && branch
            .text
            .bytes()
            .all(|byte| byte == b' ' || byte.is_ascii_graphic());
    let fix = edit.filter(|_| is_plain).map(|span| {
        CodeFix::equivalent(
            span,
            format!("{operator} {{{}}}", branch.text),
            format!("Replace 'matches_regex' with '{operator}'"),
        )
    });
    Some((
        format!("Use '{operator}' for the equivalent literal comparison."),
        fix,
    ))
}
