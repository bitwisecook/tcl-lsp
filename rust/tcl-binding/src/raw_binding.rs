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

//! Retained variable wrappers and callable-owned static storage.
//!
//! Jim can retain a `VarVal` containing either direct contents or a logical-level
//! name link. Retaining that wrapper differs from retaining its current target.
//! Named slots and retained allocations have typed, separate storage keys;
//! namespace component geometry and incarnation survive every capture and join.

use crate::var_resolve::{ResolveContext, VariableProofRelocation, canonical_place_key};
use std::collections::BTreeSet;
use tcl_core_types::NameBytes;
use tcl_names::command::AllocationIncarnation;
use tcl_names::place;
use tcl_names::place::{CellIdentity, CellOwner, Place};
use tcl_names::variable::RawBindingSlotId;
use tcl_names::variable::{
    CallableStorageIdentity, VariableCellKey, VariableCellSet, VariableCellTable,
};

/// Alpha relocation of a retained wrapper identity, which reaches the
/// variable proof relocation of binding.
pub trait RawBindingSlotRelocation {
    /// Alpha-relocate variable allocations while retaining external callable allocations.
    #[must_use]
    fn relocated(&self, relocation: &VariableProofRelocation) -> Self;
}

impl RawBindingSlotRelocation for RawBindingSlotId {
    fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        match self {
            Self::Variable(cell) => {
                let mut original = place::scalar(
                    cell.name.try_utf8().unwrap_or_default(),
                    place::LOCAL_NS,
                    false,
                );
                original.cell = Some((**cell).clone());
                Self::Variable(Box::new(relocation.place(&original).cell.unwrap()))
            }
            callable @ Self::Callable { .. } => callable.clone(),
        }
    }
}

/// Contents of a raw wrapper. A name link is resolved at access time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RawBindingContents {
    /// A retained direct value cell.
    Direct(Box<Place>),
    /// Jim stores an absolute logical level, whose activation can later be reused.
    SelectedName {
        /// Absolute interpreter frame level.
        level: u32,
        /// Already evaluated counted target, resolved at the retained logical level.
        name: NameBytes,
    },
    /// Unproved retargeting, allocation multiplicity or incoming wrapper contents.
    Unknown,
}

/// One typed wrapper allocation and its current contents.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RawBindingSlot {
    /// Retained allocation identity.
    pub identity: RawBindingSlotId,
    /// Direct contents or selected-name link.
    pub contents: RawBindingContents,
}

/// Shared wrapper world; frame views retain only binding tables in the contexts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RawBindingArena {
    /// Physical allocations, including wrappers retained after name deletion.
    pub slots: VariableCellTable<RawBindingSlot>,
    /// Named variable slots to their raw wrapper identities.
    pub bindings: VariableCellTable<VariableCellKey>,
    /// Allocations retained by callable statics.
    pub pinned: VariableCellSet,
    /// Local fallback entries installed from a callable static table.
    pub static_bindings: VariableCellSet,
    /// Unique retained array roots whose original members are undergoing teardown.
    pub retiring_arrays: VariableCellSet,
    /// Members retired before their frozen callbacks; indices are literal keys,
    /// separate from the typed retained-root allocation identity.
    pub retired_array_members: VariableCellTable<BTreeSet<tcl_core_types::NameBytes>>,
}

impl RawBindingArena {
    pub(crate) fn active_array_member(&self, receiver: &Place) -> bool {
        let Some(CellOwner::RetainedSlot(identity)) =
            receiver.cell.as_ref().map(|cell| &cell.owner)
        else {
            return false;
        };
        let key = identity.storage_key();
        receiver.index.is_some() && self.retiring_arrays.contains(&key)
            && self.slots.get(&key).is_some_and(|slot| {
                matches!(&slot.contents, RawBindingContents::Direct(root)
                    if root.kind == tcl_names::place::PlaceKind::ArrayWhole && root.cell == receiver.cell)
            })
    }

    /// Follow an existing direct element alias to its uniquely retained old root.
    /// Callable statics and selected-name wrappers do not supply this identity.
    pub(crate) fn retained_array_member(&self, original: &Place) -> Option<Place> {
        original.index.as_ref()?;
        let cell = original.cell.as_ref()?;
        let key = RawBindingSlotId::Variable(Box::new(cell.clone())).storage_key();
        let slot = self.slots.get(&key)?;
        if slot.identity != RawBindingSlotId::Variable(Box::new(cell.clone())) {
            return None;
        }
        let RawBindingContents::Direct(root) = &slot.contents else {
            return None;
        };
        if root.kind != tcl_names::place::PlaceKind::ArrayWhole {
            return None;
        }
        let mut member = original.clone();
        member.cell.clone_from(&root.cell);
        Some(member)
    }

