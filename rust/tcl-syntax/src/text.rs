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

//! Lossless Tcl value text. Ordinary strings retain their shared UTF-8
//! allocation. Isolated surrogates use their three-byte Tcl UTF encoding.

use std::rc::Rc;

use tcl_dialect::StringCharacterModel;

/// Read the character units addressed or classified by a Tcl release.
#[derive(Clone, Copy, Debug)]
pub struct UnitReader {
    model: StringCharacterModel,
}

impl UnitReader {
    /// Select the release's character model.
    #[must_use]
    pub const fn new(model: StringCharacterModel) -> Self {
        Self { model }
    }

    /// Units that string indexing, compiled character tests and object glob
    /// matching address in a scalar string.
    pub fn indexed_str(self, text: &str) -> impl Iterator<Item = u32> + '_ {
        self.indexed_points(text.chars().map(u32::from))
    }

    /// Characters classified by the command form of `string is`. Tcl 8.6
    /// classifies a supplementary character by its low sixteen bits. A
    /// resulting isolated surrogate is outside every character class.
    pub fn class_chars(self, text: &str) -> impl Iterator<Item = Option<char>> + '_ {
        let points = text.chars().map(move |character| {
            let point = u32::from(character);
            if self.model == StringCharacterModel::Utf16CodeUnits {
                point & 0xffff
            } else {
                point
            }
        });
        self.indexed_points(points).map(char::from_u32)
    }

    fn indexed_points(self, points: impl Iterator<Item = u32>) -> impl Iterator<Item = u32> {
        points.flat_map(move |point| {
            let mut units = [0; 4];
            let len = self.model.address_codepoint(point, &mut units);
            units.into_iter().take(len)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TclText(Text);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Text {
    Utf8(Rc<str>),
    Extended(Rc<[u8]>),
}

impl TclText {
    #[must_use]
    pub fn utf8(text: impl Into<Rc<str>>) -> Self {
        Self(Text::Utf8(text.into()))
    }

    /// Decode Tcl UTF bytes. Where the runtime's release joins them
    /// ([`joins_surrogates`]), a high surrogate immediately followed by a low
    /// one is stored as a single supplementary code point.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        match String::from_utf8(bytes) {
            Ok(text) => Self::utf8(text),
            Err(error) => {
                let bytes = error.into_bytes();
                Self::from_codepoints(codepoints(&bytes))
            }
        }
    }

    /// Validate the internal byte form, which admits UTF-8 and surrogate
    /// encodings. Arbitrary bytes supplied by an embedder remain a separate
    /// value path.
    #[must_use]
    pub fn is_text(bytes: &[u8]) -> bool {
        let mut rest = bytes;
        while let Err(error) = std::str::from_utf8(rest) {
            rest = &rest[error.valid_up_to()..];
            if !starts_with_surrogate(rest) {
                return false;
            }
            rest = &rest[3..];
        }
        true
    }

    /// Copy Tcl text into a scalar string while keeping original byte offsets.
    /// A three-byte replacement occupies each isolated surrogate's byte range.
    /// Returns `None` for a byte sequence outside the Tcl text representation.
    #[must_use]
    pub fn scalar_projection_preserving_offsets(mut bytes: &[u8]) -> Option<String> {
        let mut projected = Vec::with_capacity(bytes.len());
        loop {
            match std::str::from_utf8(bytes) {
                Ok(tail) => {
                    projected.extend_from_slice(tail.as_bytes());
                    return String::from_utf8(projected).ok();
                }
                Err(error) => {
                    let (valid, rest) = bytes.split_at(error.valid_up_to());
                    if !starts_with_surrogate(rest) {
                        return None;
                    }
                    projected.extend_from_slice(valid);
                    projected.extend_from_slice("\u{fffd}".as_bytes());
                    bytes = &rest[3..];
                }
            }
        }
    }

    #[must_use]
    pub fn from_codepoints(points: impl IntoIterator<Item = u32>) -> Self {
        let mut out = Vec::new();
        let joins = joins_surrogates();
        for point in points {
            push_joining(&mut out, point, joins);
        }
        match String::from_utf8(out) {
            Ok(text) => Self::utf8(text),
            Err(error) => Self(Text::Extended(Rc::from(error.into_bytes()))),
        }
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match &self.0 {
            Text::Utf8(text) => text.as_bytes(),
            Text::Extended(bytes) => bytes,
        }
    }

    #[must_use]
    pub fn as_utf8(&self) -> Option<&str> {
        match &self.0 {
            Text::Utf8(text) => Some(text),
            Text::Extended(_) => None,
        }
    }

    /// Project onto a Rust string at an API that requires Unicode scalars.
    /// Replace each isolated surrogate with one replacement character.
    #[must_use]
    pub fn to_unicode(&self) -> Rc<str> {
        match &self.0 {
            Text::Utf8(text) => Rc::clone(text),
            Text::Extended(_) => Rc::from(
                self.codepoints()
                    .map(|point| char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect::<String>(),
            ),
        }
    }

    pub fn codepoints(&self) -> impl Iterator<Item = u32> + '_ {
        codepoints(self.as_bytes())
    }

    /// Indexable units. Tcl 8.6 indexes the two halves of a supplementary
    /// character separately. Operations such as split use code points instead.
    pub fn indexed_units(&self, model: StringCharacterModel) -> impl Iterator<Item = u32> + '_ {
        UnitReader::new(model).indexed_points(self.codepoints())
    }

    /// Collect the indexable units for a caller that needs random access.
    #[must_use]
    pub fn index_units(&self, model: StringCharacterModel) -> Vec<u32> {
        self.indexed_units(model).collect()
    }

    /// Tcl's internal byte width of a code point. NUL uses the modified
    /// UTF encoding, and Tcl 8.6 stores supplementary characters in CESU-8.
    #[must_use]
    pub fn tcl_byte_width(point: u32, model: StringCharacterModel) -> usize {
        match point {
            1..=0x7f => 1,
            0 | 0x80..=0x7ff => 2,
            0x800..=0xffff => 3,
            _ if model == StringCharacterModel::Utf16CodeUnits => 6,
            _ if model == StringCharacterModel::BmpCharsElseUtf8Bytes => 8,
            _ => 4,
        }
    }

    #[must_use]
    pub fn char_len(&self, model: StringCharacterModel) -> usize {
        self.as_utf8().map_or_else(
            || self.indexed_units(model).count(),
            |text| {
                if text.is_ascii() {
                    text.len()
                } else if chars_are_units(text, model) {
                    text.chars().count()
                } else {
                    model.count(text)
                }
            },
        )
    }

    /// The indexable unit at `index`, read without collecting the rest.
    #[must_use]
    pub fn unit_at(&self, model: StringCharacterModel, index: usize) -> Option<u32> {
        let head = self.as_bytes().get(..=index)?;
        if head.is_ascii() {
            return Some(u32::from(head[index]));
        }
        match self.as_utf8() {
            Some(text) if chars_are_units(text, model) => text.chars().nth(index).map(u32::from),
            _ => self.indexed_units(model).nth(index),
        }
    }

    /// The indexable units from `from` up to `to`, clamped to the text.
    #[must_use]
    pub fn unit_range(&self, model: StringCharacterModel, from: usize, to: usize) -> Self {
        if from >= to {
            return Self::from("");
        }
        if let Some(text) = self.as_utf8() {
            let end = to.min(text.len());
            if text.as_bytes()[..end].is_ascii() {
                return Self::from(text.get(from..end).unwrap_or_default());
            }
            if chars_are_units(text, model) {
                let tail = skip_chars(text, from);
                let rest = skip_chars(tail, to - from);
                return Self::from(&tail[..tail.len() - rest.len()]);
            }
        }
        Self::from_codepoints(self.indexed_units(model).skip(from).take(to - from))
    }
}

