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

//! The operations whose effects the advice could not read, in source order.

use std::sync::Arc;
use tcl_lexer::NativeWord;

/// Every advice receipt and every possible branch keeps the operations before
/// it. The list and its index are persistent, so a copy costs the same however
/// many operations came earlier.
#[derive(Clone, Default)]
pub struct UncertainOperations {
    list: imbl::Vector<Arc<[NativeWord]>>,
    /// The same operations by the start of their first word.
    by_start: imbl::OrdMap<Option<u32>, imbl::Vector<Arc<[NativeWord]>>>,
}

fn start(operation: &[NativeWord]) -> Option<u32> {
    operation.first().map(|word| word.span().start())
}

impl UncertainOperations {
    /// The operations in the order they were met.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<[NativeWord]>> {
        self.list.iter()
    }

    /// How many operations were met.
    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether every earlier operation was read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub(super) fn contains(&self, operation: &[NativeWord]) -> bool {
        self.by_start
            .get(&start(operation))
            .is_some_and(|known| known.iter().any(|known| known.as_ref() == operation))
    }

    pub(super) fn push(&mut self, operation: Arc<[NativeWord]>) {
        self.by_start
            .entry(start(&operation))
            .or_default()
            .push_back(Arc::clone(&operation));
        self.list.push_back(operation);
    }

    /// Add the operations of `branch`, a grown copy of `original`, that are
    /// not here yet. All of `original` must be here already.
    pub(super) fn add_branch(&mut self, branch: &Self, original: &Self) {
        let kept = original.len();
        let grown = kept == 0
            || branch
                .list
                .get(kept - 1)
                .zip(original.list.last())
                .is_some_and(|(left, right)| Arc::ptr_eq(left, right));
        for operation in &branch.list.skip(if grown { kept } else { 0 }) {
            if !self.contains(operation) {
                self.push(Arc::clone(operation));
            }
        }
    }
}

impl PartialEq for UncertainOperations {
    fn eq(&self, other: &Self) -> bool {
        self.list.ptr_eq(&other.list) || self.list == other.list
    }
}

impl Eq for UncertainOperations {}

impl std::fmt::Debug for UncertainOperations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(&self.list).finish()
    }
}

impl std::ops::Index<usize> for UncertainOperations {
    type Output = Arc<[NativeWord]>;

    fn index(&self, index: usize) -> &Self::Output {
        &self.list[index]
    }
}
