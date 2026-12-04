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

//! Ordered delivery of committed diagnostics publications.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ls_types::{Diagnostic, MessageType, Uri};
use tcl_lsp_session::client_sink::{ClientSink, Refresh, bounded_client_request};
use tcl_lsp_session::rt;
use tokio::sync::{Notify, oneshot};

/// One diagnostics notification committed after its currency check.
///
/// The outbound LSP channel is deliberately consumed by a single persistent
/// publisher.  A slow client may park that publisher, but it cannot park the
/// global document map.
struct PendingDiagnosticPublish {
    uri: Uri,
    diagnostics: Vec<Diagnostic>,
    version: Option<i32>,
    client_supports_pull: bool,
    announce: bool,
    delivered: oneshot::Sender<DiagnosticPublishOutcome>,
}

/// Settlement of a committed diagnostics publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticPublishOutcome {
    /// The client send or best-effort refresh attempt has finished.
    Delivered,
    /// A newer commit replaced this publication before delivery started.
    Superseded,
}

#[derive(Default)]
struct DiagnosticMailboxState {
    /// Latest not-yet-started publication per URI.
    pending: HashMap<Uri, PendingDiagnosticPublish>,
    /// Cross-URI commit order. Replacing a URI moves it to the tail, so the
    /// order reflects the latest surviving commit rather than the stale one it
    /// replaced.
    order: VecDeque<Uri>,
}

/// Persistent diagnostics publisher with per-URI bounded coalescing.
///
/// The mailbox is latest-wins per URI: while the client is stalled, at most one
/// not-yet-started diagnostic vector is retained for each URI.  The one item
/// already being sent cannot be cancelled safely — `SinkExt::send` may have
/// completed `start_send` before parking in `poll_flush` — so it is allowed to
/// finish and the newest queued state follows it.  This gives close/edit
/// ordering without timeout-and-retry duplicates.
pub struct DiagnosticMailbox {
    client: Arc<dyn ClientSink>,
    state: Mutex<DiagnosticMailboxState>,
    ready: Notify,
    started: AtomicBool,
}

impl DiagnosticMailbox {
    #[must_use]
    pub fn new(client: Arc<dyn ClientSink>) -> Self {
        Self {
            client,
            state: Mutex::new(DiagnosticMailboxState::default()),
            ready: Notify::new(),
            started: AtomicBool::new(false),
        }
    }

    /// Commit one publication and return a receipt for its settlement.
    ///
    /// The caller commits any corresponding pull-cache state before enqueueing.
    /// The receipt settles after the client operation or when a newer commit
    /// supersedes this publication while queued.
    pub fn enqueue(
        self: &Arc<Self>,
        uri: Uri,
        diagnostics: Vec<Diagnostic>,
        version: Option<i32>,
        client_supports_pull: bool,
        announce: bool,
    ) -> oneshot::Receiver<DiagnosticPublishOutcome> {
        let (delivered, receipt) = oneshot::channel();
        let publish = PendingDiagnosticPublish {
            uri: uri.clone(),
            diagnostics,
            version,
            client_supports_pull,
            announce,
            delivered,
        };
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(old) = state.pending.remove(&uri) {
            let _ = old.delivered.send(DiagnosticPublishOutcome::Superseded);
            state.order.retain(|queued| queued != &uri);
        }
        state.pending.insert(uri.clone(), publish);
        state.order.push_back(uri);
        drop(state);

        self.ensure_started();
        self.ready.notify_one();
        receipt
    }

    fn ensure_started(self: &Arc<Self>) {
        if self
            .started
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let publisher = Arc::clone(self);
        drop(rt::spawn(async move { publisher.run().await }));
    }

    fn pop(&self) -> Option<PendingDiagnosticPublish> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(uri) = state.order.pop_front() {
            if let Some(publish) = state.pending.remove(&uri) {
                return Some(publish);
            }
        }
        None
    }

    async fn run(&self) {
        loop {
            // Construct the notified future before checking the queue. A notify
            // racing the empty check is then retained as the Notify permit.
            let ready = self.ready.notified();
            let Some(publish) = self.pop() else {
                ready.await;
                continue;
            };

            if publish.announce {
                self.client
                    .log_message(
                        MessageType::LOG,
                        format!(
                            "[timing] diagnostics.publish.enqueued (uri={}, version={})",
                            publish.uri.as_str(),
                            publish
                                .version
                                .map_or_else(|| "none".to_owned(), |v| v.to_string()),
                        ),
                    )
                    .await;
            }
            deliver_diagnostics(
                self.client.as_ref(),
                &publish.uri,
                publish.diagnostics,
                publish.version,
                publish.client_supports_pull,
            )
            .await;
            let _ = publish.delivered.send(DiagnosticPublishOutcome::Delivered);
        }
    }
}

/// Deliver a freshly-computed diagnostic set to the client.
///
/// The pull cache is always updated by the caller *before* this runs, so a
/// `textDocument/diagnostic` request reflects the latest set either way. How
/// the client is *notified* then depends on what it supports:
///
/// - **Pull-capable client** (`client_supports_pull`): don't push. Ask the
///   client to re-pull via `workspace/diagnostic/refresh`; it then issues a
///   `textDocument/diagnostic` and reads the cache we just primed. Pushing
///   *and* pulling the same set makes such clients show every diagnostic
///   twice; a refresh also covers cross-file (`crossFileResolution`)
///   updates the client would otherwise not know to re-pull.
/// - **Push-only client**: publish as before, the only channel it has.
///
/// This await runs only in [`DiagnosticMailbox`]'s single persistent
/// consumer. The transport's backpressure is retained, but it can park only
/// diagnostics delivery — never a global document/index guard or the request
/// admission path. Do not detach an independent send per result: the mailbox's
/// single-consumer order and latest-wins coalescing are the delivery invariant.
async fn deliver_diagnostics(
    client: &dyn ClientSink,
    uri: &Uri,
    diags: Vec<Diagnostic>,
    version: Option<i32>,
    client_supports_pull: bool,
) {
    if client_supports_pull {
        // Best-effort: a client that advertised pull support is expected to
        // honour the refresh, but a transport error here must not abort the
        // worker (the primed cache still serves the next manual pull).
        let _ = bounded_client_request(client.refresh(Refresh::Diagnostics)).await;
    } else {
        client
            .publish_diagnostics(uri.clone(), diags, version)
            .await;
    }
}
