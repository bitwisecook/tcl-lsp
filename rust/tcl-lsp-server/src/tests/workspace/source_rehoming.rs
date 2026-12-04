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

//! Source rehoming snapshot lock ordering.

use super::*;

/// A closed-file rehoming snapshot must release
/// the global document map before waiting for Salsa and must reject the
/// captured disk source if the editor opens the URI in that interval.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rehoming_snapshot_releases_documents_and_rechecks_open_1854() {
    let backend = Arc::new(test_backend());
    let uri = Uri::from_str("file:///rehoming-snapshot-1854.tcl").unwrap();
    backend
        .db_set_source(&uri, "proc disk {} {}\n", "tcl8.6".to_owned())
        .await
        .unwrap();

    let database = backend.session.database.db.lock().await;
    let snapshot = crate::rt::spawn({
        let backend = Arc::clone(&backend);
        let uri = uri.clone();
        async move { backend.rehoming_document_snapshot(&uri).await }
    });
    crate::rt::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if backend
                .session
                .database
                .db
                .contention()
                .contains("1 queued waiter")
            {
                break;
            }
            crate::rt::yield_now().await;
        }
    })
    .await
    .expect("the rehoming snapshot must reach the held Salsa database");
    let mut documents = crate::rt::timeout(
        std::time::Duration::from_millis(500),
        backend.session.documents.lock("rehoming-review"),
    )
    .await
    .expect("a rehoming Salsa wait retained the global document map");
    documents.insert(
        uri.clone(),
        DocumentState::with_version("proc live {} {}\n".to_owned(), "tcl8.6".to_owned(), 1),
    );
    drop(documents);
    drop(database);

    assert!(matches!(
        snapshot.await.expect("snapshot task panicked").unwrap(),
        RehomingDocumentSnapshot::Pending
    ));
}
