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

//! Source snapshots and publication currency for open and saved documents.

use std::sync::Arc;

use ls_types::TextDocumentContentChangeEvent;

use crate::path_admission::DocumentPathAdmission;

/// The text, line index and publication status captured at one document revision.
/// Updating the buffer replaces the text and index together. Existing snapshots
/// keep their shared text and index while requests finish reading that revision.
#[derive(Debug, Clone)]
pub struct DocumentState<Dependencies> {
    /// URI-bound admission retained by genuine protocol/disk ingress.
    pub path_admission: Option<Arc<DocumentPathAdmission>>,
    /// Actual diagnostic workspace-command read dependencies, never runtime reachability.
    pub orphan_command_dependencies: Option<Arc<Dependencies>>,
    /// The document's text **as analysis sees it**, behind an [`Arc`] so a
    /// snapshot handed to a request handler (`read_document`) is a
    /// reference-count bump rather than a copy of the whole buffer.
    ///
    /// Inside the session document map this is byte-for-byte what the client
    /// sent (the shadow buffer every incremental `didChange` splices into).
    /// `read_document` hands out a snapshot whose lone `\r`s have
    /// been rewritten to `\n` ([`tcl_lexer::normalise_lone_cr`]) and stashes
    /// the client's bytes in `raw_text`, so every provider that re-lexes this
    /// field sees the same script `tclsh` would (a channel opened with
    /// `-translation auto` turns each `\r` into a command terminator before
    /// the parser runs) and lands on the same lines as the client. The
    /// rewrite is byte-length preserving, so spans and offsets are
    /// interchangeable between the two.
    ///
    /// Mutated by build-and-swap, never in place: [`crate::apply_content_changes`]
    /// splices into an owned `String` and installs a **new** `Arc`, so a
    /// snapshot taken before the edit keeps the exact bytes it was given.
    /// That, and not a lock, is what lets an in-flight request finish against
    /// the revision it started on while the editor keeps typing — and it is
    /// why `text` and `line_index` must only ever be replaced together (see
    /// the type-level invariant on [`DocumentState`]).
    pub text: Arc<str>,
    /// The client's Unicode text or the selected file's decoded text, when it
    /// differs from `text` — only for an old-Mac / mixed document handed out
    /// by `read_document`. This is not original file bytes.
    /// Read it via [`DocumentState::raw`] for anything that must see the real
    /// terminators: the W118 line-ending lint and the formatter (whose output
    /// EOL and whose replace range are both computed from the real document).
    pub raw_text: Option<Arc<str>>,
    /// Exact selected saved bytes, retained only by closed-source reads.
    pub saved_source_bytes: Option<Arc<[u8]>>,
    /// Persisted line-start index for `text`, built with the **LSP** EOL model
    /// ([`tcl_lexer::LineIndex::new_lsp`]) so the server's `(line, character)`
    /// coordinates match the client's (`\n`, `\r\n`, and lone `\r` all break a
    /// line). Kept in lock-step with `text`: every mutation of `text` rebuilds
    /// this alongside it (see [`crate::apply_content_changes`]).
    pub line_index: tcl_lexer::LineIndex,
    /// Whether `text` contains a bare `\r` — [`tcl_lexer::LineIndex::contains_bare_cr`]
    /// at the last point `line_index` was rebuilt from scratch. `did_change`
    /// uses this to decide whether [`tcl_lexer::LineIndex::apply_edit`] remains
    /// sound for the next incremental edit (see [`crate::apply_content_changes`]).
    pub has_bare_cr: bool,
    /// Byte-level decoding evidence from the selected closed-file read, or
    /// a backing file that decoded to this exact buffer at `didOpen`. The
    /// report describes the pre-normalisation decoded text returned by `raw`,
    /// not original-byte identity for the analysis view. It is cleared by an
    /// edit: LSP carries text, not source bytes, so an edited buffer must not
    /// inherit a verdict about an older on-disk version.
    pub decode_report: Option<tcl_source_store::source_decode::DecodeReport>,
    /// Dialect resolved for this document revision.
    pub dialect: String,
    /// The LSP `languageId` the client opened this document with (empty
    /// for documents materialised from disk by the folder scan).  Retained
    /// so a later dialect change — `workspace/didChangeConfiguration` from
    /// `tclLsp.selectDialect` — can re-resolve the document's dialect with
    /// the same precedence `dialect_for_open` applied at `didOpen` (an
    /// explicit language id still wins over the new session default).
    pub language_id: String,
    /// Monotonic local revision.  Incremented before each
    /// asynchronous analyser run so stale workers cannot publish
    /// analysis/cache state for an older edit.
    pub revision: u64,
    /// Last LSP document version reported by the client.  Forwarded
    /// with published diagnostics so clients can discard obsolete
    /// diagnostics if messages arrive out of order.
    pub version: Option<i32>,
    /// The backing file was deleted on disk while this buffer stayed open —
    /// an out-of-band `mv`/`rm`/branch switch, for which no editor sends a
    /// `didClose`.
    ///
    /// The buffer keeps working (its own diagnostics, hover, symbols all still
    /// resolve from `text`), but it stops contributing to the **cross-document**
    /// workspace index: the path it claims no longer exists, so leaving it
    /// indexed duplicates every proc of the file it was renamed to and sends
    /// go-to-definition to a path the editor cannot open.  Cleared when the
    /// path comes back (`didOpen`, a save, or a watched `CREATED`/`CHANGED`).
    pub backing_file_deleted: bool,
    /// The document is a read-only view of code outside the workspace — a Git
    /// revision or a merge-request diff, on a scheme the client listed in
    /// `initializationOptions.viewOnlySchemes`. Fixed at `didOpen`.
    ///
    /// It is analysed for its own providers (semantic tokens, hover) exactly
    /// like an orphaned buffer, and like one it never joins the cross-document
    /// index or the Salsa project: an old revision's procs must not resolve,
    /// or widen the arity of, calls in the workspace's own files.
    pub view_only: bool,
    /// How far deferred publication has caught up with this exact live
    /// revision. Semantic tokens need the Salsa boundary; cross-document
    /// providers need the indexed boundary.
    pub publication: DocumentPublication,
    /// Monotonic request to re-resolve `dialect` from the current language id,
    /// text hints, folder settings, and session default. A later edit carries
    /// an unresolved generation forward instead of losing the earlier change.
    pub dialect_resolution_generation: u64,
    /// Last [`Self::dialect_resolution_generation`] resolved against this
    /// exact document revision. Inequality is the persistent dirty bit; using
    /// a generation prevents two racing configuration changes from clearing
    /// each other's work.
    pub resolved_dialect_generation: u64,
}

