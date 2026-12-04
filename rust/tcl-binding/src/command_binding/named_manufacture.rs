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

//! Original named instance cells at the actual constructor boundary.

use super::{
    Arc, BTreeSet, MayBinding, ModuleCommandBindings, SourceExecutionContext,
    SourceObjectInstanceProof,
};
use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_names::command::{BindingKind, SourceCommandKey};

/// Genuine original name and a fresh current command cell. This pre-operation
/// selection grants no constructor completion or native object allocation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct OriginalNamedManufacture {
    input: SignatureSourceNameInput,
    key: SourceCommandKey,
}

/// Historical full-name result issued by a complete source constructor at its
/// actual surviving named allocation. It grants no written word, current table
/// liveness or physical native object authority.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OriginalObjectCommandNameResult {
    allocation: tcl_names::variable::SourceObjectAllocation,
    requested: SignatureSourceNameInput,
    slot: tcl_core_types::ByteCommandSlot,
    policy: tcl_syntax::naming::NamePolicyProtocol,
}

impl OriginalObjectCommandNameResult {
    pub(crate) fn requested_name_input(&self) -> &SignatureSourceNameInput {
        &self.requested
    }
    pub(crate) fn slot(&self) -> &tcl_core_types::ByteCommandSlot {
        &self.slot
    }
    pub(crate) fn policy(&self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.policy
    }
}

impl OriginalNamedManufacture {
    pub(super) fn capture(
        input: &SignatureSourceNameInput,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Self> {
        if state.has_opaque_domain()
            || !input.is_current(&state.source_variables)
            || matches!(input, SignatureSourceNameInput::OriginalVariableRoot(_))
        {
            return None;
        }
        let key = state.original_publication_key(
            &context.namespace_identity(),
            input,
            super::namespace_slots::PublicationPurpose::Object,
        )?;
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_COMMAND_TABLE").is_some() {
            eprintln!(
                "ORIGINAL_NAMED_CELL key={key:?} current={} namespace={} unknown_holder={} cell={:?}",
                input.is_current(&state.source_variables),
                state.namespaces.contains(key.holder().as_ref()),
                state
                    .unknown_lookup_namespaces
                    .contains(key.holder().as_ref()),
                state.original_bindings_for_key(&key)
            );
        }
        let SourceCommandKey::Slot { namespace, simple } = &key else {
            return None;
        };
        if simple.as_bytes().is_empty()
            || !state.namespaces.contains(namespace)
            || state.unknown_lookup_namespaces.contains(namespace)
            || state.original_bindings_for_key(&key)? != BTreeSet::from([MayBinding::Missing])
        {
            return None;
        }
        Some(Self {
            input: input.clone(),
            key,
        })
    }

    pub(super) fn result(
        &self,
        proof: &SourceObjectInstanceProof,
        outcomes: &super::SourceOutcomes,
    ) -> Option<OriginalObjectCommandNameResult> {
        if outcomes.normal_completion.is_none() || !outcomes.abrupt.is_empty() {
            return None;
        }
        let state = outcomes.normal.as_deref()?;
        if !state.receiver_allocation_is_current(proof) {
            return None;
        }
        let policy = self.input.policy();
        if state.baseline.execution_name_policy?.native_recipe()? != policy {
            return None;
        }
        let key = state.constructed_command_key(proof)?;
        Some(OriginalObjectCommandNameResult {
            allocation: proof.allocation().clone(),
            requested: self.input.clone(),
            slot: state.original_byte_slot_for_key(key, policy)?,
            policy,
        })
    }

    pub(super) fn install(&self, site: u32, state: &mut ModuleCommandBindings) -> Option<()> {
        if !self.input.is_current(&state.source_variables)
            || state.original_bindings_for_key(&self.key)? != BTreeSet::from([MayBinding::Missing])
        {
            return None;
        }
        let policy = self.input.policy();
        let slot = state.original_byte_slot_for_key(&self.key, policy)?;
        let preserve_dispatcher = slot.namespace.is_root();
        let dispatcher = state.object_instances.receiver_dispatcher_generation;
        let receivers = preserve_dispatcher.then(|| state.object_instances.receivers.clone());
        state.install(
            self.key.clone(),
            MayBinding::Target(super::ResolvedCommandTarget {
                command: ModuleCommandBindings::command_key_label(&self.key).unwrap_or_default(),
                prepended: Vec::new(),
                registry_backed: false,
                kind: BindingKind::Command,
                implementation_generation: site,
                terminal: true,
                target_lookup: tcl_registry::AliasTargetLookup::Global,
                token: None,
                implementation_allocation: None,
            }),
        );
        if let Some(receivers) = receivers {
            let objects = Arc::make_mut(&mut state.object_instances);
            objects.receiver_dispatcher_generation = dispatcher;
            objects.receivers = receivers;
        }
        Some(())
    }

    pub(super) fn retain(
        &self,
        proof: &mut Arc<SourceObjectInstanceProof>,
        state: &mut ModuleCommandBindings,
    ) -> Option<()> {
        let bindings = state.original_bindings_for_key(&self.key)?;
        let alternatives = bindings.iter().collect::<Vec<_>>();
        let [MayBinding::Target(target)] = alternatives.as_slice() else {
            return None;
        };
        if target.kind != BindingKind::Command
            || target.registry_backed
            || !target.terminal
            || !target.prepended.is_empty()
        {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_COMMAND_TABLE").is_some() {
            eprintln!(
                "ORIGINAL_NAMED_ALLOCATION site={} command_incarnation={:?} object_incarnation={:?} same_site={} same_namespace={} same_token={}",
                allocation.site.offset,
                allocation.incarnation,
                proof.allocation().incarnation,
                allocation.site == proof.allocation().site,
                allocation.namespace == self.key.holder().as_ref().clone(),
                target
                    .token
                    .as_ref()
                    .is_some_and(|token| token.allocation.as_ref() == Some(allocation))
            );
        }
        if allocation.site != proof.allocation().site
            || allocation.incarnation != proof.allocation().incarnation
            || allocation.namespace != self.key.holder().as_ref().clone()
            || target.token.as_ref()?.allocation.as_ref() != Some(allocation)
        {
            return None;
        }
        let identity = target.token.clone()?;
        Arc::make_mut(proof).receiver_dispatcher_generation =
            state.object_instances.receiver_dispatcher_generation;
        Arc::make_mut(&mut state.object_instances)
            .named
            .insert(identity, Arc::clone(proof));
        Some(())
    }
}

impl ModuleCommandBindings {
    /// The current exact cell of this actual named allocation. Reporting text
    /// cannot establish its presence or decide whether construction deleted it.
    pub(super) fn constructed_command_key(
        &self,
        proof: &SourceObjectInstanceProof,
    ) -> Option<&SourceCommandKey> {
        let mut slots = self.bindings.iter().filter_map(|(key, bindings)| {
            let alternatives = bindings.iter().collect::<Vec<_>>();
            let [MayBinding::Target(target)] = alternatives.as_slice() else {
                return None;
            };
            if !target.terminal || !target.prepended.is_empty() {
                return None;
            }
            let receiver = self.object_instances.named.get(target.token.as_ref()?)?;
            (receiver.allocation() == proof.allocation()).then_some(key)
        });
        let key = slots.next()?;
        slots.next().is_none().then_some(key)
    }
}
