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

//! The characters a release counts in a string: UTF-16 code units in 8.6,
//! code points from 9.0, and in 8.4 and 8.5 the characters of the Basic
//! Multilingual Plane, any other character being its bytes. Half of a
//! surrogate pair is a character to 8.6 and has no Rust `char`, so the string
//! cores work on these units rather than on host text.

use tcl_dialect::{StringCharacterModel, TclVersion};
use tcl_syntax::native_tcl_utf::{NativeTclUtf, joined_pair};
use tcl_syntax::value::{ValueError, ValueOps};

use super::caseless;

/// A release that counts characters as `ops` does.
pub(crate) fn release<O: ValueOps>(ops: &O) -> TclVersion {
    match ops.string_character_model() {
        Some(StringCharacterModel::BmpCharsElseUtf8Bytes) => TclVersion::V8_4,
        Some(StringCharacterModel::Utf16CodeUnits) => TclVersion::V8_6,
        _ => TclVersion::V9_0,
    }
}

/// The release whose Unicode tables classify and case characters.
pub(crate) fn unicode_release<O: ValueOps>(ops: &O) -> TclVersion {
    ops.unicode_release().unwrap_or_else(|| release(ops))
}

/// The units of `bytes`, a string in Tcl's internal form.
pub(crate) fn decode(bytes: &[u8], release: TclVersion) -> Vec<u32> {
    if bytes.is_ascii() {
        return bytes.iter().copied().map(u32::from).collect();
    }
    NativeTclUtf::for_version(release).decode_units(bytes)
}

/// The units of `value`, read as C's `Tcl_GetUnicodeFromObj` reads them: 8.x
/// makes the value a string, so a number is one no longer.
pub(crate) fn characters<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    release: TclVersion,
) -> Result<Vec<u32>, ValueError> {
    if release < TclVersion::V9_0 {
        ops.native_char_len(value)?;
    }
    Ok(decode(&ops.native_string_bytes(value)?, release))
}

/// The string `units` spell. A surrogate pair is the one character it
/// encodes, so that a string taken apart and rejoined keeps its spelling.
pub(crate) fn encode(units: &[u32], release: TclVersion) -> Vec<u8> {
    NativeTclUtf::for_version(release)
        .encode_string(units)
        .expect("a unit is within the release's range")
}

/// `bytes` as host text, each half of a surrogate pair being U+FFFD.
#[must_use]
pub fn lossy_text(bytes: &[u8], release: TclVersion) -> String {
    join_pairs(&decode(bytes, release), release)
        .map(|point| char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// The value `units` spell: text where they are, else the string's bytes.
pub(crate) fn value<O: ValueOps>(ops: &mut O, units: &[u32], release: TclVersion) -> O::Value {
    let mut bytes = encode(units, release);
    // Jim keeps U+0000 as a zero byte, which C Tcl writes as two bytes.
    if units.contains(&0) && ops.string_character_model() == Some(StringCharacterModel::Jim084Utf8)
    {
        bytes = units
            .split(|&unit| unit == 0)
            .map(|part| encode(part, release))
            .collect::<Vec<_>>()
            .join(&0);
    }
    match String::from_utf8(bytes) {
        Ok(text) => ops.new_text(text),
        Err(error) => {
            let value = ops.new_bytes(error.as_bytes());
            // A constant folder has no spelling for half of a surrogate pair
            // and notes the refusal; a runtime keeps the value.
            let _ = ops.try_as_str(&value);
            value
        }
    }
}

/// `units` with each surrogate pair as its code point, under the one release
/// whose units come in pairs.
pub(crate) fn join_pairs(units: &[u32], release: TclVersion) -> impl Iterator<Item = u32> + '_ {
    let pairs = release == TclVersion::V8_6;
    let mut at = 0;
    std::iter::from_fn(move || {
        let unit = *units.get(at)?;
        at += 1;
        if pairs
            && let Some(&low) = units.get(at)
            && let Some(character) = joined_pair(unit, low)
        {
            at += 1;
            return Some(u32::from(character));
        }
        Some(unit)
    })
}

/// `units` with each mapped by itself, `mapping` taking a unit's index. Half
/// of a surrogate pair has no case, and 8.6 maps none of the characters its
/// pairs encode.
pub(super) fn map_units(units: &[u32], mapping: impl Fn(usize, char) -> char) -> Vec<u32> {
    units
        .iter()
        .enumerate()
        .map(|(at, &unit)| char::from_u32(unit).map_or(unit, |c| u32::from(mapping(at, c))))
        .collect()
}

/// `units` in lower case, as `Tcl_UniCharToLower` maps each.
pub(super) fn lower(units: &[u32], release: TclVersion) -> Vec<u32> {
    map_units(units, |_, c| caseless(c, release))
}

/// The units in reverse order. `Tcl_StringReverse` puts the halves of each
/// surrogate pair back in order.
pub(super) fn reversed(units: &[u32], release: TclVersion) -> Vec<u32> {
    let mut reversed: Vec<u32> = units.iter().rev().copied().collect();
    if release == TclVersion::V8_6 {
        let mut at = 0;
        while at + 1 < reversed.len() {
            if joined_pair(reversed[at + 1], reversed[at]).is_some() {
                reversed.swap(at, at + 1);
                at += 1;
            }
            at += 1;
        }
    }
    reversed
}

#[cfg(test)]
mod tests {
    use super::{decode, encode, lower, reversed};
    use tcl_dialect::TclVersion;

    #[test]
    fn a_surrogate_pair_is_two_units_only_to_8_6() {
        let text = "a\u{1f600}b";
        let units = decode(text.as_bytes(), TclVersion::V8_6);
        assert_eq!(units, [0x61, 0xd83d, 0xde00, 0x62]);
        assert_eq!(encode(&units, TclVersion::V8_6), text.as_bytes());
        assert_eq!(encode(&units[1..2], TclVersion::V8_6), [0xed, 0xa0, 0xbd]);
        assert_eq!(
            decode(text.as_bytes(), TclVersion::V9_0),
            [0x61, 0x1_f600, 0x62]
        );
        assert_eq!(decode(text.as_bytes(), TclVersion::V8_4).len(), 6);
    }

    #[test]
    fn a_surrogate_pair_reverses_whole_and_keeps_its_case() {
        let units = decode("A\u{10400}b".as_bytes(), TclVersion::V8_6);
        assert_eq!(
            encode(&lower(&units, TclVersion::V8_6), TclVersion::V8_6),
            "a\u{10400}b".as_bytes()
        );
        assert_eq!(
            encode(&reversed(&units, TclVersion::V8_6), TclVersion::V8_6),
            "b\u{10400}A".as_bytes()
        );
        let units = decode("A\u{10400}b".as_bytes(), TclVersion::V9_0);
        assert_eq!(
            encode(&lower(&units, TclVersion::V9_0), TclVersion::V9_0),
            "a\u{10428}b".as_bytes()
        );
    }
}
