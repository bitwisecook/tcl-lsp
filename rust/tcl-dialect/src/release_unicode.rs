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

//! The character classes and case mappings of each C Tcl release.
//!
//! 8.4 to 8.6 know the Basic Multilingual Plane, each of its own Unicode
//! version; 9.0 and 9.1 know every plane of Unicode 18.

use crate::TclVersion;

include!("generated_release_unicode.rs");

/// A class of `string is` or of a regular expression that Unicode data
/// decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterClass {
    /// A letter or decimal digit.
    Alnum,
    /// A letter.
    Alpha,
    /// A control or format character.
    Control,
    /// A decimal digit.
    Digit,
    /// Anything visible.
    Graph,
    /// A lower case letter.
    Lower,
    /// Anything visible, or a space.
    Print,
    /// Punctuation.
    Punct,
    /// White space.
    Space,
    /// An upper case letter.
    Upper,
    /// A letter, a decimal digit or connector punctuation.
    Word,
}

// The general categories in the order of C's `enum`.
const UPPERCASE: u32 = 1;
const LOWERCASE: u32 = 2;
const DECIMAL_DIGIT: u32 = 9;
const SPACE_SEPARATOR: u32 = 12;
const PARAGRAPH_SEPARATOR: u32 = 14;
const CONTROL: u32 = 15;
const FORMAT: u32 = 16;
const PRIVATE_USE: u32 = 17;
const CONNECTOR: u32 = 19;
const OTHER_PUNCTUATION: u32 = 25;
const OTHER_SYMBOL: u32 = 29;

/// The categories `first..=last` as a mask.
const fn categories(first: u32, last: u32) -> u32 {
    (2 << last) - (1 << first)
}

const ALPHA: u32 = categories(UPPERCASE, 5);
const DIGIT: u32 = 1 << DECIMAL_DIGIT;
const SPACE: u32 = categories(SPACE_SEPARATOR, PARAGRAPH_SEPARATOR);
const WORD: u32 = ALPHA | DIGIT | 1 << CONNECTOR;
const PUNCT: u32 = categories(CONNECTOR, OTHER_PUNCTUATION);
const GRAPH: u32 = categories(UPPERCASE, 11) | categories(CONNECTOR, OTHER_SYMBOL);

impl CharacterClass {
    const fn mask(self, release: TclVersion) -> u32 {
        match self {
            Self::Alnum => ALPHA | DIGIT,
            Self::Alpha => ALPHA,
            Self::Control if release as usize <= TclVersion::V8_5 as usize => {
                categories(CONTROL, PRIVATE_USE)
            }
            Self::Control => categories(CONTROL, FORMAT),
            Self::Digit => DIGIT,
            Self::Graph => GRAPH,
            Self::Lower => 1 << LOWERCASE,
            Self::Print => GRAPH | SPACE,
            Self::Punct => PUNCT,
            Self::Space => SPACE,
            Self::Upper => 1 << UPPERCASE,
            Self::Word => WORD,
        }
    }
}

/// `tclUniData.c`'s record of a character: its category, how its case maps
/// and by how much.
#[derive(Clone, Copy)]
struct Record(i32);

/// The ASCII records, in which every release agrees.
static ASCII: [i32; 128] = {
    let mut records = [0; 128];
    let mut run = 0;
    let mut point = 0;
    while point < records.len() {
        if RUNS[run + 1].0 as usize <= point {
            run += 1;
        }
        records[point] = GROUPS[RUNS[run].1[0] as usize];
        point += 1;
    }
    records
};

impl Record {
    fn of(release: TclVersion, point: u32) -> Self {
        if let Some(record) = usize::try_from(point).ok().and_then(|at| ASCII.get(at)) {
            return Self(*record);
        }
        let column = (release as usize).min(TclVersion::V9_0 as usize);
        let run = RUNS.partition_point(|(start, _)| *start <= point) - 1;
        Self(GROUPS[usize::from(RUNS[run].1[column])])
    }

    const fn category(self) -> u32 {
        (self.0 & 0x1f).cast_unsigned()
    }

    const fn case(self) -> i32 {
        (self.0 & 0xe0) >> 5
    }

    const fn moved(self, point: u32, sign: i32) -> u32 {
        point.wrapping_add_signed(sign * (self.0 >> 8))
    }
}

impl TclVersion {
    /// Whether `string is` puts the character `point` in `class`.
    #[must_use]
    pub fn character_in(self, class: CharacterClass, point: u32) -> bool {
        match point {
            0x09..=0x0d if class == CharacterClass::Space => return true,
            0x85 | 0x200b | 0x2060 | 0xfeff
                if class == CharacterClass::Space && self >= Self::V8_6 =>
            {
                return true;
            }
            0x180e | 0x202f if class == CharacterClass::Space && self >= Self::V8_5 => return true,
            // Tags and variation selectors, past the last page of the tables.
            0xe0001 | 0xe0020..=0xe007f if self >= Self::V9_0 => {
                return class == CharacterClass::Control;
            }
            0xe0100..=0xe01ef if self >= Self::V9_0 => {
                return matches!(class, CharacterClass::Graph | CharacterClass::Print);
            }
            _ => {}
        }
        class.mask(self) >> Record::of(self, point).category() & 1 == 1
    }

