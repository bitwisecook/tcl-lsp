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

//! The folder scan: what it indexes, skips and builds, and the requests that wait for it.

use super::*;

#[tokio::test(start_paused = true)]
async fn workspace_symbol_waits_past_previous_deadlines_and_scan_gate() {
    let backend = test_backend();
    *backend.session.workspace.workspace_folders.lock().await =
        vec![Uri::from_str("file:///workspace").unwrap()];
    let scan = backend.session.workspace.workspace_scan_gate.lock().await;
    let mut waiting = Box::pin(backend.wait_for_workspace_scan());
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(std::future::Future::poll(
            waiting.as_mut(),
            cx
        )))
        .await
        .is_pending()
    );
    tokio::time::advance(std::time::Duration::from_secs(31)).await;
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(std::future::Future::poll(
            waiting.as_mut(),
            cx
        )))
        .await
        .is_pending()
    );
    tokio::time::advance(std::time::Duration::from_secs(11)).await;
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(std::future::Future::poll(
            waiting.as_mut(),
            cx
        )))
        .await
        .is_pending(),
        "a delayed scan must not produce an empty answer"
    );
    backend
        .session
        .workspace
        .workspace_scan_ready
        .mark_complete();
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(std::future::Future::poll(
            waiting.as_mut(),
            cx
        )))
        .await
        .is_pending(),
        "the in-flight scan gate must also be released"
    );
    drop(scan);
    crate::rt::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .expect("the query must resume after the scan releases its gate")
        .unwrap();
}

#[tokio::test]
async fn workspace_symbol_readiness_waits_for_completion_and_releases_on_failure() {
    let backend = test_backend();
    *backend.session.workspace.workspace_folders.lock().await =
        vec![Uri::from_str("file:///workspace").unwrap()];
    let mut waiting = Box::pin(backend.wait_for_workspace_scan());
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(20), &mut waiting)
            .await
            .is_err()
    );
    backend
        .session
        .workspace
        .workspace_scan_ready
        .mark_complete();
    crate::rt::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();

    let failed = test_backend();
    *failed.session.workspace.workspace_folders.lock().await =
        vec![Uri::from_str("file:///workspace").unwrap()];
    let guard = failed
        .session
        .workspace
        .workspace_scan_ready
        .startup_guard();
    let mut waiting = Box::pin(failed.wait_for_workspace_scan());
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(20), &mut waiting)
            .await
            .is_err()
    );
    drop(guard);
    let error = crate::rt::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(error.message, "Workspace startup scan failed");
}

#[tokio::test]
async fn workspace_symbol_readiness_releases_on_shutdown_and_cancellation() {
    let backend = test_backend();
    *backend.session.workspace.workspace_folders.lock().await =
        vec![Uri::from_str("file:///workspace").unwrap()];
    let mut cancelled = Box::pin(backend.wait_for_workspace_scan());
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(20), &mut cancelled)
            .await
            .is_err()
    );
    drop(cancelled);
    let mut waiting = Box::pin(backend.wait_for_workspace_scan());
    assert!(
        crate::rt::timeout(std::time::Duration::from_millis(20), &mut waiting)
            .await
            .is_err()
    );
    backend.shutdown().await.unwrap();
    let error = crate::rt::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(error.message, "Workspace scan stopped during shutdown");
}
