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

//! The diagnostics mailbox and a stalled client.

use super::*;

/// Latest-wins replacement is bounded per URI and moves the replacement to
/// its real cross-URI commit position.
#[tokio::test]
async fn diagnostic_mailbox_is_latest_wins_and_preserves_surviving_order() {
    use std::sync::atomic::Ordering;

    let backend = test_backend();
    let publisher = &backend.diagnostic_publisher;
    publisher.started.store(true, Ordering::Release);
    let a = Uri::from_str("file:///a.tcl").unwrap();
    let b = Uri::from_str("file:///b.tcl").unwrap();
    let first_a = publisher.enqueue(a.clone(), Vec::new(), Some(1), false, false);
    let _b = publisher.enqueue(b.clone(), Vec::new(), Some(1), false, false);
    let _latest_a = publisher.enqueue(a.clone(), Vec::new(), Some(2), false, false);

    assert_eq!(
        first_a.await.expect("publisher remains alive"),
        DiagnosticPublishOutcome::Superseded,
    );
    let state = publisher
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(state.pending.len(), 2, "one retained vector per URI");
    assert_eq!(state.order, VecDeque::from([b, a.clone()]));
    assert_eq!(state.pending.get(&a).expect("latest a").version, Some(2),);
}
