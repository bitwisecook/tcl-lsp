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

//! Which characters are letters, digits, spaces and so on, and how their case
//! converts, as each C Tcl release's own tables say.
//!
//! The releases carry different Unicode versions, and Tcl's classes differ
//! from Unicode's own properties (`string is control` holds the format
//! characters, `string is lower` the lowercase letters alone), so no general
//! Unicode library answers for them. The tests and conversions here are
//! `tclUtf.c`'s `Tcl_UniCharIs*` and `Tcl_UniCharTo*` over the vendored
//! `tclUniData.c` tables, and `regc_locale.c`'s where its classes differ.

mod tables;

const UPPERCASE_LETTER: u32 = 1 << 1;
const LOWERCASE_LETTER: u32 = 1 << 2;
const DECIMAL_DIGIT_NUMBER: u32 = 1 << 9;
const CONTROL: u32 = 1 << 15;
const FORMAT: u32 = 1 << 16;
const PRIVATE_USE: u32 = 1 << 17;
const CONNECTOR_PUNCTUATION: u32 = 1 << 19;

/// `ALPHA_BITS`: the five letter categories.
const ALPHA: u32 = 0b11_1110;
const ALNUM: u32 = ALPHA | DECIMAL_DIGIT_NUMBER;
const WORD: u32 = ALNUM | CONNECTOR_PUNCTUATION;
/// The space, line and paragraph separators.
const SPACE: u32 = 0b111 << 12;
/// The seven punctuation categories.
const PUNCT: u32 = 0b111_1111 << 19;
/// `GRAPH_BITS`: also the marks, the other numbers and the symbols.
const GRAPH: u32 = WORD | PUNCT | 0b111 << 6 | 0b11 << 10 | 0b1111 << 26;

const SHARP_S: char = 'ß';
const CAPITAL_SHARP_S: char = 'ẞ';

/// One release's characters: the words of `groups[]`, and each run of
/// characters that share one as `start << 8 | group`.
struct Table {
    groups: &'static [i32],
    runs: &'static [u32],
    /// The group of each Latin-1 character.
    latin: [u8; 0x100],
}

impl Table {
    const fn new(groups: &'static [i32], runs: &'static [u32]) -> Self {
        let mut latin = [0; 0x100];
        let mut run = 0;
        let mut c: u32 = 0;
        while c < 0x100 {
            while runs[run + 1] >> 8 <= c {
                run += 1;
            }
            latin[c as usize] = runs[run].to_le_bytes()[0];
            c += 1;
        }
        Self {
            groups,
            runs,
            latin,
        }
    }

    /// `GetUniCharInfo`.
    fn info(&self, c: u32) -> i32 {
        let group = self.latin.get(c as usize).copied().unwrap_or_else(|| {
            let next = self.runs.partition_point(|&run| run >> 8 <= c);
            self.runs[next - 1].to_le_bytes()[0]
        });
        self.groups[usize::from(group)]
    }
}

/// A character class of `string is` and of a regular expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterClass {
    Alnum,
    Alpha,
    Control,
    Digit,
    Graph,
    Lower,
    Print,
    Punct,
    Space,
    Upper,
    /// `string is wordchar`, and `\w` in a regular expression.
    Word,
}

impl CharacterClass {
    const ALL: [Self; 11] = [
        Self::Alnum,
        Self::Alpha,
        Self::Control,
        Self::Digit,
        Self::Graph,
        Self::Lower,
        Self::Print,
        Self::Punct,
        Self::Space,
        Self::Upper,
        Self::Word,
    ];
}

/// The characters of a Tcl release. 9.1 reads `utf8proc`, which answers as
/// 9.0's tables do but for the upper case of `ß`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Characters {
    Tcl84,
    Tcl85,
    Tcl86,
    Tcl90,
    #[default]
    Tcl91,
}

