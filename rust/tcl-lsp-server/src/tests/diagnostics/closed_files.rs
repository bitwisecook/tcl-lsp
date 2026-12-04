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

//! Closed-file badges.

use super::*;

/// The closed-file badge cache is bounded.  A closed file keeps its
/// diagnostics, so without a cap browsing a large tree would retain a
/// `Vec<Diagnostic>` per file ever opened for the process's life.  Past
/// [`CLOSED_DIAG_BADGE_CAP`] the least-recently-published
/// closed entry is evicted from both `pull_diag_cache` and `closed_diag_gen`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closed_diag_badge_cache_is_capped() {
    let backend = test_backend();
    let uri_at = |i: usize| Uri::from_str(&format!("file:///browse/f{i}.tcl")).unwrap();
    let total = CLOSED_DIAG_BADGE_CAP + 64;
    for i in 0..total {
        let uri = uri_at(i);
        backend.pull_diag_cache.lock().await.insert(
            uri.clone(),
            PullDiagEntry {
                currency: None,
                result_id: next_pull_diag_result_id(),
                revision: 0,
                diagnostics: Vec::new(),
            },
        );
        backend.closed_diag_gen.lock().await.insert(uri.clone(), 1);
        backend.record_closed_diag_badge(&uri).await;
    }

    let cache = backend.pull_diag_cache.lock().await;
    assert_eq!(
        cache.len(),
        CLOSED_DIAG_BADGE_CAP,
        "the closed-file badge cache must stop at the cap",
    );
    let gens = backend.closed_diag_gen.lock().await;
    assert_eq!(
        gens.len(),
        CLOSED_DIAG_BADGE_CAP,
        "the closed-run generations share the cache entry's lifetime",
    );
    // The oldest badge is gone; the newest is kept (least-recently-published
    // eviction, not arbitrary).
    assert!(!cache.contains_key(&uri_at(0)), "oldest badge evicted");
    assert!(!gens.contains_key(&uri_at(0)), "oldest generation evicted");
    assert!(cache.contains_key(&uri_at(total - 1)), "newest badge kept");
}

/// An **open** document is exempt from the closed-badge cap — its
/// cache entry is owned by the open pipeline and must survive an eviction
/// sweep that happens to reach its URI.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closed_diag_badge_cap_spares_reopened_documents() {
    let backend = test_backend();
    let reopened = Uri::from_str("file:///browse/reopened.tcl").unwrap();
    backend.pull_diag_cache.lock().await.insert(
        reopened.clone(),
        PullDiagEntry {
            currency: None,
            result_id: next_pull_diag_result_id(),
            revision: 0,
            diagnostics: Vec::new(),
        },
    );
    // Queued while closed, then reopened before the cap pushed it out.
    backend.record_closed_diag_badge(&reopened).await;
    backend.session.documents.lock("test").await.insert(
        reopened.clone(),
        DocumentState::new("set x 1\n".to_owned(), "tcl8.6".to_owned()),
    );
    for i in 0..CLOSED_DIAG_BADGE_CAP {
        let uri = Uri::from_str(&format!("file:///browse/g{i}.tcl")).unwrap();
        backend.record_closed_diag_badge(&uri).await;
    }

    assert!(
        backend.pull_diag_cache.lock().await.contains_key(&reopened),
        "an open document's cache entry must survive the closed-badge sweep",
    );
}

/// A closed run whose generation has been superseded by a newer
/// close / watched-change refresh must not publish — so an older run
/// finishing late cannot overwrite the current set with stale diagnostics.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_closed_run_does_not_publish() {
    let backend = test_backend();
    let uri = Uri::from_str("file:///gen.tcl").unwrap();
    // The URI is closed (absent from `documents`); the latest generation is 5.
    backend.closed_diag_gen.lock().await.insert(uri.clone(), 5);

    let diag = vec![tower_lsp_server::ls_types::Diagnostic::default()];
    let ctx = |generation: u64| DeliveryCtx {
        sidecar_revision: backend
            .session
            .fresh_analysis_cache
            .lock()
            .unwrap()
            .revision(),
        inputs_epoch: Some(backend.diag_inputs_epoch()),
        configuration_epoch: backend.diag_inputs_epoch(),
        source_inputs_epoch: Arc::clone(&backend.diag_inputs_epoch),
        source_inputs_gate: Arc::clone(&backend.session.database.analyser_inputs_gate),
        diagnostic_pass: None,
        client: backend.session.client.as_ref(),
        diagnostic_publisher: &backend.diagnostic_publisher,
        documents: &backend.session.documents,
        store: &backend.session.store,
        diag_slots: &backend.diag_slots,
        pull_diag_cache: &backend.pull_diag_cache,
        closed_diag_gen: &backend.closed_diag_gen,
        source: "",
        pack_seq: 0,
        pack_set: None,
        registry: None,
        spec_packs: None,
        uri: &uri,
        currency: DiagCurrency::ClosedFromDisk(generation),
        version: None,
        client_supports_pull: false,
    };

    // A stale run (generation 3 < 5) is dropped.
    ctx(3).deliver_if_current(diag.clone()).await;
    assert!(
        backend.pull_diag_cache.lock().await.get(&uri).is_none(),
        "a superseded closed run must not publish",
    );
    // The current run (generation 5) publishes.
    ctx(5).deliver_if_current(diag).await;
    assert!(
        backend.pull_diag_cache.lock().await.get(&uri).is_some(),
        "the latest closed run publishes",
    );
}
