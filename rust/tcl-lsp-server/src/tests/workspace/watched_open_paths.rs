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

//! Watched deletes and creates of paths that are open in the editor.

use super::*;

/// A disk notification for an
/// already-live open buffer is a no-op because the editor buffer remains
/// authoritative. It must not retire a contended publisher without
/// starting a replacement, especially when diagnostics cannot repair it.
#[tokio::test]
async fn watched_change_preserves_live_open_publication_currency_1854() {
    let backend = test_backend();
    let uri = Uri::from_str("file:///live-watched-change-1854.tcl").unwrap();
    backend.session.documents.lock("test").await.insert(
        uri.clone(),
        DocumentState::with_version(
            "proc still_pending {} {}\n".to_owned(),
            "tcl8.6".to_owned(),
            1,
        )
        .with_language_id("tcl".to_owned())
        .with_publication_pending(),
    );
    backend.feature_toggles.lock().await.apply(
        serde_json::json!({ "diagnostics": false })
            .as_object()
            .unwrap(),
    );
    let global_before = backend
        .live_publication_generation
        .load(std::sync::atomic::Ordering::Acquire);
    let uri_before = backend.live_publication_uri_generation(&uri);

    backend
        .did_change_watched_files(DidChangeWatchedFilesParams {
            changes: vec![tower_lsp_server::ls_types::FileEvent {
                uri: uri.clone(),
                typ: FileChangeType::CHANGED,
            }],
        })
        .await;

    assert_eq!(
        backend
            .live_publication_generation
            .load(std::sync::atomic::Ordering::Acquire),
        global_before,
        "a no-op open-buffer disk event must not wake every publisher",
    );
    assert_eq!(
        backend.live_publication_uri_generation(&uri),
        uri_before,
        "a no-op open-buffer disk event must not obsolete its publisher",
    );
    let docs = backend.session.documents.lock("test").await;
    let doc = docs.get(&uri).expect("the open buffer remains tracked");
    assert!(!doc.backing_file_deleted);
    assert_eq!(doc.publication, DocumentPublication::Pending);
}
