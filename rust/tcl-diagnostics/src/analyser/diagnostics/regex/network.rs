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
//! Address intent read from a parsed pattern (W316).

use tcl_regex::{
    Anchor, AtomKind, LinearChoiceElement, LinearElement, LinearTerm, Repetition, SyntaxFacts,
};

const IPV4_WILDCARD_SEPARATOR: &str =
    "This IPv4 separator is a wildcard. Use an escaped dot for a literal separator.";

/// Wildcard separators in a pattern that reads as one whole IPv4 address.
pub(super) fn network_pattern_findings(
    value: &str,
    facts: &SyntaxFacts,
) -> Vec<(tcl_regex::Span, &'static str)> {
    if !value.is_ascii() {
        return Vec::new();
    }
    let Some((terms, anchored)) = network_pattern(facts) else {
        return structured_ipv4_wildcards(facts)
            .into_iter()
            .flatten()
            .map(|span| (span, IPV4_WILDCARD_SEPARATOR))
            .collect();
    };
    if let [term] = terms.as_slice()
        && term.repetition == Repetition::ONCE
        && is_ipv6_bracket_expression(*term)
    {
        return vec![(
            term.span,
            "This bracket expression matches one character. Escape the brackets to match a bracketed IPv6 address.",
        )];
    }
    let labels: Vec<_> = terms.split(is_dot_separator).collect();
    if !anchored
        || labels.len() != 4
        || !labels.iter().all(|label| looks_like_ipv4_component(label))
    {
        return Vec::new();
    }
    terms
        .iter()
        .filter(|term| term.kind == AtomKind::Wildcard && is_dot_separator(term))
        .map(|term| (term.span, IPV4_WILDCARD_SEPARATOR))
        .collect()
}

fn is_literal_dot(term: &LinearTerm<'_>) -> bool {
    term.repetition == Repetition::ONCE && term.single_character() == Some(u32::from(b'.'))
}

fn is_dot_separator(term: &LinearTerm<'_>) -> bool {
    is_literal_dot(term) || (term.repetition == Repetition::ONCE && term.kind == AtomKind::Wildcard)
}

fn structured_ipv4_wildcards(facts: &SyntaxFacts) -> Option<Vec<tcl_regex::Span>> {
    use LinearChoiceElement::{Choice, FixedRepeat, Linear};

    let elements = facts.linear_pattern_with_choices()?;
    let [
        Linear(LinearElement::Anchor(start)),
        body @ ..,
        Linear(LinearElement::Anchor(end)),
    ] = elements.as_slice()
    else {
        return None;
    };
    if !whole_value_anchors(Some(*start), Some(*end), facts.has_line_anchors()) {
        return None;
    }
    let has_repeat = body
        .iter()
        .any(|element| matches!(element, FixedRepeat { .. }));
    let mut has_group = has_repeat;
    let mut sequence = Vec::new();
    expand_ipv4_sequence(body, &mut sequence)?;
    let mut components = sequence.split(
        |element| matches!(element, Linear(LinearElement::Term(term)) if is_dot_separator(term)),
    );
    for _ in 0..4 {
        let valid = match components.next()? {
            [Choice(arms)] => {
                has_group = true;
                arms.iter()
                    .all(|arm| is_bounded_octet(arm.iter().copied().map(Some)))
            }
            [Linear(LinearElement::Term(term))]
                if has_repeat
                    && term.repetition.max.is_some()
                    && looks_like_ipv4_component(std::slice::from_ref(term)) =>
            {
                true
            }
            component => is_bounded_octet(component.iter().map(|element| match element {
                Linear(LinearElement::Term(term)) => Some(*term),
                _ => None,
            })),
        };
        if !valid {
            return None;
        }
    }
    if !has_group || components.next().is_some() {
        return None;
    }
    let mut spans = Vec::new();
    for element in sequence {
        if let Linear(LinearElement::Term(term)) = element
            && term.kind == AtomKind::Wildcard
            && is_dot_separator(term)
            && !spans.contains(&term.span)
        {
            spans.push(term.span);
        }
    }
    Some(spans)
}

