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

//! Host wiring for document path admission.

use tcl_lsp_documents::path_admission::{self, DocumentPathAdmission};

use super::DocumentSourceResult;
use crate::{Arc, Backend, Uri};

impl Backend {
    pub(in super::super) async fn document_path_admission(
        &self,
        uri: &Uri,
    ) -> DocumentSourceResult<Arc<DocumentPathAdmission>> {
        path_admission::document_path_admission(
            &self.session.documents,
            &self.session.database,
            &self.source_path_admissions,
            self.session.store.as_ref(),
            uri,
        )
        .await
        .map_err(Into::into)
    }
}
