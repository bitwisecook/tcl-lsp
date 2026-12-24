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
//! C Tcl's two-byte encodings: the `M` and `D` tables of `library/encoding`,
//! read the way `LoadTableEncoding` reads them when the encoding is first used.

use std::sync::LazyLock;

use tcl_dialect::TclVersion;

use super::table::era;
use super::table_index::MULTI_BYTE;

type Page = Option<Box<[u16; 256]>>;

/// One two-byte table: the characters of each lead byte, the codes of each
/// character, and the bytes that lead a pair.
#[derive(Debug)]
pub struct MultiByteTable {
    to_unicode: Vec<Page>,
    from_unicode: Vec<Page>,
    leads: [bool; 256],
    fallback: u16,
}

fn hex(digits: &str) -> u16 {
    u16::from_str_radix(digits, 16).expect("an encoding table entry is hex")
}

fn entry(pages: &[Page], at: u16) -> u16 {
    let [low, high] = at.to_le_bytes();
    pages[usize::from(high)]
        .as_ref()
        .map_or(0, |page| page[usize::from(low)])
}

fn set_entry(pages: &mut [Page], at: u16, value: u16) {
    let [low, high] = at.to_le_bytes();
    pages[usize::from(high)].get_or_insert_with(|| Box::new([0; 256]))[usize::from(low)] = value;
}

impl MultiByteTable {
    /// Parse an `M` or `D` `.enc` file: leading `#` comments, the type letter,
    /// the `fallback symbol pages` header, each page's number and 16 rows of 16
    /// entries, then the `R` lines that add codes for further characters.
    pub(super) fn parse(text: &str) -> Self {
        let mut lines = text.lines().skip_while(|line| line.starts_with('#'));
        let double_byte = lines.next() == Some("D");
        let mut header = lines.next().expect("a header").split(' ');
        let fallback = hex(header.next().expect("a fallback"));
        let pages: usize = header
            .nth(1)
            .and_then(|count| count.trim_end().parse().ok())
            .expect("a page count");
        let mut to_unicode: Vec<Page> = vec![None; 256];
        for _ in 0..pages {
            let lead = usize::from(hex(lines.next().expect("a page number").trim_end()));
            let mut page = Box::new([0; 256]);
            for row in page.as_chunks_mut::<16>().0 {
                let digits = lines.next().expect("a table row");
                for (column, ch) in row.iter_mut().enumerate() {
                    *ch = hex(&digits[column * 4..column * 4 + 4]);
                }
            }
            to_unicode[lead] = Some(page);
        }

        // Every byte of a `D` table leads a pair.
        let mut leads = [double_byte; 256];
        for (lead, page) in to_unicode.iter().enumerate().skip(1) {
            leads[lead] |= page.is_some();
        }
        let mut from_unicode: Vec<Page> = vec![None; 256];
        for code in 0..=u16::MAX {
            let ch = entry(&to_unicode, code);
            if ch != 0 {
                set_entry(&mut from_unicode, ch, code);
            }
        }
        let backslash = u16::from(b'\\');
        if !double_byte && from_unicode[0].is_some() && entry(&from_unicode, backslash) == 0 {
            set_entry(&mut from_unicode, backslash, backslash);
        }
        for line in lines.skip_while(|line| *line != "R").skip(1) {
            let mut codes = line.split_whitespace().map(hex);
            let Some(code) = codes.next() else { continue };
            for ch in codes {
                set_entry(&mut from_unicode, ch, code);
            }
        }
        Self {
            to_unicode,
            from_unicode,
            leads,
            fallback,
        }
    }

    /// Whether `byte` starts a pair.
    #[must_use]
    pub const fn is_lead(&self, byte: u8) -> bool {
        self.leads[byte as usize]
    }

    /// The character of the pair `lead` `trail`, or of the byte `trail` where
    /// `lead` is 0; 0 where the table has none.
    #[must_use]
    pub fn decode(&self, lead: u8, trail: u8) -> u16 {
        entry(&self.to_unicode, u16::from_be_bytes([lead, trail]))
    }

