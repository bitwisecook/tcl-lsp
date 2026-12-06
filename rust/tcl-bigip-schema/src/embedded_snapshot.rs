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

/// The reader for the immutable base-configuration data shipped with the crate.
/// Strings borrow the embedded bytes, so each decoded row can retain its
/// lexemes without copying or leaking them.
pub(crate) struct SnapshotReader(&'static [u8]);

impl SnapshotReader {
    fn take(&mut self, len: usize) -> &'static [u8] {
        let (value, rest) = self.0.split_at(len);
        self.0 = rest;
        value
    }

    pub(crate) fn count(&mut self) -> usize {
        u32::from_le_bytes(self.take(4).try_into().expect("four count bytes")) as usize
    }

    pub(crate) fn byte(&mut self) -> u8 {
        self.take(1)[0]
    }

    pub(crate) fn component(&mut self) -> u16 {
        u16::from_le_bytes(self.take(2).try_into().expect("two version bytes"))
    }

    pub(crate) fn text(&mut self) -> &'static str {
        let len = self.count();
        std::str::from_utf8(self.take(len)).expect("embedded BIG-IP snapshot contains UTF-8")
    }

    pub(crate) fn rows<T>(&mut self, mut read: impl FnMut(&mut Self) -> T) -> Box<[T]> {
        (0..self.count()).map(|_| read(self)).collect()
    }
}

pub(crate) fn read_rows<T>(
    bytes: &'static [u8],
    read: impl FnMut(&mut SnapshotReader) -> T,
) -> Box<[T]> {
    let mut reader = SnapshotReader(bytes);
    let rows = reader.rows(read);
    debug_assert!(reader.0.is_empty(), "unread BIG-IP snapshot bytes");
    rows
}
