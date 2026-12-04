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

//! Public delivery guarantees when a client send is backpressured.

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use ls_types::{
    ConfigurationItem, Diagnostic, MessageActionItem, MessageType, PublishDiagnosticsParams,
    Registration, ShowDocumentParams, Unregistration, Uri, WorkspaceEdit,
};
use serde_json::Value;
use tcl_lsp_diagnostics::publisher::{DiagnosticMailbox, DiagnosticPublishOutcome};
use tcl_lsp_session::client_sink::{ClientFuture, ClientResult, ClientSink, Refresh};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

struct Push {
    params: PublishDiagnosticsParams,
    flushed: oneshot::Sender<()>,
}

struct BackpressuredClient(mpsc::UnboundedSender<Push>);

impl ClientSink for BackpressuredClient {
    fn publish_diagnostics(
        &self,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
    ) -> ClientFuture<'_, ()> {
        Box::pin(async move {
            let (flushed, wait) = oneshot::channel();
            self.0
                .send(Push {
                    params: PublishDiagnosticsParams {
                        uri,
                        diagnostics,
                        version,
                    },
                    flushed,
                })
                .unwrap_or_else(|_| panic!("editor stays connected"));
            wait.await.expect("editor flushes the send");
        })
    }

    fn log_message(&self, _: MessageType, _: String) -> ClientFuture<'_, ()> {
        unreachable!("these publications have timing announcements disabled")
    }

    fn show_message(&self, _: MessageType, _: String) -> ClientFuture<'_, ()> {
        unreachable!("diagnostics delivery does not show messages")
    }

    fn spec_packs_reloaded(&self, _: bool, _: Vec<Value>) -> ClientFuture<'_, ()> {
        unreachable!("diagnostics delivery does not reload packs")
    }

    fn refresh(&self, _: Refresh) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("this client uses push diagnostics")
    }

    fn configuration(
        &self,
        _: Vec<ConfigurationItem>,
    ) -> ClientFuture<'_, ClientResult<Vec<Value>>> {
        unreachable!("diagnostics delivery does not request configuration")
    }

    fn register_capability(&self, _: Vec<Registration>) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("diagnostics delivery does not register capabilities")
    }

    fn unregister_capability(&self, _: Vec<Unregistration>) -> ClientFuture<'_, ClientResult<()>> {
        unreachable!("diagnostics delivery does not unregister capabilities")
    }

    fn show_message_request(
        &self,
        _: MessageType,
        _: String,
        _: Option<Vec<MessageActionItem>>,
    ) -> ClientFuture<'_, ClientResult<Option<MessageActionItem>>> {
        unreachable!("diagnostics delivery does not request message actions")
    }

    fn show_document(&self, _: ShowDocumentParams) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("diagnostics delivery does not show documents")
    }

    fn apply_edit(&self, _: WorkspaceEdit) -> ClientFuture<'_, ClientResult<bool>> {
        unreachable!("diagnostics delivery does not apply edits")
    }
}

#[tokio::test(start_paused = true)]
async fn a_newer_commit_waits_for_an_in_flight_push_to_finish() {
    let (sent, mut received) = mpsc::unbounded_channel();
    let mailbox = Arc::new(DiagnosticMailbox::new(Arc::new(BackpressuredClient(sent))));
    let uri = Uri::from_str("file:///edit.tcl").unwrap();
    let wait = Duration::from_secs(1);

    let mut first = mailbox.enqueue(uri.clone(), Vec::new(), Some(1), false, false);
    let initial = timeout(wait, received.recv()).await.unwrap().unwrap();
    assert_eq!(initial.params.uri, uri);
    assert_eq!(initial.params.version, Some(1));

    let mut latest = mailbox.enqueue(uri.clone(), Vec::new(), Some(2), false, false);
    assert!(timeout(wait, received.recv()).await.is_err());
    assert!(matches!(
        first.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(matches!(
        latest.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));

    initial.flushed.send(()).unwrap();
    let next = timeout(wait, received.recv()).await.unwrap().unwrap();
    assert_eq!(next.params.uri, uri);
    assert_eq!(next.params.version, Some(2));
    assert_eq!(
        timeout(wait, first).await.unwrap().unwrap(),
        DiagnosticPublishOutcome::Delivered
    );
    assert!(matches!(
        latest.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));

    next.flushed.send(()).unwrap();
    assert_eq!(
        timeout(wait, latest).await.unwrap().unwrap(),
        DiagnosticPublishOutcome::Delivered
    );
    assert!(timeout(wait, received.recv()).await.is_err());
}
