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

//! Linked editing range provider.
//!
//! When the cursor sits on a proc name (either at the
//! declaration site or at a self-call inside the proc's own
//! body), this provider returns every range that should be
//! edited in lock-step — typically the declaration plus all
//! recursive self-calls.  Editors that honour the
//! `linkedEditingRangeProvider` capability paint these as
//! linked-edit chips so renaming one updates the others as
//! the user types.
//!
//! The result is intentionally narrow: we only return *self*
//! call sites that fall inside the proc's body span.  Cross-
//! proc rename remains the job of the rename / references
//! providers; linked editing is a live-edit affordance for the
//! "I'm writing a recursive proc and want to rename it" case.

use crate::definition::LspRange;
use rustc_hash::FxHashSet;
use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LineIndex, Span};

/// Word pattern matching the character set used for Tcl proc
/// names.  Editors validate live edits against this regex.
pub const WORD_PATTERN: &str = r"[A-Za-z_][A-Za-z0-9_]*";

/// A bundle of linked-editing ranges and their validating word
/// pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedEditingRanges {
    /// The ranges that edit together.
    pub ranges: Vec<LspRange>,
    /// Regex that newly-typed text must match before the
    /// editor commits the linked edits.
    pub word_pattern: String,
}

/// Return linked-editing ranges for `(line, character)`.
///
/// Returns `None` when:
///
/// * The cursor isn't on an identifier word.
/// * The word doesn't match a proc declaration whose body
///   (or own name span) contains the cursor.
/// * Fewer than two ranges are linkable (a single range
///   provides no benefit over a direct edit).
#[must_use]
pub fn linked_editing_ranges(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<LinkedEditingRanges> {
    let authoring = crate::original_command_rename::OriginalLinkedSourceSpelling::capture(
        source, analysis, line, character,
    )?;
    let index = LineIndex::new_lsp(source);
    let mut ranges = authoring
        .spans()
        .iter()
        .map(|span| span_to_range(source, &index, *span))
        .collect();
    dedup_ranges(&mut ranges);
    (ranges.len() >= 2).then(|| LinkedEditingRanges {
        ranges,
        word_pattern: if authoring.text().is_ascii() {
            WORD_PATTERN.to_owned()
        } else {
            r#"[^\\\s{}\[\];$":#]+"#.to_owned()
        },
    })
}

fn span_to_range(source: &str, line_index: &LineIndex, span: Span) -> LspRange {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    LspRange {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
    }
}

fn dedup_ranges(ranges: &mut Vec<LspRange>) {
    let mut seen: FxHashSet<(u32, u32, u32, u32)> = FxHashSet::default();
    ranges.retain(|r| seen.insert((r.start_line, r.start_character, r.end_line, r.end_character)));
}
