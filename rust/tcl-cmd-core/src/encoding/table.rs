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

//! C Tcl's single-byte encodings: the `S` tables of `library/encoding`, as each
//! release ships them (`vendor/tcl_encoding`), read the way `LoadTableEncoding`
//! reads them.

use tcl_dialect::TclVersion;

use super::table_index::CATALOGUE;

/// One single-byte table: each byte's character (0 where the byte has none),
/// the byte an unrepresentable character becomes, and whether it is a symbol
/// font encoding, which also writes each Latin-1 character it defines as that
/// character's own byte.
#[derive(Debug, PartialEq, Eq)]
pub struct Table {
    to_unicode: [u16; 256],
    fallback: u8,
    symbol: bool,
}

const fn hex(digit: u8) -> u16 {
    match digit {
        b'0'..=b'9' => (digit - b'0') as u16,
        b'A'..=b'F' => (digit - b'A' + 10) as u16,
        b'a'..=b'f' => (digit - b'a' + 10) as u16,
        _ => panic!("an encoding table entry is hex"),
    }
}

const fn hex4(bytes: &[u8], at: usize) -> u16 {
    (hex(bytes[at]) << 12)
        | (hex(bytes[at + 1]) << 8)
        | (hex(bytes[at + 2]) << 4)
        | hex(bytes[at + 3])
}

const fn next_line(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && bytes[at] != b'\n' {
        at += 1;
    }
    at + 1
}

impl Table {
    /// Parse a single-byte `.enc` file: leading `#` comments, `S`, the
    /// `fallback symbol pages` header, then page `00` as 16 rows of 16 entries.
    pub(super) const fn parse(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut at = 0;
        while bytes[at] == b'#' {
            at = next_line(bytes, at);
        }
        assert!(bytes[at] == b'S', "a single-byte table");
        at = next_line(bytes, at);
        let fallback = hex4(bytes, at).to_le_bytes();
        assert!(fallback[1] == 0, "a single-byte fallback");
        assert!(bytes[at + 4] == b' ' && bytes[at + 6] == b' ' && bytes[at + 7] == b'1');
        let symbol = bytes[at + 5] == b'1';
        at = next_line(bytes, at);
        assert!(bytes[at] == b'0' && bytes[at + 1] == b'0', "page 00");
        at = next_line(bytes, at);
        let mut to_unicode = [0; 256];
        let mut row = 0;
        while row < 16 {
            let mut column = 0;
            while column < 16 {
                to_unicode[row * 16 + column] = hex4(bytes, at + column * 4);
                column += 1;
            }
            at = next_line(bytes, at);
            row += 1;
        }
        Self {
            to_unicode,
            fallback: fallback[0],
            symbol,
        }
    }

    /// The character `byte` reads as, or `None` where the table has none.
    #[must_use]
    pub fn decode(&self, byte: u8) -> Option<u32> {
        let ch = self.to_unicode[usize::from(byte)];
        (ch != 0 || byte == 0).then_some(u32::from(ch))
    }

    /// The byte `point` writes as, or `None` where the table has none. C
    /// inverts the table in byte order, so the last byte reading as `point`
    /// wins; a symbol table first keeps each Latin-1 character it defines.
    #[must_use]
    pub fn encode(&self, point: u32) -> Option<u8> {
        if point == 0 {
            return Some(0);
        }
        if self.symbol
            && let Ok(byte) = u8::try_from(point)
            && self.to_unicode[usize::from(byte)] != 0
        {
            return Some(byte);
        }
        let unit = u16::try_from(point).ok()?;
        let at = self.to_unicode.iter().rposition(|&ch| ch == unit)?;
        u8::try_from(at).ok()
    }

    /// The byte an unrepresentable character becomes outside `strict`.
    #[must_use]
    pub const fn fallback(&self) -> u8 {
        self.fallback
    }

    /// The byte this table reads as U+001A, Tcl's text-mode EOF character.
    /// It is `0x1a` in every table but `ebcdic`, which reads `0x1a` as U+009C.
    #[must_use]
    pub fn eof_byte(&self) -> Option<u8> {
        self.to_unicode
            .iter()
            .position(|&ch| ch == 0x1a)
            .and_then(|byte| u8::try_from(byte).ok())
    }

    /// Whether every ASCII byte reads as itself, so ASCII text needs no
    /// conversion.
    #[must_use]
    pub fn keeps_ascii(&self) -> bool {
        self.to_unicode[..0x80]
            .iter()
            .enumerate()
            .all(|(byte, &ch)| usize::from(ch) == byte)
    }
}

