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

//! Installed workspace packs and the editor's pack watch state.
//!
//! The host supplies the pack representation. The session owns its publication
//! and watcher state.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Mutex;

/// The workspace pack set and the sequence of the publication that owns it.
#[derive(Default)]
pub struct PublishedPackSet<P> {
    /// The publishing reload's sequence. Zero precedes the first publication.
    pub seq: u64,
    /// Packs shared by requests and diagnostic workers in this generation.
    pub packs: Arc<P>,
}

/// State shared by pack readers, reload publications and watcher registration.
#[derive(Default)]
pub struct PackState<P> {
    /// Current packs kept under the lock that protects their publication.
    pub published: Arc<Mutex<PublishedPackSet<P>>>,
    reload_sequence: AtomicU64,
    /// Installed watch globs for pack directories outside the workspace.
    pub external_watch_globs: Mutex<Vec<String>>,
    /// File extensions claimed by the installed packs.
    pub source_extensions: Mutex<Vec<String>>,
}

impl<P> PackState<P> {
    /// Keep the published generation alive for the duration of a request.
    pub async fn snapshot(&self) -> Arc<P> {
        Arc::clone(&self.published.lock().await.packs)
    }

    /// Reserve the generation before reading input files so an older read
    /// cannot supersede a later one at publication time.
    #[must_use]
    pub fn next_reload_sequence(&self) -> u64 {
        let sequence = self.reload_sequence.fetch_add(1, Ordering::Relaxed);
        debug_assert!(sequence < u64::MAX);
        sequence.wrapping_add(1)
    }
}
