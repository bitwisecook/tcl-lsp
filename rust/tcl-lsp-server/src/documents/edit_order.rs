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

//! Document-sync notifications applied in arrival order, and the barrier requests wait behind.

use crate::Backend;

/// How long a request may wait on the document-sync barrier before the server
/// says so on its log channel.
///
/// Well past any honest wait — the barrier covers a buffer splice and a salsa
/// input set, which are milliseconds — and well inside the budgets the editor
/// harness allows a request, so the line lands while the run is still going
/// rather than after it has given up.
pub(in super::super) const EDIT_BARRIER_STALL_WARN: std::time::Duration =
    std::time::Duration::from_secs(10);

/// Greppable marker on the stall line, so a CI log scan can classify a wedged
/// run without reading the prose. Mirrors the harness's own
/// `VSCODE-WAIT-TIMEOUT`.
pub(super) const EDIT_BARRIER_STALL_LOG: &str = "[stall] document-sync barrier has not advanced";

impl Backend {
    /// Barrier: block until every document-sync notification the client sent
    /// *before* the calling request has been applied to the document store.
    ///
    /// `tower-lsp-server` drives requests and notifications through one
    /// `buffer_unordered` pool (`transport.rs`), so without this a request
    /// handler can run to completion while an earlier `didChange` is still in
    /// flight and answer from a buffer several edits stale — semantic tokens
    /// whose lines/lengths describe text the client has already replaced, and
    /// positions (hover, completion, definition) resolved against the wrong
    /// offsets. LSP requires a request to observe every notification that
    /// preceded it.
    ///
    /// Waits only for the edits that had already arrived
    /// ([`tcl_lsp_session::edit_order::EditOrder::settled_to`]), so a later edit does not hold this reader up
    /// and readers never serialise against one another.
    ///
    /// A wait here that never ends is the shape of a wedged server — it stops
    /// answering while burning no CPU — and from the outside it is
    /// indistinguishable from any other stall. So a wait that overruns
    /// [`EDIT_BARRIER_STALL_WARN`] says so on the client's log channel before
    /// resuming, which names the barrier as the culprit and says exactly where
    /// the sequence stopped. An extension-host capture quotes the tail of that
    /// channel, so a wedge carries this line with it.
    ///
    /// That reporting must not be paid for on the hot path. **Every** request
    /// handler calls this, and in the overwhelmingly common case there is no
    /// edit in flight at all, so the barrier is already satisfied: the check
    /// below settles it in two atomic loads, allocating nothing and registering
    /// no timer. Only a wait that genuinely has to block reaches the timeout,
    /// and only such a wait builds a `Notified`.
    pub(in super::super) async fn edits_settled(&self) {
        // Snapshot the target so the resumed wait asks the same question the
        // timed-out one did, rather than a stricter one that includes edits
        // which arrived while we waited.
        let target = self.session.edit_order.settle_target();
        if self.session.edit_order.served() >= target {
            return;
        }
        crate::transport_liveness::await_outside_request_admission(async {
            if crate::rt::timeout(
                EDIT_BARRIER_STALL_WARN,
                self.session.edit_order.settled_to(target),
            )
            .await
            .is_ok()
            {
                return;
            }
            self.report_edit_barrier_stall(target).await;
            self.session.edit_order.settled_to(target).await;
        })
        .await;
    }
}
