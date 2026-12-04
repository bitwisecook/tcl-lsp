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

//! Byte-oriented replacements composed by Tcl source transformations.

use tcl_ide_model::positions::{LspRange, TextEdit};
use tcl_lexer::LineIndex;

/// A single text replacement, in byte-offset space.
///
/// The transform layer composes edits in byte offsets and only converts
/// to LSP [`LspRange`] coordinates at the boundary, via
/// [`RefactorEdit::to_lsp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefactorEdit {
    /// Inclusive start byte offset.
    pub start: u32,
    /// Exclusive end byte offset.
    pub end: u32,
    /// Replacement text.
    pub new_text: String,
}

impl RefactorEdit {
    /// Convert this byte-offset edit to an LSP `(line, character)` edit
    /// with UTF-16 character columns.
    #[must_use]
    pub fn to_lsp(&self, source: &str, line_index: &LineIndex) -> TextEdit {
        let start = line_index.position_at_utf16(self.start, source);
        let end = line_index.position_at_utf16(self.end, source);
        TextEdit {
            range: LspRange {
                start_line: start.line,
                start_character: start.character.get(),
                end_line: end.line,
                end_character: end.character.get(),
            },
            new_text: self.new_text.clone(),
        }
    }
}
