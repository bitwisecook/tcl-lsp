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

//! W107 and W109 diagnostics from the source decoder's byte evidence.

use tcl_core_types::DiagCode;
use tcl_lexer::LineIndex;
use tcl_source_store::source_decode::DecodeReport;

use super::{StyleDiagnostic, StyleSeverity};
use tcl_ide_model::positions::LspRange;

/// Position of the byte at `offset` in `text`, as an LSP line/character pair
/// (character = UTF-16 code units, per the LSP default), on the client's line
/// model: `line_index` is `LineIndex::new_lsp(text)`, where `\r\n`, a lone
/// `\r` and `\n` each end a line — the model every lift reads the range back
/// through, so a lone-`\r` file cannot put the finding on another line.
///
/// Offsets that land mid-character, or past the end, clamp to the nearest
/// character boundary rather than panicking — the same defensive posture
/// token spans take.
fn position_of(text: &str, line_index: &LineIndex, offset: usize) -> (u32, u32) {
    let offset = u32::try_from(offset.min(text.len())).unwrap_or(u32::MAX);
    let position = line_index.position_at_utf16(offset, text);
    (position.line, position.character.get())
}

/// A one-character range at `offset`, or an empty range at end-of-file.
fn range_at(text: &str, offset: usize, ch_len: usize) -> LspRange {
    let line_index = LineIndex::new_lsp(text);
    let (start_line, start_character) = position_of(text, &line_index, offset);
    let (end_line, end_character) = position_of(text, &line_index, offset + ch_len);
    LspRange {
        start_line,
        start_character,
        end_line,
        end_character,
    }
}

/// W107 / W109 — the encoding-integrity pass over already-decoded `text`.
///
/// `report` is the byte-level decoder's verdict when the caller read bytes
/// ([`tcl_source_store::source_decode::decode_source`]). `None` means the caller has only Unicode text (such as
/// an unsaved LSP buffer), which is insufficient evidence for an encoding
/// finding and therefore produces no W107/W109 diagnostic.
///
/// At most one W107 and at most one W109 per file: a mis-decoded file has one
/// problem, not one per replaced byte, and repeating it per occurrence buries
/// everything else.
///
/// ```
/// use tcl_ide_diagnostics::source_style::encoding_integrity_diagnostics;
/// use tcl_source_store::source_decode::decode_source;
///
/// let (text, report) = decode_source(b"puts \xed\xa0\x80\n");
/// let diags = encoding_integrity_diagnostics(&text, Some(&report));
/// assert_eq!(diags.len(), 1);
/// assert_eq!(diags[0].code.as_str(), "W107");
/// assert!(diags[0].message.contains("byte offset 5"));
/// assert!(diags[0].message.contains("lone surrogate"));
/// ```
#[must_use]
pub fn encoding_integrity_diagnostics(
    text: &str,
    report: Option<&DecodeReport>,
) -> Vec<StyleDiagnostic> {
    let mut out = Vec::new();

    // W109: this is not UTF-8 text at all.
    // This is a byte-level verdict. A sequence of NUL characters in an LSP
    // string can be deliberate Tcl data; only the original bytes establish an
    // encoding signature.
    let non_text = report.and_then(|r| r.non_text);
    if let Some(kind) = non_text {
        out.push(StyleDiagnostic {
            range: LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 0,
            },
            message: format!(
                "Source does not look like UTF-8 text — found {}. Re-save the file as UTF-8; \
                 analysis of the rest of this file is skipped rather than reporting findings \
                 derived from mis-decoded bytes.",
                kind.label()
            ),
            severity: StyleSeverity::Warning,
            code: DiagCode::W109,
            fix: None,
        });
        // A file that is not UTF-8 at all will also be full of ill-formed
        // sequences; reporting both says the same thing twice.
        return out;
    }

    // W107: valid text, but not the bytes on disk.
    if let Some(&DecodeReport {
        first_error: Some(err),
        error_count,
        ..
    }) = report
    {
        let plural = if error_count == 1 { "" } else { "s" };
        out.push(StyleDiagnostic {
            range: replacement_range(text, err.replacement_text_offset),
            message: format!(
                "Source is not valid UTF-8: {} at byte offset {} ({} ill-formed sequence{} in \
                 total, each replaced with U+FFFD). The analysed text is not the file on \
                 disk, so positions and content in this file may differ from what you see. \
                 Tcl 9 refuses to read such a file at all.",
                err.fault.label(),
                err.byte_offset,
                error_count,
                plural,
            ),
            severity: StyleSeverity::Warning,
            code: DiagCode::W107,
            fix: None,
        });
    }
    out
}

/// Range of the decoder-inserted `U+FFFD` at `offset`.
///
/// A mismatched report/text pair violates the caller contract. Stay
/// best-effort in that case by returning a file-level range, but never search
/// for a different, possibly authored, replacement character.
fn replacement_range(text: &str, offset: usize) -> LspRange {
    if text
        .get(offset..)
        .is_some_and(|tail| tail.starts_with('\u{fffd}'))
    {
        return range_at(text, offset, '\u{fffd}'.len_utf8());
    }
    LspRange {
        start_line: 0,
        start_character: 0,
        end_line: 0,
        end_character: 0,
    }
}

#[cfg(test)]
mod tests;
