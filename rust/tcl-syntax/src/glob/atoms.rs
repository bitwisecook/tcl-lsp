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

//! A glob pattern as the atoms the matcher reads, for checks that reason
//! about what a pattern can match.

/// One atom of a Tcl glob pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternAtom<'a> {
    Literal(char),
    AnyChar,
    AnyRun,
    Class(GlobClass<'a>),
}

/// A closed, nonempty bracket expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobClass<'a> {
    source: &'a str,
}

/// A literal character or an inclusive range in a bracket expression. A range
/// may be written in either order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassMember {
    Literal(char),
    Range(char, char),
}

impl GlobClass<'_> {
    pub fn members(&self) -> impl Iterator<Item = ClassMember> + '_ {
        let mut chars = self.source.chars();
        std::iter::from_fn(move || next_member(&mut chars))
    }

    /// Whether a case-sensitive match admits `ch`.
    #[must_use]
    pub fn admits(&self, ch: char) -> bool {
        self.members().any(|member| match member {
            ClassMember::Literal(literal) => literal == ch,
            ClassMember::Range(a, b) => (a.min(b)..=a.max(b)).contains(&ch),
        })
    }
}

/// The matcher takes any character as a range's end, `]` included. A range
/// cut off by the end of the pattern is no member.
fn next_member(chars: &mut std::str::Chars<'_>) -> Option<ClassMember> {
    let mut ahead = chars.clone();
    let start = ahead.next().filter(|&ch| ch != ']')?;
    *chars = ahead.clone();
    if ahead.next() != Some('-') {
        return Some(ClassMember::Literal(start));
    }
    let end = ahead.next();
    *chars = ahead;
    Some(ClassMember::Range(start, end?))
}

/// The class that follows a `[`, and the text after its `]`.
fn class(tail: &str) -> Option<(GlobClass<'_>, &str)> {
    let mut chars = tail.chars();
    while next_member(&mut chars).is_some() {}
    let rest = chars.as_str();
    let source = &tail[..tail.len() - rest.len()];
    let rest = rest.strip_prefix(']')?;
    (!source.is_empty()).then_some((GlobClass { source }, rest))
}

/// Read a pattern as its atoms. A dangling escape and an empty or unclosed
/// class give one `None` item and end the iterator.
pub fn pattern_atoms(pattern: &str) -> impl Iterator<Item = Option<PatternAtom<'_>>> + '_ {
    let mut chars = pattern.chars();
    std::iter::from_fn(move || {
        Some(match chars.next()? {
            '*' => Some(PatternAtom::AnyRun),
            '?' => Some(PatternAtom::AnyChar),
            '\\' => chars.next().map(PatternAtom::Literal),
            '[' => {
                let class = class(chars.as_str());
                chars = class.map_or("", |(_, rest)| rest).chars();
                class.map(|(class, _)| PatternAtom::Class(class))
            }
            literal => Some(PatternAtom::Literal(literal)),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atoms(pattern: &str) -> Vec<Option<PatternAtom<'_>>> {
        pattern_atoms(pattern).collect()
    }

    #[test]
    fn escapes_are_literals_and_wildcards_stay() {
        assert_eq!(
            atoms(r"/\?*?"),
            [
                Some(PatternAtom::Literal('/')),
                Some(PatternAtom::Literal('?')),
                Some(PatternAtom::AnyRun),
                Some(PatternAtom::AnyChar),
            ]
        );
    }

    #[test]
    fn classes_agree_with_the_matcher() {
        for source in ["0-9", "9-0", "a-z&", "-/", "a-]", "9-A"] {
            let pattern = format!("[{source}]x");
            let read = atoms(&pattern);
            let Some(Some(PatternAtom::Class(class))) = read.first() else {
                panic!("{pattern}: {read:?}");
            };
            assert_eq!(read.len(), 2, "{pattern}: {read:?}");
            for ch in ' '..='~' {
                assert_eq!(
                    class.admits(ch),
                    super::super::string_match(&pattern, &format!("{ch}x")),
                    "{pattern} {ch:?}"
                );
            }
        }
    }

    #[test]
    fn incomplete_atoms_end_the_pattern() {
        for pattern in [r"a\", "a[", "a[]b", "a[bc", "a[b-"] {
            assert_eq!(
                atoms(pattern),
                [Some(PatternAtom::Literal('a')), None],
                "{pattern}"
            );
        }
    }
}