    /// Publish a wrapper allocation. Conflicting identities never become equality proof.
    pub fn insert(&mut self, slot: RawBindingSlot) -> VariableCellKey {
        let key = slot.identity.storage_key();
        if let Some(existing) = self.slots.get_mut(&key) {
            if *existing != slot {
                existing.contents = RawBindingContents::Unknown;
            }
        } else {
            self.slots.insert(key.clone(), slot);
        }
        key
    }

    /// Join wrapper contents and named-slot ownership across executable paths.
    pub fn join(&mut self, other: &Self) {
        for (key, slot) in &mut self.slots {
            if other.slots.get(key) != Some(slot) {
                slot.contents = RawBindingContents::Unknown;
            }
        }
        for (key, slot) in &other.slots {
            self.slots
                .entry(key.clone())
                .or_insert_with(|| RawBindingSlot {
                    identity: slot.identity.clone(),
                    contents: RawBindingContents::Unknown,
                });
        }
        self.bindings
            .retain(|key, value| other.bindings.get(key) == Some(value));
        self.pinned.extend(other.pinned.iter().cloned());
        self.static_bindings
            .retain(|key| other.static_bindings.contains(key) && self.bindings.contains_key(key));
        self.retiring_arrays.retain(|key| {
            other.retiring_arrays.contains(key) && self.slots.get(key) == other.slots.get(key)
        });
        for (key, members) in &mut self.retired_array_members {
            if other.retired_array_members.get(key) != Some(members) {
                self.retiring_arrays.remove(key);
                if let Some(slot) = self.slots.get_mut(key) {
                    slot.contents = RawBindingContents::Unknown;
                }
            }
        }
        for (key, members) in &other.retired_array_members {
            self.retired_array_members
                .entry(key.clone())
                .or_insert_with(|| members.clone());
        }
    }

    /// Resolve a retained wrapper against the current logical frame stack.
    #[must_use]
    pub fn resolve(
        &self,
        key: &VariableCellKey,
        context: &ResolveContext,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Place {
        let mut current = key.clone();
        let mut visited = VariableCellSet::default();
        loop {
            if !visited.insert(current.clone()) {
                return place::unknown_top();
            }
            match self.slots.get(&current).map(|slot| &slot.contents) {
                Some(RawBindingContents::Direct(target)) => return (**target).clone(),
                Some(RawBindingContents::SelectedName { level, name }) => {
                    let Some(frame) =
                        context.selected_frame_context(tcl_registry::FrameLevel::Absolute(*level))
                    else {
                        return place::unknown_top();
                    };
                    let mut selected = frame;
                    selected.raw_bindings = self.clone();
                    let slot = raw_destination_bytes(name.as_bytes(), &selected, registry);
                    if let Some(next) = self.bindings.get(&crate::var_resolve::cell_key(&slot)) {
                        current.clone_from(next);
                    } else {
                        selected.raw_bindings = Self::default();
                        return raw_value_bytes(name.as_bytes(), &selected, registry);
                    }
                }
                _ => return place::unknown_top(),
            }
        }
    }

    /// Relocate the complete retained world without erasing external allocations.
    #[must_use]
    pub fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        let slots = self
            .slots
            .values()
            .map(|slot| {
                let identity = slot.identity.relocated(relocation);
                let contents = match &slot.contents {
                    RawBindingContents::Direct(target) => {
                        RawBindingContents::Direct(Box::new(relocation.place(target)))
                    }
                    other => other.clone(),
                };
                (
                    identity.storage_key(),
                    RawBindingSlot { identity, contents },
                )
            })
            .collect();
        let relocate_id = |key: &VariableCellKey| {
            self.slots.get(key).map_or_else(
                || relocation.cell_key(key),
                |slot| slot.identity.relocated(relocation).storage_key(),
            )
        };
        Self {
            slots,
            bindings: self
                .bindings
                .iter()
                .map(|(name, key)| (relocation.cell_key(name), relocate_id(key)))
                .collect(),
            pinned: self.pinned.iter().map(relocate_id).collect(),
            static_bindings: self
                .static_bindings
                .iter()
                .map(|key| relocation.cell_key(key))
                .collect(),
            retiring_arrays: self.retiring_arrays.iter().map(relocate_id).collect(),
            retired_array_members: self
                .retired_array_members
                .iter()
                .map(|(key, members)| (relocate_id(key), members.clone()))
                .collect(),
        }
    }
}

