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
//! C Tcl's escape-driven encodings (`iso2022*`): the `E` files of
//! `library/encoding`, whose escape sequences select one of several tables.

use std::sync::LazyLock;

use tcl_dialect::TclVersion;

use super::multibyte::{MultiByteEncoding, MultiByteTable};
use super::table::{Table, TableEncoding, era};
use super::table_index::ESCAPES;

/// The characters one escape sequence selects.
#[derive(Debug, Clone, Copy)]
enum Selected {
    /// `ascii` up to this byte.
    Ascii(u8),
    Latin1,
    Single(&'static Table),
    Pairs(MultiByteEncoding),
}

impl Selected {
    fn lookup(era: usize, name: &str) -> Self {
        match name {
            "ascii" => Self::Ascii(if era == 2 { 0x7F } else { 0x7E }),
            "iso8859-1" => Self::Latin1,
            _ => TableEncoding::in_era(era, name)
                .map(|found| Self::Single(found.table()))
                .or_else(|| MultiByteEncoding::in_era(era, name).map(Self::Pairs))
                .expect("an escape sequence selects a shipped table"),
        }
    }

    fn pairs(self) -> Option<&'static MultiByteTable> {
        match self {
            Self::Pairs(encoding) => Some(encoding.table()),
            _ => None,
        }
    }

    /// The character of one byte; 0 where the table has none.
    fn decode(self, byte: u8) -> u32 {
        match self {
            Self::Ascii(last) if byte > last => 0,
            Self::Ascii(_) | Self::Latin1 => byte.into(),
            Self::Single(table) => table.decode(byte).unwrap_or(0),
            Self::Pairs(encoding) => encoding.table().decode(0, byte).into(),
        }
    }

    fn encode(self, point: u32) -> Option<u16> {
        match self {
            Self::Ascii(last) => u16::try_from(point).ok().filter(|&ch| ch <= last.into()),
            Self::Latin1 => u8::try_from(point).ok().map(u16::from),
            Self::Single(table) => table.encode(point).map(u16::from),
            Self::Pairs(encoding) => encoding.table().encode(point),
        }
    }

    fn fallback(self) -> u16 {
        match self {
            Self::Ascii(_) | Self::Latin1 => b'?'.into(),
            Self::Single(table) => table.fallback().into(),
            Self::Pairs(encoding) => encoding.table().fallback(),
        }
    }
}

/// One `E` file: what a text starts and ends with, and the sequence that
/// selects each table.
#[derive(Debug)]
pub struct EscapeTable {
    init: Vec<u8>,
    end: Vec<u8>,
    tables: Vec<(Vec<u8>, Selected)>,
}

/// What an escape-driven text continues with.
pub(super) enum EscapeStep {
    /// A character and the bytes it came from.
    Char(u32, usize),
    /// A sequence of this length.
    Sequence(usize),
    /// A sequence the encoding does not have: the most bytes one takes.
    Unknown(usize),
    /// A pair cut short by the end of the text.
    Truncated,
}

/// The bytes a `.enc` word writes: `{}` is empty and `\xHH` one byte.
fn word_bytes(word: &str) -> Vec<u8> {
    if word == "{}" {
        return Vec::new();
    }
    let mut pieces = word.split("\\x");
    let mut out = pieces.next().unwrap_or_default().as_bytes().to_vec();
    for piece in pieces {
        let (hex, literal) = piece.split_at(2);
        out.push(u8::from_str_radix(hex, 16).expect("a hex escape"));
        out.extend_from_slice(literal.as_bytes());
    }
    out
}

