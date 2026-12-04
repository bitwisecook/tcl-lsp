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

//! Document snapshots at the publication boundary requested by a provider.

use std::{path::Path, sync::Arc};

use ls_types::Uri;
use tcl_lsp_session::document_store::DocumentStore;
use tcl_lsp_session::live_publication::LivePublication;
use tcl_lsp_session::request_admission::await_outside_request_admission;
use tcl_lsp_session::rt;
use tcl_lsp_session::vfs::SourceStore;

use crate::document_state::{DocumentReadiness, DocumentState};
use crate::path_admission::{
    DocumentPathAdmission, DocumentPathUnavailable, source_read_is_absent,
};

/// Read and normalise the live source once this revision has reached the
/// requested publication stage. Return absence when the URI is no longer open.
///
/// # Errors
/// Returns the path admission failure if the retained source no longer owns the URI.
pub async fn read_open_document<D: Clone + Send + Sync>(
    documents: &DocumentStore<DocumentState<D>>,
    publication: &LivePublication,
    store: &dyn SourceStore,
    url: &Uri,
    path_admission: &Arc<DocumentPathAdmission>,
    readiness: DocumentReadiness,
) -> Result<Option<DocumentState<D>>, DocumentPathUnavailable> {
    // A document-sync notification publishes the shadow buffer first and
    // shared derived stores second so it can release the global request
    // barrier before a contended store. Preserve revision
    // consistency by waiting only requests for this URI until the store
    // tier their provider needs has caught up.
    loop {
        let advanced = publication.subscribe_progress();
        tokio::pin!(advanced);
        advanced.as_mut().enable();
        let doc = {
            let docs = documents.lock("read_document").await;
            docs.get(url).cloned()
        };
        match doc {
            Some(doc) if readiness.is_ready(&doc) => {
                let admission = doc.path_admission.as_ref().unwrap_or(path_admission);
                admission.check_for(url, store)?;
                let admission = Arc::clone(admission);
                return Ok(Some(
                    doc.with_path_admission(admission).normalised_for_analysis(),
                ));
            }
            Some(_) => {
                await_outside_request_admission(advanced).await;
            }
            None => return Ok(None),
        }
    }
}

/// Failure to read the bytes selected by a saved document's admission.
#[derive(Debug)]
pub enum SavedSourceReadError {
    /// The selected source no longer owns the URI.
    Admission(DocumentPathUnavailable),
    /// The provider could not read the selected source.
    Read(std::io::Error),
    /// The blocking source worker did not return a result.
    Worker,
}

/// Read the currently admitted path on the blocking worker. A missing
/// source counts as absent only while the receipt still owns the URI.
///
/// # Errors
/// Returns a source admission, read or worker error for an unavailable source.
pub async fn read_admitted_saved_bytes(
    store: &Arc<dyn SourceStore>,
    uri: &Uri,
    admission: &DocumentPathAdmission,
) -> Result<Option<Vec<u8>>, SavedSourceReadError> {
    let Some(path) = admission.path().map(Path::to_path_buf) else {
        return Ok(None);
    };
    // Through the shared decoder, not `read_to_string`: a closed file with
    // one ill-formed byte must still resolve its spans rather than vanish
    // from cross-document navigation.
    let read_store = Arc::clone(store);
    let selected_path = path.clone();
    match rt::spawn_blocking(move || read_store.read(&path)).await {
        Ok(Ok(source)) => Ok(Some(source)),
        Ok(Err(cause)) if source_read_is_absent(store.as_ref(), &selected_path, &cause) => {
            admission
                .check_for(uri, store.as_ref())
                .map_err(SavedSourceReadError::Admission)?;
            Ok(None)
        }
        Ok(Err(cause)) => Err(SavedSourceReadError::Read(cause)),
        Err(_) => Err(SavedSourceReadError::Worker),
    }
}
