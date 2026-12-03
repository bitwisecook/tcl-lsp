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

//! Native entry inventory retained for conditional source syntax only.

use super::{AdviceCell, AdviceGraph};
use tcl_registry::model::ContextRegistry;
use tcl_runtime_api::native_compilation::{NativeCommandImplementation, NativeCompilationEntry};

impl AdviceGraph {
    pub(super) fn retain_native_baseline(
        &mut self,
        context: &ContextRegistry,
        entry: &NativeCompilationEntry,
    ) -> Option<()> {
        // naming.source.native-baseline-conditional-source-roles
        // docs/design/analysis/name-resolution-proofs/native-baseline-conditional-source-roles.md
        if !entry.closed || self.policy.native() != entry.command_name_policy() {
            return None;
        }
        let current = entry.namespace_context(entry.current_namespace).ok()?;
        if !current.visible || !current.path.is_root() {
            return None;
        }
        if entry.command_name_policy()?.recipe().is_jim084()
            && current.jim_namespace_object.as_ref()?.as_bytes() != b""
        {
            return None;
        }
        // Catalogue availability cannot restore an implementation absent from
        // the authentic closed native entry. Installed opaque rows shadow it.
        for cell in self.cells.values_mut() {
            *cell = AdviceCell::Deleted;
        }
        self.namespaces.clear();
        self.namespaces.extend(
            entry
                .namespaces
                .iter()
                .filter(|row| row.visible)
                .map(|row| row.path.clone()),
        );
        let mut installed = std::collections::BTreeSet::new();
        for row in &entry.commands {
            let namespace = entry.namespace_context(row.namespace_token).ok()?;
            if !namespace.visible {
                continue;
            }
            if namespace.path != row.slot.namespace {
                return None;
            }
            let cell = match &row.implementation {
                NativeCommandImplementation::Registry { identity, .. }
                    if context
                        .context()
                        .resolve_spec(context.commands().facts(), identity)
                        .is_some() =>
                {
                    AdviceCell::Descriptor(identity.clone(), Vec::new())
                }
                NativeCommandImplementation::Registry { .. }
                | NativeCommandImplementation::Alias { .. }
                | NativeCommandImplementation::PartialAlias { .. }
                | NativeCommandImplementation::Imported { .. }
                | NativeCommandImplementation::Opaque => AdviceCell::Shadowed,
            };
            let key = row.slot.clone();
            if installed.insert(key.clone()) {
                self.cells.insert(key, cell);
            } else {
                self.cells.insert(key, AdviceCell::Shadowed);
            }
        }
        self.native_baseline = true;
        Some(())
    }
}