/// Publication stages for a live source revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentPublication {
    /// The live buffer is authoritative, but Salsa still names an older source.
    Pending,
    /// Salsa names these live bytes; the workspace index is still catching up.
    Salsa,
    /// Salsa and the workspace-index view both name this live revision.
    Indexed,
}

impl DocumentPublication {
    fn salsa_ready(self) -> bool {
        self != Self::Pending
    }

    /// Whether the workspace index has published this source revision.
    #[must_use]
    pub fn indexed(self) -> bool {
        self == Self::Indexed
    }
}

/// The publication stage a document reader requires.
#[derive(Clone, Copy)]
pub enum DocumentReadiness {
    /// The current live bytes have reached Salsa. This is sufficient for the
    /// semantic-token bounded-enrichment/coarse-fallback pipeline.
    Salsa,
    /// Salsa and every derived cross-document index view are current.
    Indexed,
}

impl DocumentReadiness {
    /// Whether this document has reached the requested stage.
    #[must_use]
    pub fn is_ready<T>(self, doc: &DocumentState<T>) -> bool {
        match self {
            Self::Salsa => doc.publication.salsa_ready(),
            Self::Indexed => doc.publication.indexed(),
        }
    }
}

impl<Dependencies> DocumentState<Dependencies> {
    /// Materialise a closed snapshot from one admitted read. Retain the saved
    /// bytes and decoding evidence before normalising line ends for analysis.
    #[must_use]
    pub fn from_saved_source(
        text: String,
        dialect: String,
        bytes: Vec<u8>,
        decode_report: tcl_source_store::source_decode::DecodeReport,
        admission: Arc<DocumentPathAdmission>,
    ) -> Self {
        let mut document = Self::new(text, dialect).with_path_admission(admission);
        document.decode_report = Some(decode_report);
        document.saved_source_bytes = Some(bytes.into());
        document.normalised_for_analysis()
    }

    /// Create a closed-source snapshot with an index matching its decoded text.
    #[must_use]
    pub fn new(text: String, dialect: String) -> Self {
        Self::create(text, dialect, None)
    }

    /// Create an open-buffer snapshot at the supplied editor version.
    #[must_use]
    pub fn with_version(text: String, dialect: String, version: i32) -> Self {
        Self::create(text, dialect, Some(version))
    }

