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

//! Host services used by document-local requests.

use std::future::Future;
use std::sync::Arc;

use ls_types::Uri;
use tcl_diagnostics::analyser::AnalysisResult;

use crate::serve_error::ServeResult;

/// The normalised source and resolved dialect from one document snapshot.
pub struct LocalDocumentSource {
    pub text: Arc<str>,
    pub dialect: String,
}

/// Configuration, source admission and analysis for document-local requests.
pub trait DocumentRequestHost: Sync {
    /// Resolve the live feature setting for this URI, including folder overrides.
    fn feature_enabled(&self, feature: &str, uri: &Uri) -> impl Future<Output = bool> + Send;

    /// Read a source once its database revision is ready, independently of workspace indexing.
    fn read_local_document(
        &self,
        uri: &Uri,
    ) -> impl Future<Output = ServeResult<Option<LocalDocumentSource>>> + Send;

    /// Resolve analysis for the captured source and dialect.
    fn analysis_for(
        &self,
        uri: &Uri,
        source: &LocalDocumentSource,
    ) -> impl Future<Output = ServeResult<Arc<AnalysisResult>>> + Send;
}
