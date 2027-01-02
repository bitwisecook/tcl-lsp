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

//! The compiled-regex abstract syntax tree — an idiomatic Rust analogue of the
//! C engine's `struct subre` tree, plus the character-set / class model that
//! replaces the colour map. The matcher in [`crate::exec`] walks this tree.
//!
//! We do not mirror the C colour machinery: a [`Node::Set`] carries its own
//! character predicate. Newline semantics (`-linestop` for `.`/`[^…]`) and
//! case-folding (`-nocase`) are resolved at compile time and baked into the
//! set, so the matcher only asks "does codepoint `c` belong to this set?".

use crate::defs::Chr;
use tcl_core_types::{CharacterClass, Characters};

/// A POSIX character class (`[:alpha:]`, …) plus the ARE shorthands.
/// Membership follows the selected release ([`Characters::regex_is`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassKind {
    Alnum,
    Alpha,
    Ascii,
    Blank,
    Cntrl,
    Digit,
    Graph,
    Lower,
    Print,
    Punct,
    Space,
    Upper,
    /// `\w`, which has no `[:name:]`.
    Word,
    Xdigit,
}

impl ClassKind {
    /// Map a `[:name:]` to its kind, or `None` if unknown (`REG_ECTYPE`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<ClassKind> {
        Some(match name {
            "alnum" => ClassKind::Alnum,
            "alpha" => ClassKind::Alpha,
            "ascii" => ClassKind::Ascii,
            "blank" => ClassKind::Blank,
            "cntrl" => ClassKind::Cntrl,
            "digit" => ClassKind::Digit,
            "graph" => ClassKind::Graph,
            "lower" => ClassKind::Lower,
            "print" => ClassKind::Print,
            "punct" => ClassKind::Punct,
            "space" => ClassKind::Space,
            "upper" => ClassKind::Upper,
            "xdigit" => ClassKind::Xdigit,
            _ => return None,
        })
    }

    /// Whether codepoint `c` is a member of this class.
    #[must_use]
    pub fn matches(self, c: Chr, characters: Characters) -> bool {
        let class = match self {
            ClassKind::Ascii => return c <= 0x7F,
            ClassKind::Blank => return c == u32::from(b'\t') || c == u32::from(b' '),
            ClassKind::Xdigit => return char::from_u32(c).is_some_and(|c| c.is_ascii_hexdigit()),
            ClassKind::Alnum => CharacterClass::Alnum,
            ClassKind::Alpha => CharacterClass::Alpha,
            ClassKind::Cntrl => CharacterClass::Control,
            ClassKind::Digit => CharacterClass::Digit,
            ClassKind::Graph => CharacterClass::Graph,
            ClassKind::Lower => CharacterClass::Lower,
            ClassKind::Print => CharacterClass::Print,
            ClassKind::Punct => CharacterClass::Punct,
            ClassKind::Space => CharacterClass::Space,
            ClassKind::Upper => CharacterClass::Upper,
            ClassKind::Word => CharacterClass::Word,
        };
        characters.regex_is(class, c)
    }
}

/// A set of codepoints that one [`Node::Set`] matches. Built at compile time
/// with `-nocase` and `-linestop` already folded in.
#[derive(Clone, Debug, Default)]
pub struct CharSet {
    /// `true` for `[^…]` / `.` — membership is complemented.
    pub negated: bool,
    /// Inclusive codepoint ranges (single chars are `(c, c)`).
    pub ranges: Vec<(Chr, Chr)>,
    /// POSIX classes referenced (`[:alpha:]`, `\d`-expansions, …).
    pub classes: Vec<ClassKind>,
    /// `-nocase`: the case variants of `ranges` are members too.
    pub nocase: bool,
    /// Those variants, where `ranges` do not hold them already.
    pub(crate) folded: Vec<(Chr, Chr)>,
    /// The release's character tables.
    pub characters: Characters,
    /// `-linestop`: never match a newline (applies to `.`, `[^…]`, `\D`, `\S` and `\W`).
    pub exclude_newline: bool,
}

impl CharSet {
    /// The heap bytes the set holds.
    pub(crate) fn heap_bytes(&self) -> usize {
        (self.ranges.capacity() + self.folded.capacity()) * std::mem::size_of::<(Chr, Chr)>()
            + self.classes.capacity() * std::mem::size_of::<ClassKind>()
    }

    /// A `.`-style set: matches everything (minus newline under `-linestop`).
    #[must_use]
    pub fn any(exclude_newline: bool) -> CharSet {
        CharSet {
            negated: true,
            exclude_newline,
            ..CharSet::default()
        }
    }

    /// A single literal codepoint.
    #[must_use]
    pub fn one(c: Chr, nocase: bool, characters: Characters) -> CharSet {
        CharSet {
            ranges: vec![(c, c)],
            nocase,
            characters,
            ..CharSet::default()
        }
        .folded()
    }