    fn create(text: String, dialect: String, version: Option<i32>) -> Self {
        let line_index = tcl_lexer::LineIndex::new_lsp(&text);
        let has_bare_cr = tcl_lexer::LineIndex::contains_bare_cr(&text);
        Self {
            path_admission: None,
            orphan_command_dependencies: None,
            text: text.into(),
            raw_text: None,
            saved_source_bytes: None,
            line_index,
            has_bare_cr,
            decode_report: None,
            dialect,
            language_id: String::new(),
            revision: 0,
            version,
            backing_file_deleted: false,
            view_only: false,
            publication: DocumentPublication::Indexed,
            dialect_resolution_generation: 0,
            resolved_dialect_generation: 0,
        }
    }

    /// Associate the source snapshot with its checked document path.
    #[must_use]
    pub fn with_path_admission(mut self, admission: Arc<DocumentPathAdmission>) -> Self {
        self.path_admission = Some(admission);
        self
    }

    /// Record the LSP `languageId` the document was opened with (builder
    /// form, so the existing constructors stay two-argument).
    #[must_use]
    pub fn with_language_id(mut self, language_id: String) -> Self {
        self.language_id = language_id;
        self
    }

    /// Set the editor-supplied read-only view status.
    #[must_use]
    pub fn with_view_only(mut self, view_only: bool) -> Self {
        self.view_only = view_only;
        self
    }

    /// Whether this buffer is kept out of the cross-document index and the
    /// Salsa project: an orphan ([`Self::backing_file_deleted`]) or a view
    /// ([`Self::view_only`]).
    #[must_use]
    pub fn outside_index(&self) -> bool {
        self.backing_file_deleted || self.view_only
    }

    /// Record that the source revision still needs publication.
    #[must_use]
    pub fn with_publication_pending(mut self) -> Self {
        self.publication = DocumentPublication::Pending;
        self
    }

    /// The pre-normalisation Unicode text — `text` unless this snapshot has
    /// been normalised for analysis, in which case it is in `raw_text`.
    /// For a closed file this is decoded text, not original file bytes.
    #[must_use]
    pub fn raw(&self) -> &str {
        self.raw_text.as_deref().unwrap_or(&self.text)
    }

