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

//! Which part of a URI a literal operand can only match.

use tcl_cmd_core::regex::RegexFlags;
use tcl_dialect::TclVersion;
use tcl_expr::ast::BinOp;
use tcl_regex::LiteralRequirement::{Absent, Required};
use tcl_regex::{Anchor, AtomKind, LinearElement, Repetition, SyntaxFacts};
use tcl_syntax::glob::{PatternAtom, pattern_atoms};
use tcl_syntax::native_regex::NativeRegexpRecipe;
use tcl_syntax::native_tcl_utf::NativeCPlainChar;

/// The iRules regular expression engine is Tcl 8.4's.
const VERSION: TclVersion = TclVersion::V8_4;
const MAX_PATTERN_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Component {
    Path,
    Query,
}

/// A path: a leading `/` or a file extension, with no query character.
pub(super) fn is_path_like(operand: &str) -> bool {
    !operand.contains(['?', '&', '='])
        && (operand.starts_with('/') || (operand.starts_with('.') && !operand.contains('/')))
}

/// A query: a pair or separator, or a leading `?`.
fn is_query_like(operand: &str) -> bool {
    operand.contains(['&', '=']) || operand.starts_with('?')
}

/// Classify the operand of a string comparison, or the cooked pattern of a
/// matching operator.
pub(super) fn classify_operand(op: BinOp, operand: &str) -> Option<Component> {
    match op {
        BinOp::StartsWith | BinOp::Contains | BinOp::StrEq | BinOp::StrEquals | BinOp::Eq => {
            if is_path_like(operand) {
                Some(Component::Path)
            } else {
                is_query_like(operand).then_some(Component::Query)
            }
        }
        // Any suffix with no query character ends a path.
        BinOp::EndsWith if is_query_like(operand) => Some(Component::Query),
        BinOp::EndsWith => (!operand.contains('?')).then_some(Component::Path),
        BinOp::Matches | BinOp::MatchesGlob => classify_glob(operand),
        BinOp::MatchesRegex => classify_regex(operand),
        _ => None,
    }
}

/// `/api/*` is a path and `*&key=*` a query. A pattern that can require a
/// question mark reads the whole target, and a class that admits both kinds of
/// delimiter reads neither part.
pub(super) fn classify_glob(pattern: &str) -> Option<Component> {
    let mut atoms = pattern_atoms(pattern)
        .skip_while(|atom| *atom == Some(PatternAtom::AnyRun))
        .peekable();
    let path_prefix = atoms.peek() == Some(&Some(PatternAtom::Literal('/')));
    let mut slash = false;
    let mut pair = false;
    let mut possible_pair = false;
    for atom in atoms {
        match atom? {
            PatternAtom::Literal('?') => return None,
            PatternAtom::Literal('/') => slash = true,
            PatternAtom::Literal('&' | '=') => pair = true,
            PatternAtom::Class(class) if class.admits('?') => return None,
            PatternAtom::Class(class) => {
                slash |= class.admits('/');
                possible_pair |= class.admits('&') || class.admits('=');
            }
            _ => {}
        }
    }
    if path_prefix && !pair && !possible_pair {
        Some(Component::Path)
    } else {
        (pair && !slash).then_some(Component::Query)
    }
}

fn inspect(pattern: &str, flags: RegexFlags) -> Option<SyntaxFacts> {
    if pattern.len() > MAX_PATTERN_BYTES {
        return None;
    }
    let units = NativeRegexpRecipe::for_version(VERSION)
        .pattern_units(pattern.as_bytes(), NativeCPlainChar::Signed);
    let flags = RegexFlags {
        z_anchor: VERSION.regex_z_anchor(),
        ..flags
    };
    tcl_regex::cmd_core::AreEngine::inspect(&units, flags).ok()
}

fn classify_regex(pattern: &str) -> Option<Component> {
    let facts = inspect(pattern, RegexFlags::default())?;
    let requirement = |byte: u8| facts.literal_requirement(u32::from(byte));
    if requirement(b'?') != Absent {
        return None;
    }
    let pair = [requirement(b'='), requirement(b'&')];
    if facts.first_required_character() == Some(u32::from(b'/')) && pair == [Absent; 2] {
        Some(Component::Path)
    } else {
        (requirement(b'/') == Absent && pair.contains(&Required)).then_some(Component::Query)
    }
}

