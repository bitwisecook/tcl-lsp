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

//! Position and range conversions used by language server handlers.

use ls_types::{Position, Range};
use tcl_ide_model::positions::LspRange as CoreLspRange;

/// Convert a provider range with UTF-16 columns to its LSP representation.
#[must_use]
pub fn lift_lsp_range(r: CoreLspRange) -> Range {
    Range {
        start: Position {
            line: r.start_line,
            character: r.start_character,
        },
        end: Position {
            line: r.end_line,
            character: r.end_character,
        },
    }
}

/// Byte offset of the LSP `(line, character)` cursor in `source`.
/// `character` is a UTF-16 code-unit offset. `None` when the line is
/// out of range.
#[must_use]
pub fn line_col_to_byte_offset(source: &str, line: u32, col: u32) -> Option<usize> {
    line_col_to_byte_offset_indexed(&tcl_lexer::LineIndex::new_lsp(source), source, line, col)
}

/// [`line_col_to_byte_offset`], but resolved through a caller-supplied
/// `index` instead of rebuilding one — for a caller that already holds the
/// document's persisted [`tcl_lexer::LineIndex`] (`DocumentState::line_index`),
/// so a per-request lookup doesn't pay for a whole-document rescan.
#[must_use]
pub fn line_col_to_byte_offset_indexed(
    index: &tcl_lexer::LineIndex,
    source: &str,
    line: u32,
    col: u32,
) -> Option<usize> {
    if line as usize >= index.line_count() {
        return None;
    }
    Some(index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(col), source) as usize)
}

/// Convert a source byte span to the client's UTF-16 coordinate range.
#[must_use]
pub fn lift_span(source: &str, line_index: &tcl_lexer::LineIndex, span: tcl_lexer::Span) -> Range {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    Range {
        start: Position {
            line: start.line,
            character: start.character.get(),
        },
        end: Position {
            line: end.line,
            character: end.character.get(),
        },
    }
}

/// The protocol's reading of a position whose character lies beyond its
/// line: the end of that line. A line beyond the document stays as sent.
#[must_use]
pub fn position_within_line(source: &str, position: Position) -> Position {
    let index = tcl_lexer::LineIndex::new_lsp(source);
    if position.line as usize >= index.line_count() {
        return position;
    }
    let end = index.position_at_utf16(
        index.offset_at_utf16(position.line, tcl_lexer::Utf16Col::new(u32::MAX), source),
        source,
    );
    if end.line == position.line && position.character > end.character.get() {
        Position::new(position.line, end.character.get())
    } else {
        position
    }
}

/// The position a symbol query at `position` asks about. An editor cursor
/// resting just past the last character of a word still names that word, so
/// it reads as a position on that character. A cursor with a word on its
/// right names that word, and stays.
#[must_use]
pub fn symbol_position(source: &str, position: Position) -> Position {
    let position = position_within_line(source, position);
    let index = tcl_lexer::LineIndex::new_lsp(source);
    let offset = index.offset_at_utf16(
        position.line,
        tcl_lexer::Utf16Col::new(position.character),
        source,
    ) as usize;
    let Some((before, after)) = source.split_at_checked(offset) else {
        return position;
    };
    let closes =
        |c: char| c.is_whitespace() || matches!(c, ']' | '}' | ')' | '(' | ';' | '"' | ',');
    let delimits = |c: char| closes(c) || matches!(c, '[' | '{' | '$' | '\\');
    match before.chars().next_back() {
        Some(last)
            if position.character > 0
                && !delimits(last)
                && after.chars().next().is_none_or(closes) =>
        {
            let width = u32::from(last.len_utf16() == 2) + 1;
            Position::new(position.line, position.character.saturating_sub(width))
        }
        _ => position,
    }
}

/// [`position_within_line`] applied to both ends of `range`.
#[must_use]
pub fn range_within_lines(source: &str, range: Range) -> Range {
    Range::new(
        position_within_line(source, range.start),
        position_within_line(source, range.end),
    )
}

#[cfg(test)]
mod tests {
    use super::symbol_position;
    use ls_types::Position;

    #[test]
    fn a_cursor_just_past_a_word_names_that_word() {
        let source = "foo [bar] $x\n  baz;q\u{1f600}\n";
        for (at, expected) in [
            ((0, 0), (0, 0)),
            ((0, 3), (0, 2)),
            ((0, 4), (0, 4)),
            ((0, 8), (0, 7)),
            ((0, 9), (0, 9)),
            ((0, 12), (0, 11)),
            ((0, 99), (0, 11)),
            ((1, 1), (1, 1)),
            ((1, 5), (1, 4)),
            ((1, 9), (1, 7)),
            ((9, 3), (9, 3)),
        ] {
            assert_eq!(
                symbol_position(source, Position::new(at.0, at.1)),
                Position::new(expected.0, expected.1),
                "{at:?}"
            );
        }
    }
}
