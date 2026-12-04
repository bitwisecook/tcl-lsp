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

//! Memoised reads of one document from the query database.

use super::super::Backend;
use std::sync::Arc;

use ls_types::Uri;

impl Backend {
    // A sidecar invalidation can strand an otherwise valid Salsa snapshot.
    // Capture its published revision before opening the database read.
    pub(in super::super) async fn db_file_analysis_handle(
        &self,
        uri: &Uri,
    ) -> Option<crate::rt::JoinHandle<Option<Arc<tcl_compiler::analyser::AnalysisResult>>>> {
        let revision = self
            .session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()?;
        self.session
            .database
            .db_file_analysis_handle(uri, revision)
            .await
    }

    // A sidecar invalidation can strand an otherwise valid Salsa snapshot.
    // Capture its published revision before opening the database read.
    pub(in super::super) async fn db_compilation_unit_handle(
        &self,
        uri: &Uri,
    ) -> Option<crate::rt::JoinHandle<Option<Arc<tcl_compiler::compilation_unit::CompilationUnit>>>>
    {
        let revision = self
            .session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()?;
        self.session
            .database
            .db_compilation_unit_handle(uri, revision)
            .await
    }

    // A sidecar invalidation can strand an otherwise valid Salsa snapshot.
    // Capture its published revision before opening the database read.
    pub(in super::super) async fn db_semantic_tokens(
        &self,
        uri: &Uri,
    ) -> Option<crate::rt::JoinHandle<Option<tcl_ide_tokens::SemanticTokens>>> {
        let revision = self
            .session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .published_revision()?;
        self.session
            .database
            .db_semantic_tokens(uri, revision)
            .await
    }

    /// Read the memoised `AnalysisResult` for `uri` from the query database, if
    /// the document has a `SourceFile` input.  Returns the shared `Arc` so the
    /// caller can move a refcounted handle into a `spawn_blocking` worker (and
    /// deref it there) rather than paying an O(file) deep copy per feature
    /// request.  `None` when there is no input (the caller analyses fresh) or a
    /// concurrent edit cancelled the read.
    pub(in super::super) async fn cached_analysis(
        &self,
        uri: &Uri,
    ) -> Option<Arc<tcl_compiler::analyser::AnalysisResult>> {
        self.db_file_analysis_handle(uri)
            .await?
            .await
            .ok()
            .flatten()
    }
}
