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

//! Edit tickets, turns and the barrier requests wait behind.

use super::*;

/// Register a document in the store and the workspace index.
/// A request that reads a document must not observe a buffer that is missing
/// an already-received edit.
///
/// `tower-lsp-server` drives requests and notifications through one
/// `buffer_unordered` pool, so a request handler can be polled while an
/// earlier `didChange` is still in flight. `read_document` must therefore
/// wait for the outstanding edit rather than racing ahead and answering from
/// the pre-edit text (which yielded semantic tokens whose lines/lengths
/// described text the client had already replaced).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_waiter_does_not_wedge_the_edit_order() {
    let order = EditOrder::default();
    let uri = Uri::from_str("file:///w/ordering.tcl").unwrap();

    // Ticket 0 is held by an edit that is getting on with its work.
    let first = order.take_ticket("didChange", &uri);
    let first_turn = order.wait_turn(first).await;

    // Ticket 1's handler is dropped while parked — it never reaches the
    // grant, so it never owns an `EditTurn`.
    let abandoned = order.take_ticket("didChange", &uri);
    let abandoned_n = abandoned.ticket;
    {
        let mut waiting = Box::pin(order.wait_turn(abandoned));
        // Poll it so it really is registered and parked, then drop it.
        assert!(
            crate::rt::timeout(std::time::Duration::from_millis(50), &mut waiting)
                .await
                .is_err(),
            "ticket {abandoned_n} must not be granted while an earlier ticket holds the turn",
        );
    }

    // Ticket 2 is a later edit, waiting its turn behind the abandoned one.
    let third = order.take_ticket("didChange", &uri);
    let third_n = third.ticket;
    let next = order.wait_turn(third);

    drop(first_turn);

    assert!(
        crate::rt::timeout(std::time::Duration::from_secs(5), next)
            .await
            .is_ok(),
        "a waiter dropped before its turn was granted stopped the edit order for ever: \
             ticket {third_n} never ran behind abandoned ticket {abandoned_n}. Every later edit \
             and every request handler waiting on `edits_settled` would now be blocked \
             permanently (#1657)",
    );

    // And the sequence is genuinely caught up, not merely unblocked: a
    // request barrier taken now must see every drawn ticket accounted for.
    assert!(
        crate::rt::timeout(
            std::time::Duration::from_secs(5),
            order.settled_to(order.settle_target()),
        )
        .await
        .is_ok(),
        "`settled` must not still be waiting on the abandoned ticket",
    );
}
