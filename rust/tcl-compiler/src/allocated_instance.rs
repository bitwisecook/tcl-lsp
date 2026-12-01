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

//! Physical storage of an actual bounded object allocation.

use crate::var_resolve::{
    ContentsPresence, ResolveContext, VariableFrameKind, VariableProofRelocation,
};
use std::collections::HashSet;
use tcl_names::command::{AllocationIncarnation, CommandAllocationSite};
use tcl_names::place::{CellGeneration, CellIdentity, CellOwner};
use tcl_names::variable::{SourceObjectAllocation, VariableCellKey};
use tcl_registry::CommandRegistry;

/// Own-provider candidates retained at one actual entered instance activation.
/// Selection stays lazy because compiled primaries and runtime resolver roots
/// can address different variables with the same counted input bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OriginalReceiverVariableCandidates {
    activation: String,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    candidates: Vec<(
        crate::signature_scan::scope::SignatureSourceNameInput,
        tcl_names::place::Place,
    )>,
}

impl OriginalReceiverVariableCandidates {
    pub(crate) fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        Self {
            activation: relocation
                .activations
                .get(&self.activation)
                .cloned()
                .unwrap_or_else(|| self.activation.clone()),
            policy: self.policy,
            candidates: self
                .candidates
                .iter()
                .map(|(input, target)| (input.clone(), relocation.place(target)))
                .collect(),
        }
    }

    pub(crate) fn select(
        &self,
        supplied: &[u8],
        purpose: tcl_syntax::naming::NativeOoVariableResolverPurpose,
        context: &ResolveContext,
    ) -> Option<tcl_names::place::Place> {
        if context.activation.as_ref() != Some(&self.activation)
            || context.frame_kind != VariableFrameKind::Local
            || context.dynamic_bindings
            || context
                .execution_name_policy
                .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
                != Some(self.policy)
        {
            return Some(tcl_names::place::unknown_top());
        }
        if purpose == tcl_syntax::naming::NativeOoVariableResolverPurpose::RuntimeRoot
            && supplied.contains(&0)
            && !self.candidates.is_empty()
        {
            // Runtime lookup first searches installed locals. A full counted
            // CPP entry might already be linked even though the subsequent
            // CString resolver would not match it. Without that complete table
            // receipt neither a local nor object address is established.
            return Some(tcl_names::place::unknown_top());
        }
        let mut agreed = None;
        for (input, target) in &self.candidates {
            match tcl_syntax::naming::native_oo_variable_resolver_matches(
                self.policy.recipe(),
                purpose,
                input.bytes(),
                supplied,
            ) {
                Ok(false) => continue,
                Ok(true) => {}
                Err(_) => return Some(tcl_names::place::unknown_top()),
            }
            let mut selected = target.clone();
            let key = crate::var_resolve::cell_key(&selected);
            let cell = selected.cell.as_mut()?;
            if cell.interpreter != context.interpreter || cell.execution != context.execution {
                return Some(tcl_names::place::unknown_top());
            }
            cell.generation = context.generations.get(&key).copied().unwrap_or_default();
            if agreed
                .as_ref()
                .is_some_and(|previous| previous != &selected)
            {
                return Some(tcl_names::place::unknown_top());
            }
            agreed = Some(selected);
        }
        agreed
    }

    fn belongs_to(&self, allocation: &SourceObjectAllocation) -> bool {
        self.candidates.iter().any(|(_, target)| {
            matches!(target.cell.as_ref().map(|cell| &cell.owner), Some(CellOwner::AllocatedInstance(owner)) if owner.as_ref() == allocation)
        })
    }
}

/// Completion of a sequential native instance-variable link operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocatedInstanceLinkOutcome {
    /// Every selected local name is linked to the actual receiver's storage.
    Linked,
    /// A definitely invalid operand or occupied direct destination stopped linking.
    Error,
    /// An unresolved operand, destination, or owner retains a residual effect.
    Unknown,
}

