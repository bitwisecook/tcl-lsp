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

use tcl_lsp_diagnostics::closed_badges::ClosedDiagnosticGeneration;

use super::*;

const BADGE_CAP: usize = 512;

fn closed_delivery<'a>(
    backend: &'a Backend,
    uri: &'a Uri,
    generation: ClosedDiagnosticGeneration,
) -> DeliveryCtx<'a> {
    DeliveryCtx {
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
        closed_diagnostic_badges: &backend.closed_diagnostic_badges,
        source: "",
        pack_seq: 0,
        pack_set: None,
        registry: None,
        spec_packs: None,
        uri,
        currency: DiagCurrency::ClosedFromDisk(generation),
        version: None,
        client_supports_pull: false,
    }
}

async fn badged_uris(backend: &Backend, changed: &[Uri]) -> Vec<Uri> {
    let cache = backend.pull_diag_cache.lock().await;
    Backend::watched_closed_badge_uris(&cache, &[], changed, &HashSet::new()).1
}

/// Browse beyond the cap and retain precisely the most recent badge reports
/// and their closed-run generations.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closed_diag_badge_cache_is_capped() {
    let backend = test_backend();
    let uris = (0..BADGE_CAP + 64)
        .map(|i| Uri::from_str(&format!("file:///browse/f{i}.tcl")).unwrap())
        .collect::<Vec<_>>();
    let mut generations = Vec::new();
    for uri in &uris {
        let generation = backend.closed_diagnostic_badges.next_generation(uri).await;
        let delivered = closed_delivery(&backend, uri, generation)
            .delivered_non_tcl_report(Vec::new())
            .await;
        assert!(delivered.is_some());
        generations.push(generation);
        backend.record_closed_diag_badge(uri).await;
    }

    let retained = &uris[64..];
    assert_eq!(
        badged_uris(&backend, &uris).await.as_slice(),
        retained,
        "only the most recent badge records should be kept",
    );
    for (i, (uri, generation)) in uris.iter().zip(generations).enumerate() {
        assert_eq!(
            backend
                .closed_diagnostic_badges
                .is_current(uri, generation)
                .await,
            i >= 64,
            "closed-run generations share the lifetime of the badge record for {uri:?}",
        );
    }
}

/// A formerly closed badge record survives the eviction sweep if the
/// document has reopened in the meantime.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closed_diag_badge_cap_spares_reopened_documents() {
    let backend = test_backend();
    let reopened = Uri::from_str("file:///browse/reopened.tcl").unwrap();
    let generation = backend
        .closed_diagnostic_badges
        .next_generation(&reopened)
        .await;
    let delivered = closed_delivery(&backend, &reopened, generation)
        .delivered_non_tcl_report(Vec::new())
        .await;
    assert!(delivered.is_some());
    backend.record_closed_diag_badge(&reopened).await;
    backend.session.documents.lock("test").await.insert(
        reopened.clone(),
        DocumentState::new("set x 1\n".to_owned(), "tcl8.6".to_owned()),
    );
    for i in 0..BADGE_CAP {
        let uri = Uri::from_str(&format!("file:///browse/g{i}.tcl")).unwrap();
        backend.record_closed_diag_badge(&uri).await;
    }

    let expected = std::slice::from_ref(&reopened);
    assert_eq!(
        badged_uris(&backend, expected).await.as_slice(),
        expected,
        "an open document's cache entry must survive the closed-badge sweep",
    );
}

/// A closed run superseded by a newer refresh cannot deliver stale diagnostics.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_closed_run_does_not_publish() {
    let backend = test_backend();
    let uri = Uri::from_str("file:///gen.tcl").unwrap();
    let stale = backend.closed_diagnostic_badges.next_generation(&uri).await;
    let current = backend.closed_diagnostic_badges.next_generation(&uri).await;
    let expected = std::slice::from_ref(&uri);
    let diag = vec![tower_lsp_server::ls_types::Diagnostic::default()];

    let delivered = closed_delivery(&backend, &uri, stale)
        .delivered_non_tcl_report(diag.clone())
        .await;
    assert!(delivered.is_none());
    assert!(
        badged_uris(&backend, expected).await.is_empty(),
        "a superseded closed run must not publish",
    );

    let delivered = closed_delivery(&backend, &uri, current)
        .delivered_non_tcl_report(diag)
        .await;
    assert!(delivered.is_some());
    assert_eq!(
        badged_uris(&backend, expected).await.as_slice(),
        expected,
        "the latest closed run publishes",
    );
}