/// Whether each character of `text` is one of `model`'s units: all but the
/// supplementary ones are, whose UTF-8 starts with a byte from `0xf0`.
fn chars_are_units(text: &str, model: StringCharacterModel) -> bool {
    model == StringCharacterModel::UnicodeScalars || text.bytes().fold(0, u8::max) < 0xf0
}

/// `text` after its first `count` characters.
fn skip_chars(text: &str, count: usize) -> &str {
    let mut chars = text.chars();
    if let Some(last) = count.checked_sub(1) {
        chars.nth(last);
    }
    chars.as_str()
}

impl From<&str> for TclText {
    fn from(text: &str) -> Self {
        Self::utf8(text)
    }
}

fn starts_with_surrogate(bytes: &[u8]) -> bool {
    matches!(bytes, [0xed, 0xa0..=0xbf, 0x80..=0xbf, ..])
}

fn codepoints(mut bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    std::iter::from_fn(move || {
        let (point, width) = crate::utf::decode(bytes)?;
        bytes = &bytes[width..];
        u32::try_from(point).ok()
    })
}

/// Whether two adjacent surrogate halves are one character. Only 8.6 stores a
/// supplementary character as its halves; every other release keeps them apart.
/// Without a runtime they are joined, as text outside Tcl reads them.
fn joins_surrogates() -> bool {
    crate::number::runtime_release().is_none_or(|release| {
        release.string_character_model() == StringCharacterModel::Utf16CodeUnits
    })
}

