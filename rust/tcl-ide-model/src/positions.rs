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

//! UTF-16 editor geometry and source edits.

use tcl_lexer::{LineIndex, Utf16Col};

/// Word-delimiter set used by `find_word_span_at_position`.
const WORD_DELIMS: &[char] = &[' ', '\t', '\n', ';', '{', '}', '[', ']', '"', '$'];

/// Standalone lexical bounds, also reporting whether the word is the **residual
/// tail of a computed name** — the literal fragment that follows a `${var}` /
/// `[cmd]` substitution inside the same word (`${ns}::setdef` → `::setdef`).
///
/// The scan cannot see the substitution (it stops at its closer, which is a
/// delimiter), so without this flag `::setdef` is indistinguishable from a
/// genuinely absolute `::setdef` and resolution looks for a global proc of
/// that literal name — finding nothing, and reporting no definition for a
/// call that statically resolves fine (`${ns}::setdef` with `ns ==
/// "::ticklecharts"`). The flag separates standalone absolute spellings from
/// computed tails; it supplies no lookup identity.
fn word_char_bounds_kinded(chars: &[char], col: usize) -> Option<(usize, usize, bool)> {
    let mut start = col.min(chars.len());
    while start > 0 && !WORD_DELIMS.contains(&chars[start - 1]) {
        start -= 1;
    }
    let mut end = col.min(chars.len());
    while end < chars.len() && !WORD_DELIMS.contains(&chars[end]) {
        end += 1;
    }
    if start == end {
        return None;
    }
    // A `}` / `]` immediately left of the word closes a `${…}` / `[…]`
    // substitution that is part of this same word: whatever follows is a
    // *fragment*, not a standalone name.
    let after_substitution = start > 0 && matches!(chars[start - 1], '}' | ']');
    let residual = after_substitution && chars[start..end].starts_with(&[':', ':']);
    Some((start, end, residual))
}

/// Find the word and its `[start, end)` columns at the given
/// position, using Tcl's word delimiters.
///
/// Returns `None` when
/// `line` / `character` is out of bounds or the cursor sits on a
/// delimiter run.
///
/// A residual literal tail after a `${var}` / `[cmd]` substitution, such as
/// `setdef` in `${ns}::setdef`, excludes the preceding `::` from its reported
/// name and span. Rename can then preserve the computed namespace prefix.
/// This lexical tail alone supplies no command identity.
#[must_use]
pub fn find_word_span_at_position(
    source: &str,
    line: u32,
    character: u32,
) -> Option<(String, u32, u32)> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character);
    if col >= chars.len() {
        return None;
    }
    let (mut start, end, residual) = word_char_bounds_kinded(&chars, col)?;
    if residual && col >= start + 2 {
        start += 2;
        if start >= end {
            return None;
        }
    }
    let word: String = chars[start..end].iter().collect();
    let prefix: String = chars[..start].iter().collect();
    let start_u32 = utf16_len(&prefix);
    let end_u32 = start_u32.saturating_add(utf16_len(&word));
    Some((word, start_u32, end_u32))
}

/// LSP `Range` analogue — line/character pairs in UTF-16 code
/// units per the LSP spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LspRange {
    /// Start position (0-based inclusive).
    pub start_line: u32,
    /// Start character (0-based UTF-16 code units).
    pub start_character: u32,
    /// End position (0-based exclusive).
    pub end_line: u32,
    /// End character (0-based, exclusive).
    pub end_character: u32,
}

/// Convert an editor column to a Unicode scalar index in a single line.
#[must_use]
pub fn utf16_col_to_char_col(line_text: &str, character: u32) -> usize {
    let mut utf16 = 0u32;
    for (idx, ch) in line_text.chars().enumerate() {
        if utf16 >= character {
            return idx;
        }
        utf16 = utf16.saturating_add(u32::try_from(ch.len_utf16()).expect("len_utf16 fits u32"));
    }
    line_text.chars().count()
}

/// Count the editor column width in UTF-16 code units.
#[must_use]
pub fn utf16_len(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).expect("UTF-16 length fits u32")
}

/// Compute the byte offset of a 0-based LSP `(line, character)`
/// pair in `source`. `character` is a UTF-16 code-unit offset.
///
/// Clamped geometry for compatibility/presentation callers. Exact source
/// selection uses `CurrentSourcePosition` instead. A returned offset alone
/// supplies no current-source, declaration or edit authority.
/// Takes a pre-built index so repeated presentation conversions can share it.
#[must_use]
pub fn byte_offset_at(line_index: &LineIndex, source: &str, line: u32, character: u32) -> u32 {
    line_index.offset_at_utf16(line, Utf16Col::new(character), source)
}

/// Convert a byte extent to editor UTF-16 geometry in its owning source.
/// This supplies no name, declaration, source-currency or edit authority.
#[must_use]
pub fn span_to_range(source: &str, line_index: &LineIndex, span: tcl_lexer::Span) -> LspRange {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    LspRange {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
    }
}

/// One text edit in a rename — span plus replacement text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextEdit {
    /// Range to replace (byte spans translated to LSP
    /// line/character coordinates).
    pub range: LspRange,
    /// Replacement text.
    pub new_text: String,
}
