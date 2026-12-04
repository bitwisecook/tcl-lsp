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

#![cfg(not(target_family = "wasm"))]

use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use tcl_lsp_workspace::WorkspaceScanTaskWindow;
use tokio::sync::{Notify, oneshot};

struct RetainedOutput {
    value: usize,
    live: Arc<AtomicUsize>,
    dropped: Arc<Notify>,
}

impl RetainedOutput {
    fn new(value: usize, live: &Arc<AtomicUsize>, dropped: &Arc<Notify>) -> Self {
        live.fetch_add(1, Ordering::SeqCst);
        Self {
            value,
            live: Arc::clone(live),
            dropped: Arc::clone(dropped),
        }
    }
}

impl Drop for RetainedOutput {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
        self.dropped.notify_one();
    }
}

#[tokio::test]
async fn completed_scan_outputs_are_drained_before_refilling_the_window() {
    let live = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(Notify::new());
    let mut window = WorkspaceScanTaskWindow::new(NonZeroUsize::new(2).unwrap());
    let mut pending = (0..9).peekable();
    let mut observed = Vec::new();
    loop {
        let mut completions = Vec::new();
        while window.has_capacity() {
            let Some(value) = pending.next() else { break };
            let output = RetainedOutput::new(value, &live, &dropped);
            let (completed, completion) = oneshot::channel();
            window.spawn(async move {
                completed.send(()).unwrap();
                output
            });
            completions.push(completion);
            assert!(live.load(Ordering::SeqCst) <= 2);
        }
        for completion in completions {
            completion.await.unwrap();
        }
        // On the test's current-thread runtime the workers have returned.
        if pending.peek().is_some() {
            assert!(!window.has_capacity());
            assert_eq!(live.load(Ordering::SeqCst), 2);
        }
        let Some(result) = window.join_next().await else {
            break;
        };
        let output = result.unwrap();
        observed.push(output.value);
        drop(output);
        assert!(window.has_capacity());
    }
    observed.sort_unstable();
    assert_eq!(observed, (0..9).collect::<Vec<_>>());
    assert_eq!(live.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn dropped_scan_window_releases_pending_and_completed_outputs() {
    let live = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(Notify::new());
    let mut window = WorkspaceScanTaskWindow::new(NonZeroUsize::new(2).unwrap());
    let complete = RetainedOutput::new(1, &live, &dropped);
    let (completed, completion) = oneshot::channel();
    window.spawn(async move {
        completed.send(()).unwrap();
        complete
    });
    let pending = RetainedOutput::new(2, &live, &dropped);
    let (started, start) = oneshot::channel();
    window.spawn(async move {
        started.send(()).unwrap();
        std::future::pending::<()>().await;
        pending
    });
    completion.await.unwrap();
    start.await.unwrap();
    assert!(!window.has_capacity());
    assert_eq!(live.load(Ordering::SeqCst), 2);
    drop(window);
    tokio::time::timeout(Duration::from_secs(5), async {
        while live.load(Ordering::SeqCst) != 0 {
            dropped.notified().await;
        }
    })
    .await
    .expect("dropping the window releases both worker outputs");
}

#[tokio::test]
async fn scan_window_preserves_worker_failure_and_other_outputs() {
    let mut window = WorkspaceScanTaskWindow::new(NonZeroUsize::new(2).unwrap());
    window.spawn(async { panic!("actual worker failure") });
    window.spawn(async { 7usize });
    let mut failures = 0;
    let mut values = Vec::new();
    while let Some(result) = window.join_next().await {
        match result {
            Ok(value) => values.push(value),
            Err(error) => {
                assert!(error.is_panic());
                failures += 1;
            }
        }
    }
    assert_eq!(values, vec![7]);
    assert_eq!(failures, 1);
}