pub(crate) fn relocate_allocation(
    allocation: &SourceObjectAllocation,
    relocation: &VariableProofRelocation,
) -> SourceObjectAllocation {
    SourceObjectAllocation {
        site: CommandAllocationSite {
            source: relocation.source_origin(&allocation.site.source),
            offset: relocation.source_offset(allocation.site.offset),
        },
        frame: relocation.frame(&allocation.frame),
        incarnation: allocation.incarnation,
    }
}

/// Outward storage keys come from typed places, never object-name parsing.
pub(crate) fn outward_cell_keys(context: &ResolveContext) -> HashSet<VariableCellKey> {
    let mut keys = HashSet::new();
    for (key, place) in &context.contents_presence_slots {
        if matches!(
            place.cell.as_ref().map(|cell| &cell.owner),
            Some(CellOwner::AllocatedInstance(_))
        ) {
            keys.insert(key.clone());
            keys.insert(crate::var_resolve::cell_key(place));
            if let Some(key) = crate::var_resolve::canonical_binding_value_key(place) {
                keys.insert(key);
            }
            keys.insert(crate::var_resolve::trace_key(place));
        }
    }
    keys
}

pub(crate) fn relocation_with_cell_keys<'a>(
    context: &ResolveContext,
    relocation: &'a VariableProofRelocation,
) -> std::borrow::Cow<'a, VariableProofRelocation> {
    if !context.contents_presence_slots.values().any(|place| {
        matches!(
            place.cell.as_ref().map(|cell| &cell.owner),
            Some(CellOwner::AllocatedInstance(_))
        )
    }) {
        return std::borrow::Cow::Borrowed(relocation);
    }
    let mut expanded = relocation.clone();
    for place in context.contents_presence_slots.values() {
        if !matches!(
            place.cell.as_ref().map(|cell| &cell.owner),
            Some(CellOwner::AllocatedInstance(_))
        ) {
            continue;
        }
        let relocated = relocation.place(place);
        let mut retain = |old: VariableCellKey, new: VariableCellKey| {
            expanded.storage_keys.insert(old, new);
        };
        retain(
            crate::var_resolve::cell_key(place),
            crate::var_resolve::cell_key(&relocated),
        );
        retain(
            crate::var_resolve::trace_key(place),
            crate::var_resolve::trace_key(&relocated),
        );
        if let (Some(old), Some(new)) = (
            crate::var_resolve::canonical_binding_value_key(place),
            crate::var_resolve::canonical_binding_value_key(&relocated),
        ) {
            retain(old, new);
        }
    }
    std::borrow::Cow::Owned(expanded)
}

