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

//! Progress and currency of live document publication.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ls_types::Uri;
use tokio::sync::futures::Notified;
use tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncMutexGuard, Notify};

/// Coordinates deferred document publication with workspace commits.
#[derive(Default)]
pub struct LivePublication {
    advanced: Notify,
    invalidated: Notify,
    generation: AtomicU64,
    uri_generations: Mutex<HashMap<Uri, u64>>,
    gate: Arc<AsyncMutex<()>>,
}

/// Holds URI generations fixed for a source currency check and commit.
#[must_use]
pub struct UriGenerations<'a>(MutexGuard<'a, HashMap<Uri, u64>>);

impl UriGenerations<'_> {
    /// Read the URI's generation. A URI without an invalidation starts at zero.
    #[must_use]
    pub fn generation(&self, uri: &Uri) -> u64 {
        self.0.get(uri).copied().unwrap_or_default()
    }
}

impl LivePublication {
    /// Wake readers waiting for a deferred publication to advance.
    pub fn notify_progress(&self) {
        self.advanced.notify_waiters();
    }

    /// Subscribe before reading the condition that publication progress may change.
    pub fn subscribe_progress(&self) -> Notified<'_> {
        self.advanced.notified()
    }

    /// Serialise deferred source and index commits after document edit turns
    /// have been released.
    pub async fn lock(&self) -> AsyncMutexGuard<'_, ()> {
        self.gate.lock().await
    }

    /// Retain the commit gate for a workspace snapshot that outlives its preparation.
    #[must_use]
    pub fn shared_gate(&self) -> Arc<AsyncMutex<()>> {
        Arc::clone(&self.gate)
    }

    /// Read the global invalidation epoch used to cancel fair dependency waits.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Invalidate each URI and retire its original source views under the same
    /// generation lock. Release the lock before advancing the epoch and waking
    /// publishers parked in a dependency queue.
    pub fn invalidate<'a>(
        &self,
        uris: impl IntoIterator<Item = &'a Uri>,
        mut retire: impl FnMut(&Uri),
    ) {
        let mut uri_generations = self
            .uri_generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for uri in uris {
            let generation = uri_generations.entry(uri.clone()).or_default();
            *generation = generation.saturating_add(1);
            retire(uri);
        }
        drop(uri_generations);
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.invalidated.notify_waiters();
    }

    /// Read one URI's invalidation generation without entering the document map.
    #[must_use]
    pub fn uri_generation(&self, uri: &Uri) -> u64 {
        self.uri_generations().generation(uri)
    }

    /// Freeze URI generations until the returned read-only guard is dropped.
    pub fn uri_generations(&self) -> UriGenerations<'_> {
        UriGenerations(
            self.uri_generations
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Join a dependency's fair lock queue for the current epoch, releasing
    /// the acquired guard immediately or cancelling the wait on invalidation.
    pub async fn join_queue<T>(&self, lock: impl Future<Output = T>, generation: u64) {
        let invalidated = self.invalidated.notified();
        tokio::pin!(invalidated);
        invalidated.as_mut().enable();
        if self.epoch() != generation {
            return;
        }
        tokio::select! {
            guard = lock => drop(guard),
            () = invalidated => {}
        }
    }
}
