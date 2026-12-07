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

//! Namespace holders of exact retained procedure implementations.
//!
//! Each entry retains the original immutable command-table Arc. Its address is
//! only a lookup bucket: `Arc::ptr_eq` authenticates reuse. Existing table changes
//! must continue through COW mutation or replacement, so a cached table cannot
//! change in place and each changed table gets its own index. Equal copied table
//! contents do not authenticate another retained table's derived index.
//!
//! One deferred-entry walk owns these indexes while it revisits the exact
//! tables of the incoming world and republished outcomes. Entries retain no
//! collector, and the walk drops the indexes before publishing its bindings.
//! Only namespace holders are indexed. Full metadata, frame, actual incoming and
//! completion-outcome states remain with their existing owners and consumers.

use super::{DeferredImplementationId, MayBinding, SourceCommandTable};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use tcl_names::command::BindingKind;
use tcl_names::namespace::SourceNamespaceKey;

type BindingTable = SourceCommandTable<BTreeSet<MayBinding>>;

pub(super) struct DeferredNamespaceIndex {
    namespaces: BTreeMap<DeferredImplementationId, BTreeSet<SourceNamespaceKey>>,
}

impl DeferredNamespaceIndex {
    fn from_bindings(bindings: &BindingTable, mut count_row: impl FnMut(usize)) -> Self {
        let mut namespaces: BTreeMap<DeferredImplementationId, BTreeSet<SourceNamespaceKey>> =
            BTreeMap::new();
        for (slot, alternatives) in bindings.iter() {
            count_row(alternatives.len());
            for binding in alternatives {
                let MayBinding::Target(target) = binding else {
                    continue;
                };
                if target.kind != BindingKind::Proc {
                    continue;
                }
                let Some(token) = &target.token else { continue };
                let implementation = DeferredImplementationId {
                    command: token.origin.clone(),
                    generation: target.implementation_generation,
                    allocation: target.implementation_allocation.clone(),
                };
                namespaces
                    .entry(implementation)
                    .or_default()
                    .insert(slot.holder().into_owned());
            }
        }
        Self { namespaces }
    }
    pub(super) fn for_implementation(
        &self,
        implementation: &DeferredImplementationId,
    ) -> Option<&BTreeSet<SourceNamespaceKey>> {
        self.namespaces.get(implementation)
    }
}

struct TableIndexEntry {
    // Retaining the exact table prevents allocator reuse and forces existing
    // COW mutations to detach.
    bindings: Arc<BindingTable>,
    index: Arc<DeferredNamespaceIndex>,
}

#[cfg_attr(not(any(test, debug_assertions)), derive(Default))]
pub(super) struct DeferredNamespaceIndexes {
    entries: HashMap<usize, TableIndexEntry>,
    #[cfg(any(test, debug_assertions))]
    trace: bool,
    #[cfg(any(test, debug_assertions))]
    requests: usize,
    #[cfg(any(test, debug_assertions))]
    builds: usize,
    #[cfg(any(test, debug_assertions))]
    rows: usize,
    #[cfg(any(test, debug_assertions))]
    alternatives: usize,
}

#[cfg(any(test, debug_assertions))]
impl Default for DeferredNamespaceIndexes {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            trace: tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES").is_some(),
            requests: 0,
            builds: 0,
            rows: 0,
            alternatives: 0,
        }
    }
}

impl DeferredNamespaceIndexes {
    pub(super) fn for_bindings(
        &mut self,
        bindings: &Arc<BindingTable>,
    ) -> Arc<DeferredNamespaceIndex> {
        #[cfg(any(test, debug_assertions))]
        if self.trace {
            self.requests = self.requests.wrapping_add(1);
        }
        let address = Arc::as_ptr(bindings) as usize;
        let entry = self.entries.entry(address).or_insert_with(|| {
            #[cfg(any(test, debug_assertions))]
            if cfg!(test) || self.trace {
                self.builds = self.builds.wrapping_add(1);
            }
            #[cfg(any(test, debug_assertions))]
            let (mut rows, mut alternatives) = (0, 0);
            let index = DeferredNamespaceIndex::from_bindings(bindings, |count| {
                #[cfg(any(test, debug_assertions))]
                if self.trace {
                    rows += 1;
                    alternatives += count;
                }
                #[cfg(not(any(test, debug_assertions)))]
                let _ = count;
            });
            #[cfg(any(test, debug_assertions))]
            if self.trace {
                self.rows = self.rows.wrapping_add(rows);
                self.alternatives = self.alternatives.wrapping_add(alternatives);
            }
            TableIndexEntry {
                bindings: Arc::clone(bindings),
                index: Arc::new(index),
            }
        });
        debug_assert!(Arc::ptr_eq(&entry.bindings, bindings));
        Arc::clone(&entry.index)
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) const fn trace_counts(&self) -> (usize, usize, usize, usize) {
        (self.requests, self.builds, self.rows, self.alternatives)
    }
}
