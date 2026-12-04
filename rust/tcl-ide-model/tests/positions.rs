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

use tcl_ide_model::positions::{byte_offset_at, span_to_range};
use tcl_lexer::LineIndex;

#[test]
fn byte_offset_at_handles_newlines() {
    let src = "abc\ndef\nghi\n";
    let line_index = LineIndex::new(src);
    assert_eq!(byte_offset_at(&line_index, src, 0, 0), 0);
    assert_eq!(byte_offset_at(&line_index, src, 0, 3), 3);
    assert_eq!(byte_offset_at(&line_index, src, 1, 0), 4);
    assert_eq!(byte_offset_at(&line_index, src, 2, 2), 10);
}

#[test]
fn byte_offset_at_uses_lsp_utf16_columns() {
    let src = "a😀b";
    let line_index = LineIndex::new(src);
    assert_eq!(byte_offset_at(&line_index, src, 0, 0), 0);
    assert_eq!(byte_offset_at(&line_index, src, 0, 1), 1);
    assert_eq!(byte_offset_at(&line_index, src, 0, 3), 5);
    assert_eq!(byte_offset_at(&line_index, src, 0, 4), 6);
}

#[test]
fn span_to_range_translates_offsets() {
    let src = "abc\ndef\n";
    let line_index = LineIndex::new(src);
    // Span covering `def` (offsets 4..7).
    let span = tcl_lexer::Span::new(4, 7);
    let range = span_to_range(src, &line_index, span);
    assert_eq!(range.start_line, 1);
    assert_eq!(range.start_character, 0);
    assert_eq!(range.end_line, 1);
    assert_eq!(range.end_character, 3);
}

#[test]
fn span_to_range_uses_lsp_utf16_columns() {
    let src = "é😀x\n";
    let line_index = LineIndex::new(src);
    let range = span_to_range(src, &line_index, tcl_lexer::Span::new(6, 7));
    assert_eq!(range.start_line, 0);
    assert_eq!(range.start_character, 3);
    assert_eq!(range.end_line, 0);
    assert_eq!(range.end_character, 4);
}
