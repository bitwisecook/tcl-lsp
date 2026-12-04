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

//! Text synchronisation invariants.

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn did_change_on_unopened_document_is_dropped() {
    // Notification handlers run concurrently, so a
    // `didChange` can be processed before its `didOpen` or after its
    // `didClose`. It must NOT resurrect/create a phantom document.
    let backend = test_backend();
    let uri = Uri::from_str("file:///phantom.tcl").unwrap();
    backend
        .did_change(DidChangeTextDocumentParams {
            text_document: tower_lsp_server::ls_types::VersionedTextDocumentIdentifier {
                uri: uri.clone(),
                version: 5,
            },
            content_changes: vec![tower_lsp_server::ls_types::TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "set y 2\n".to_owned(),
            }],
        })
        .await;
    assert!(
        !backend
            .session
            .documents
            .lock("test")
            .await
            .contains_key(&uri),
        "did_change on an unopened URI must not create a document",
    );
}
