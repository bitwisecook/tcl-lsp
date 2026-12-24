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
use tcl_unit::uri_split::HostValue;

const IPV4_WILDCARD_SEPARATOR: &str =
    "This IPv4 separator is a wildcard. Use an escaped dot for a literal separator.";

const IPV6_BRACKET_EXPRESSION: &str = "This bracket expression matches one character. Escape the brackets to match a bracketed IPv6 address.";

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
        return vec![(term.span, IPV6_BRACKET_EXPRESSION)];
    }
    let labels: Vec<_> = terms.split(is_dot_separator).collect();
    if !anchored
        || labels.len() != 4
        || !labels.iter().all(|label| looks_like_ipv4_component(label))
    {
        return Vec::new();
    }
    wildcard_separators(&terms, IPV4_WILDCARD_SEPARATOR)
}

/// What only the subject shows: a hostname's wildcard separators, and an
/// address before a port. [`network_pattern_findings`] reports a bare address.
pub(super) fn host_pattern_findings(
    value: &str,
    subject: HostValue,
    facts: &SyntaxFacts,
) -> Vec<(tcl_regex::Span, &'static str)> {
    let Some(pattern) = value
        .is_ascii()
        .then(|| host_pattern(facts, subject == HostValue::Authority))
        .flatten()
    else {
        return Vec::new();
    };
    let terms = pattern.terms.as_slice();
    if let Some((last, hostname)) = terms.split_last()
        && last.kind == AtomKind::Wildcard
        && looks_like_dns_name(&hostname.split(is_literal_dot).collect::<Vec<_>>())
    {
        if pattern.has_port && last.repetition == Repetition::ONCE {
            return vec![(
                last.span,
                "This dot before the port is a wildcard. If you intend a literal trailing hostname dot, escape it.",
            )];
        }
        let is_optional = last.repetition
            == (Repetition {
                min: 0,
                max: Some(1),
            });
        if is_optional && pattern.whole_authority && !pattern.has_port {
            return vec![(
                last.span,
                "This optional dot is a wildcard. If you intend an optional trailing hostname dot, escape it.",
            )];
        }
    }
    if let [term] = terms
        && pattern.has_port
        && term.repetition == Repetition::ONCE
        && is_ipv6_bracket_expression(*term)
    {
        return vec![(term.span, IPV6_BRACKET_EXPRESSION)];
    }
    let mut labels: Vec<_> = terms.split(is_dot_separator).collect();
    let is_address = pattern.anchored
        && labels.len() == 4
        && labels.iter().all(|label| looks_like_ipv4_component(label));
    if pattern.has_port && terms.last().is_some_and(is_literal_dot) {
        labels.pop();
    }
    let message = match (is_address, pattern.has_port) {
        (true, true) => IPV4_WILDCARD_SEPARATOR,
        (false, _) if looks_like_dns_name(&labels) => {
            "This hostname separator is a wildcard. Use an escaped dot for a literal separator."
        }
        _ => return Vec::new(),
    };
    wildcard_separators(terms, message)
}

fn wildcard_separators(
    terms: &[LinearTerm<'_>],
    message: &'static str,
) -> Vec<(tcl_regex::Span, &'static str)> {
    terms
        .iter()
        .filter(|term| term.kind == AtomKind::Wildcard && is_dot_separator(term))
        .map(|term| (term.span, message))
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
    let (terms, start, end) = anchored_terms(facts)?;
    Some((terms, start.is_some() && end.is_some()))
}

/// The consuming terms between the anchors at each end.
fn anchored_terms(
    facts: &SyntaxFacts,
) -> Option<(Vec<LinearTerm<'_>>, Option<Anchor>, Option<Anchor>)> {
    let elements = facts.linear_pattern()?;
    let (start, body) = match elements.as_slice() {
        [
            LinearElement::Anchor(anchor @ (Anchor::Bos | Anchor::Bol)),
            body @ ..,
        ] => (Some(*anchor), body),
        body => (None, body),
    };
    let (end, body) = match body {
        [
            body @ ..,
            LinearElement::Anchor(anchor @ (Anchor::Eos | Anchor::Eol)),
        ] => (Some(*anchor), body),
        body => (None, body),
    };
    Some((consuming_terms(body)?, start, end))
}

/// A pattern split into the host it describes and the port after it.
struct HostTerms<'a> {
    terms: Vec<LinearTerm<'a>>,
    anchored: bool,
    /// It has to match a complete `Host` value.
    whole_authority: bool,
    has_port: bool,
}

fn host_pattern(facts: &SyntaxFacts, authority: bool) -> Option<HostTerms<'_>> {
    let Some((mut terms, start, end)) = anchored_terms(facts) else {
        return authority.then(|| optional_port_pattern(facts))?;
    };
    let whole_authority = authority && whole_value_anchors(start, end, facts.has_line_anchors());
    let port = terms
        .iter()
        .rposition(|term| literal_byte(term) == Some(b':'))
        .filter(|&colon| whole_authority && colon > 0 && is_port_suffix(&terms[colon..]));
    if let Some(colon) = port {
        terms.truncate(colon);
    }
    Some(HostTerms {
        terms,
        anchored: start.is_some() && end.is_some(),
        whole_authority,
        has_port: port.is_some(),
    })
}

/// `^host(:port)?$`
fn optional_port_pattern(facts: &SyntaxFacts) -> Option<HostTerms<'_>> {
    let split = facts.linear_optional_suffix()?;
    let [LinearElement::Anchor(start), host @ ..] = split.prefix.as_slice() else {
        return None;
    };
    let [end] = split.trailing_anchors.as_slice() else {
        return None;
    };
    let is_whole = whole_value_anchors(Some(*start), Some(*end), facts.has_line_anchors());
    if host.is_empty() || !is_whole || !is_port_suffix(&split.suffix) {
        return None;
    }
    Some(HostTerms {
        terms: consuming_terms(host)?,
        anchored: true,
        whole_authority: true,
        has_port: true,
    })
}

/// A colon and one to five digits.
fn is_port_suffix(terms: &[LinearTerm<'_>]) -> bool {
    let Some((colon, digits)) = terms.split_first() else {
        return false;
    };
    let most = digits.iter().try_fold(0u32, |most, term| {
        let is_digit = term.is_ascii_digits()
            || term.single_character().is_some_and(|character| {
                char::from_u32(character).is_some_and(|digit| digit.is_ascii_digit())
            });
        (is_digit && term.repetition.min > 0)
            .then(|| most.checked_add(term.repetition.max?))
            .flatten()
    });
    literal_byte(colon) == Some(b':') && most.is_some_and(|most| (1..=5).contains(&most))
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

fn looks_like_dns_label(terms: &[LinearTerm<'_>]) -> bool {
    let hyphen = |term: Option<&LinearTerm<'_>>| term.and_then(literal_byte) == Some(b'-');
    !terms.is_empty()
        && terms.len() <= 63
        && !hyphen(terms.first())
        && !hyphen(terms.last())
        && terms.iter().all(|term| {
            literal_byte(term).is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn looks_like_dns_name(labels: &[&[LinearTerm<'_>]]) -> bool {
    labels.len() >= 2
        && labels.iter().all(|label| looks_like_dns_label(label))
        && labels.last().is_some_and(|label| {
            label
                .iter()
                .filter_map(literal_byte)
                .any(|byte| byte.is_ascii_alphabetic())
        })
}
