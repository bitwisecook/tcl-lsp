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

//! Currency and bounded retention of closed-file diagnostic badges.

use std::collections::{HashMap, VecDeque};

use ls_types::Uri;
use tokio::sync::Mutex;

/// The number of closed badges retained for later refresh.
const CLOSED_DIAG_BADGE_CAP: usize = 512;

/// The per-URI generation captured by a closed-file run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ClosedDiagnosticGeneration(u64);

/// Tracks closed-file runs and which badge records to retire. The host orders
/// their publication with document changes and stores the associated reports.
#[derive(Default)]
pub struct ClosedDiagnosticBadges {
    generations: Mutex<HashMap<Uri, ClosedDiagnosticGeneration>>,
    recency: Mutex<VecDeque<Uri>>,
}

impl ClosedDiagnosticBadges {
    /// Start a closed run, superseding the previous run for this URI.
    pub async fn next_generation(&self, uri: &Uri) -> ClosedDiagnosticGeneration {
        let mut generations = self.generations.lock().await;
        let slot = generations
            .entry(uri.clone())
            .or_insert(ClosedDiagnosticGeneration(0));
        slot.0 = slot.0.wrapping_add(1);
        *slot
    }

    /// Check a run's generation while the host holds its document snapshot.
    pub async fn is_current(&self, uri: &Uri, generation: ClosedDiagnosticGeneration) -> bool {
        self.generations.lock().await.get(uri) == Some(&generation)
    }

    /// Retire the cached report and generation before the host enqueues its
    /// clear. The host holds the document lock and has verified the URI is
    /// still closed. Recency is retired separately after delivery.
    pub async fn clear_cached_badge<T>(&self, uri: &Uri, cache: &Mutex<HashMap<Uri, T>>) {
        let Self {
            generations,
            recency: _,
        } = self;
        cache.lock().await.remove(uri);
        generations.lock().await.remove(uri);
    }

    /// Remove the URI from recency after the publisher has settled the clear.
    pub async fn forget_recency(&self, uri: &Uri) {
        self.recency.lock().await.retain(|queued| queued != uri);
    }

    /// Mark the URI most recent and return the oldest entries over capacity.
    /// The recency lock is released before the host checks which URIs reopened.
    pub async fn mark_recent(&self, uri: &Uri) -> Vec<Uri> {
        let mut order = self.recency.lock().await;
        order.retain(|queued| queued != uri);
        order.push_back(uri.clone());
        let mut evicted = Vec::new();
        while order.len() > CLOSED_DIAG_BADGE_CAP {
            if let Some(oldest) = order.pop_front() {
                evicted.push(oldest);
            }
        }
        evicted
    }

    /// Forget evicted badge records and their generations with the host's
    /// document snapshot held. The client keeps its last delivered report.
    pub async fn evict<T>(
        &self,
        evicted: &[Uri],
        cache: &Mutex<HashMap<Uri, T>>,
        is_open: impl Fn(&Uri) -> bool,
    ) {
        let mut cache = cache.lock().await;
        let mut generations = self.generations.lock().await;
        for uri in evicted {
            if is_open(uri) {
                continue;
            }
            cache.remove(uri);
            generations.remove(uri);
        }
    }
}
