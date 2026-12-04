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

//! Snapshot-drain intent shared by live and disk publication.

use super::*;

/// A stream of overlapping request snapshots
/// must not keep a live source publication short of Salsa forever. Once a
/// publisher announces drain intent, later snapshot requests queue; the
/// finite pre-existing set retires and the writer runs before readers are
/// admitted again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_publication_intent_stops_new_snapshots_until_drain_1854() {
    let backend = Arc::new(test_backend());
    let uri = Uri::from_str("file:///snapshot-drain-1854.tcl").unwrap();
    let old_text = "set value old\n";
    let live_text = "set value current\n";
    backend
        .db_set_source(&uri, old_text, "tcl8.6".to_owned())
        .await
        .unwrap();
    backend.session.documents.lock("test").await.insert(
        uri.clone(),
        DocumentState::with_version(live_text.to_owned(), "tcl8.6".to_owned(), 2)
            .with_language_id("tcl".to_owned())
            .with_publication_pending(),
    );

    let existing = backend
        .session
        .database
        .db
        .snapshot("issue-1854-pre-drain-reader")
        .await;
    let publishing = crate::rt::spawn({
        let backend = Arc::clone(&backend);
        let uri = uri.clone();
        async move {
            backend
                .commit_live_source("test_snapshot_drain", &uri, live_text, "tcl8.6", 0, false)
                .await
                .unwrap()
        }
    });
    let store = &backend.session.database.db;
    crate::rt::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let drains = {
                let database = store.lock().await;
                store
                    .snapshot_from(&database, "issue-1854-admission-probe")
                    .is_none()
            };
            if drains {
                break;
            }
            crate::rt::yield_now().await;
        }
    })
    .await
    .expect("the live publisher must establish drain intent");

    let database = crate::rt::timeout(
        std::time::Duration::from_secs(5),
        backend.session.database.db.lock(),
    )
    .await
    .expect("the test must briefly win transient database contention");
    crate::rt::sleep(std::time::Duration::from_millis(25)).await;
    assert!(
        store
            .snapshot_from(&database, "issue-1854-during-contention")
            .is_none(),
        "transient database contention must not reopen the snapshot stream",
    );
    drop(database);

    let mut later_reader = crate::rt::spawn({
        let backend = Arc::clone(&backend);
        async move {
            backend
                .session
                .database
                .db
                .snapshot("issue-1854-post-drain-reader")
                .await
        }
    });
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(100), &mut later_reader)
            .await
            .is_err(),
        "a later reader must queue instead of extending the snapshot stream",
    );

    drop(existing);
    assert!(
        crate::rt::timeout(std::time::Duration::from_secs(5), publishing)
            .await
            .expect("publication must finish as soon as the old reader retires")
            .expect("the publication task must not panic"),
        "the current live source must publish",
    );
    let later = crate::rt::timeout(std::time::Duration::from_secs(5), later_reader)
        .await
        .expect("queued readers must resume after publication")
        .expect("the reader task must not panic");
    drop(later);

    let db = backend.session.database.db.lock().await;
    let files = backend.session.database.db_files.lock().await;
    assert_eq!(
        files.get(&uri).map(|file| file.text(&*db).as_str()),
        Some(live_text),
        "the writer must run between the old and later snapshots",
    );
}