fn raw_destination_bytes(
    name: &[u8],
    context: &ResolveContext,
    registry: tcl_registry::facts::FactView<'_>,
) -> Place {
    if context.execution_name_policy.is_some() {
        crate::var_resolve::resolve_original_alias_destination_bytes(name, context, registry)
    } else {
        std::str::from_utf8(name).map_or_else(
            |_| place::unknown_top(),
            |name| crate::var_resolve::resolve_alias_destination_slot(name, context, registry),
        )
    }
}

fn raw_value_bytes(
    name: &[u8],
    context: &ResolveContext,
    registry: tcl_registry::facts::FactView<'_>,
) -> Place {
    if context.execution_name_policy.is_some() {
        crate::var_resolve::resolve_evaluated_variable_input(
            tcl_syntax::naming::NativeVariableInputForm::Combined(name),
            context,
            false,
            registry,
            tcl_registry::TraceOperation::Read,
        )
    } else {
        std::str::from_utf8(name).map_or_else(
            |_| place::unknown_top(),
            |name| crate::var_resolve::resolve_literal_place(name, context, false, registry),
        )
    }
}

/// Static local names installed before formal parameter assignments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct CapturedStaticBindings {
    /// Evaluated local name and retained wrapper allocation.
    pub bindings: Vec<(NameBytes, VariableCellKey)>,
}

/// Definition-time static preparation preserves possible native errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticCaptureResult {
    /// Successful definition installs these retained wrappers.
    Prepared {
        /// Captured static bindings.
        bindings: CapturedStaticBindings,
        /// Incoming contents can still make definition fail.
        may_error: bool,
    },
    /// A definitely missing copy/capture cannot define the callable.
    Invalid,
    /// Selected dialect, callable allocation or frame cannot prove this storage contract.
    Unknown,
}

impl ResolveContext {
    /// Prepare static wrappers at the definition's actual variable point.
    /// Literal/copy statics allocate private storage; `&name` retains a raw wrapper.
    pub fn capture_callable_statics(
        &mut self,
        allocation: &CallableStorageIdentity,
        declarations: &[tcl_registry::native_procedure::StaticVariableDeclaration],
        registry: tcl_registry::facts::FactView<'_>,
    ) -> StaticCaptureResult {
        use tcl_registry::native_procedure::StaticVariableInitialiser as Initialiser;
        if self
            .invocation_dialect
            .and_then(tcl_native_model::InvocationDialect::family)
            != Some(tcl_dialect::model::Family::Jim)
            || allocation.incarnation == AllocationIncarnation::RepeatedFresh
        {
            return StaticCaptureResult::Unknown;
        }
        let mut candidate = self.clone();
        let mut bindings = CapturedStaticBindings::default();
        let mut may_error = false;
        for declaration in declarations {
            let captured = match &declaration.initialiser {
                Initialiser::CaptureCurrentCell(name) => candidate.capture_raw_slot(name, registry),
                Initialiser::CopyCurrent(name) => {
                    let target = crate::var_resolve::resolve_literal_place(
                        name, &candidate, false, registry,
                    );
                    match candidate.contents_presence(&target) {
                        crate::var_resolve::ContentsPresence::Undefined => {
                            return StaticCaptureResult::Invalid;
                        }
                        crate::var_resolve::ContentsPresence::Unknown
                        | crate::var_resolve::ContentsPresence::DefinedOrUndefined => {
                            may_error = true;
                        }
                        crate::var_resolve::ContentsPresence::Defined => {}
                    }
                    let value = candidate.literal_value(name, registry).map(str::to_owned);
                    let representation = candidate.contents_representation_at(&target);
                    Some(candidate.allocate_private_static(
                        allocation,
                        &NameBytes::from(declaration.name.as_str()),
                        value.as_deref(),
                        representation,
                    ))
                }
                Initialiser::Literal(value) => Some(candidate.allocate_private_static(
                    allocation,
                    &NameBytes::from(declaration.name.as_str()),
                    Some(value),
                    tcl_syntax::value::ValueRepresentation::Unknown,
                )),
            };
            let Some((key, possible_error)) = captured else {
                return StaticCaptureResult::Invalid;
            };
            may_error |= possible_error;
            candidate.raw_bindings.pinned.insert(key.clone());
            bindings
                .bindings
                .push((declaration.name.as_str().into(), key));
        }
        *self = candidate;
        StaticCaptureResult::Prepared {
            bindings,
            may_error,
        }
    }

