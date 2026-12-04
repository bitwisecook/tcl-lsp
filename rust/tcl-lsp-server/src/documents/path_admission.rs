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

//! Server lookup of the admission paired with a live or published source.

use tcl_lsp_documents::path_admission::DocumentPathAdmission;

use super::{DocumentSourceResult, DocumentSourceUnavailable};
use crate::{Arc, Backend, Uri};

impl Backend {
    pub(in super::super) async fn published_document_path_admission(
        &self,
        uri: &Uri,
    ) -> DocumentSourceResult<Option<Arc<DocumentPathAdmission>>> {
        // Writers update `db_files` and `source_path_admissions` together under
        // `db` and `db_files` (see `debug_assert_published_paths_in_step`), so
        // `db_files` alone yields a consistent pair without waiting on `db`.
        let selected = {
            let files = self.session.database.db_files.lock().await;
            let Some(file) = files.get(uri) else {
                return Ok(None);
            };
            let retained = self
                .source_path_admissions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(uri)
                .cloned()
                .ok_or_else(|| DocumentSourceUnavailable::PublishedPathUnavailable {
                    uri: uri.clone(),
                })?;
            if retained.file != *file {
                return Err(DocumentSourceUnavailable::PublishedPathUnavailable {
                    uri: uri.clone(),
                });
            }
            retained.admission
        };
        selected.check_for(uri, self.session.store.as_ref())?;
        Ok(Some(selected))
    }

    /// Reborrow the URI's retained checked path, validating synthetic inputs
    /// through the same protocol before any source read or cache access.
    pub(in super::super) async fn document_path_admission(
        &self,
        uri: &Uri,
    ) -> DocumentSourceResult<Arc<DocumentPathAdmission>> {
        let checked = DocumentPathAdmission::capture(uri, self.session.store.as_ref())?;
        let retained = self
            .session
            .documents
            .lock("source_path_admission")
            .await
            .get(uri)
            .and_then(|state| state.path_admission.clone());
        if let Some(retained) = retained {
            retained.check_for(uri, self.session.store.as_ref())?;
            return Ok(retained);
        }
        if let Some(published) = self.published_document_path_admission(uri).await? {
            return Ok(published);
        }
        checked.check_for(uri, self.session.store.as_ref())?;
        Ok(Arc::new(checked))
    }
}
