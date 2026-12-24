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

//! Snapshot reads of a document at the readiness a provider needs.

use super::{
    DocumentPathAdmission, DocumentReadiness, DocumentSourceResult, DocumentSourceUnavailable,
};
use crate::{Arc, Backend, DocumentState, Uri, vfs};
use tcl_lsp_documents::reads::{self, SavedSourceReadError};
use tcl_lsp_session::document_path::DocumentPath as _;

impl Backend {
    /// A snapshot of `url`'s text, **normalised for analysis**: every lone
    /// `\r` in the open buffer (or the on-disk fallback) is rewritten to `\n`
    /// before the snapshot is handed out, with the client's own bytes kept in
    /// [`DocumentState::raw`].
    ///
    /// Normalisation aligns the providers' line positions with the editor's
    /// LF, CRLF and lone CR boundaries and matches the Tcl channel's default
    /// newline handling.
    /// Only the formatter and the W118 line-ending lint read
    /// [`DocumentState::raw`] instead.
    pub(in super::super) async fn read_document_at(
        &self,
        url: &Uri,
        readiness: DocumentReadiness,
    ) -> DocumentSourceResult<Option<DocumentState>> {
        let path_admission = self.document_path_admission(url).await?;
        self.edits_settled().await;
        if let Some(document) = reads::read_open_document(
            &self.session.documents,
            &self.session.live_publication,
            self.session.store.as_ref(),
            url,
            &path_admission,
            readiness,
        )
        .await?
        {
            return Ok(Some(document));
        }
        // On-disk fallback: files the folder scan indexed but the
        // editor hasn't opened aren't in the open-document map.
        // Read them from disk so cross-document span→range
        // resolution (references / rename / call-hierarchy) can
        // reach their sources.  Non-`file://` URLs and unreadable
        // paths have no fallback read. The actual selected provider path moves
        // into the worker; URI/provider refusal remains distinct from absence.
        let Some(bytes) = self.read_admitted_saved_bytes(url, &path_admission).await? else {
            return Ok(None);
        };
        let (text, decode_report) = tcl_source_store::source_decode::decode_source_as(
            &bytes,
            self.declared_script_encoding(),
        );
        // Dialect uses the selected source and original URI, independently
        // of the provider path's spelling.
        let dialect = self.dialect_for_closed(url, &text).await;
        path_admission.check_for(url, self.session.store.as_ref())?;
        Ok(Some(DocumentState::from_saved_source(
            text,
            dialect,
            bytes,
            decode_report,
            path_admission,
        )))
    }

    /// Read the currently admitted path on the blocking worker. A missing
    /// source counts as absent only while the receipt still owns the URI.
    pub(in super::super) async fn read_admitted_saved_bytes(
        &self,
        uri: &Uri,
        admission: &DocumentPathAdmission,
    ) -> DocumentSourceResult<Option<Vec<u8>>> {
        reads::read_admitted_saved_bytes(&self.session.store, uri, admission)
            .await
            .map_err(|error| match error {
                SavedSourceReadError::Admission(error) => error.into(),
                SavedSourceReadError::Read(cause) => DocumentSourceUnavailable::Read {
                    uri: uri.clone(),
                    cause: Arc::new(cause),
                },
                SavedSourceReadError::Worker => {
                    DocumentSourceUnavailable::Worker { uri: uri.clone() }
                }
            })
    }

    /// Read a document only after its Salsa source **and** workspace-index view
    /// are current. This is the ordinary provider boundary: navigation and
    /// workspace-aware analysis must not observe the deliberately empty index
    /// slot between `didOpen` retirement and live re-indexing.
    pub(in super::super) async fn read_document(
        &self,
        url: &Uri,
    ) -> DocumentSourceResult<Option<DocumentState>> {
        self.read_document_at(url, DocumentReadiness::Indexed).await
    }

    /// The position a symbol query at `position` in `url` asks about.
    pub(in super::super) async fn symbol_position(
        &self,
        url: &Uri,
        position: tower_lsp_server::ls_types::Position,
    ) -> DocumentSourceResult<tower_lsp_server::ls_types::Position> {
        Ok(self.read_document(url).await?.map_or(position, |document| {
            tcl_lsp_session::positions::symbol_position(&document.text, position)
        }))
    }

    /// Read the current live bytes once their matching Salsa source exists.
    ///
    /// Formatting, folding, outlines, linked editing, and selection ranges are
    /// document-local operations. They must not inherit the independent
    /// workspace-index barrier, which can remain pending while a cold large
    /// file's first index analysis runs.
    pub(in super::super) async fn read_local_document(
        &self,
        url: &Uri,
    ) -> DocumentSourceResult<Option<DocumentState>> {
        self.read_document_at(url, DocumentReadiness::Salsa).await
    }

    /// Read the current document as soon as its matching Salsa source exists.
    ///
    /// Semantic tokens do not consume the workspace index. Their enriched
    /// Salsa read is explicitly raced against a small budget and falls back to
    /// lexical tokens over this returned text. Making them wait for the
    /// independent whole-file index seed defeats that fast path on cold large
    /// files.
    pub(in super::super) async fn read_document_for_semantic_tokens(
        &self,
        url: &Uri,
    ) -> DocumentSourceResult<Option<DocumentState>> {
        self.read_document_at(url, DocumentReadiness::Salsa).await
    }

    /// Return byte-level decoding evidence only when `text` is exactly the
    /// lossy decoding of `uri`'s current on-disk bytes. LSP synchronisation
    /// transports Unicode text rather than those bytes, so this equality is
    /// the boundary between a fact (safe to diagnose) and a guess (not safe).
    pub(in super::super) async fn decode_report_for_matching_disk_text(
        store: &Arc<dyn vfs::SourceStore>,
        uri: &Uri,
        text: &str,
        encoding: tcl_cmd_core::encoding::ScriptEncoding,
    ) -> Option<tcl_source_store::source_decode::DecodeReport> {
        let path = uri.document_path()?.into_owned();
        let store = Arc::clone(store);
        let (decoded, report) =
            crate::rt::spawn_blocking(move || store.read_source_as(&path, encoding))
                .await
                .ok()?
                .ok()?;
        (decoded == text).then_some(report)
    }
}