    /// The code `point` writes as, or `None` where the table has none.
    #[must_use]
    pub fn encode(&self, point: u32) -> Option<u16> {
        if point == 0 {
            return Some(0);
        }
        let code = entry(&self.from_unicode, u16::try_from(point).ok()?);
        (code != 0).then_some(code)
    }

    /// The code an unrepresentable character becomes outside `strict`.
    #[must_use]
    pub const fn fallback(&self) -> u16 {
        self.fallback
    }

    /// Append `code`: a pair where its high byte leads one, else one byte.
    pub(super) fn write(&self, out: &mut Vec<u8>, code: u16) {
        let [high, low] = code.to_be_bytes();
        if self.is_lead(high) {
            out.push(high);
        }
        out.push(low);
    }

    /// Whether every ASCII byte reads as itself.
    #[must_use]
    pub fn keeps_ascii(&self) -> bool {
        (0..0x80).all(|byte| !self.is_lead(byte) && self.decode(0, byte) == u16::from(byte))
    }
}

/// A two-byte encoding as one release ships it.
#[derive(Debug, Clone, Copy)]
pub struct MultiByteEncoding {
    name: &'static str,
    table: &'static LazyLock<MultiByteTable>,
}

impl PartialEq for MultiByteEncoding {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.table, other.table) && self.name == other.name
    }
}

impl Eq for MultiByteEncoding {}

impl MultiByteEncoding {
    /// The table `name` names in `version`'s catalogue.
    #[must_use]
    pub fn lookup(version: TclVersion, name: &str) -> Option<Self> {
        Self::in_era(era(version), name)
    }

    pub(super) fn in_era(era: usize, name: &str) -> Option<Self> {
        let (name, eras) = MULTI_BYTE.iter().find(|(known, _)| *known == name)?;
        Some(Self {
            name,
            table: eras[era]?,
        })
    }

    /// The names `version` ships, in catalogue order.
    pub fn names(version: TclVersion) -> impl Iterator<Item = &'static str> {
        MULTI_BYTE
            .iter()
            .filter(move |(_, eras)| eras[era(version)].is_some())
            .map(|(name, _)| *name)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    #[must_use]
    pub fn table(self) -> &'static MultiByteTable {
        self.table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(version: TclVersion, name: &str) -> &'static MultiByteTable {
        MultiByteEncoding::lookup(version, name)
            .expect(name)
            .table()
    }

    #[test]
    fn every_table_parses_and_inverts() {
        for (name, eras) in &MULTI_BYTE {
            for table in eras.iter().flatten() {
                for code in 0..=u16::MAX {
                    let ch = entry(&table.to_unicode, code);
                    if ch != 0 {
                        assert!(table.encode(ch.into()).is_some(), "{name} {code:04x}");
                    }
                }
            }
        }
    }

    #[test]
    fn pairs_and_single_bytes_read_and_write() {
        let shiftjis = table(TclVersion::V8_6, "shiftjis");
        assert!(shiftjis.is_lead(0x82) && !shiftjis.is_lead(b'A'));
        assert_eq!(shiftjis.decode(0x82, 0xA0), 0x3042);
        assert_eq!(shiftjis.encode(0x3042), Some(0x82A0));
        assert_eq!(shiftjis.encode(0xAC00), None);
        assert!(shiftjis.keeps_ascii());
        // The `R` lines write characters the table does not read.
        assert_eq!(shiftjis.encode(0x2016), shiftjis.encode(0x2225));

        let jis0208 = table(TclVersion::V9_0, "jis0208");
        assert!(jis0208.is_lead(b'A') && !jis0208.keeps_ascii());
        assert_eq!(jis0208.fallback(), 0x2129);
        assert!(MultiByteEncoding::lookup(TclVersion::V8_5, "cns11643").is_none());
    }
}
