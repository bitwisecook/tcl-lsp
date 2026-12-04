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

//! Incremental content changes applied to an open buffer.

use super::DocumentPublication;
use super::path_admission::DocumentPathAdmission;
use crate::{Arc, Backend, DocumentState};

impl Backend {
    pub(in super::super) fn apply_document_content_changes(
        entry: &mut DocumentState,
        changes: &[tower_lsp_server::ls_types::TextDocumentContentChangeEvent],
        path_admission: &Arc<DocumentPathAdmission>,
        change_version: i32,
    ) -> (Arc<str>, String, String, u64, bool) {
        if entry.path_admission.is_none() {
            entry.path_admission = Some(Arc::clone(path_admission));
        }
        // Prepare the next immutable buffer and its coordinate index together.
        let mut index = std::mem::replace(&mut entry.line_index, tcl_lexer::LineIndex::new(""));
        let mut has_bare_cr = entry.has_bare_cr;
        let (text, dialect_hint_may_have_changed) = tcl_lsp_documents::apply_content_changes(
            Arc::clone(&entry.text),
            &mut index,
            &mut has_bare_cr,
            changes,
            entry.language_id == "tcl",
        );
        // `text` and `line_index` are installed together — the snapshot
        // invariant on `DocumentState`: no reader may ever pair text from
        // this revision with an index from the previous one.
        let index_needs_seed = entry.publication != DocumentPublication::Indexed;
        entry.text = Arc::clone(&text);
        entry.line_index = index;
        entry.has_bare_cr = has_bare_cr;
        // The client supplied text for this revision, not the on-disk
        // bytes that established the old report. Do not carry an encoding
        // verdict across even a no-op-looking edit.
        entry.decode_report = None;
        entry.saved_source_bytes = None;
        if dialect_hint_may_have_changed {
            // Persist this across deferred publication. If a later edit
            // supersedes this handler, that authoritative handler must
            // still resolve the combined buffer's hint.
            entry.mark_dialect_resolution_dirty();
        }
        entry.bump_revision(change_version);
        let dialect = entry.dialect.clone();
        let language_id = entry.language_id.clone();
        let revision = entry.revision;
        (text, dialect, language_id, revision, index_needs_seed)
    }
}
