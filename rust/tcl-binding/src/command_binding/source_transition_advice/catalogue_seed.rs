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

//! Pure catalogue geometry, independent of source walks and Native overlays.

use super::{
    AdviceCell, AdviceNamingPolicy, Arc, ByteCommandSlot, ByteNamespacePath, ContextRegistry,
    InvocationDialect, NameBytes, NamePolicyProtocol, NativeNameProtocol, root_context,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, Weak};

pub(super) struct AdviceCatalogueSeed {
    cells: crate::command_binding::SharedSourceInventory<
        rustc_hash::FxHashMap<ByteCommandSlot, AdviceCell>,
    >,
    namespaces: crate::command_binding::SharedSourceInventory<BTreeSet<ByteNamespacePath>>,
    namespace_exports: BTreeMap<ByteNamespacePath, Vec<NameBytes>>,
}

impl AdviceCatalogueSeed {
    pub(super) fn cells(
        &self,
    ) -> crate::command_binding::SharedSourceInventory<
        rustc_hash::FxHashMap<ByteCommandSlot, AdviceCell>,
    > {
        self.cells.clone()
    }
    pub(super) fn namespaces(
        &self,
    ) -> crate::command_binding::SharedSourceInventory<BTreeSet<ByteNamespacePath>> {
        self.namespaces.clone()
    }
    pub(super) fn namespace_exports(&self) -> BTreeMap<ByteNamespacePath, Vec<NameBytes>> {
        self.namespace_exports.clone()
    }
    pub(super) fn build(context: &ContextRegistry, policy: &AdviceNamingPolicy) -> Option<Self> {
        let mut seed = Self {
            cells: rustc_hash::FxHashMap::default().into(),
            namespaces: BTreeSet::from([ByteNamespacePath::root()]).into(),
            namespace_exports: BTreeMap::new(),
        };
        for command in context.commands().facts().command_names() {
            if context
                .context()
                .resolve_spec(context.commands().facts(), command)
                .is_none()
            {
                continue;
            }
            let key = match policy.native().map(NamePolicyProtocol::recipe) {
                Some(NativeNameProtocol::C(_)) => {
                    let native = policy.native()?;
                    native
                        .recipe()
                        .command_c_api_publication_slot(root_context(native), command.as_bytes())
                        .ok()?
                }
                Some(NativeNameProtocol::Jim084) => ByteCommandSlot::new(
                    ByteNamespacePath::root(),
                    NameBytes::from(command.as_bytes()),
                ),
                None => AdviceNamingPolicy::logical_slot(command.as_bytes())?,
            };
            seed.namespaces.insert(key.namespace.clone());
            if context
                .commands()
                .facts()
                .get(command)
                .is_some_and(|spec| spec.is_namespace_exported)
            {
                seed.namespace_exports
                    .entry(key.namespace.clone())
                    .or_default()
                    .push(key.simple.clone());
            }
            seed.cells
                .insert(key, AdviceCell::Descriptor(command.to_owned(), Vec::new()));
        }
        Some(seed)
    }
}

struct SeedEntry {
    commands: Weak<tcl_registry::CommandRegistry>,
    generation: tcl_registry::RegistrySemanticKey,
    context: tcl_registry::model::ResolvedContext,
    policy: AdviceNamingPolicy,
    dialect: InvocationDialect,
    seed: Option<Arc<AdviceCatalogueSeed>>,
}

impl SeedEntry {
    fn matches(
        &self,
        context: &ContextRegistry,
        policy: &AdviceNamingPolicy,
        dialect: InvocationDialect,
        generation: &tcl_registry::RegistrySemanticKey,
    ) -> bool {
        let policy_matches = match (&self.policy, policy) {
            (AdviceNamingPolicy::Native(old), AdviceNamingPolicy::Native(new)) => old == new,
            (AdviceNamingPolicy::Logical(old), AdviceNamingPolicy::Logical(new)) => old == new,
            _ => false,
        };
        self.commands.ptr_eq(&Arc::downgrade(context.commands()))
            && self.generation == *generation
            && self.context == *context.context()
            && policy_matches
            && self.dialect == dialect
    }
}

/// A bounded derived memo only; original baseline equality remains unchanged.
#[derive(Default)]
pub(in crate::command_binding) struct AdviceCatalogueSeedMemo {
    entries: Mutex<Vec<SeedEntry>>,
}

impl std::fmt::Debug for AdviceCatalogueSeedMemo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AdviceCatalogueSeedMemo")
            .finish_non_exhaustive()
    }
}

impl AdviceCatalogueSeedMemo {
    /// The process-wide memo. A seed is a pure function of its complete key,
    /// and a registry's weak handle keeps its address from being reused.
    pub(super) fn shared() -> &'static Self {
        static SHARED: std::sync::OnceLock<AdviceCatalogueSeedMemo> = std::sync::OnceLock::new();
        SHARED.get_or_init(Self::default)
    }

    pub(super) fn get(
        &self,
        context: &ContextRegistry,
        policy: &AdviceNamingPolicy,
        dialect: InvocationDialect,
    ) -> Option<Arc<AdviceCatalogueSeed>> {
        const MAX_SEEDS: usize = 8;
        let generation = context.commands().facts().snapshot().semantic_key();
        {
            let Ok(mut entries) = self.entries.lock() else {
                return AdviceCatalogueSeed::build(context, policy).map(Arc::new);
            };
            entries.retain(|entry| entry.commands.strong_count() != 0);
            if let Some(entry) = entries
                .iter()
                .find(|entry| entry.matches(context, policy, dialect, &generation))
            {
                return entry.seed.clone();
            }
        }
        // Availability and coordinate work never runs under the memo lock.
        let seed = AdviceCatalogueSeed::build(context, policy).map(Arc::new);
        if generation != context.commands().facts().snapshot().semantic_key() {
            return AdviceCatalogueSeed::build(context, policy).map(Arc::new);
        }
        let Ok(mut entries) = self.entries.lock() else {
            return seed;
        };
        entries.retain(|entry| entry.commands.strong_count() != 0);
        if let Some(entry) = entries
            .iter()
            .find(|entry| entry.matches(context, policy, dialect, &generation))
        {
            return entry.seed.clone();
        }
        if entries.len() >= MAX_SEEDS {
            entries.remove(0);
        }
        entries.push(SeedEntry {
            commands: Arc::downgrade(context.commands()),
            generation,
            context: context.context().clone(),
            policy: policy.clone(),
            dialect,
            seed: seed.clone(),
        });
        seed
    }
}
