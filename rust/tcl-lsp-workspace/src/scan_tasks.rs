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

use std::future::Future;
use std::num::NonZeroUsize;

use tcl_lsp_session::rt::{JoinError, JoinSet};

/// Bounds both running workspace scan workers and their undrained results.
/// Completed results can retain complete analyses until collected.
pub struct WorkspaceScanTaskWindow<T> {
    tasks: JoinSet<T>,
    capacity: NonZeroUsize,
}

impl<T: Send + 'static> WorkspaceScanTaskWindow<T> {
    /// Create an empty window with a positive capacity.
    #[must_use]
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            tasks: JoinSet::new(),
            capacity,
        }
    }

    /// Whether another worker can be submitted without draining a result.
    #[must_use]
    pub fn has_capacity(&self) -> bool {
        self.tasks.len() < self.capacity.get()
    }

    /// Start a worker after checking that the window has capacity.
    pub fn spawn<F>(&mut self, task: F)
    where
        F: Future<Output = T> + Send + 'static,
    {
        debug_assert!(
            self.has_capacity(),
            "scan window must drain before refilling"
        );
        self.tasks.spawn(task);
    }

    /// Await the next worker result, or return `None` once all results are drained.
    pub async fn join_next(&mut self) -> Option<Result<T, JoinError>> {
        self.tasks.join_next().await
    }
}