    /// Collect distinct checked saved sources retained by the snapshots.
    #[must_use]
    pub fn saved_source_inputs<'a>(
        snapshots: impl IntoIterator<Item = &'a Self>,
    ) -> Vec<(&'a DocumentPathAdmission, &'a [u8])>
    where
        Dependencies: 'a,
    {
        let mut retained: Vec<(&Arc<DocumentPathAdmission>, &Arc<[u8]>)> = Vec::new();
        for snapshot in snapshots {
            let (Some(admission), Some(bytes)) = (
                snapshot.path_admission.as_ref(),
                snapshot.saved_source_bytes.as_ref(),
            ) else {
                continue;
            };
            if !retained.iter().any(|(selected, image)| {
                Arc::ptr_eq(selected, admission) && Arc::ptr_eq(image, bytes)
            }) {
                retained.push((admission, bytes));
            }
        }
        retained
            .into_iter()
            .map(|(admission, bytes)| (admission.as_ref(), bytes.as_ref()))
            .collect()
    }

    /// Rewrite `text` into its analysis form, keeping the client's bytes in
    /// `raw_text`.  A no-op for the overwhelmingly common LF / CRLF document
    /// (`has_bare_cr` is already known, so this costs one branch); only an
    /// old-Mac / mixed buffer allocates.
    #[must_use]
    pub fn normalised_for_analysis(mut self) -> Self {
        if !self.has_bare_cr || self.raw_text.is_some() {
            return self;
        }
        let normalised: Arc<str> = tcl_lexer::normalise_lone_cr(&self.text).into_owned().into();
        self.raw_text = Some(std::mem::replace(&mut self.text, normalised));
        self
    }

    /// Record an editor-provided version and invalidate the previous publication.
    pub fn bump_revision(&mut self, version: i32) {
        self.revision = self.revision.saturating_add(1);
        self.version = Some(version);
        self.publication = DocumentPublication::Pending;
    }

    /// Invalidate derived state without changing the editor's text version.
    /// A dialect-only change is still a new analysis generation: diagnostics
    /// and index workers captured under the previous dialect must fail their
    /// revision currency check before they can publish.
    pub fn bump_analysis_generation(&mut self) {
        self.revision = self.revision.saturating_add(1);
        self.publication = DocumentPublication::Pending;
    }

    #[must_use]
    pub fn matches_open_publication(&self, text: &str, dialect: &str, version: i32) -> bool {
        self.version == Some(version)
            && self.text.as_ref() == text
            && self.dialect.as_str() == dialect
            && !self.backing_file_deleted
    }

    #[must_use]
    pub fn matches_live_publication(&self, text: &str, dialect: &str, revision: u64) -> bool {
        self.revision == revision
            && self.text.as_ref() == text
            && self.dialect.as_str() == dialect
            && !self.backing_file_deleted
    }

    /// Whether these bytes still identify this live revision, including an
    /// open buffer whose backing path has been deleted. Orphaned buffers keep
    /// serving local providers even though they have no workspace-index view.
    #[must_use]
    pub fn matches_live_source_publication(
        &self,
        text: &str,
        dialect: &str,
        revision: u64,
    ) -> bool {
        self.revision == revision && self.text.as_ref() == text && self.dialect.as_str() == dialect
    }

    /// Keep a dialect resolution request pending until it reaches this revision.
    pub fn mark_dialect_resolution_dirty(&mut self) {
        self.dialect_resolution_generation = self.dialect_resolution_generation.saturating_add(1);
    }

    #[must_use]
    pub fn dialect_resolution_pending(&self) -> bool {
        self.dialect_resolution_generation != self.resolved_dialect_generation
    }

    /// Install one ordered editor change batch and return the resulting revision.
    pub fn apply_document_content_changes(
        &mut self,
        changes: &[TextDocumentContentChangeEvent],
        path_admission: &Arc<DocumentPathAdmission>,
        change_version: i32,
    ) -> (Arc<str>, String, String, u64, bool) {
        if self.path_admission.is_none() {
            self.path_admission = Some(Arc::clone(path_admission));
        }
        // Prepare the next immutable buffer and its coordinate index together.
        let mut index = std::mem::replace(&mut self.line_index, tcl_lexer::LineIndex::new(""));
        let mut has_bare_cr = self.has_bare_cr;
        let original = self
            .raw_text
            .take()
            .unwrap_or_else(|| Arc::clone(&self.text));
        let (text, dialect_hint_may_have_changed) = crate::apply_content_changes(
            original,
            &mut index,
            &mut has_bare_cr,
            changes,
            self.language_id == "tcl",
        );
        // `text` and `line_index` are installed together — the snapshot
        // invariant on `DocumentState`: no reader may ever pair text from
        // this revision with an index from the previous one.
        let index_needs_seed = self.publication != DocumentPublication::Indexed;
        self.text = Arc::clone(&text);
        self.line_index = index;
        self.has_bare_cr = has_bare_cr;
        // The client supplied text for this revision, not the on-disk
        // bytes that established the old report. Do not carry an encoding
        // verdict across even a no-op-looking edit.
        self.decode_report = None;
        self.saved_source_bytes = None;
        if dialect_hint_may_have_changed {
            // Persist this across deferred publication. If a later edit
            // supersedes this handler, that authoritative handler must
            // still resolve the combined buffer's hint.
            self.mark_dialect_resolution_dirty();
        }
        self.bump_revision(change_version);
        let dialect = self.dialect.clone();
        let language_id = self.language_id.clone();
        let revision = self.revision;
        (text, dialect, language_id, revision, index_needs_seed)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ls_types::{Position, Range, TextDocumentContentChangeEvent};
    use tcl_source_store::MemoryStore;

    use super::{DocumentPathAdmission, DocumentReadiness, DocumentState};

    #[test]
    fn editing_normalised_snapshot_preserves_client_line_endings() {
        let uri = "untitled:scratch.tcl".parse().unwrap();
        let admission =
            Arc::new(DocumentPathAdmission::capture(&uri, &MemoryStore::default()).unwrap());
        let mut document =
            DocumentState::<()>::with_version("first\rsecond".into(), "tcl".into(), 3)
                .normalised_for_analysis();

        let change = TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(1, 0), Position::new(1, 6))),
            range_length: None,
            text: "edited".into(),
        };
        let (text, _, _, revision, _) =
            document.apply_document_content_changes(&[change], &admission, 4);

        assert_eq!(text.as_ref(), "first\redited");
        assert_eq!(document.raw(), text.as_ref());
        assert_eq!(document.version, Some(4));
        assert!(document.matches_live_source_publication(&text, "tcl", revision));
        assert!(!DocumentReadiness::Salsa.is_ready(&document));
    }
}
