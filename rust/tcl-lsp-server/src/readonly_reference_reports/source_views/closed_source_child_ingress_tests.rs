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

use super::*;

#[tokio::test]
async fn refused_closed_source_child_path_creates_no_publication() {
    let backend = crate::tests::test_backend();
    let uri: Uri = "file:///source-%FF.tcl".parse().unwrap();
    assert!(matches!(
        backend.source_child_document_snapshot(&uri).await,
        Err(crate::DocumentSourceUnavailable::Admission(
            crate::documents::DocumentPathUnavailable::Path { .. }
        ))
    ));
    assert!(
        !backend
            .session
            .database
            .db_files
            .lock()
            .await
            .contains_key(&uri)
    );
    assert!(
        !backend
            .source_path_admissions
            .lock()
            .unwrap()
            .contains_key(&uri)
    );
    assert!(
        !backend
            .session
            .workspace
            .workspace_index
            .read()
            .await
            .contains_document(uri.as_str())
    );
}
