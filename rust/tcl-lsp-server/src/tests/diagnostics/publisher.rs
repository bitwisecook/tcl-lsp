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

//! Diagnostics publication through the in-memory editor connection.

use std::future::{Future, ready};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use ls_types::{Diagnostic, InitializeParams, InitializeResult, Uri};
use serde_json::{Value, json};
use tower::{Service as _, ServiceExt as _};
use tower_lsp_server::jsonrpc::{self, Request, Response};
use tower_lsp_server::{ClientSocket, LanguageServer, LspService};

use crate::service::client::TowerClientSink;
use crate::{DiagnosticPublishOutcome, DiagnosticPublisher, rt};

struct PublisherService(DiagnosticPublisher);

impl LanguageServer for PublisherService {
    fn initialize(
        &self,
        _: InitializeParams,
    ) -> impl Future<Output = jsonrpc::Result<InitializeResult>> {
        ready(Ok(InitializeResult::default()))
    }

    fn shutdown(&self) -> impl Future<Output = jsonrpc::Result<()>> {
        ready(Ok(()))
    }
}

async fn next_message(socket: &mut ClientSocket) -> Request {
    rt::timeout(Duration::from_secs(1), socket.next())
        .await
        .expect("publisher sends a message")
        .expect("editor connection stays open")
}

#[tokio::test(start_paused = true)]
async fn diagnostic_mailbox_is_latest_wins_and_preserves_surviving_order() {
    let (mut service, mut socket) = LspService::new(|client| {
        PublisherService(DiagnosticPublisher::new(Arc::new(TowerClientSink(client))))
    });
    let initialize = Request::build("initialize")
        .id(0)
        .params(json!({ "capabilities": {} }))
        .finish();
    let initialized = service.ready().await.unwrap().call(initialize).await;
    assert!(initialized.unwrap().unwrap().is_ok());

    let publisher = &service.inner().0;
    let a = Uri::from_str("file:///a.tcl").unwrap();
    let b = Uri::from_str("file:///b.tcl").unwrap();

    // Hold the refresh reply so every subsequent commit queues behind it.
    let refreshing = publisher.enqueue(a.clone(), Vec::new(), None, true, false);
    let refresh = next_message(&mut socket).await;
    assert_eq!(refresh.method(), "workspace/diagnostic/refresh");
    let (_, id, _) = refresh.into_parts();

    let first_a = publisher.enqueue(a.clone(), Vec::new(), Some(1), false, true);
    let first_b = publisher.enqueue(b, Vec::new(), Some(1), false, false);
    let fresh = Diagnostic {
        message: "latest a".into(),
        ..Diagnostic::default()
    };
    let latest_a = publisher.enqueue_assembled(a, vec![fresh.clone()], Some(2), false, true);
    assert_eq!(
        rt::timeout(Duration::from_secs(1), first_a)
            .await
            .unwrap()
            .unwrap(),
        DiagnosticPublishOutcome::Superseded,
    );
    assert!(
        rt::timeout(Duration::from_secs(1), socket.next())
            .await
            .is_err(),
        "pushes wait behind the refresh reply",
    );
    socket
        .send(Response::from_parts(id.unwrap(), Ok(Value::Null)))
        .await
        .unwrap();

    let published_b = next_message(&mut socket).await;
    assert_eq!(published_b.method(), "textDocument/publishDiagnostics");
    assert_eq!(
        published_b.params(),
        Some(&json!({ "uri": "file:///b.tcl", "diagnostics": [], "version": 1 })),
    );
    let timing = next_message(&mut socket).await;
    assert_eq!(timing.method(), "window/logMessage");
    assert_eq!(
        timing.params(),
        Some(&json!({
            "type": 4,
            "message": "[timing] diagnostics.publish.enqueued (uri=file:///a.tcl, version=2)",
        })),
    );
    let published_a = next_message(&mut socket).await;
    assert_eq!(published_a.method(), "textDocument/publishDiagnostics");
    assert_eq!(
        published_a.params(),
        Some(&json!({ "uri": "file:///a.tcl", "diagnostics": [fresh], "version": 2 })),
    );
    for receipt in [refreshing, first_b, latest_a] {
        assert_eq!(
            rt::timeout(Duration::from_secs(1), receipt)
                .await
                .unwrap()
                .unwrap(),
            DiagnosticPublishOutcome::Delivered,
        );
    }
}
