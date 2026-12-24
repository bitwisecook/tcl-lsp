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
//! The encodings a user may declare for script files (#2129): those every
//! release has and reads ASCII alike in, so a declaration needs no release.

use tcl_dialect::{DeclaredEncoding, TclVersion};
use tcl_platform::SystemEncoding;

use super::table_index::CATALOGUE;
use super::{Encoding, convert_from, convert_to, resolve_encoding};
use crate::channel::EncodingProfile;

/// The release whose tables decode and write a declared file. A character
/// another release's table reads otherwise is not one the encoding
/// [holds](DeclaredEncoding::holds).
const RELEASE: TclVersion = TclVersion::V8_6;

/// The names [`declare`] accepts.
pub fn declarable() -> impl Iterator<Item = &'static str> {
    [
        SystemEncoding::Utf8,
        SystemEncoding::Iso88591,
        SystemEncoding::Ascii,
    ]
    .into_iter()
    .map(SystemEncoding::as_str)
    .chain(CATALOGUE.iter().filter_map(|(name, eras)| {
        eras.iter()
            .all(|table| table.is_some_and(super::table::Table::keeps_ascii))
            .then_some(*name)
    }))
}

/// The declaration of `name` as the encoding script files are read in.
#[must_use]
pub fn declare(name: &str) -> Option<DeclaredEncoding> {
    declarable()
        .find(|known| *known == name)
        .map(|name| DeclaredEncoding::new(name, holds))
}

fn encoding(name: &str) -> Encoding {
    resolve_encoding(RELEASE, name).expect("a declared encoding resolves")
}

/// Whether every release reads and writes `ch` as the same byte of `name`.
fn holds(name: &'static str, ch: char) -> bool {
    match encoding(name) {
        Encoding::System(SystemEncoding::Utf8) => true,
        Encoding::System(SystemEncoding::Iso88591) => u32::from(ch) <= 0xFF,
        Encoding::System(SystemEncoding::Ascii) => ch.is_ascii(),
        Encoding::Table(table) => {
            let byte = table.table().encode(ch.into());
            byte.is_some()
                && CATALOGUE
                    .iter()
                    .filter(|(known, _)| *known == name)
                    .flat_map(|(_, eras)| eras.iter().flatten())
                    .all(|table| {
                        table.encode(ch.into()) == byte
                            && byte.and_then(|byte| table.decode(byte)) == Some(ch.into())
                    })
        }
        _ => false,
    }
}

/// The text of a script file read in `declared`.
#[must_use]
pub fn decode_declared(bytes: &[u8], declared: DeclaredEncoding) -> String {
    convert_from(
        bytes,
        encoding(declared.name()),
        RELEASE,
        EncodingProfile::Tcl8,
    )
    .value
}

/// The bytes of `text` in `declared`, the inverse of [`decode_declared`]: a
/// character that came from a byte the encoding leaves undefined is written
/// as that byte.
///
/// # Errors
/// The first character the encoding cannot write.
pub fn encode_declared(text: &str, declared: DeclaredEncoding) -> Result<Vec<u8>, char> {
    let encoding = encoding(declared.name());
    let strict = |text: &str| convert_to(text, encoding, RELEASE, EncodingProfile::Strict);
    let converted = strict(text);
    if converted.failure.is_none() {
        return Ok(converted.value);
    }
    let mut out = Vec::with_capacity(text.len());
    let mut utf8 = [0; 4];
    for ch in text.chars() {
        let spelling: &str = ch.encode_utf8(&mut utf8);
        let converted = strict(spelling);
        if converted.failure.is_none() {
            out.extend(converted.value);
            continue;
        }
        let byte = u8::try_from(ch).map_err(|_| ch)?;
        if decode_declared(&[byte], declared) != spelling {
            return Err(ch);
        }
        out.push(byte);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_names_an_encoding_every_release_has() {
        let names: Vec<_> = declarable().collect();
        for name in [
            "utf-8",
            "iso8859-1",
            "ascii",
            "cp1252",
            "koi8-r",
            "iso8859-15",
        ] {
            assert!(names.contains(&name), "{name}");
        }
        // Not ASCII, not in 8.4, or not a file's encoding.
        for name in [
            "ebcdic", "symbol", "koi8-ru", "identity", "unicode", "auto", "UTF-8",
        ] {
            assert!(declare(name).is_none(), "{name}");
        }
    }

    #[test]
    fn the_text_of_every_byte_survives_an_encode() {
        let bytes: Vec<u8> = (0..=0xFF).collect();
        for name in declarable().filter(|name| *name != "utf-8") {
            let declared = declare(name).expect(name);
            let text = decode_declared(&bytes, declared);
            let encoded = encode_declared(&text, declared).expect(name);
            assert_eq!(decode_declared(&encoded, declared), text, "{name}");
        }
        // 0xAA is undefined in cp1253.
        let cp1253 = declare("cp1253").expect("cp1253");
        assert_eq!(encode_declared("\u{aa}", cp1253), Ok(vec![0xAA]));
    }

    /// tclsh 8.6.18 reads 0x81 in cp1252 as U+0081; 9.0.5 has no character
    /// for it.
    #[test]
    fn an_encoding_holds_what_every_release_reads_alike() {
        let cp1252 = declare("cp1252").expect("cp1252");
        assert_eq!(decode_declared(b"\x80\x81", cp1252), "\u{20AC}\u{81}");
        assert!(cp1252.holds('\u{20AC}'));
        assert!(!cp1252.holds('\u{81}'));
        assert!(!cp1252.holds('\u{416}'));
        assert_eq!(encode_declared("a\u{416}", cp1252), Err('\u{416}'));
        assert!(declare("utf-8").expect("utf-8").holds('\u{1F600}'));
    }
}
