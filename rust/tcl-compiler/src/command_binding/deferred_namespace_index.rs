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
//! A collector clone starts with an empty cache; warmth affects neither semantic
//! equality nor Debug output. Entries retain no collector and introduce no Arc
//! cycle. Index construction runs outside the cache mutex through `OnceLock`.
//! Only namespace holders are indexed. Full metadata, frame, actual incoming and
//! completion-outcome states remain with their existing owners and consumers.

use super::{DeferredImplementationId, MayBinding, SourceCommandTable};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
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
    // COW mutations to detach. Bucket lookup independently checks Arc identity.
    bindings: Arc<BindingTable>,
    index: OnceLock<Arc<DeferredNamespaceIndex>>,
}

#[cfg_attr(not(any(test, debug_assertions)), derive(Default))]
pub(super) struct DeferredNamespaceIndexCache {
    entries: Mutex<HashMap<usize, Arc<TableIndexEntry>>>,
    #[cfg(any(test, debug_assertions))]
    trace: bool,
    #[cfg(any(test, debug_assertions))]
    requests: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, debug_assertions))]
    builds: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, debug_assertions))]
    rows: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, debug_assertions))]
    alternatives: std::sync::atomic::AtomicUsize,
}
#[cfg(any(test, debug_assertions))]
impl Default for DeferredNamespaceIndexCache {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
            trace: tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES").is_some(),
            requests: std::sync::atomic::AtomicUsize::default(),
            builds: std::sync::atomic::AtomicUsize::default(),
            rows: std::sync::atomic::AtomicUsize::default(),
            alternatives: std::sync::atomic::AtomicUsize::default(),
        }
    }
}
// A forked collector starts with an empty derived cache. Warmth contributes
// neither to retained semantic equality nor to diagnostic Debug output.
impl Clone for DeferredNamespaceIndexCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl std::fmt::Debug for DeferredNamespaceIndexCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DeferredNamespaceIndexCache")
    }
}
impl DeferredNamespaceIndexCache {
    pub(super) fn for_bindings(&self, bindings: &Arc<BindingTable>) -> Arc<DeferredNamespaceIndex> {
        #[cfg(any(test, debug_assertions))]
        if self.trace {
            self.requests
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        // The address is an indexing bucket only. The actual strong table Arc
        // below proves reuse, independently of hashes or displayed names.
        let address = Arc::as_ptr(bindings) as usize;
        let entry = {
            let mut entries = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(entry) = entries
                .get(&address)
                .filter(|entry| Arc::ptr_eq(&entry.bindings, bindings))
            {
                Arc::clone(entry)
            } else {
                let entry = Arc::new(TableIndexEntry {
                    bindings: Arc::clone(bindings),
                    index: OnceLock::new(),
                });
                entries.insert(address, Arc::clone(&entry));
                entry
            }
        };
        // No table traversal or future callback runs under the memo mutex.
        Arc::clone(entry.index.get_or_init(|| {
            #[cfg(any(test, debug_assertions))]
            if cfg!(test) || self.trace {
                self.builds
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            #[cfg(any(test, debug_assertions))]
            let (mut rows, mut alternatives) = (0, 0);
            let index = DeferredNamespaceIndex::from_bindings(&entry.bindings, |count| {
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
                self.rows
                    .fetch_add(rows, std::sync::atomic::Ordering::Relaxed);
                self.alternatives
                    .fetch_add(alternatives, std::sync::atomic::Ordering::Relaxed);
            }
            Arc::new(index)
        }))
    }
    #[cfg(any(test, debug_assertions))]
    pub(super) fn trace_counts(&self) -> (usize, usize, usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.requests.load(Relaxed),
            self.builds.load(Relaxed),
            self.rows.load(Relaxed),
            self.alternatives.load(Relaxed),
        )
    }
}
