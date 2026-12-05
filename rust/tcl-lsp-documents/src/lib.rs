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

//! Incremental document synchronization for Tcl LSP hosts.

#![forbid(unsafe_code)]
// Shared provider analyses retain the same compiler source leases as the server.
#![recursion_limit = "256"]

pub mod disk_publication;
pub mod document_state;
pub mod file_rename_publication_custody;
pub mod fresh_analysis;
pub mod live_source_publication;
pub mod path_admission;
pub mod provider_source;
pub mod reads;
pub mod transform_receipts;

use ls_types::{Range, TextDocumentContentChangeEvent};
use std::sync::Arc;

/// Apply an ordered LSP change batch and keep its index and EOL state current.
///
/// The incoming ranges are UTF-16 coordinates in the *preceding* revision of
/// each change. The caller installs the returned, immutable text together
/// with the updated index. When dialect hints are tracked, the second return
/// value tells the caller whether it must re-resolve the document's dialect.
#[must_use]
pub fn apply_content_changes(
    mut text: Arc<str>,
    index: &mut tcl_lexer::LineIndex,
    has_bare_cr: &mut bool,
    changes: &[TextDocumentContentChangeEvent],
    watch_dialect_hint: bool,
) -> (Arc<str>, bool) {
    let mut dialect_hint_may_have_changed = false;
    for change in changes {
        if watch_dialect_hint
            && !dialect_hint_may_have_changed
            && change_could_affect_dialect_hint(&text, change.range, &change.text, index)
        {
            dialect_hint_may_have_changed = true;
        }
        text = apply_content_change_indexed(&text, change.range, &change.text, index, has_bare_cr)
            .into();
    }
    (text, dialect_hint_may_have_changed)
}

/// Whether splicing `new_text` into `text[start..end)` could leave a bare
/// `\r` — a `\r` not immediately followed by `\n` — somewhere the edit
/// touches, given that `text` itself has none (checked by the caller via
/// [`tcl_lexer::LineIndex::contains_bare_cr`] before relying on this).
///
/// A change can only ever *introduce* a bare `\r` at the seam it touches: a
/// `\r` inside `new_text` itself, or a `\r` immediately before `start` that
/// `new_text` no longer pairs with a following `\n`. Nothing elsewhere in
/// `text` is affected, so this is a local, `O(new_text.len())` check — not a
/// document-wide rescan.
fn edit_introduces_bare_cr(text: &str, start: usize, end: usize, new_text: &str) -> bool {
    let bytes = text.as_bytes();
    let new_bytes = new_text.as_bytes();
    let stays_paired = |next: Option<u8>| next == Some(b'\n');
    if start > 0
        && bytes[start - 1] == b'\r'
        && !stays_paired(
            new_bytes
                .first()
                .copied()
                .or_else(|| bytes.get(end).copied()),
        )
    {
        return true;
    }
    new_bytes.iter().enumerate().any(|(i, &b)| {
        b == b'\r'
            && !stays_paired(
                new_bytes
                    .get(i + 1)
                    .copied()
                    .or_else(|| bytes.get(end).copied()),
            )
    })
}

/// Resolve the edit through a **persisted**
/// [`tcl_lexer::LineIndex`] built with the LSP end-of-line model
/// ([`tcl_lexer::LineIndex::new_lsp`]), keeping it (and `has_bare_cr`) in
/// lock-step with the returned text.
///
/// The index **must** use the LSP EOL model (`\n`, `\r\n`, *and lone `\r`*):
/// the client resolves the incoming `range` against that model, so a `\n`-only
/// index would resolve a bare-`\r` file's edit to the wrong byte offset and
/// corrupt the shadow buffer.
///
/// [`tcl_lexer::LineIndex::apply_edit`] only tracks `\n`-delimited breaks
/// (plus the LF half of a CRLF pair), so it patches an `new_lsp`-built index
/// exactly as a full [`tcl_lexer::LineIndex::new_lsp`] rebuild would **only**
/// while the document has no bare `\r` to disambiguate — the same condition
/// its own fuzz-equivalence test (`apply_edit_matches_rebuild_under_fuzz`,
/// whose edit alphabet is `\n`/`x` only) relies on. `*has_bare_cr` is the
/// document-level fast path (checked once per edit rather than rescanning);
/// [`edit_introduces_bare_cr`] additionally catches an edit that would be the
/// *first* to introduce one, so a document that opened clean stays on the
/// incremental path for exactly as long as it stays clean, and falls back —
/// correctly, not just fast — the moment it doesn't.
fn apply_content_change_indexed(
    text: &str,
    range: Option<Range>,
    new_text: &str,
    index: &mut tcl_lexer::LineIndex,
    has_bare_cr: &mut bool,
) -> String {
    let Some(range) = range else {
        *index = tcl_lexer::LineIndex::new_lsp(new_text);
        *has_bare_cr = tcl_lexer::LineIndex::contains_bare_cr(new_text);
        return new_text.to_owned();
    };
    let a = index.offset_at_utf16(
        range.start.line,
        tcl_lexer::Utf16Col::new(range.start.character),
        text,
    ) as usize;
    let b = index.offset_at_utf16(
        range.end.line,
        tcl_lexer::Utf16Col::new(range.end.character),
        text,
    ) as usize;
    let len = text.len();
    let start = a.min(b).min(len);
    let end = a.max(b).min(len);
    let mut out = String::with_capacity(len - (end - start) + new_text.len());
    out.push_str(&text[..start]);
    out.push_str(new_text);
    out.push_str(&text[end..]);
    if *has_bare_cr || edit_introduces_bare_cr(text, start, end, new_text) {
        *index = tcl_lexer::LineIndex::new_lsp(&out);
        *has_bare_cr = tcl_lexer::LineIndex::contains_bare_cr(&out);
    } else {
        index.apply_edit(
            u32::try_from(start).expect("splice start fits u32 (LineIndex's own 4 GiB budget)"),
            u32::try_from(end).expect("splice end fits u32 (LineIndex's own 4 GiB budget)"),
            new_text,
        );
    }
    out
}

