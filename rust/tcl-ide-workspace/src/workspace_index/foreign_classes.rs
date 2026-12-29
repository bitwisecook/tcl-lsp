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

//! The classes other documents write that one document can meet, for the
//! checks on their instances (#2613).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use tcl_binding::declarations::WorkspaceClassDefs;

use super::{WorkspaceClass, WorkspaceIndex};

/// Live class records by qualified name, built once for every document.
pub struct ForeignClassLookup<'a> {
    index: &'a WorkspaceIndex,
    by_name: HashMap<&'a str, Vec<&'a WorkspaceClass>>,
}

impl WorkspaceIndex {
    #[must_use]
    pub fn foreign_class_lookup(&self) -> ForeignClassLookup<'_> {
        let mut by_name: HashMap<&str, Vec<&WorkspaceClass>> = HashMap::new();
        for class in self.live_classes() {
            by_name
                .entry(class.qualified_name.as_str())
                .or_default()
                .push(class);
        }
        for records in by_name.values_mut() {
            records.sort_by_key(|class| (class.uri.as_str(), class.name_span.start()));
        }
        ForeignClassLookup {
            index: self,
            by_name,
        }
    }
}

impl ForeignClassLookup<'_> {
    /// The records other documents hold of the classes `uri` can meet: those
    /// its calls could name, those it extends, and their superclasses and
    /// mixins. `None` when there are none.
    #[must_use]
    pub fn defs_for(&self, uri: &str) -> Option<WorkspaceClassDefs> {
        let doc = &self.index.docs[*self.index.slots.get(uri)?];
        let mut wanted: BTreeSet<&str> = doc
            .invocations
            .iter()
            .flat_map(|invocation| &invocation.resolution_candidates)
            .chain(doc.classes.iter().map(|class| &class.qualified_name))
            .filter_map(|name| self.by_name.get_key_value(name.as_str()))
            .map(|(name, _)| *name)
            .collect();
        let mut queue: Vec<&str> = wanted.iter().copied().collect();
        while let Some(name) = queue.pop() {
            for class in self.by_name.get(name).into_iter().flatten() {
                for written in class.superclasses.iter().chain(&class.mixins) {
                    if let Some(resolved) = self.index.resolve_class_relation(class, written)
                        && let Some((found, _)) = self.by_name.get_key_value(resolved.as_str())
                        && wanted.insert(found)
                    {
                        queue.push(found);
                    }
                }
            }
        }
        let mut out = WorkspaceClassDefs::new();
        for name in wanted {
            for class in &self.by_name[name] {
                if class.uri != uri {
                    out.entry(name.to_owned())
                        .or_default()
                        .push(Arc::clone(&class.record));
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}