impl ResolveContext {
    /// Retain own-provider declarations only after every local exclusion and
    /// observer obligation passes. This does not eagerly install local aliases;
    /// each variable access selects its independently supplied resolver purpose.
    pub(crate) fn link_original_instance_declarations(
        &mut self,
        allocation: &SourceObjectAllocation,
        inventory: &crate::command_binding::receiver_variable_inventory::OriginalReceiverVariableInventory,
        formals: Option<&crate::command_binding::formal_topology::OriginalFormalTopology>,
        registry: &CommandRegistry,
    ) -> AllocatedInstanceLinkOutcome {
        use AllocatedInstanceLinkOutcome as Outcome;
        if self
            .execution_name_policy
            .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
            != Some(inventory.policy())
            || allocation.incarnation == AllocationIncarnation::RepeatedFresh
            || self.frame_kind != VariableFrameKind::Local
            || self.binding_identity != crate::var_resolve::BindingIdentity::Bound
            || self.dynamic_bindings
        {
            return Outcome::Unknown;
        }
        let Some(activation) = self.activation.clone() else {
            return Outcome::Unknown;
        };
        if inventory.declarations().is_empty() {
            return Outcome::Linked;
        }
        let Some(formals) =
            formals.filter(|formals| formals.original_input().policy() == inventory.policy())
        else {
            return Outcome::Unknown;
        };
        let mut links = Vec::new();
        for input in inventory.declarations() {
            let name = input.bytes();
            if formals
                .parameters()
                .iter()
                .any(|formal| formal.name == name)
            {
                continue;
            }
            let simple = tcl_core_types::NameBytes::from(name);
            let key = VariableCellKey::Activation {
                identity: activation.clone(),
                simple: simple.clone(),
            };
            if self.unknown_bindings.contains(&key)
                || self.name_alias_bindings.contains_key(&key)
                || self.namespace_name_alias_bindings.contains_key(&key)
                || self.alias_bindings.contains_key(&key)
                || self.namespace_alias_bindings.contains_key(&key)
            {
                return Outcome::Unknown;
            }
            let mut slot = tcl_names::place::scalar(
                simple.try_utf8().unwrap_or_default(),
                tcl_names::place::LOCAL_NS,
                false,
            );
            slot.cell = Some(CellIdentity {
                owner: CellOwner::Activation(activation.clone()),
                name: simple.clone(),
                generation: self.generations.get(&key).copied().unwrap_or_default(),
                interpreter: self.interpreter.clone(),
                storage_domain: None,
                execution: self.execution,
            });
            if self.captured_contents_presence(&slot) != ContentsPresence::Undefined
                || self.unenumerated_observers_may_run(&slot)
                || [
                    tcl_registry::TraceOperation::Read,
                    tcl_registry::TraceOperation::Write,
                    tcl_registry::TraceOperation::Unset,
                ]
                .into_iter()
                .any(|operation| {
                    let observers = self.variable_observers_at(&slot, operation, registry);
                    observers.unknown_residual
                        || !observers.callbacks.is_empty()
                        || !observers.possible_callbacks.is_empty()
                })
            {
                return Outcome::Unknown;
            }
            let target = self.original_instance_declaration_target(allocation, simple);
            links.push((input.clone(), target));
        }
        self.original_receiver_variable_candidates =
            Some(std::sync::Arc::new(OriginalReceiverVariableCandidates {
                activation,
                policy: inventory.policy(),
                candidates: links,
            }));
        Outcome::Linked
    }

    fn original_instance_declaration_target(
        &self,
        allocation: &SourceObjectAllocation,
        simple: tcl_core_types::NameBytes,
    ) -> tcl_names::place::Place {
        let mut target = tcl_names::place::scalar(
            simple.try_utf8().unwrap_or_default(),
            tcl_names::place::LOCAL_NS,
            false,
        );
        target.cell = Some(CellIdentity {
            owner: CellOwner::AllocatedInstance(Box::new(allocation.clone())),
            name: simple,
            generation: CellGeneration::Incoming,
            interpreter: self.interpreter.clone(),
            storage_domain: None,
            execution: self.execution,
        });
        let generation = self
            .generations
            .get(&crate::var_resolve::cell_key(&target))
            .copied()
            .unwrap_or_default();
        target
            .cell
            .as_mut()
            .expect("original instance owner was installed")
            .generation = generation;
        target
    }