/// Append one code point as [`push_codepoint`] does, completing the high
/// surrogate `out` ends in if the release `joins` the two.
fn push_joining(out: &mut Vec<u8>, point: u32, joins: bool) {
    if joins
        && (0xdc00..=0xdfff).contains(&point)
        && let [.., 0xed, second @ 0xa0..=0xaf, third] = out[..]
    {
        out.truncate(out.len() - 3);
        let high = (u32::from(second & 0x0f) << 6) | u32::from(third & 0x3f);
        push_codepoint(out, 0x10000 + (high << 10) + (point - 0xdc00));
    } else {
        push_codepoint(out, point);
    }
}

/// Append one code point in Tcl UTF, preserving an isolated surrogate.
pub fn push_codepoint(out: &mut Vec<u8>, point: u32) {
    if (0xd800..=0xdfff).contains(&point) {
        out.extend([
            0xe0 | (point >> 12).to_le_bytes()[0],
            0x80 | ((point >> 6) & 0x3f).to_le_bytes()[0],
            0x80 | (point & 0x3f).to_le_bytes()[0],
        ]);
    } else {
        let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
        out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::TclText;
    use tcl_dialect::StringCharacterModel;

    #[test]
    fn isolated_surrogates_are_distinct_from_unicode_scalars() {
        let high = TclText::from_codepoints([0xd83d]);
        let low = TclText::from_codepoints([0xde00]);
        assert_ne!(high, low);
        assert_ne!(high, TclText::from("�"));
        assert_ne!(high, TclText::from("\u{e000}"));
        assert!(TclText::is_text(high.as_bytes()));
        assert!(!TclText::is_text(b"\xed\xa0"));
        assert_eq!(high.codepoints().collect::<Vec<_>>(), [0xd83d]);
        assert_eq!(low.as_bytes(), b"\xed\xb8\x80");
        assert_eq!(
            TclText::from_bytes([high.as_bytes(), low.as_bytes()].concat()),
            TclText::from("😀")
        );
    }

    #[test]
    fn character_position_check_agrees_with_the_release_model() {
        let text = TclText::from("é😀Z");
        for &model in StringCharacterModel::ALL {
            assert_eq!(text.index_units(model).len(), text.char_len(model));
        }
        assert_eq!(
            text.index_units(StringCharacterModel::Utf16CodeUnits),
            [0xe9, 0xd83d, 0xde00, 0x5a]
        );
    }

    #[test]
    fn compiled_and_command_character_reads_agree_with_their_own_units() {
        let text = "a\u{1d11e}\u{1d800}";
        let utf16 = super::UnitReader::new(StringCharacterModel::Utf16CodeUnits);
        assert_eq!(
            utf16.indexed_str(text).collect::<Vec<_>>(),
            [0x61, 0xd834, 0xdd1e, 0xd836, 0xdc00]
        );
        assert_eq!(
            utf16.class_chars(text).collect::<Vec<_>>(),
            [Some('a'), char::from_u32(0xd11e), None]
        );
        let legacy = super::UnitReader::new(StringCharacterModel::BmpCharsElseUtf8Bytes);
        assert_eq!(
            legacy.indexed_str(text).collect::<Vec<_>>(),
            [0x61, 0xf0, 0x9d, 0x84, 0x9e, 0xf0, 0x9d, 0xa0, 0x80]
        );
        assert_eq!(
            legacy.class_chars(text).collect::<Vec<_>>(),
            text.bytes()
                .map(|byte| Some(char::from(byte)))
                .collect::<Vec<_>>()
        );
        let scalar = super::UnitReader::new(StringCharacterModel::UnicodeScalars);
        assert_eq!(
            scalar.class_chars(text).collect::<Vec<_>>(),
            text.chars().map(Some).collect::<Vec<_>>()
        );
    }

    /// Every read of a unit or a span agrees with the collected units.
    #[test]
    fn direct_unit_reads_agree_with_the_collected_units() {
        let texts = [
            TclText::from(""),
            TclText::from("plain ascii"),
            TclText::from("ab\u{e9}cd\u{20ac}ef"),
            TclText::from("a\u{1d11e}b\u{e9}\u{1f600}"),
            TclText::from_codepoints([0x61, 0xd800, 0x62, 0xe9]),
        ];
        for text in &texts {
            for &model in StringCharacterModel::ALL {
                let units = text.index_units(model);
                assert_eq!(text.char_len(model), units.len(), "{text:?} {model:?}");
                for from in 0..units.len() + 2 {
                    assert_eq!(text.unit_at(model, from), units.get(from).copied());
                    for to in (0..units.len() + 2).chain([usize::MAX]) {
                        let end = to.min(units.len());
                        let expected = units.get(from..end).unwrap_or_default().iter().copied();
                        assert_eq!(
                            text.unit_range(model, from, to),
                            TclText::from_codepoints(expected),
                            "{text:?} {model:?} {from}..{to}"
                        );
                    }
                }
            }
        }
    }
}