    /// Whether a regular expression puts the character `point` in `class`,
    /// `Word` being `\w`. The classes come from tables of their own.
    #[must_use]
    pub fn regex_character_in(self, class: CharacterClass, point: u32) -> bool {
        match class {
            CharacterClass::Control if self == Self::V8_4 && point < 0x20 => false,
            CharacterClass::Space
                if self == Self::V8_5 && matches!(point, 0x200b | 0x2060 | 0xfeff) =>
            {
                true
            }
            CharacterClass::Print => {
                self.character_in(CharacterClass::Graph, point)
                    || (point >= 0x20 && self.regex_character_in(CharacterClass::Space, point))
            }
            CharacterClass::Word if self <= Self::V8_5 && point != u32::from(b'_') => {
                self.character_in(CharacterClass::Alnum, point)
            }
            _ => self.character_in(class, point),
        }
    }

    /// `Tcl_UniCharToUpper`.
    #[must_use]
    pub fn upper_case(self, point: u32) -> u32 {
        // utf8proc, which 9.1 reads case from, gives `ß` its capital.
        if point == 0xdf && self >= Self::V9_1 {
            return 0x1e9e;
        }
        let record = Record::of(self, point);
        if record.case() & 4 != 0 {
            record.moved(point, -1)
        } else {
            point
        }
    }

    /// `Tcl_UniCharToLower`.
    #[must_use]
    pub fn lower_case(self, point: u32) -> u32 {
        let record = Record::of(self, point);
        if record.case() & 2 != 0 && record.case() != 7 {
            record.moved(point, 1)
        } else {
            point
        }
    }

    /// `Tcl_UniCharToTitle`.
    #[must_use]
    pub fn title_case(self, point: u32) -> u32 {
        let record = Record::of(self, point);
        match record.case() {
            7 => point,
            case if case & 5 == 5 => point - 1,
            case if case & 1 != 0 => point + 1,
            4 => record.moved(point, -1),
            _ => point,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CharacterClass as Class, TclVersion as Tcl};

    #[test]
    fn every_release_agrees_on_ascii() {
        for (start, row) in super::RUNS.iter().take_while(|(start, _)| *start < 0x80) {
            assert_eq!([row[0]; 4], *row, "{start:#x}");
        }
        assert!(Tcl::V9_0.character_in(Class::Upper, u32::from(b'Z')));
        assert_eq!(Tcl::V8_4.lower_case(u32::from(b'Z')), u32::from(b'z'));
    }

    #[test]
    fn classes_follow_the_release_that_added_the_character() {
        // U+1C90, a Georgian capital, came with Unicode 11.
        assert!(!Tcl::V8_5.character_in(Class::Upper, 0x1c90));
        assert!(Tcl::V8_6.character_in(Class::Upper, 0x1c90));
        assert!(!Tcl::V8_6.character_in(Class::Alpha, 0x1_0400));
        assert!(Tcl::V9_0.character_in(Class::Alpha, 0x1_0400));
        for release in Tcl::ALL {
            assert!(release.character_in(Class::Digit, 0x0663), "{release:?}");
            assert!(!release.character_in(Class::Alpha, 0x0301), "{release:?}");
            assert!(release.character_in(Class::Space, 0x09), "{release:?}");
        }
    }

    #[test]
    fn regular_expressions_differ_from_string_is_in_a_few_characters() {
        assert!(!Tcl::V8_5.regex_character_in(Class::Word, 0x203f));
        assert!(Tcl::V8_5.character_in(Class::Word, 0x203f));
        assert!(Tcl::V8_6.regex_character_in(Class::Word, 0x203f));
        assert!(!Tcl::V8_4.regex_character_in(Class::Control, 0x1f));
        assert!(Tcl::V9_0.regex_character_in(Class::Print, 0x85));
        assert!(!Tcl::V9_0.character_in(Class::Print, 0x85));
        assert!(!Tcl::V9_0.regex_character_in(Class::Print, 0x0a));
    }

    #[test]
    fn case_maps_one_character_to_one() {
        assert_eq!(Tcl::V9_0.upper_case(0xdf), 0xdf);
        assert_eq!(Tcl::V9_1.upper_case(0xdf), 0x1e9e);
        for release in Tcl::ALL {
            assert_eq!(release.upper_case(0xe9), 0xc9, "{release:?}");
            assert_eq!(release.lower_case(0x130), 0x69, "{release:?}");
            assert_eq!(release.title_case(0x1c4), 0x1c5, "{release:?}");
            assert_eq!(release.title_case(0x1c6), 0x1c5, "{release:?}");
        }
        assert_eq!(Tcl::V9_0.title_case(0x10d0), 0x10d0);
        assert_eq!(Tcl::V9_0.upper_case(0x10d0), 0x1c90);
    }
}