    /// Withdraw storage evidence for the exact object whose destruction was
    /// reached. Names and class labels cannot retire another allocation.
    pub fn retire_allocated_instance_variables(&mut self, allocation: &SourceObjectAllocation) {
        if self
            .original_receiver_variable_candidates
            .as_ref()
            .is_some_and(|candidates| candidates.belongs_to(allocation))
        {
            self.original_receiver_variable_candidates = None;
            self.dynamic_bindings = true;
        }
        self.closed_observer_allocations.remove(allocation);
        let places = self
            .contents_presence_slots
            .values()
            .filter(|place| {
                matches!(place.cell.as_ref().map(|cell| &cell.owner),
                Some(CellOwner::AllocatedInstance(owner)) if **owner == *allocation)
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut retired_keys = HashSet::new();
        for place in places {
            let root = crate::var_resolve::cell_key(&place);
            self.generations
                .insert(root.clone(), CellGeneration::Unknown);
            self.contents_kinds.remove(&root);
            if let Some(key) = crate::var_resolve::canonical_binding_value_key(&place) {
                retired_keys.insert(key.clone());
                self.forget_literal_value(&key);
                self.value_representations.remove(&key);
                self.contents_presence
                    .insert(key.clone(), ContentsPresence::Unknown);
                self.contents_origins
                    .insert(key, crate::var_resolve::ContentsOrigin::Unknown);
            }
        }
        self.contents_source_proofs.restore(
            &crate::contents_source::ContentsSourceProofs::default(),
            &|key| retired_keys.contains(key),
        );
        for (name, target) in &self.alias_bindings {
            if matches!(target.cell.as_ref().map(|cell| &cell.owner),
                Some(CellOwner::AllocatedInstance(owner)) if **owner == *allocation)
            {
                self.unknown_bindings.insert(name.clone());
            }
        }
    }

    /// Link original local operands to one current, uniquely bounded receiver.
    /// The source dispatcher proves the live receiver and builtin operation;
    /// this owner validates each local destination and preserves earlier links
    /// if a later operand fails. No namespace name or class label supplies storage.
    pub fn link_allocated_instance_variables(
        &mut self,
        allocation: &SourceObjectAllocation,
        names: &[Option<String>],
        registry: &CommandRegistry,
    ) -> AllocatedInstanceLinkOutcome {
        if allocation.incarnation == AllocationIncarnation::RepeatedFresh
            || self.frame_kind != VariableFrameKind::Local
            || self.activation.is_none()
            || self.dynamic_bindings
            || self.invocation_dialect.is_none_or(|dialect| {
                dialect.variable_lookup_policy != Some(tcl_dialect::VariableLookupPolicy::Tcl)
            })
        {
            return AllocatedInstanceLinkOutcome::Unknown;
        }
        for name in names {
            let Some(name) = name else {
                return AllocatedInstanceLinkOutcome::Unknown;
            };
            if !tcl_registry::definer::BuiltinObjectMethodOperation::ObjectVariableLinks
                .accepts_variable_link_name(name)
            {
                return AllocatedInstanceLinkOutcome::Error;
            }
            let slot = crate::var_resolve::resolve_alias_destination_slot(name, self, registry);
            if slot.dynamic || slot.cell.is_none() || self.unknown_bindings.contains(name) {
                return AllocatedInstanceLinkOutcome::Unknown;
            }
            if crate::variable_bindings::alias_destination_is_direct(self, name, &slot) {
                if self.captured_contents_presence(&slot) == ContentsPresence::Defined {
                    return AllocatedInstanceLinkOutcome::Error;
                }
                if self.traced.contains(&crate::var_resolve::cell_key(&slot))
                    || self
                        .trace_registrations
                        .contains_key(&crate::var_resolve::trace_key(&slot))
                {
                    return AllocatedInstanceLinkOutcome::Error;
                }
                if self.unenumerated_observers_may_run(&slot)
                    || self
                        .untracked_traces
                        .contains(&crate::var_resolve::cell_key(&slot))
                    || self.captured_contents_presence(&slot) != ContentsPresence::Undefined
                {
                    return AllocatedInstanceLinkOutcome::Unknown;
                }
            }
            let mut target = tcl_names::place::scalar(name, tcl_names::place::LOCAL_NS, false);
            target.cell = Some(CellIdentity {
                owner: CellOwner::AllocatedInstance(Box::new(allocation.clone())),
                name: name.into(),
                generation: CellGeneration::Incoming,
                interpreter: self.interpreter.clone(),
                storage_domain: None,
                execution: self.execution,
            });
            let generation = self
                .generations
                .get(&crate::var_resolve::cell_key(&target))
                .copied()
                .unwrap_or_default();
            target
                .cell
                .as_mut()
                .expect("instance owner was installed")
                .generation = generation;
            self.record_presence_slot(&target);
            let local_key = crate::var_resolve::cell_key(&slot);
            if let Some(wrapper) = self
                .raw_bindings
                .bindings
                .get(&local_key)
                .and_then(|key| self.raw_bindings.slots.get_mut(key))
            {
                wrapper.contents =
                    crate::raw_binding::RawBindingContents::Direct(Box::new(target.clone()));
            }
            self.name_alias_bindings.remove(name);
            self.unknown_bindings.remove(name);
            self.alias_bindings.insert(name.clone(), target);
        }
        AllocatedInstanceLinkOutcome::Linked
    }
}
