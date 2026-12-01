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

//! Original body intervals derived from one exact retained declaration inventory.

use super::{DeferredImplementationId, DeferredSourceBody};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use tcl_names::origin::SourceOriginId;

type Inventory = BTreeMap<DeferredImplementationId, DeferredSourceBody>;

struct BodyRange {
    implementation: DeferredImplementationId,
    start: u32,
    end: u64,
    prefix_end: u64,
    length: usize,
}

pub(super) struct DeferredBodyIndex {
    inventory: Weak<Inventory>,
    origins: BTreeMap<Arc<SourceOriginId>, Vec<BodyRange>>,
}

impl DeferredBodyIndex {
    fn build(inventory: &Arc<Inventory>) -> Self {
        let mut origins: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (implementation, body) in inventory.iter() {
            let Some(origin) = &body.source_origin else {
                continue;
            };
            origins
                .entry(Arc::clone(origin))
                .or_default()
                .push(BodyRange {
                    implementation: implementation.clone(),
                    start: body.offset,
                    end: u64::from(body.offset) + body.source.len() as u64,
                    prefix_end: 0,
                    length: body.source.len(),
                });
        }
        for ranges in origins.values_mut() {
            ranges.sort_unstable_by_key(|range| range.start);
            let mut end = 0;
            for range in ranges {
                end = end.max(range.end);
                range.prefix_end = end;
            }
        }
        Self {
            inventory: Arc::downgrade(inventory),
            origins,
        }
    }

    /// Preserve all innermost candidates, including conflicting equal spans.
    /// This index supplies no frame, namespace, formal, compiler or Native role.
    pub(super) fn innermost<'a>(
        &self,
        inventory: &'a Arc<Inventory>,
        origin: &Arc<SourceOriginId>,
        offset: u32,
    ) -> Vec<&'a DeferredSourceBody> {
        if !self
            .inventory
            .upgrade()
            .is_some_and(|original| Arc::ptr_eq(&original, inventory))
        {
            return Vec::new();
        }
        let Some(ranges) = self.origins.get(origin) else {
            return Vec::new();
        };
        let mut cursor = ranges.partition_point(|range| range.start <= offset);
        let mut shortest = usize::MAX;
        let mut selected = Vec::new();
        while cursor != 0 {
            cursor -= 1;
            let range = &ranges[cursor];
            if range.prefix_end <= u64::from(offset) {
                break;
            }
            if u64::from(offset) >= range.end || range.length > shortest {
                continue;
            }
            if range.length < shortest {
                shortest = range.length;
                selected.clear();
            }
            selected.push(&range.implementation);
        }
        // The original worker visits the exact inventory's ordered entries.
        selected.sort_unstable();
        selected
            .into_iter()
            .filter_map(|id| inventory.get(id))
            .collect()
    }
}

struct RetainedIndex {
    inventory: Weak<Inventory>,
    index: Arc<DeferredBodyIndex>,
}

/// One derived index; inventory detachment replaces it rather than retaining
/// every earlier flow world. The Weak owner prevents allocator reuse and does
/// not force cloning the inventory's body payloads on an exclusive mutation.
#[derive(Default)]
pub(super) struct DeferredBodyIndexCache(Mutex<Option<RetainedIndex>>);

impl Clone for DeferredBodyIndexCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl std::fmt::Debug for DeferredBodyIndexCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeferredBodyIndexCache")
    }
}
impl DeferredBodyIndexCache {
    pub(super) fn for_inventory(&self, inventory: &Arc<Inventory>) -> Arc<DeferredBodyIndex> {
        {
            let held = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(held) = held.as_ref()
                && held
                    .inventory
                    .upgrade()
                    .is_some_and(|original| Arc::ptr_eq(&original, inventory))
            {
                return Arc::clone(&held.index);
            }
        }
        // Construction and semantic source comparisons run outside the mutex.
        let index = Arc::new(DeferredBodyIndex::build(inventory));
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(RetainedIndex {
            inventory: Arc::downgrade(inventory),
            index: Arc::clone(&index),
        });
        index
    }
}
