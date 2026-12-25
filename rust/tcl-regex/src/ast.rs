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

use tcl_dialect::{CharacterClass, TclVersion};

use crate::defs::Chr;

/// A POSIX character class (`[:alpha:]`, …) plus the ARE shorthands. Membership
/// is decided by [`ClassKind::matches`] from the selected release's tables.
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

    /// Whether codepoint `c` is a member of this class in `release`'s tables.
    #[must_use]
    pub fn matches(self, c: Chr, release: TclVersion) -> bool {
        let class = match self {
            ClassKind::Ascii => return c <= 0x7F,
            ClassKind::Blank => return c == u32::from(b'\t') || c == u32::from(b' '),
            ClassKind::Xdigit => {
                return char::from_u32(c).is_some_and(|c| c.is_ascii_hexdigit());
            }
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
        release.regex_character_in(class, c)
    }
}

/// A set of codepoints that one [`Node::Set`] matches. Built at compile time
/// with `-nocase` and `-linestop` already folded in.
#[derive(Clone, Debug)]
pub struct CharSet {
    /// The release whose tables decide the classes and case variants.
    pub release: TclVersion,
    /// `true` for `[^…]` / `.` — membership is complemented.
    pub negated: bool,
    /// Inclusive codepoint ranges (single chars are `(c, c)`).
    pub ranges: Vec<(Chr, Chr)>,
    /// POSIX classes referenced (`[:alpha:]`, `\d`-expansions, …).
    pub classes: Vec<ClassKind>,
    /// `-nocase`: test the case-folded variants of `c` as well.
    pub nocase: bool,
    /// `-linestop`: never match a newline (applies to `.` and `[^…]`).
    pub exclude_newline: bool,
}

impl CharSet {
    /// The set that matches nothing.
    #[must_use]
    pub const fn empty(release: TclVersion) -> CharSet {
        CharSet {
            release,
            negated: false,
            ranges: Vec::new(),
            classes: Vec::new(),
            nocase: false,
            exclude_newline: false,
        }
    }

    /// The bytes the set holds on the heap.
    pub(crate) fn retained_bytes(&self) -> usize {
        self.ranges.capacity() * size_of::<(Chr, Chr)>()
            + self.classes.capacity() * size_of::<ClassKind>()
    }

    /// A `.`-style set: matches everything (minus newline under `-linestop`).
    #[must_use]
    pub fn any(exclude_newline: bool, release: TclVersion) -> CharSet {
        CharSet {
            negated: true,
            exclude_newline,
            ..CharSet::empty(release)
        }
    }

    /// A single literal codepoint.
    #[must_use]
    pub fn one(c: Chr, nocase: bool, release: TclVersion) -> CharSet {
        CharSet {
            ranges: vec![(c, c)],
            nocase,
            ..CharSet::empty(release)
        }
    }

    fn raw_member(&self, c: Chr) -> bool {
        self.ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi)
            || self.classes.iter().any(|k| k.matches(c, self.release))
    }

    /// Whether `c` is a case variant of a character in the ranges. `-nocase`
    /// adds the variants of the pattern's characters, so `ς` finds `Σ` and `Σ`
    /// doesn't find `ς`. In a wider range the candidates are `c`'s own variants.
    fn variant_member(&self, c: Chr) -> bool {
        let own = case_variants(c, self.release);
        self.ranges.iter().any(|&(lo, hi)| {
            if lo == hi {
                case_variants(lo, self.release).contains(&c)
            } else {
                own.iter()
                    .any(|&v| (lo..=hi).contains(&v) && case_variants(v, self.release).contains(&c))
            }
        })
    }

    /// Whether codepoint `c` is matched by this set.
    #[must_use]
    pub fn matches(&self, c: Chr) -> bool {
        let inside = self.raw_member(c) || (self.nocase && self.variant_member(c));
        let mut result = if self.negated { !inside } else { inside };
        if result && self.exclude_newline && c == u32::from(b'\n') {
            result = false;
        }
        result
    }
}

/// A character with its lower, upper and title case, as `allcases` gives them.
#[must_use]
pub fn case_variants(c: Chr, release: TclVersion) -> [Chr; 4] {
    [
        c,
        release.lower_case(c),
        release.upper_case(c),
        release.title_case(c),
    ]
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