    /// The finished set: under `-nocase` it takes in every case variant of
    /// the characters it lists (`regc_locale.c`'s `range` and `allcases`).
    #[must_use]
    pub fn folded(mut self) -> CharSet {
        if self.nocase {
            for &(low, high) in &self.ranges {
                for c in self.characters.cased(low, high) {
                    for variant in self.characters.case_variants(c) {
                        let variant = u32::from(variant);
                        let held = |&(low, high): &(Chr, Chr)| (low..=high).contains(&variant);
                        if self.ranges.iter().any(held) || self.folded.last().is_some_and(held) {
                            continue;
                        }
                        match self.folded.last_mut() {
                            Some((_, high)) if *high + 1 == variant => *high = variant,
                            _ => self.folded.push((variant, variant)),
                        }
                    }
                }
            }
        }
        self
    }

    /// Whether codepoint `c` is matched by this set.
    #[must_use]
    pub fn matches(&self, c: Chr) -> bool {
        let listed = |ranges: &[(Chr, Chr)]| ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi);
        let inside = listed(&self.ranges)
            || listed(&self.folded)
            || self.classes.iter().any(|k| k.matches(c, self.characters));
        inside != self.negated && !(self.exclude_newline && c == u32::from(b'\n'))
    }
}

/// A zero-width assertion (constraint).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// `^` — beginning of line/string (line-aware per `lineanchor`).
    Bol,
    /// `$` — end of line/string.
    Eol,
    /// `\A` — absolute beginning of string.
    Bos,
    /// `\Z` — absolute end of string.
    Eos,
    /// `\m` / `[[:<:]]` — beginning of a word.
    WordBegin,
    /// `\M` / `[[:>:]]` — end of a word.
    WordEnd,
    /// `\y` — a word boundary.
    WordBoundary,
    /// `\Y` — not a word boundary.
    NotWordBoundary,
}

/// Match-preference for a quantifier (POSIX longest vs. ARE shortest `*?`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pref {
    Longer,
    Shorter,
}

/// The "leading" match preference of a node — the first quantifier with an
/// imposed preference, left to right (mirrors the C `PREF2` propagation). `{m}`
/// exact bounds impose none and pass their operand's preference through.
#[must_use]
pub fn leading_pref(node: &Node) -> Option<Pref> {
    match node {
        Node::Empty
        | Node::Set(_)
        | Node::Anchor(..)
        | Node::Look { .. }
        | Node::Backref { .. } => None,
        Node::Capture { sub, .. } => leading_pref(sub),
        Node::Repeat {
            sub,
            min,
            max,
            pref,
            ..
        } => {
            if min == max {
                leading_pref(sub)
            } else {
                Some(*pref)
            }
        }
        Node::Concat(items) => items.iter().find_map(leading_pref),
        // A multi-branch alternation has no leading shortest preference: the C
        // engine seeds the `'|'` subre with `LONGER` (`sub_re(v, '|', LONGER,
        // …)`), and `PREF2` keeps that seed regardless of the branches' own
        // preferences — so the overall extent is the POSIX-longest one across
        // alternatives (`a+?|aa` on "aa" matches "aa", not the lazy "a"). The
        // branch preferences only matter once an alternative is chosen, during
        // dissection. A single-branch alternation is collapsed away by the
        // parser (see `Parser::parse_inner`), so this arm is the ≥2-branch case;
        // we still pass a lone branch through for robustness.
        Node::Alt(branches) => match branches.as_slice() {
            [only] => leading_pref(only),
            _ => Some(Pref::Longer),
        },
    }
}

/// One AST node. Capturing parens become [`Node::Capture`]; the rest mirror
/// the structural `subre` ops `=`/`.`/`|`/`*`/`(`/`b`.
#[derive(Clone, Debug)]
pub enum Node {
    /// Matches the empty string.
    Empty,
    /// Matches exactly one codepoint in the set.
    Set(CharSet),
    /// A zero-width assertion.
    Anchor(Anchor, Option<crate::Span>),
    /// Lookahead constraint `(?=…)` (`positive == true`) / `(?!…)`.
    Look { positive: bool, sub: Box<Node> },
    /// Concatenation of sub-nodes (matched left to right).
    Concat(Vec<Node>),
    /// Alternation `a|b|…` (branches in source order).
    Alt(Vec<Node>),
    /// Capturing group with 1-based subexpression number.
    Capture { subno: usize, sub: Box<Node> },
    /// Iteration `sub{min,max}` (`max == DUPINF` for unbounded).
    Repeat {
        sub: Box<Node>,
        min: i32,
        max: i32,
        pref: Pref,
        operand_start: usize,
        quantifier: crate::Span,
    },
    /// Backreference to capture `subno`, optionally quantified `{min,max}`.
    Backref {
        subno: usize,
        min: i32,
        max: i32,
        pref: Pref,
    },
}