/// A single-byte encoding as one release ships it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableEncoding {
    name: &'static str,
    table: &'static Table,
}

pub(super) const fn era(version: TclVersion) -> usize {
    match version {
        TclVersion::V8_4 | TclVersion::V8_5 => 0,
        TclVersion::V8_6 => 1,
        TclVersion::V9_0 | TclVersion::V9_1 => 2,
    }
}

impl TableEncoding {
    /// The table `name` names in `version`'s catalogue.
    #[must_use]
    pub fn lookup(version: TclVersion, name: &str) -> Option<Self> {
        Self::in_era(era(version), name)
    }

    pub(super) fn in_era(era: usize, name: &str) -> Option<Self> {
        let (name, eras) = CATALOGUE.iter().find(|(known, _)| *known == name)?;
        Some(Self {
            name,
            table: eras[era]?,
        })
    }

    /// The names `version` ships, in catalogue order.
    pub fn names(version: TclVersion) -> impl Iterator<Item = &'static str> {
        CATALOGUE
            .iter()
            .filter(move |(_, eras)| eras[era(version)].is_some())
            .map(|(name, _)| *name)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    #[must_use]
    pub const fn table(self) -> &'static Table {
        self.table
    }
}

#[cfg(test)]
mod tests {
    use super::super::table_index::{ESCAPES, MULTI_BYTE};
    use super::*;

    fn table(version: TclVersion, name: &str) -> &'static Table {
        TableEncoding::lookup(version, name).expect(name).table()
    }

    #[test]
    fn the_catalogue_names_each_vendored_table_once() {
        let vendor = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/tcl_encoding");
        let mut on_disk: Vec<String> = std::fs::read_dir(&vendor)
            .expect("vendored tables")
            .flat_map(|release| {
                std::fs::read_dir(release.expect("entry").path())
                    .into_iter()
                    .flatten()
            })
            .map(|file| file.expect("entry").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "enc"))
            .map(|path| {
                path.file_stem()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        on_disk.sort_unstable();
        on_disk.dedup();
        let mut named: Vec<String> = CATALOGUE
            .iter()
            .map(|(name, _)| *name)
            .chain(MULTI_BYTE.iter().map(|(name, _)| *name))
            .chain(ESCAPES.iter().map(|(name, _)| *name))
            .map(str::to_owned)
            .collect();
        named.sort_unstable();
        assert_eq!(named, on_disk);
    }

    #[test]
    fn each_era_reads_its_own_release_table() {
        // cp1252 leaves 0x81 undefined from 9.0; 8.x reads it as U+0081.
        assert_eq!(table(TclVersion::V8_6, "cp1252").decode(0x81), Some(0x81));
        assert_eq!(table(TclVersion::V9_0, "cp1252").decode(0x81), None);
        assert_eq!(table(TclVersion::V9_1, "cp1252").decode(0x80), Some(0x20AC));
        assert!(TableEncoding::lookup(TclVersion::V8_5, "koi8-ru").is_none());
        assert!(TableEncoding::lookup(TclVersion::V8_6, "koi8-ru").is_some());
        assert!(TableEncoding::names(TclVersion::V8_4).all(|name| name != "cp165"));
        assert!(TableEncoding::lookup(TclVersion::V9_0, "CP1252").is_none());
    }

    #[test]
    fn encoding_inverts_the_table_as_c_does() {
        let cp1252 = table(TclVersion::V9_0, "cp1252");
        assert_eq!(cp1252.encode(0x20AC), Some(0x80));
        assert_eq!(cp1252.encode(0x81), None);
        assert_eq!(cp1252.encode(0), Some(0));
        assert_eq!(cp1252.encode(0x1_F600), None);
        assert_eq!(cp1252.fallback(), b'?');
        assert!(cp1252.keeps_ascii());

        let ebcdic = table(TclVersion::V9_0, "ebcdic");
        assert_eq!(ebcdic.decode(0xC1), Some(u32::from('A')));
        assert_eq!(ebcdic.fallback(), 0x6F);
        assert!(!ebcdic.keeps_ascii());

        // Symbol fonts write `a` as byte 0x61 even though it reads as alpha.
        let symbol = table(TclVersion::V9_0, "symbol");
        assert_eq!(symbol.decode(0x61), Some(0x03B1));
        assert_eq!(symbol.encode(u32::from('a')), Some(0x61));
        assert_eq!(symbol.encode(0x03B1), Some(0x61));
    }
}
