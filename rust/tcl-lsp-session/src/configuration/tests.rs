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

//! Public reload contracts for failed and cancelled settings notifications.

use std::future::ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use super::{ConfigurationReload, ReloadFailure};

#[tokio::test]
async fn failed_configuration_reload_allows_next_notification() {
    let reload = Arc::new(ConfigurationReload::default());
    assert!(matches!(
        reload
            .run(|| ready(Err("settings temporarily unavailable")))
            .await,
        Err(ReloadFailure::Apply("settings temporarily unavailable"))
    ));
    let applied = Arc::new(AtomicBool::new(false));
    let record = Arc::clone(&applied);
    reload
        .run(move || {
            record.store(true, Ordering::Relaxed);
            ready(Ok::<(), &str>(()))
        })
        .await
        .unwrap();
    assert!(applied.load(Ordering::Relaxed));
}

#[tokio::test]
async fn accepted_configuration_change_survives_cancellation_of_leaders_wait() {
    let reload = Arc::new(ConfigurationReload::default());
    let (passes, mut applied) = mpsc::unbounded_channel();
    let (release, blocked) = oneshot::channel();
    let leader = tokio::spawn({
        let reload = Arc::clone(&reload);
        let mut blocked = Some(blocked);
        async move {
            reload
                .run(move || {
                    let mut blocked = blocked.take();
                    let passes = passes.clone();
                    async move {
                        passes.send(()).unwrap();
                        if let Some(release) = blocked.take() {
                            release.await.unwrap();
                        }
                        Ok::<(), &str>(())
                    }
                })
                .await
        }
    });
    tokio::time::timeout(Duration::from_secs(3), applied.recv())
        .await
        .unwrap()
        .unwrap();
    reload
        .run(|| ready(Err("only the active worker should apply queued settings")))
        .await
        .unwrap();
    leader.abort();
    assert!(leader.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(3), applied.recv())
        .await
        .unwrap()
        .unwrap();
}