/// Classify a pattern anchored at the start of the subject: fixed path
/// characters after a `/`, or a query key and its `=`.
pub(super) fn classify_anchored_regex(pattern: &str, flags: RegexFlags) -> Option<Component> {
    let facts = inspect(pattern, flags)?;
    let elements = facts.linear_pattern()?;
    let (anchor, terms) = elements.split_first()?;
    match anchor {
        LinearElement::Anchor(Anchor::Bos) => {}
        LinearElement::Anchor(Anchor::Bol) if !facts.has_line_anchors() => {}
        _ => return None,
    }
    let absent = |byte: u8| facts.literal_requirement(u32::from(byte)) == Absent;
    if !absent(b'?') {
        return None;
    }
    if let Some(LinearElement::Term(first)) = terms.first()
        && first.repetition.min > 0
        && first.single_character() == Some(u32::from(b'/'))
        && has_fixed_path_terms(terms, facts.has_line_anchors())
    {
        return Some(Component::Path);
    }
    (absent(b'/') && has_query_key(terms)).then_some(Component::Query)
}

fn has_fixed_path_terms(terms: &[LinearElement<'_>], line_anchors: bool) -> bool {
    let body = match terms {
        [body @ .., LinearElement::Anchor(anchor)]
            if *anchor == Anchor::Eos || (*anchor == Anchor::Eol && !line_anchors) =>
        {
            body
        }
        _ => terms,
    };
    // A wildcard or a broad class may consume the query separator.
    body.iter().all(|element| {
        let LinearElement::Term(term) = element else {
            return false;
        };
        let character = match term.kind {
            AtomKind::Literal(character) => Some(character),
            _ => term.single_character(),
        };
        character.is_some_and(|character| !(*b"?&=").map(u32::from).contains(&character))
    })
}

/// Under `-nocase` a letter admits two characters, so the key is read from the
/// spelling the parser decoded.
fn has_query_key(terms: &[LinearElement<'_>]) -> bool {
    for (index, term) in terms.iter().enumerate() {
        let LinearElement::Term(term) = term else {
            return false;
        };
        if term.repetition != Repetition::ONCE {
            return false;
        }
        if term.single_character() == Some(u32::from(b'=')) {
            return index > 0;
        }
        let AtomKind::Literal(character) = term.kind else {
            return false;
        };
        let is_key = u8::try_from(character).is_ok_and(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'~')
        });
        if !is_key {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_need_literal_component_delimiters() {
        for (pattern, component) in [
            ("/api/*", Some(Component::Path)),
            ("*/static/*", Some(Component::Path)),
            ("*&key=*", Some(Component::Query)),
            ("/a[0-9]*", Some(Component::Path)),
            ("/a[9-A]*", None),
            ("/a[&=]*", None),
            ("/a?b*", Some(Component::Path)),
            (r"/a\?b*", None),
            ("*mode=[-/]*", None),
            ("*docs*", None),
            ("/a[", None),
        ] {
            assert_eq!(classify_glob(pattern), component, "{pattern}");
        }
    }

    #[test]
    fn regexes_need_required_component_delimiters() {
        for (pattern, component) in [
            ("^/api/", Some(Component::Path)),
            (r"^/api\?", None),
            ("^/api/?$", Some(Component::Path)),
            ("[&]key=", Some(Component::Query)),
            ("key=|/path", None),
            ("docs", None),
            ("(", None),
        ] {
            assert_eq!(classify_regex(pattern), component, "{pattern}");
        }
    }

    #[test]
    fn anchored_regexes_name_one_component() {
        let nocase = RegexFlags {
            nocase: true,
            ..RegexFlags::default()
        };
        let line = RegexFlags {
            lineanchor: true,
            ..RegexFlags::default()
        };
        for (pattern, flags, component) in [
            ("^/api/", RegexFlags::default(), Some(Component::Path)),
            ("^/api/$", RegexFlags::default(), Some(Component::Path)),
            ("^/api/.*", RegexFlags::default(), None),
            ("/api/", RegexFlags::default(), None),
            ("^mode=", nocase, Some(Component::Query)),
            ("^=", RegexFlags::default(), None),
            ("^/api/", line, None),
        ] {
            assert_eq!(
                classify_anchored_regex(pattern, flags),
                component,
                "{pattern}"
            );
        }
    }
}