/// Leading lines within which a directive/shebang dialect hint can appear —
/// generous margin over [`tcl_registry::dialects::DIALECT_DIRECTIVE_SCAN_LINES`]
/// (5 lines) and the shebang's line 0, so a short header comment ahead of one
/// still counts as "near the top" for [`change_could_affect_dialect_hint`].
const DIALECT_HINT_LINE_MARGIN: u32 = 20;

/// Whether an edit could change what the session's in-source
/// detection ([`tcl_registry::dialects::detect_dialect`]) returns for this
/// document, so `did_change` can skip the whole-document clone + rescan it
/// would otherwise pay on every keystroke of a `languageId: "tcl"` buffer.
///
/// A conservative superset, not an exact replay of the detector: `true` when
/// the edit touches the leading [`DIALECT_HINT_LINE_MARGIN`] lines (covers the
/// directive/shebang tiers with margin), or when the **whole lines** the edit
/// touches — before *and* after the splice — contain one of the substrings
/// [`tcl_registry::dialects::dialect_hint_markers`] lists (covers the
/// content-signature / version-guard tiers, wherever in the document they
/// land). A `None` range (a full-document replacement) always returns `true`
/// — there is no local edit to reason about.
///
/// Widening to line boundaries is what makes the marker test sound.
/// [`tcl_registry::dialects::detect_dialect`] scans the *whole* source for
/// those tiers (head first, then the full text on a miss), so a marker at line
/// 500 counts — and a one-character edit *inside* such a line changes what the
/// detector returns while the changed slice itself holds no marker at all.
/// Editing the `6` of `package require Tcl 8.6` is the canonical case: the
/// removed and inserted slices are both a single digit. Reading the touched
/// lines instead costs those lines, not the document, and the persisted
/// [`tcl_lexer::LineIndex`] gives their bounds without a scan.
fn change_could_affect_dialect_hint(
    text: &str,
    range: Option<Range>,
    new_text: &str,
    index: &tcl_lexer::LineIndex,
) -> bool {
    let Some(range) = range else {
        return true;
    };
    if range.start.line < DIALECT_HINT_LINE_MARGIN {
        return true;
    }
    let len = text.len();
    let offset = |line: u32, character: u32| {
        index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(character), text) as usize
    };
    let (first_line, last_line) = (
        range.start.line.min(range.end.line),
        range.start.line.max(range.end.line),
    );
    // The touched lines in full, in the pre-edit text: `[line_start(first) ..
    // line_start(last + 1))`, clamped for the last line of the document.
    let line_from = offset(first_line, 0).min(len);
    let line_to = last_line.checked_add(1).map_or(len, |next_line| {
        if (next_line as usize) < index.line_count() {
            offset(next_line, 0).min(len)
        } else {
            len
        }
    });
    let touched = &text[line_from..line_to.max(line_from)];
    if contains_dialect_hint_marker(touched) {
        return true;
    }
    // The same lines as the splice leaves them: everything before the edit on
    // the first touched line, the inserted text, everything after the edit on
    // the last one. Built rather than tested piecewise so a marker straddling
    // the splice point is still seen.
    let a = offset(range.start.line, range.start.character).min(len);
    let b = offset(range.end.line, range.end.character).min(len);
    let (cut_from, cut_to) = (a.min(b), a.max(b));
    let mut spliced =
        String::with_capacity((cut_from - line_from) + new_text.len() + (line_to - cut_to));
    spliced.push_str(&text[line_from..cut_from]);
    spliced.push_str(new_text);
    spliced.push_str(&text[cut_to..line_to.max(cut_to)]);
    contains_dialect_hint_marker(&spliced)
}

/// Whether `s` contains any of [`tcl_registry::dialects::dialect_hint_markers`].
///
/// Case-insensitive to match the detector: the `tcl-dialect:` directive key is
/// compared with `eq_ignore_ascii_case` and the content-signature tiers
/// lowercase their words, so `# TCL-DIALECT: irules` is live to
/// [`tcl_registry::dialects::detect_dialect`] and must not slip past this
/// filter. The haystack is only an edit's touched lines, so the lowercase
/// copy is a few bytes, not the document.
fn contains_dialect_hint_marker(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    tcl_registry::dialects::dialect_hint_markers().any(|m| lower.contains(m))
}
