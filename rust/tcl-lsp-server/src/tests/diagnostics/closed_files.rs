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

//! Closed-run delivery currency.

use super::*;

/// A closed run superseded by a newer refresh cannot deliver stale diagnostics.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_closed_run_does_not_publish() {
    let backend = test_backend();
    let uri = Uri::from_str("file:///gen.tcl").unwrap();
    let stale = backend.closed_diagnostic_badges.next_generation(&uri).await;
    let current = backend.closed_diagnostic_badges.next_generation(&uri).await;
    let delivery = |generation| DeliveryCtx {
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
        uri: &uri,
        currency: DiagCurrency::ClosedFromDisk(generation),
        version: None,
        client_supports_pull: false,
    };
    let diag = vec![tower_lsp_server::ls_types::Diagnostic::default()];

    let stale_receipt = delivery(stale).delivered_non_tcl_report(diag.clone()).await;
    assert!(
        stale_receipt.is_none(),
        "a superseded closed run must not receive a delivery acknowledgement",
    );

    let current_receipt = delivery(current).delivered_non_tcl_report(diag).await;
    assert!(
        current_receipt.is_some(),
        "the latest closed run receives a delivery acknowledgement",
    );
}
