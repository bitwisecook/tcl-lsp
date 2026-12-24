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

//! The settled marker of a run that a worker panic ended.

use std::sync::Mutex as StdMutex;

use tcl_lsp_session::client_sink::{ClientFuture, ClientResult, ClientSink, Refresh};
use tower_lsp_server::ls_types::{
    ConfigurationItem, MessageActionItem, Registration, ShowDocumentParams, Unregistration,
    WorkspaceEdit,
};

use super::*;
use crate::diagnostics::{
    DiagnosticPublicationSources, PublishTiming, publish_diagnostics_result_with_sources,
};

#[derive(Default)]
struct LogClient(StdMutex<Vec<String>>);

impl ClientSink for LogClient {
    fn publish_diagnostics(
        &self,
        _: Uri,
        _: Vec<tower_lsp_server::ls_types::Diagnostic>,
        _: Option<i32>,
    ) -> ClientFuture<'_, ()> {
        unreachable!("a failed run publishes nothing")
    }

    fn log_message(&self, _: MessageType, text: String) -> ClientFuture<'_, ()> {
        Box::pin(async move { self.0.lock().unwrap().push(text) })
    }

    fn show_message(&self, _: MessageType, _: String) -> ClientFuture<'_, ()> {
        unreachable!("a failed run shows no message")
    }

    fn spec_packs_reloaded(&self, _: bool, _: Vec<serde_json::Value>) -> ClientFuture<'_, ()> {
        unreachable!("a failed run reloads no packs")
    }

    fn refresh(&self, _: Refresh) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("a failed run requests no refresh")
    }

    fn configuration(
        &self,
        _: Vec<ConfigurationItem>,
    ) -> ClientFuture<'_, ClientResult<Vec<serde_json::Value>>> {
        unreachable!("a failed run requests no configuration")
    }

    fn register_capability(&self, _: Vec<Registration>) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("a failed run registers no capability")
    }

    fn unregister_capability(&self, _: Vec<Unregistration>) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("a failed run unregisters no capability")
    }

    fn show_message_request(
        &self,
        _: MessageType,
        _: String,
        _: Option<Vec<MessageActionItem>>,
    ) -> ClientFuture<'_, ClientResult<Option<MessageActionItem>>> {
        unreachable!("a failed run asks nothing")
    }

    fn show_document(&self, _: ShowDocumentParams) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("a failed run shows no document")
    }

    fn apply_edit(&self, _: WorkspaceEdit) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("a failed run edits nothing")
    }
}

/// A client that waits for the timing marker learns at once that the run ended
/// in a panic, and which document it was for (#3460).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_worker_panic_still_logs_a_settled_marker_3460() {
    let backend = test_backend();
    let client = LogClient::default();
    let uri = Uri::from_str("file:///panics.tcl").unwrap();
    let generation = backend.closed_diagnostic_badges.next_generation(&uri).await;
    let delivery = DeliveryCtx {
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
        client: &client,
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
    let panicked = tokio::spawn(async { panic!("the worker fails") })
        .await
        .map(|()| Vec::new());

    let settled = publish_diagnostics_result_with_sources(
        &delivery,
        &backend.session.workspace.workspace_index,
        &Arc::default(),
        &Arc::default(),
        &Arc::default(),
        DiagnosticPublicationSources {
            result: (Ok(()), panicked, None),
            workspace_sources: None,
        },
        PublishTiming {
            started: crate::rt::Instant::now(),
            uri_str: uri.as_str(),
            line_count: 1,
        },
    )
    .await;

    assert!(settled, "a panic is not retried");
    let logs = client.0.into_inner().unwrap();
    assert!(
        logs.iter()
            .any(|line| line.starts_with("[timing] deep diagnostics failed")
                && line.contains("uri=file:///panics.tcl")),
        "{logs:?}"
    );
}