impl Characters {
    const fn table(self) -> &'static Table {
        match self {
            Self::Tcl84 => &tables::V8_4,
            Self::Tcl85 => &tables::V8_5,
            Self::Tcl86 => &tables::V8_6,
            Self::Tcl90 | Self::Tcl91 => &tables::V9_0,
        }
    }

    /// Whether the release has a table for `c`: 8.x builds hold the Basic
    /// Multilingual Plane, and no table goes past plane 3.
    const fn holds(self, c: u32) -> bool {
        match self {
            Self::Tcl90 | Self::Tcl91 => c < 0x3_FC40,
            Self::Tcl84 | Self::Tcl85 | Self::Tcl86 => c < 0x1_0000,
        }
    }

    const fn full_range(self) -> bool {
        matches!(self, Self::Tcl90 | Self::Tcl91)
    }

    /// Whether `self` and `other` class and convert `c` alike.
    #[must_use]
    pub fn agrees_with(self, other: Self, c: char) -> bool {
        let point = u32::from(c);
        CharacterClass::ALL.into_iter().all(|class| {
            self.is(class, point) == other.is(class, point)
                && self.regex_is(class, point) == other.regex_is(class, point)
        }) && self.case_variants(c) == other.case_variants(c)
    }

    /// The category bit of `c`. 8.x tests a supplementary character as the
    /// one its low 16 bits number.
    fn category(self, c: u32) -> u32 {
        let c = if self.full_range() { c } else { c & 0xFFFF };
        1 << (self.table().info(c) & 0x1F)
    }

    /// Whether `c` is in `class`, as `string is` tests it.
    #[must_use]
    pub fn is(self, class: CharacterClass, c: u32) -> bool {
        if self.full_range() && !self.holds(c) {
            return match class {
                CharacterClass::Control => matches!(c, 0xE_0001 | 0xE_0020..=0xE_007F),
                CharacterClass::Graph | CharacterClass::Print => {
                    matches!(c, 0xE_0100..=0xE_01EF)
                }
                _ => false,
            };
        }
        let categories = match class {
            CharacterClass::Alnum => ALNUM,
            CharacterClass::Alpha => ALPHA,
            CharacterClass::Control => match self {
                Self::Tcl84 | Self::Tcl85 => CONTROL | FORMAT | PRIVATE_USE,
                Self::Tcl86 | Self::Tcl90 | Self::Tcl91 => CONTROL | FORMAT,
            },
            CharacterClass::Digit => DECIMAL_DIGIT_NUMBER,
            CharacterClass::Graph => GRAPH,
            CharacterClass::Lower => LOWERCASE_LETTER,
            CharacterClass::Print => GRAPH | SPACE,
            CharacterClass::Punct => PUNCT,
            CharacterClass::Space => return self.is_space(c),
            CharacterClass::Upper => UPPERCASE_LETTER,
            CharacterClass::Word => WORD,
        };
        self.category(c) & categories != 0
    }

    fn is_space(self, c: u32) -> bool {
        let c = if self.full_range() { c } else { c & 0xFFFF };
        match (c, self) {
            (0..0x80, _) => matches!(c, 0x09..=0x0D | 0x20),
            (0x180E | 0x202F, Self::Tcl85)
            | (
                0x85 | 0x180E | 0x200B | 0x202F | 0x2060 | 0xFEFF,
                Self::Tcl86 | Self::Tcl90 | Self::Tcl91,
            ) => true,
            _ => self.category(c) & SPACE != 0,
        }
    }

    /// Whether `c` is in `class`, as a regular expression tests it.
    #[must_use]
    pub fn regex_is(self, class: CharacterClass, c: u32) -> bool {
        match (class, self) {
            // `controlRangeTable` starts at U+007F.
            (CharacterClass::Control, Self::Tcl84) if c < 0x20 => false,
            (CharacterClass::Space, Self::Tcl85) if matches!(c, 0x200B | 0x2060 | 0xFEFF) => true,
            // Its own table of spaces, less the ASCII controls.
            (CharacterClass::Print, _) => {
                self.is(CharacterClass::Graph, c)
                    || c >= 0x20 && self.regex_is(CharacterClass::Space, c)
            }
            (CharacterClass::Word, Self::Tcl84 | Self::Tcl85) => {
                c == u32::from(b'_') || self.is(CharacterClass::Alnum, c)
            }
            _ => self.is(class, c),
        }
    }

    /// The case type and distance of `c`'s table word.
    fn case(self, c: u32) -> (i32, i32) {
        let info = self.table().info(c);
        ((info & 0xE0) >> 5, info >> 8)
    }

    /// `Tcl_UniCharToUpper`.
    #[must_use]
    pub fn to_upper(self, c: char) -> char {
        if self == Self::Tcl91 && c == SHARP_S {
            return CAPITAL_SHARP_S;
        }
        self.convert(
            c,
            |mode, distance| {
                if mode & 0x4 == 0 { 0 } else { -distance }
            },
        )
    }

    /// `Tcl_UniCharToLower`.
    #[must_use]
    pub fn to_lower(self, c: char) -> char {
        self.convert(c, |mode, distance| {
            if mode & 0x2 == 0 || mode == 0x7 {
                0
            } else {
                distance
            }
        })
    }

    /// `Tcl_UniCharToTitle`. The title case of a digraph lies between its
    /// upper and lower case.
    #[must_use]
    pub fn to_title(self, c: char) -> char {
        if self == Self::Tcl91 && c == SHARP_S {
            return CAPITAL_SHARP_S;
        }
        self.convert(c, |mode, distance| match mode {
            0x7 => 0,
            _ if mode & 0x1 != 0 => {
                if mode & 0x4 == 0 {
                    1
                } else {
                    -1
                }
            }
            0x4 => -distance,
            _ => 0,
        })
    }

    /// The other characters `c` stands for in a case-insensitive regular
    /// expression: its lower, upper and title case.
    #[must_use]
    pub fn case_variants(self, c: char) -> [char; 3] {
        [self.to_lower(c), self.to_upper(c), self.to_title(c)]
    }

    /// The characters from `low` to `high` whose case converts.
    pub fn cased(self, low: u32, high: u32) -> impl Iterator<Item = char> {
        let runs = self.table().runs;
        let first = runs.partition_point(|&run| run >> 8 <= low) - 1;
        runs[first..]
            .iter()
            .enumerate()
            .map(move |(at, &run)| {
                let next = runs.get(first + at + 1).map_or(run >> 8, |&next| next >> 8);
                (run, (run >> 8).max(low)..next.min(high.saturating_add(1)))
            })
            .take_while(move |(run, _)| run >> 8 <= high)
            .filter(move |(run, _)| self.case(run >> 8).0 != 0)
            .flat_map(|(_, points)| points)
            .filter_map(char::from_u32)
            .chain(
                (self == Self::Tcl91 && (low..=high).contains(&u32::from(SHARP_S)))
                    .then_some(SHARP_S),
            )
    }

    fn convert(self, c: char, distance: impl Fn(i32, i32) -> i32) -> char {
        let point = u32::from(c);
        if !self.holds(point) {
            return c;
        }
        let (mode, by) = self.case(point);
        point
            .checked_add_signed(distance(mode, by))
            .and_then(char::from_u32)
            .unwrap_or(c)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use super::{CharacterClass as Class, Characters};

    const ALL: [Characters; 5] = [
        Characters::Tcl84,
        Characters::Tcl85,
        Characters::Tcl86,
        Characters::Tcl90,
        Characters::Tcl91,
    ];

    fn per_release(test: impl Fn(Characters) -> bool) -> [bool; 5] {
        ALL.map(test)
    }

    #[test]
    fn ascii_is_the_same_in_every_release() {
        for characters in ALL {
            for c in 0..0x80_u8 {
                let is = |class| characters.is(class, u32::from(c));
                assert_eq!(is(Class::Alpha), c.is_ascii_alphabetic());
                assert_eq!(is(Class::Digit), c.is_ascii_digit());
                assert_eq!(is(Class::Upper), c.is_ascii_uppercase());
                assert_eq!(is(Class::Control), c.is_ascii_control());
                assert_eq!(is(Class::Graph), c.is_ascii_graphic());
                assert_eq!(is(Class::Word), c.is_ascii_alphanumeric() || c == b'_');
                // The symbols are not punctuation.
                assert_eq!(
                    is(Class::Punct),
                    c.is_ascii_punctuation() && !b"$+<=>^`|~".contains(&c)
                );
            }
        }
    }

    #[test]
    fn classes_follow_the_release() {
        let is = |class, c: char| per_release(|chars| chars.is(class, u32::from(c)));
        assert_eq!(is(Class::Digit, '\u{1040}'), [true; 5]);
        assert_eq!(is(Class::Digit, '\u{ABF0}'), [true; 5]);
        assert_eq!(is(Class::Space, '\u{180E}'), [true; 5]);
        assert_eq!(is(Class::Space, '\u{85}'), [false, false, true, true, true]);
        assert_eq!(
            is(Class::Control, '\u{E000}'),
            [true, true, false, false, false]
        );
        // 8.x tests U+10428 as U+0428, an uppercase letter.
        assert_eq!(
            is(Class::Lower, '\u{10428}'),
            [false, false, false, true, true]
        );
        assert_eq!(is(Class::Graph, '\u{E0100}')[3..], [true, true]);
    }

    #[test]
    fn a_regular_expression_has_its_own_classes() {
        let is = |class, c: char| per_release(|chars| chars.regex_is(class, u32::from(c)));
        assert_eq!(is(Class::Control, '\u{1}'), [false, true, true, true, true]);
        assert_eq!(
            is(Class::Word, '\u{203F}'),
            [false, false, true, true, true]
        );
        assert_eq!(
            is(Class::Print, '\u{200B}'),
            [false, true, true, true, true]
        );
    }

    #[test]
    fn cased_characters_are_those_that_convert() {
        for characters in ALL {
            for (low, high) in [(0, 0x10_FFFF), (0x62, 0x64), (0x1C4, 0x1C4), (0x30, 0x39)] {
                let converts = (low..=high)
                    .filter_map(char::from_u32)
                    .filter(|&c| characters.case_variants(c) != [c; 3]);
                let mut cased: Vec<char> = characters
                    .cased(low, high)
                    .filter(|&c| characters.case_variants(c) != [c; 3])
                    .collect();
                cased.sort_unstable();
                assert!(converts.eq(cased));
            }
        }
    }

    #[test]
    fn case_follows_the_release() {
        let upper = |c| ALL.map(|chars| chars.to_upper(c));
        assert_eq!(upper('\u{1FB3}'), ['\u{1FBC}'; 5]);
        assert_eq!(
            upper('\u{10D0}'),
            ['\u{10D0}', '\u{10D0}', '\u{1C90}', '\u{1C90}', '\u{1C90}']
        );
        assert_eq!(upper('ß'), ['ß', 'ß', 'ß', 'ß', 'ẞ']);
        assert_eq!(
            upper('\u{10428}'),
            [
                '\u{10428}',
                '\u{10428}',
                '\u{10428}',
                '\u{10400}',
                '\u{10400}'
            ]
        );
        for characters in ALL {
            assert_eq!(characters.to_lower('\u{130}'), 'i');
            assert_eq!(characters.to_title('\u{1F3}'), '\u{1F2}');
            assert_eq!(characters.to_title('\u{1F1}'), '\u{1F2}');
            assert_eq!(characters.to_title('\u{10D0}'), '\u{10D0}');
        }
    }
}
