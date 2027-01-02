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

//! Turns for the index analyses of opened files: a session that restores
//! hundreds of tabs, or changes a spec pack under them, would otherwise run
//! one analysis per file at once (#2546).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};
use tower_lsp_server::ls_types::Uri;

/// One turn per core, and as many again for files that a request waits for.
///
/// Take a turn before reading the inputs of the analysis, so that none goes to
/// inputs that went out of date meanwhile, and never while holding a lock,
/// which another turn may need. An edit takes no turn: it must not queue
/// behind the opened files.
pub(crate) struct OpenAnalysisTurns {
    pub(crate) opened: Arc<Semaphore>,
    asked: Arc<Semaphore>,
    requests: Mutex<HashMap<Uri, usize>>,
    request_came: Notify,
}

impl Default for OpenAnalysisTurns {
    fn default() -> Self {
        let turns = || Arc::new(Semaphore::new(crate::rt::available_parallelism()));
        Self {
            opened: turns(),
            asked: turns(),
            requests: Mutex::default(),
            request_came: Notify::new(),
        }
    }
}

impl OpenAnalysisTurns {
    pub(crate) async fn take(&self, uri: &Uri) -> OwnedSemaphorePermit {
        let of = |turns: &Arc<Semaphore>| Arc::clone(turns).acquire_owned();
        tokio::select! {
            turn = of(&self.opened) => turn,
            turn = async {
                self.request_for(uri).await;
                of(&self.asked).await
            } => turn,
        }
        .expect("the turns are never closed")
    }

    /// Let `uri` pass the other opened files while the result lives.
    pub(crate) fn ask(&self, uri: &Uri) -> Asked<'_> {
        *self.requests().entry(uri.clone()).or_default() += 1;
        self.request_came.notify_waiters();
        Asked {
            turns: self,
            uri: uri.clone(),
        }
    }

    async fn request_for(&self, uri: &Uri) {
        loop {
            let came = self.request_came.notified();
            tokio::pin!(came);
            came.as_mut().enable();
            if self.requests().contains_key(uri) {
                return;
            }
            came.await;
        }
    }

    fn requests(&self) -> std::sync::MutexGuard<'_, HashMap<Uri, usize>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A request that waits for a file's analysis.
pub(crate) struct Asked<'a> {
    turns: &'a OpenAnalysisTurns,
    uri: Uri,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        let mut requests = self.turns.requests();
        if let Some(count) = requests.get_mut(&self.uri) {
            *count -= 1;
            if *count == 0 {
                requests.remove(&self.uri);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr as _;
    use std::time::Duration;

    #[tokio::test]
    async fn a_file_that_a_request_waits_for_goes_first_2546() {
        let turns = OpenAnalysisTurns::default();
        let all = u32::try_from(crate::rt::available_parallelism()).unwrap();
        let _taken = Arc::clone(&turns.opened)
            .acquire_many_owned(all)
            .await
            .unwrap();
        let [asked, other] = ["asked", "other"]
            .map(|name| Uri::from_str(&format!("file:///{name}-2546.tcl")).unwrap());
        let soon = Duration::from_millis(50);
        {
            let waiting = turns.take(&asked);
            tokio::pin!(waiting);
            assert!(crate::rt::timeout(soon, &mut waiting).await.is_err());
            let first = turns.ask(&asked);
            drop(turns.ask(&asked));
            let turn = crate::rt::timeout(Duration::from_secs(5), waiting).await;
            assert!(turn.is_ok(), "the request lets its file pass");
            assert!(crate::rt::timeout(soon, turns.take(&other)).await.is_err());
            drop(first);
        }
        assert!(crate::rt::timeout(soon, turns.take(&asked)).await.is_err());
        assert!(turns.requests().is_empty());
    }
}