fn expand_ipv4_sequence<'s, 'a>(
    elements: &'s [LinearChoiceElement<'a>],
    sequence: &mut Vec<&'s LinearChoiceElement<'a>>,
) -> Option<()> {
    // Four components have at most three independent digits each, plus three
    // separators. Choice arms remain compressed and are checked separately.
    const MAX_ELEMENTS: usize = 15;
    for element in elements {
        if let LinearChoiceElement::FixedRepeat {
            elements, count, ..
        } = element
        {
            let start = sequence.len();
            let count = usize::try_from(*count).ok()?;
            if count > MAX_ELEMENTS - start {
                return None;
            }
            expand_ipv4_sequence(elements, sequence)?;
            let end = sequence.len();
            if count * (end - start) > MAX_ELEMENTS - start {
                return None;
            }
            for _ in 1..count {
                sequence.extend_from_within(start..end);
            }
        } else {
            if sequence.len() == MAX_ELEMENTS {
                return None;
            }
            sequence.push(element);
        }
    }
    Some(())
}

fn is_bounded_octet<'a>(mut terms: impl Iterator<Item = Option<LinearTerm<'a>>>) -> bool {
    terms
        .try_fold((0u32, 0u32, 0u32), |(min, max, value), term| {
            let term = term?;
            let count = term.repetition.max?;
            let width = max.checked_add(count)?;
            if width > 3 {
                return None;
            }
            let digit = u32::from(term.max_ascii_digit()?);
            // For independent digit sets the maximum uses each greatest
            // digit at its maximum count. Inserting a digit cannot lower it.
            let value = (0..count).fold(value, |value, _| value * 10 + digit);
            Some((min + term.repetition.min, width, value))
        })
        .is_some_and(|(min, _, value)| min > 0 && u8::try_from(value).is_ok())
}

fn is_ipv6_bracket_expression(term: LinearTerm<'_>) -> bool {
    term.ordered_bracket_literals()
        .and_then(|members| {
            members
                .iter()
                .map(|member| char::from_u32(member.character).filter(char::is_ascii))
                .collect::<Option<String>>()
        })
        .is_some_and(|address| address.parse::<std::net::Ipv6Addr>().is_ok())
}

/// The consuming terms, and whether both ends are anchored.
fn network_pattern(facts: &SyntaxFacts) -> Option<(Vec<LinearTerm<'_>>, bool)> {
    let elements = facts.linear_pattern()?;
    let (start, body) = match elements.as_slice() {
        [LinearElement::Anchor(Anchor::Bos | Anchor::Bol), body @ ..] => (true, body),
        body => (false, body),
    };
    let (end, body) = match body {
        [body @ .., LinearElement::Anchor(Anchor::Eos | Anchor::Eol)] => (true, body),
        body => (false, body),
    };
    Some((consuming_terms(body)?, start && end))
}

fn consuming_terms<'a>(elements: &[LinearElement<'a>]) -> Option<Vec<LinearTerm<'a>>> {
    elements
        .iter()
        .map(|element| match element {
            LinearElement::Term(term) => Some(*term),
            LinearElement::Anchor(_) => None,
        })
        .collect()
}

fn whole_value_anchors(start: Option<Anchor>, end: Option<Anchor>, line_anchors: bool) -> bool {
    (start == Some(Anchor::Bos) || (!line_anchors && start == Some(Anchor::Bol)))
        && (end == Some(Anchor::Eos) || (!line_anchors && end == Some(Anchor::Eol)))
}

fn literal_byte(term: &LinearTerm<'_>) -> Option<u8> {
    let AtomKind::Literal(character) = term.kind else {
        return None;
    };
    if term.repetition != Repetition::ONCE {
        return None;
    }
    u8::try_from(character).ok()
}

fn looks_like_ipv4_component(terms: &[LinearTerm<'_>]) -> bool {
    if let [term] = terms
        && term.is_ascii_digits()
        && matches!(
            (term.repetition.min, term.repetition.max),
            (1, Some(3) | None) | (3, Some(3))
        )
    {
        return true;
    }
    let Some(bytes) = terms.iter().map(literal_byte).collect::<Option<Vec<_>>>() else {
        return false;
    };
    !bytes.is_empty()
        && bytes.len() <= 3
        && bytes.iter().all(u8::is_ascii_digit)
        && std::str::from_utf8(&bytes).is_ok_and(|text| text.parse::<u8>().is_ok())
}
