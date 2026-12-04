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

//! Fair waits behind a contended publication dependency.

use super::*;

/// A disk transaction must join each failed dependency fairly only after
/// releasing both outer gates. This drives one publication through a held
/// database and then a held seed store, while an unrelated live edit proves
/// the second wait does not monopolise foreground publication.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_publication_releases_gate_while_waiting_fairly_1854() {
    let backend = Arc::new(test_backend());
    let uri = Uri::from_str("file:///live-fair-gate-1854.tcl").unwrap();
    let text = "proc current {} {}\n";
    backend.session.documents.lock("test").await.insert(
        uri.clone(),
        DocumentState::with_version(text.to_owned(), "tcl8.6".to_owned(), 1)
            .with_publication_pending(),
    );

    let database = backend.session.database.db.lock().await;
    let publishing = crate::rt::spawn({
        let backend = Arc::clone(&backend);
        let uri = uri.clone();
        async move {
            backend
                .commit_live_source("test_live_fair_gate", &uri, text, "tcl8.6", 0, false)
                .await
                .unwrap()
        }
    });

    let publication = crate::rt::timeout(
        std::time::Duration::from_secs(5),
        backend.live_publication_gate.lock(),
    )
    .await
    .expect("the contended live publisher must release its global gate");
    drop(database);
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(100), async {
            while !publishing.is_finished() {
                crate::rt::yield_now().await;
            }
        })
        .await
        .is_err(),
        "the publisher must reacquire the publication gate before committing",
    );
    drop(publication);
    assert!(
        crate::rt::timeout(std::time::Duration::from_secs(5), publishing)
            .await
            .expect("the live publisher must finish after both locks are released")
            .expect("the live publisher must not panic"),
        "the still-current live source must publish",
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unrelated_invalidation_refreshes_fair_queue_generation_1854() {
    let backend = Arc::new(test_backend());
    let uri = Uri::from_str("file:///fair-queue-a-1854.tcl").unwrap();
    let text = "proc current {} {}\n";
    backend.session.documents.lock("test").await.insert(
        uri.clone(),
        DocumentState::with_version(text.to_owned(), "tcl8.6".to_owned(), 1)
            .with_publication_pending(),
    );
    let generation = backend
        .live_publication_generation
        .load(std::sync::atomic::Ordering::Acquire);
    let mut retry =
        LivePublicationRetry::new(generation, backend.live_publication_uri_generation(&uri));

    // This represents an edit to document B: A's identity remains current,
    // but its captured global generation is now old.
    let unrelated = Uri::from_str("file:///fair-queue-b-1854.tcl").unwrap();
    backend.invalidate_live_publication(std::iter::once(&unrelated));
    {
        let docs = backend.session.documents.lock("test").await;
        assert!(
            docs.get(&uri)
                .is_some_and(|doc| doc.matches_open_publication(text, "tcl8.6", 1)),
            "the unrelated invalidation must not obsolete document A",
        );
    }
    retry.retries = 1023;

    let documents = backend.session.documents.lock("test-held-map").await;
    let joining = crate::rt::spawn({
        let backend = Arc::clone(&backend);
        let uri = uri.clone();
        async move {
            let publication = backend.live_publication_gate.lock().await;
            assert!(
                backend
                    .pause_open_publication(
                        publication,
                        "did_open",
                        &uri,
                        LivePublicationWait::Documents,
                        &mut retry,
                    )
                    .await
                    .is_some(),
                "an unrelated invalidation must preserve the publisher",
            );
        }
    });
    crate::rt::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let (_, waiters) = backend.session.documents.watchdog_snapshot();
            if waiters.iter().any(|waiter| waiter.site == "did_open") {
                break;
            }
            crate::rt::yield_now().await;
        }
    })
    .await
    .expect("the current publisher must rejoin the document map's fair queue");
    drop(documents);
    crate::rt::timeout(std::time::Duration::from_secs(5), joining)
        .await
        .expect("the refreshed fair-queue join must finish")
        .expect("the refreshed fair-queue join must not panic");
}