impl EscapeTable {
    /// Parse an `E` file, selecting the tables of `era`.
    pub(super) fn parse(text: &str, era: usize) -> Self {
        let mut parsed = Self {
            init: Vec::new(),
            end: Vec::new(),
            tables: Vec::new(),
        };
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(key), Some(value)) = (words.next(), words.next()) else {
                continue;
            };
            match key {
                "#" | "name" => {}
                "init" => parsed.init = word_bytes(value),
                "final" => parsed.end = word_bytes(value),
                _ => parsed
                    .tables
                    .push((word_bytes(value), Selected::lookup(era, key))),
            }
        }
        parsed
    }

    /// The sequences a text can hold, with the table each selects.
    fn sequences(&self) -> impl Iterator<Item = (&[u8], Option<u8>)> {
        [(self.init.as_slice(), None), (self.end.as_slice(), None)]
            .into_iter()
            .chain(
                (0..)
                    .zip(&self.tables)
                    .map(|(at, (bytes, _))| (bytes.as_slice(), Some(at))),
            )
            .filter(|(bytes, _)| !bytes.is_empty())
    }

    fn longest(&self) -> usize {
        self.sequences()
            .map(|(bytes, _)| bytes.len())
            .max()
            .unwrap_or(0)
    }

    /// How many bytes the character or sequence that starts with `byte` can
    /// take while `selected` is in use.
    pub(super) fn sequence_limit(&self, byte: u8, selected: u8) -> usize {
        if self.sequences().any(|(bytes, _)| bytes[0] == byte) {
            return self.longest();
        }
        let pairs = self.tables[usize::from(selected)].1.pairs();
        1 + usize::from(pairs.is_some_and(|table| table.is_lead(byte)))
    }

    /// Read what `rest` starts with, following the table in use in `selected`.
    pub(super) fn decode(&self, rest: &[u8], selected: &mut u8) -> EscapeStep {
        let byte = rest[0];
        if self.sequences().any(|(bytes, _)| bytes[0] == byte) {
            let found = self.sequences().find(|(bytes, _)| rest.starts_with(bytes));
            return match found {
                Some((bytes, table)) => {
                    *selected = table.unwrap_or(*selected);
                    EscapeStep::Sequence(bytes.len())
                }
                None => EscapeStep::Unknown(self.longest()),
            };
        }
        let table = self.tables[usize::from(*selected)].1;
        match table.pairs().filter(|pairs| pairs.is_lead(byte)) {
            Some(pairs) => rest.get(1).map_or(EscapeStep::Truncated, |&trail| {
                EscapeStep::Char(pairs.decode(byte, trail).into(), 2)
            }),
            None => EscapeStep::Char(table.decode(byte), 1),
        }
    }

    pub(super) fn start(&self) -> &[u8] {
        &self.init
    }

    /// Append `point`, selecting another table where the one in use lacks it;
    /// a character no table has is the fallback, or `false` under `strict`.
    pub(super) fn encode(
        &self,
        out: &mut Vec<u8>,
        point: u32,
        strict: bool,
        selected: &mut u8,
    ) -> bool {
        let mut table = self.tables[usize::from(*selected)].1;
        let code = table.encode(point).or_else(|| {
            let (at, (sequence, found, code)) =
                (0..)
                    .zip(&self.tables)
                    .find_map(|(at, (sequence, found))| {
                        Some((at, (sequence, *found, found.encode(point)?)))
                    })?;
            *selected = at;
            table = found;
            out.extend_from_slice(sequence);
            Some(code)
        });
        if code.is_none() && strict {
            return false;
        }
        let code = code.unwrap_or_else(|| table.fallback());
        match table.pairs() {
            Some(pairs) => pairs.write(out, code),
            None => out.push(code.to_le_bytes()[0]),
        }
        true
    }

    /// Append what ends a text: the first table's sequence, unless it is in
    /// use, and the closing sequence.
    pub(super) fn finish(&self, out: &mut Vec<u8>, selected: u8) {
        if selected != 0 {
            out.extend_from_slice(&self.tables[0].0);
        }
        out.extend_from_slice(&self.end);
    }
}

/// An escape-driven encoding as one release ships it.
#[derive(Debug, Clone, Copy)]
pub struct EscapeEncoding {
    name: &'static str,
    table: &'static LazyLock<EscapeTable>,
}

impl PartialEq for EscapeEncoding {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.table, other.table)
    }
}

impl Eq for EscapeEncoding {}

impl EscapeEncoding {
    /// The encoding `name` names in `version`'s catalogue.
    #[must_use]
    pub fn lookup(version: TclVersion, name: &str) -> Option<Self> {
        let (name, eras) = ESCAPES.iter().find(|(known, _)| *known == name)?;
        Some(Self {
            name,
            table: eras[era(version)]?,
        })
    }

    /// The names every release ships, in catalogue order.
    pub fn names() -> impl Iterator<Item = &'static str> {
        ESCAPES.iter().map(|(name, _)| *name)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    pub(super) fn table(self) -> &'static EscapeTable {
        self.table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enc_words_name_bytes() {
        assert_eq!(word_bytes("{}"), b"");
        assert_eq!(word_bytes(r"\x1b&@\x1b$B"), b"\x1b&@\x1b$B");
        assert_eq!(word_bytes(r"\x0f"), b"\x0f");
    }

    #[test]
    fn a_text_changes_tables_and_returns_to_the_first() {
        let table = EscapeEncoding::lookup(TclVersion::V8_6, "iso2022-jp")
            .expect("iso2022-jp")
            .table();
        let mut out = table.start().to_vec();
        let mut selected = 0;
        for ch in "A\u{3042}B\u{3042}".chars() {
            assert!(table.encode(&mut out, ch.into(), true, &mut selected));
        }
        assert!(!table.encode(&mut out, 0x20AC, true, &mut selected));
        table.finish(&mut out, selected);
        assert_eq!(out, b"A\x1b$B$\"\x1b(BB\x1b$B$\"\x1b(B");

        let mut read = Vec::new();
        let (mut at, mut selected) = (0, 0);
        while at < out.len() {
            match table.decode(&out[at..], &mut selected) {
                EscapeStep::Char(ch, len) => {
                    read.push(ch);
                    at += len;
                }
                EscapeStep::Sequence(len) => at += len,
                EscapeStep::Unknown(_) | EscapeStep::Truncated => panic!("well formed"),
            }
        }
        assert_eq!(read, [0x41, 0x3042, 0x42, 0x3042]);
    }
}
