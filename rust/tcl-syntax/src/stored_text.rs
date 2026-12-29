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

//! Characters of a string where it is stored, without copying or decoding it.

use tcl_dialect::StringCharacterModel;

use crate::text::TclText;
use crate::utf::restore_nuls;

/// The stored form of a value read by character.
#[derive(Clone, Copy, Debug)]
pub enum StoredText<'a> {
    /// A byte array: each byte is a character.
    Bytes(&'a [u8]),
    /// Tcl's UTF-8, in which a NUL may be `C0 80`.
    Utf8(&'a [u8]),
}

impl<'a> StoredText<'a> {
    /// The number of characters, or `None` for text that must be decoded to be
    /// counted: malformed, with surrogates, or with a character that is more
    /// than one unit of `model`.
    #[must_use]
    pub fn char_len(self, model: StringCharacterModel) -> Option<usize> {
        match self {
            Self::Bytes(bytes) => Some(bytes.len()),
            Self::Utf8(bytes) => utf8_char_len(bytes, model),
        }
    }

    /// The characters from `from` up to `to` of a text that [`Self::char_len`]
    /// has counted.
    #[must_use]
    pub fn slice(self, from: usize, to: usize) -> TclText {
        let count = to.saturating_sub(from);
        match self {
            Self::Bytes(bytes) => {
                let tail = bytes.get(from..).unwrap_or_default();
                TclText::from_codepoints(tail.iter().take(count).copied().map(u32::from))
            }
            Self::Utf8(bytes) => {
                let tail = &bytes[char_offset(bytes, from)..];
                let mut slice = tail[..char_offset(tail, count)].to_vec();
                restore_nuls(&mut slice);
                TclText::from_bytes(slice)
            }
        }
    }
}

/// Bytes counted together: a count fits in a byte, so the compiler can use
/// vector instructions.
const COUNTED: usize = 255;

const fn starts_char(byte: u8) -> bool {
    byte & 0xc0 != 0x80
}

fn count(chunk: &[u8], counted: impl Fn(u8) -> bool) -> usize {
    usize::from(
        chunk
            .iter()
            .map(|&byte| u8::from(counted(byte)))
            .sum::<u8>(),
    )
}

fn utf8_char_len(bytes: &[u8], model: StringCharacterModel) -> Option<usize> {
    if bytes.is_ascii() {
        return Some(bytes.len());
    }
    let (mut starts, mut following, mut supplementary, mut undecided) = (0, 0, 0, 0);
    for chunk in bytes.chunks(COUNTED) {
        let four = count(chunk, |byte| byte >= 0xf0);
        starts += count(chunk, starts_char);
        following += count(chunk, |byte| byte >= 0xc0) + count(chunk, |byte| byte >= 0xe0) + four;
        supplementary += four;
        // The lead byte of a surrogate, or of no character.
        undecided += count(chunk, |byte| byte == 0xed || byte >= 0xf5);
    }
    let one_unit_each = supplementary == 0 || model == StringCharacterModel::UnicodeScalars;
    (undecided == 0 && one_unit_each && starts + following == bytes.len()).then_some(starts)
}

/// The offset of character `index` in well-formed UTF-8, or the length of
/// `bytes` past the last one.
pub(crate) fn char_offset(bytes: &[u8], index: usize) -> usize {
    if bytes.get(..index).is_some_and(<[u8]>::is_ascii) {
        return index;
    }
    let mut left = index;
    for (n, chunk) in bytes.chunks(COUNTED).enumerate() {
        let starts = count(chunk, starts_char);
        if left < starts {
            let mut offsets = (0..chunk.len()).filter(|&at| starts_char(chunk[at]));
            return n * COUNTED + offsets.nth(left).unwrap_or(chunk.len());
        }
        left -= starts;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use tcl_dialect::StringCharacterModel;

    use super::StoredText;
    use crate::text::TclText;

    #[test]
    fn a_stored_text_has_the_characters_of_its_decoded_form() {
        let long = "a\u{e9}\u{4e2d}\u{1f600}\0".repeat(130);
        for text in ["", "abc", "\u{e9}", "\u{4e2d}b\0", long.as_str()] {
            let stored = text.replace('\0', "\u{1}").into_bytes();
            let stored: Vec<u8> = stored
                .into_iter()
                .flat_map(|byte| {
                    if byte == 1 {
                        vec![0xc0, 0x80]
                    } else {
                        vec![byte]
                    }
                })
                .collect();
            let stored = StoredText::Utf8(&stored);
            let decoded = TclText::from(text);
            for &model in StringCharacterModel::ALL {
                let Some(length) = stored.char_len(model) else {
                    assert!(
                        text.contains('\u{1f600}') && model != StringCharacterModel::UnicodeScalars
                    );
                    continue;
                };
                assert_eq!(length, decoded.char_len(model));
                for from in [0, 1, 2, 254, 255, 256, 300, length] {
                    for to in [0, from + 1, from + 280, length] {
                        assert_eq!(
                            stored.slice(from, to).as_bytes(),
                            decoded.unit_range(model, from, to).as_bytes(),
                            "{from}..{to}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_text_that_needs_decoding_is_not_counted() {
        let surrogate: &[u8] = b"a\xed\xa0\xbd";
        for bytes in [surrogate, b"\x80", b"a\xe4\xb8", b"\xff\x80\x80\x80"] {
            let stored = StoredText::Utf8(bytes);
            assert_eq!(stored.char_len(StringCharacterModel::UnicodeScalars), None);
        }
    }

    #[test]
    fn a_byte_array_has_a_character_a_byte() {
        let stored = StoredText::Bytes(b"a\xff\x80");
        assert_eq!(
            stored.char_len(StringCharacterModel::Utf16CodeUnits),
            Some(3)
        );
        assert_eq!(stored.slice(1, 9).as_bytes(), "\u{ff}\u{80}".as_bytes());
    }
}