    /// Capture the actual Jim static-list operand at the definition point.
    /// Its list children retain original producers; copied contents and raw
    /// wrappers have separate lifetime owners. Preparation remains conditional
    /// on the native definition succeeding and supplies no Normal certificate.
    pub(crate) fn capture_original_callable_statics(
        &mut self,
        allocation: &CallableStorageIdentity,
        input: &crate::signature_scan::scope::SignatureSourceNameInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> StaticCaptureResult {
        let Some(dialect) = self.invocation_dialect else {
            return StaticCaptureResult::Unknown;
        };
        if self
            .execution_name_policy
            .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
            != Some(input.policy())
            || !input.policy().recipe().is_jim084()
            || !input.is_current(self)
            || allocation.incarnation == AllocationIncarnation::RepeatedFresh
        {
            return StaticCaptureResult::Unknown;
        }
        let declarations = match tcl_registry::native_procedure::parse_static_variables_bytes(
            input.bytes(),
            dialect,
        ) {
            Some(Ok(declarations)) => declarations,
            Some(Err(_)) => return StaticCaptureResult::Invalid,
            None => return StaticCaptureResult::Unknown,
        };
        let Some(children) = input.original_list_elements() else {
            return StaticCaptureResult::Unknown;
        };
        if declarations.len() != children.len() {
            return StaticCaptureResult::Unknown;
        }
        let mut candidate = self.clone();
        let mut bindings = CapturedStaticBindings::default();
        let mut may_error = false;
        for (declaration, child) in declarations.iter().zip(&children) {
            let (name, key, possible_error) = match candidate.capture_original_static_declaration(
                allocation,
                declaration,
                child,
                registry,
            ) {
                Ok(binding) => binding,
                Err(outcome) => return outcome,
            };
            may_error |= possible_error;
            candidate.raw_bindings.pinned.insert(key.clone());
            bindings.bindings.push((name, key));
        }
        *self = candidate;
        StaticCaptureResult::Prepared {
            bindings,
            may_error,
        }
    }

    fn capture_original_static_declaration(
        &mut self,
        allocation: &CallableStorageIdentity,
        declaration: &tcl_registry::native_procedure::ByteStaticVariableDeclaration,
        child: &crate::signature_scan::scope::SignatureSourceNameInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Result<(NameBytes, VariableCellKey, bool), StaticCaptureResult> {
        use tcl_registry::native_procedure::StaticVariableInitialiser as Initialiser;
        let fields = child
            .original_list_elements()
            .ok_or(StaticCaptureResult::Unknown)?;
        let first = fields.first().ok_or(StaticCaptureResult::Unknown)?;
        let name = NameBytes::from(declaration.name.as_slice());
        let selected_name = match declaration.initialiser {
            Initialiser::CaptureCurrentCell(_) => first.bytes().strip_prefix(b"&"),
            _ => Some(first.bytes()),
        };
        // The shared grammar selected the marker/name role. This byte
        // correspondence authenticates its actual child, not a new Word.
        if selected_name != Some(name.as_bytes())
            || fields.iter().any(|field| !field.is_current(self))
        {
            return Err(StaticCaptureResult::Unknown);
        }
        let (key, possible_error) = match &declaration.initialiser {
            Initialiser::CopyCurrent(_) | Initialiser::CaptureCurrentCell(_) => self
                .capture_original_static_variable(
                    allocation,
                    &name,
                    matches!(declaration.initialiser, Initialiser::CaptureCurrentCell(_)),
                    registry,
                )?,
            Initialiser::Literal(value) => {
                let input = fields.get(1).ok_or(StaticCaptureResult::Unknown)?;
                if fields.len() != 2 || input.bytes() != value {
                    return Err(StaticCaptureResult::Unknown);
                }
                let held = crate::command_binding::original_name_value::OriginalProducedNameValue::from_source_input(
                    input, self,
                ).ok_or(StaticCaptureResult::Unknown)?;
                let captured = self.allocate_private_static(
                    allocation,
                    &name,
                    std::str::from_utf8(held.bytes()).ok(),
                    tcl_syntax::value::ValueRepresentation::Unknown,
                );
                self.retain_private_static_value(&captured.0, Some(&held), registry);
                captured
            }
        };
        Ok((name, key, possible_error))
    }

    /// A known failed capture cannot supply even a possible static lookup.
    /// This classifies the existing source-variable model only, without
    /// cloning the context, constructing wrappers or changing any bindings.
    pub(crate) fn original_static_capture_is_definitely_invalid(
        &self,
        declaration: &tcl_registry::native_procedure::ByteStaticVariableDeclaration,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        use tcl_registry::native_procedure::StaticVariableInitialiser as Initialiser;
        match &declaration.initialiser {
            Initialiser::Literal(_) => false,
            Initialiser::CaptureCurrentCell(name) => self
                .original_static_reference_is_definitely_invalid(
                    &NameBytes::from(name.as_slice()),
                    registry,
                ),
            Initialiser::CopyCurrent(name) => {
                let target = raw_value_bytes(name, self, registry);
                let observers = self.variable_observers_at(
                    &target,
                    tcl_registry::TraceOperation::Read,
                    registry,
                );
                target.kind != tcl_names::place::PlaceKind::Unknown
                    && !target.dynamic
                    && !target.observed
                    && !observers.unknown_residual
                    && observers.callbacks.is_empty()
                    && observers.possible_callbacks.is_empty()
                    && self.contents_presence(&target)
                        == crate::var_resolve::ContentsPresence::Undefined
            }
        }
    }

    /// Exact `Invalid` exits of `capture_original_static_reference` and its
    /// `capture_raw_slot_at` callee, without creating even a discarded wrapper.
    fn original_static_reference_is_definitely_invalid(
        &self,
        name: &NameBytes,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let slot = raw_destination_bytes(name.as_bytes(), self, registry);
        let key = crate::var_resolve::cell_key(&slot);
        if slot.kind == tcl_names::place::PlaceKind::Unknown
            || slot.cell.is_none()
            || self.dynamic_bindings
            || self.unknown_bindings.contains(&key)
            || self.raw_bindings.bindings.contains_key(&key)
        {
            return false;
        }
        let link = self
            .namespace_name_alias_bindings
            .get(&key)
            .or_else(|| self.name_alias_bindings.get(&key));
        let target = link
            .cloned()
            .unwrap_or_else(|| raw_value_bytes(name.as_bytes(), self, registry));
        if target.kind == tcl_names::place::PlaceKind::Unknown {
            return false;
        }
        if link.is_none()
            && self.contents_presence(&target) == crate::var_resolve::ContentsPresence::Undefined
        {
            return true;
        }
        canonical_place_key(&slot).is_some()
            && link.is_none()
            && !self.namespace_alias_bindings.contains_key(&key)
            && !self.alias_bindings.contains_key(&key)
            && target.cell.is_none()
    }

    fn capture_original_static_variable(
        &mut self,
        allocation: &CallableStorageIdentity,
        name: &NameBytes,
        reference: bool,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Result<(VariableCellKey, bool), StaticCaptureResult> {
        if reference {
            return self.capture_original_static_reference(name, registry);
        }
        let target = raw_value_bytes(name.as_bytes(), self, registry);
        if target.kind == tcl_names::place::PlaceKind::Unknown || target.dynamic {
            return Err(StaticCaptureResult::Unknown);
        }
        let observers =
            self.variable_observers_at(&target, tcl_registry::TraceOperation::Read, registry);
        if target.observed
            || observers.unknown_residual
            || !observers.callbacks.is_empty()
            || !observers.possible_callbacks.is_empty()
        {
            return Err(StaticCaptureResult::Unknown);
        }
        let presence = self.contents_presence(&target);
        if presence == crate::var_resolve::ContentsPresence::Undefined {
            return Err(StaticCaptureResult::Invalid);
        }
        let held = self
            .original_name_read_result(&target, registry)
            .map(|read| read.value().clone());
        let value = self
            .literal_contents_at(&target, registry)
            .map(str::to_owned);
        let representation = self.contents_representation_at(&target);
        let (key, _) =
            self.allocate_private_static(allocation, name, value.as_deref(), representation);
        self.retain_private_static_value(&key, held.as_ref(), registry);
        Ok((
            key,
            presence != crate::var_resolve::ContentsPresence::Defined,
        ))
    }

    fn capture_original_static_reference(
        &mut self,
        name: &NameBytes,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Result<(VariableCellKey, bool), StaticCaptureResult> {
        let slot = raw_destination_bytes(name.as_bytes(), self, registry);
        let key = crate::var_resolve::cell_key(&slot);
        if slot.kind == tcl_names::place::PlaceKind::Unknown
            || slot.cell.is_none()
            || self.dynamic_bindings
            || self.unknown_bindings.contains(&key)
        {
            return Err(StaticCaptureResult::Unknown);
        }
        if let Some(existing) = self.raw_bindings.bindings.get(&key) {
            return if self.raw_bindings.slots.contains_key(existing) {
                Ok((existing.clone(), false))
            } else {
                Err(StaticCaptureResult::Unknown)
            };
        }
        // JimCreateProcedureStatics retains the VarVal selected by
        // SetVariableFromAny. It does not read an existing link's target.
        let link = self
            .namespace_name_alias_bindings
            .get(&key)
            .or_else(|| self.name_alias_bindings.get(&key))
            .cloned();
        let target = link.unwrap_or_else(|| raw_value_bytes(name.as_bytes(), self, registry));
        if target.kind == tcl_names::place::PlaceKind::Unknown {
            return Err(StaticCaptureResult::Unknown);
        }
        self.capture_raw_slot_at(&slot, &target, None, registry)
            .ok_or(StaticCaptureResult::Invalid)
    }

    fn retain_private_static_value(
        &mut self,
        key: &VariableCellKey,
        value: Option<&crate::command_binding::original_name_value::OriginalProducedNameValue>,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let Some(value) = value else {
            return;
        };
        let receiver = match self.raw_bindings.slots.get(key).map(|slot| &slot.contents) {
            Some(RawBindingContents::Direct(receiver)) => (**receiver).clone(),
            _ => return,
        };
        self.retain_original_name_value(&receiver, value, registry);
    }

    fn allocate_private_static(
        &mut self,
        allocation: &CallableStorageIdentity,
        name: &NameBytes,
        value: Option<&str>,
        representation: tcl_syntax::value::ValueRepresentation,
    ) -> (VariableCellKey, bool) {
        let identity = RawBindingSlotId::Callable {
            allocation: allocation.clone(),
            name: name.clone(),
        };
        let mut target = place::scalar(name.try_utf8().unwrap_or_default(), place::LOCAL_NS, false);
        target.cell = Some(CellIdentity {
            owner: CellOwner::RetainedSlot(Box::new(identity.clone())),
            name: name.clone(),
            generation: tcl_names::place::CellGeneration::Incoming,
            interpreter: self.interpreter.clone(),
            storage_domain: None,
            execution: self.execution,
        });
        let key = self.raw_bindings.insert(RawBindingSlot {
            identity,
            contents: RawBindingContents::Direct(Box::new(target.clone())),
        });
        let contents = crate::var_resolve::canonical_binding_value_key(&target).unwrap();
        self.record_presence_slot(&target);
        self.contents_presence.insert(
            contents.clone(),
            crate::var_resolve::ContentsPresence::Defined,
        );
        self.contents_kinds.insert(
            contents.clone(),
            crate::var_resolve::RootContentsKind::Scalar,
        );
        self.contents_origins.insert(
            contents.clone(),
            crate::var_resolve::ContentsOrigin::Incoming,
        );
        if let Some(value) = value {
            self.store_literal_value(contents.clone(), value.to_owned());
        }
        if representation != tcl_syntax::value::ValueRepresentation::Unknown {
            self.value_representations
                .insert(contents, representation.into());
        }
        (key, false)
    }

    fn capture_raw_slot(
        &mut self,
        name: &str,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<(VariableCellKey, bool)> {
        let slot = crate::var_resolve::resolve_alias_destination_slot(name, self, registry);
        let target = crate::var_resolve::resolve_literal_place(name, self, false, registry);
        self.capture_raw_slot_at(&slot, &target, Some(name), registry)
    }

    fn capture_raw_slot_at(
        &mut self,
        slot: &Place,
        target: &Place,
        logical_name: Option<&str>,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<(VariableCellKey, bool)> {
        let slot_key = crate::var_resolve::cell_key(slot);
        if let Some(existing) = self.raw_bindings.bindings.get(&slot_key) {
            return Some((existing.clone(), false));
        }
        let link = self
            .namespace_name_alias_bindings
            .get(&slot_key)
            .or_else(|| self.name_alias_bindings.get(&slot_key))
            .or_else(|| logical_name.and_then(|name| self.name_alias_bindings.get(name)))
            .cloned();
        let presence = self.contents_presence(target);
        if link.is_none() && presence == crate::var_resolve::ContentsPresence::Undefined {
            return None;
        }
        let identity = RawBindingSlotId::Variable(Box::new(slot.cell.clone()?));
        let contents = if canonical_place_key(slot).is_none() {
            RawBindingContents::Unknown
        } else if let Some(link) = &link {
            self.raw_name_link(link)
        } else if self.namespace_alias_bindings.contains_key(&slot_key)
            || self.alias_bindings.contains_key(&slot_key)
            || logical_name.is_some_and(|name| self.alias_bindings.contains_key(name))
        {
            RawBindingContents::Unknown
        } else {
            let mut retained = target.clone();
            retained.cell.as_mut()?.owner = CellOwner::RetainedSlot(Box::new(identity.clone()));
            retained.cell.as_mut()?.generation = tcl_names::place::CellGeneration::Incoming;
            self.copy_retained_contents(target, &retained);
            RawBindingContents::Direct(Box::new(retained))
        };
        let held = self
            .original_name_read_result(target, registry)
            .map(|read| read.value().clone());
        let key = self
            .raw_bindings
            .insert(RawBindingSlot { identity, contents });
        self.retain_private_static_value(&key, held.as_ref(), registry);
        self.raw_bindings.bindings.insert(slot_key, key.clone());
        Some((
            key,
            link.is_none() && presence != crate::var_resolve::ContentsPresence::Defined,
        ))
    }

    pub(crate) fn copy_retained_contents(&mut self, original: &Place, retained: &Place) {
        self.record_presence_slot(retained);
        let Some(original) = crate::var_resolve::canonical_binding_value_key(original) else {
            return;
        };
        let Some(retained) = crate::var_resolve::canonical_binding_value_key(retained) else {
            return;
        };
        if let Some(value) = self.constant_values.get(&original).cloned() {
            self.store_literal_value(retained.clone(), value);
        }
        if let Some(value) = self.closed_literal_contents.get(&original).cloned() {
            let target = self.contents_presence_slots.get(&retained);
            if let Some(target) = target {
                self.closed_literal_contents
                    .insert(retained.clone(), value.at_receiver(target));
            }
        }
        if let Some(representation) = self.value_representations.get(&original).cloned() {
            self.value_representations
                .insert(retained.clone(), representation);
        }
        if let Some(presence) = self.contents_presence.get(&original).copied() {
            self.contents_presence.insert(retained.clone(), presence);
        }
        if let Some(kind) = self.contents_kinds.get(&original).copied() {
            self.contents_kinds.insert(retained.clone(), kind);
        }
        self.contents_source_proofs.copy_slot(&original, &retained);
        if let Some(origin) = self.contents_origins.get(&original).cloned() {
            self.contents_origins.insert(retained, origin);
        }
    }

    fn raw_name_link(&self, target: &Place) -> RawBindingContents {
        if target.index.is_some() || target.dynamic {
            return RawBindingContents::Unknown;
        }
        let level = match target.cell.as_ref().map(|cell| &cell.owner) {
            Some(CellOwner::Namespace(_) | CellOwner::NamespaceIdentity(_)) => Some(0),
            Some(CellOwner::Activation(identity)) => self.absolute_activation_level(identity),
            _ => None,
        };
        let Some(level) = level else {
            return RawBindingContents::Unknown;
        };
        let Some(cell) = target.cell.as_ref() else {
            return RawBindingContents::Unknown;
        };
        let name = match &cell.owner {
            CellOwner::NamespaceIdentity(namespace) => {
                // Jim namespace variables occupy the flat root table. The
                // exact root receipt permits an absolute name for that flat
                // key; a C tree namespace or its display cannot supply it.
                if !namespace
                    .exact_native_path()
                    .is_some_and(tcl_core_types::ByteNamespacePath::is_root)
                {
                    return RawBindingContents::Unknown;
                }
                tcl_syntax::naming::root_unrooted_key_bytes(cell.name.as_bytes()).into()
            }
            CellOwner::Namespace(namespace) if self.execution_name_policy.is_none() => {
                tcl_syntax::naming::qualify(namespace, &target.name).into()
            }
            CellOwner::Activation(_) => cell.name.clone(),
            _ => return RawBindingContents::Unknown,
        };
        RawBindingContents::SelectedName { level, name }
    }

    fn absolute_activation_level(&self, identity: &str) -> Option<u32> {
        let mut chain = Vec::new();
        let mut current = self;
        while !current.global_frame() {
            chain.push(current.activation.as_deref()?);
            current = current.caller.as_deref()?;
        }
        chain
            .iter()
            .rev()
            .position(|activation| *activation == identity)
            .and_then(|index| u32::try_from(index).ok()?.checked_add(1))
    }

    /// Install retained statics before assigning actual/default formal arguments.
    pub fn install_callable_statics(
        &mut self,
        statics: &CapturedStaticBindings,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        for (name, wrapper) in &statics.bindings {
            // Jim absolute names bypass the procedure static table.
            if tcl_syntax::naming::is_absolute_bytes(name.as_bytes()) {
                continue;
            }
            let slot = raw_destination_bytes(name.as_bytes(), self, registry);
            if slot.cell.is_none() || !self.raw_bindings.slots.contains_key(wrapper) {
                self.dynamic_bindings = true;
            } else {
                let named = crate::var_resolve::cell_key(&slot);
                self.raw_bindings.static_bindings.insert(named.clone());
                self.raw_bindings.bindings.insert(named, wrapper.clone());
            }
        }
    }

    /// Retarget the existing wrapper, so an earlier raw capture observes its new link.
    pub fn retarget_raw_binding(
        &mut self,
        name: &str,
        target: &Place,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let slot = crate::var_resolve::resolve_alias_destination_slot(name, self, registry);
        self.retarget_raw_binding_at_slot(&slot, target);
    }

    /// Retarget a separately selected direct slot without parsing a label or
    /// changing the identity of an already captured raw wrapper.
    pub(crate) fn retarget_raw_binding_at_slot(&mut self, slot: &Place, target: &Place) {
        let named = crate::var_resolve::cell_key(slot);
        let Some(key) = self.raw_bindings.bindings.get(&named).cloned() else {
            return;
        };
        let contents = self.raw_name_link(target);
        if let Some(wrapper) = self.raw_bindings.slots.get_mut(&key) {
            wrapper.contents = contents;
        }
    }

    /// Prove Jim's direct static fallback cannot be removed from the local
    /// variable table. A linked wrapper instead delegates unset to its target.
    #[must_use]
    pub fn raw_static_unset_error(
        &self,
        name: &str,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let slot = crate::var_resolve::resolve_alias_destination_slot(name, self, registry);
        self.raw_static_unset_error_at_slot(&slot)
    }

    /// Classify the separately selected named slot without reading its target.
    #[must_use]
    pub(crate) fn raw_static_unset_error_at_slot(&self, slot: &Place) -> bool {
        if slot.kind == place::PlaceKind::Unknown || slot.index.is_some() {
            return false;
        }
        let named = crate::var_resolve::cell_key(slot);
        self.raw_bindings.static_bindings.contains(&named)
            && self
                .raw_bindings
                .bindings
                .get(&named)
                .and_then(|key| self.raw_bindings.slots.get(key))
                .is_some_and(|slot| matches!(slot.contents, RawBindingContents::Direct(_)))
    }

    /// Detach a pinned named scalar without destroying the retained direct `VarVal`.
    /// Array element deletion and observer callbacks require the ordinary mutation path.
    pub fn detach_retained_binding(
        &mut self,
        name: &str,
        source: u32,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let slot = crate::var_resolve::resolve_alias_destination_slot(name, self, registry);
        if !self.detach_retained_binding_at_slot(&slot, source) {
            return false;
        }
        self.alias_bindings.remove(name);
        self.name_alias_bindings.remove(name);
        true
    }

    /// Detach one actual named slot while the independently pinned wrapper
    /// keeps its direct contents. A static-table fallback is not that slot.
    pub(crate) fn detach_retained_binding_at_slot(&mut self, slot: &Place, source: u32) -> bool {
        if slot.kind == place::PlaceKind::Unknown || slot.index.is_some() || slot.observed {
            return false;
        }
        let named = crate::var_resolve::cell_key(slot);
        if self.raw_bindings.static_bindings.contains(&named) {
            return false;
        }
        let Some(key) = self.raw_bindings.bindings.get(&named) else {
            return false;
        };
        if !self.raw_bindings.pinned.contains(key)
            || !matches!(
                self.raw_bindings.slots.get(key),
                Some(RawBindingSlot {
                    identity: RawBindingSlotId::Variable(_),
                    contents: RawBindingContents::Direct(_),
                    ..
                })
            )
        {
            return false;
        }
        self.raw_bindings.bindings.remove(&named);
        self.alias_bindings.remove(&named);
        self.name_alias_bindings.remove(&named);
        self.namespace_alias_bindings.remove(&named);
        self.namespace_name_alias_bindings.remove(&named);
        self.generations.insert(
            named.clone(),
            tcl_names::place::CellGeneration::After(source),
        );
        self.forget_literal_value(&named);
        self.value_representations.remove(&named);
        self.contents_presence
            .insert(named, crate::var_resolve::ContentsPresence::Undefined);
        true
    }
}
