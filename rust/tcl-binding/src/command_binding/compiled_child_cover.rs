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

//! Which compiled children can cover a command, by its offset.

use super::compiled_preflight::SourceCompiledChild;
use super::shared_inventory::InventoryIndexCache;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::SourceOriginId;

type CompiledChildren = BTreeMap<CommandAllocationSite, Vec<SourceCompiledChild>>;

pub(super) type CompiledChildCoverCache = InventoryIndexCache<CompiledChildren, CompiledChildCover>;

/// For each stretch of one source, the sites of the children whose text
/// covers it, in site order.
pub(super) struct CompiledChildCover(BTreeMap<u32, Vec<CommandAllocationSite>>);

impl CompiledChildCover {
    pub(super) fn new(children: &CompiledChildren, source: &Arc<SourceOriginId>) -> Self {
        let mut edges = BTreeMap::<u32, (Vec<u32>, Vec<u32>)>::new();
        for (site, children) in children {
            let length = children.iter().map(|child| child.script.text.len()).max();
            let Some(length) = length.filter(|length| *length > 0) else {
                continue;
            };
            if site.source != *source {
                continue;
            }
            edges.entry(site.offset).or_default().0.push(site.offset);
            if let Some(end) = u32::try_from(length)
                .ok()
                .and_then(|length| site.offset.checked_add(length))
            {
                edges.entry(end).or_default().1.push(site.offset);
            }
        }
        let mut open = BTreeSet::new();
        Self(
            edges
                .into_iter()
                .map(|(at, (starts, ends))| {
                    for offset in ends {
                        open.remove(&offset);
                    }
                    open.extend(starts);
                    let sites = open
                        .iter()
                        .map(|&offset| CommandAllocationSite {
                            source: Arc::clone(source),
                            offset,
                        })
                        .collect();
                    (at, sites)
                })
                .collect(),
        )
    }

    pub(super) fn at(&self, offset: u32) -> &[CommandAllocationSite] {
        self.0
            .range(..=offset)
            .next_back()
            .map_or(&[], |(_, sites)| sites)
    }
}
