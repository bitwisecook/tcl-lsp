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

//! Physical variable receivers retained across native read/write callbacks.

use super::{CellContents, Var, VarError, VarTable};
use crate::obj::{self, TclObj};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use tcl_runtime_api::VarId;

/// An entry created by an operation in its actual original table. The weak
/// ledger cannot retain a dropped table or re-resolve a replacement by name.
pub(super) struct RootShellEntry {
    ledger: Weak<RefCell<tcl_core_types::NativeEntryLedger>>,
    keys: Weak<
        RefCell<std::collections::BTreeMap<Vec<u8>, super::native_variable_names::NativeHashKey>>,
    >,
    name: Vec<u8>,
    binding: VarId,
}

impl RootShellEntry {
    pub(super) fn new(
        ledger: &Rc<RefCell<tcl_core_types::NativeEntryLedger>>,
        keys: &super::native_variable_names::NativeHashKeys,
        name: &[u8],
        binding: VarId,
    ) -> Self {
        Self {
            ledger: Rc::downgrade(ledger),
            keys: Rc::downgrade(keys),
            name: name.to_vec(),
            binding,
        }
    }

    pub(super) fn retire(
        self,
        binding: Option<VarId>,
    ) -> Option<super::native_variable_names::NativeHashKey> {
        if binding == Some(self.binding) {
            if let Some(ledger) = self.ledger.upgrade() {
                ledger.borrow_mut().remove(&self.name);
            }
            if let Some(keys) = self.keys.upgrade() {
                let retired = keys.borrow_mut().remove(&self.name);
                return retired;
            }
        }
        None
    }
}

/// One physical receiver. Its cell borrow never survives a guest callback.
pub(crate) struct VariableReceiver {
    contents: Rc<RefCell<CellContents>>,
    /// Exact original slot spelling, used only to recognise its undefined marker.
    root_name: Option<Vec<u8>>,
    element: Option<Vec<u8>>,
    array_epoch: u64,
    retained_array: Option<super::RetainedArrayCell>,
}

/// Original pending publication identity; this holds no native cell reference.
pub(crate) struct PendingC84Scalar {
    role: super::pending_scalar::PendingScalarObservation,
    binding: Option<VarId>,
    epoch: u64,
}
impl PendingC84Scalar {
    pub(crate) fn original(&self) -> *mut TclObj {
        self.role.original()
    }
}

impl VariableReceiver {
    pub(crate) fn binding_id(&self) -> Option<VarId> {
        self.retained_array
            .as_ref()
            .map(super::RetainedArrayCell::identity)
            .or_else(|| self.contents.borrow().binding_id)
    }
    /// Trace reentrancy uses the member actually selected by this receiver.
    pub(crate) fn trace_member(&self) -> Option<(Vec<u8>, VarId)> {
        let element = self.element.as_ref()?;
        let id = if let Some(array) = &self.retained_array {
            array.trace_member_identity(element)?
        } else {
            let contents = self.contents.borrow();
            if contents.rmw_array_epoch != self.array_epoch {
                return None;
            }
            *contents.element_ids.get(element)?
        };
        Some((element.clone(), id))
    }
    pub(crate) fn is_constant(&self) -> bool {
        self.contents.borrow().constant
    }
    /// Materialise an array on this independently selected root receiver.
    pub(crate) fn ensure_array(&self) -> Result<(), VarError> {
        if self.element.is_some() {
            return Err(VarError::IsScalar);
        }
        let old = {
            let mut cell = self.contents.borrow_mut();
            if let Some(error) = cell.rmw_retirement {
                return Err(error);
            }
            cell.publish_selected_array(self.root_name.as_deref())?
        };
        if let Some(old) = old {
            old.release();
        }
        Ok(())
    }

    pub(crate) fn is_array(&self) -> bool {
        matches!(self.contents.borrow().var.as_ref(), Some(Var::Array(_)))
    }
    pub(crate) fn selected_array(&self) -> Option<super::RetainedArrayCell> {
        if let Some(array) = &self.retained_array {
            return Some(array.clone());
        }
        let cell = self.contents.borrow();
        if !matches!(cell.var.as_ref(), Some(Var::Array(_))) {
            return None;
        }
        Some(super::RetainedArrayCell {
            contents: Rc::clone(&self.contents),
            id: cell.binding_id?,
            epoch: cell.rmw_array_epoch,
        })
    }
    #[cfg(test)]
    pub(crate) fn begin_array_destruction(&self) -> Option<super::RetainedArrayCell> {
        let (array, old) = self.publish_array_destruction();
        drop(old);
        array
    }
    pub(crate) fn publish_array_destruction(
        &self,
    ) -> (
        Option<super::RetainedArrayCell>,
        super::RetiredVariableParts,
    ) {
        let mut old = super::RetiredVariableParts::default();
        if self.element.is_some() {
            return (None, old);
        }
        let mut contents = self.contents.borrow_mut();
        let Some(id) = contents.binding_id else {
            return (None, old);
        };
        let epoch = contents.rmw_array_epoch;
        if !matches!(contents.var.as_ref(), Some(Var::Array(_))) {
            return (None, old);
        }
        let Some(Var::Array(values)) = contents.take_value() else {
            unreachable!()
        };
        contents.namespace_declared = false;
        contents.undefined_shell = false;
        let entry_order = std::mem::take(&mut contents.member_order);
        contents.member_order.select_recipe(entry_order.recipe());
        let native_keys = std::mem::take(&mut contents.native_member_keys);
        let element_ids = std::mem::take(&mut contents.element_ids);
        contents.detached_arrays.insert(
            (id, epoch),
            super::destruction::DetachedArray {
                values,
                retired: Default::default(),
                element_ids,
                entry_order,
                native_keys,
            },
        );
        contents.rmw_array_epoch = contents.rmw_array_epoch.wrapping_add(1);
        contents.array_search_epoch = contents.array_search_epoch.wrapping_add(1);
        contents.array_searches.clear();
        contents.element_ids.clear();
        old.array_default(
            contents
                .array_default
                .take()
                .map(super::RetiredArrayDefault::capture),
        );
        drop(contents);
        (
            Some(super::RetainedArrayCell {
                contents: Rc::clone(&self.contents),
                id,
                epoch,
            }),
            old,
        )
    }
    pub(crate) fn retain_original_element_key(&self, original: Option<*mut TclObj>) {
        if let Some(key) = &self.element {
            let mut contents = self.contents.borrow_mut();
            contents.insert_member_entry(key);
            let id = contents.element_ids[key.as_slice()];
            contents.native_member_keys.ensure(id, key, original);
        }
    }
    /// Remove only this selected cell/member; callbacks belong to the caller.
    #[cfg(test)]
    pub(crate) fn unset(&self) -> Result<bool, VarError> {
        let (removed, old) = self.publish_unset(true)?;
        drop(old);
        Ok(removed)
    }
    pub(crate) fn unset_checked(
        &self,
        currency: &crate::interp::native_operation_currency::NativeOperationCurrency,
    ) -> Result<bool, super::JimLinkStoreError> {
        currency.ensure_current_or_refuse().map_err(|first| {
            super::JimLinkStoreError::Command(tcl_cmd_core::CmdError::from_execution_refusal(first))
        })?;
        let (removed, old) = self.publish_unset(true)?;
        old.finish(|| currency.ensure_current_or_refuse())
            .map_err(|first| {
                super::JimLinkStoreError::Command(tcl_cmd_core::CmdError::from_execution_refusal(
                    first,
                ))
            })?;
        Ok(removed)
    }
    /// `ends_searches` says whether the array this element belongs to is known
    /// to the unset, which then ends its searches.
    pub(crate) fn publish_unset(
        &self,
        ends_searches: bool,
    ) -> Result<(bool, super::RetiredVariableParts), VarError> {
        if let Some(error) = self.contents.borrow().rmw_retirement {
            return Err(error);
        }
        if let (Some(array), Some(key)) = (&self.retained_array, &self.element) {
            return Ok(array.publish_remove(key, ends_searches));
        }
        let mut old = super::RetiredVariableParts::default();
        let mut contents = self.contents.borrow_mut();
        if contents.constant {
            return Err(VarError::IsConstant);
        }
        if self
            .element
            .as_ref()
            .is_none_or(|element| ends_searches && contents.member_order.contains_key(element))
        {
            contents.array_search_epoch = contents.array_search_epoch.wrapping_add(1);
            contents.array_searches.clear();
        }
        let value = if let Some(key) = &self.element {
            match contents.var.as_mut() {
                Some(Var::Array(values)) => {
                    let old = values.remove(key).map(Var::Scalar);
                    if old.is_some() {
                        contents.rmw_member_shells.insert(key.clone());
                    }
                    old
                }
                Some(Var::Scalar(_) | Var::PendingScalar(_)) => return Err(VarError::IsScalar),
                _ => None,
            }
        } else {
            contents.namespace_declared = false;
            contents.undefined_shell = false;
            contents.rmw_array_epoch = contents.rmw_array_epoch.wrapping_add(1);
            // Root unset already selects these actual owners. Publication and
            // bookkeeping finish before their release, with no additional +1.
            old.elements(std::mem::take(&mut contents.native_member_keys));
            old.array_default(
                contents
                    .array_default
                    .take()
                    .map(super::RetiredArrayDefault::capture),
            );
            contents.element_ids.clear();
            let recipe = contents.member_order.recipe();
            contents.member_order = Default::default();
            contents.member_order.select_recipe(recipe);
            contents.rmw_member_shells.clear();
            contents.take_value()
        };
        let removed = matches!(
            value.as_ref(),
            Some(Var::Scalar(_) | Var::PendingScalar(_) | Var::Array(_))
        );
        old.value(value);
        drop(contents);
        Ok((removed, old))
    }
    pub(super) fn capture_contents(
        contents: Rc<RefCell<CellContents>>,
        element: Option<Vec<u8>>,
        root_name: Option<Vec<u8>>,
    ) -> Self {
        let array_epoch = {
            let mut cell = contents.borrow_mut();
            cell.rmw_refs += 1;
            cell.binding_id.get_or_insert_with(super::fresh_var_id);
            if let Some(key) = &element {
                if !cell.element_ids.contains_key(key) {
                    cell.rmw_member_shells.insert(key.clone());
                }
                cell.insert_member_entry(key);
                cell.element_ids
                    .entry(key.clone())
                    .or_insert_with(super::fresh_var_id);
                *cell.element_operation_refs.entry(key.clone()).or_default() += 1;
            } else {
                cell.rmw_root_refs += 1;
            }
            cell.rmw_array_epoch
        };
        VariableReceiver {
            contents,
            root_name,
            element,
            array_epoch,
            retained_array: None,
        }
    }
    pub(crate) fn read(&self) -> Result<Option<*mut TclObj>, VarError> {
        if let Some(error) = self.contents.borrow().rmw_retirement {
            return Err(error);
        }
        if let Some(array) = &self.retained_array {
            return Ok(array.read(self.element.as_deref().expect("array element receiver")));
        }
        let contents = self.contents.borrow();
        contents
            .check_owned_value_role()
            .map_err(|_| VarError::NameProtocolUnavailable)?;
        if let Some(error) = contents.rmw_retirement {
            return Err(error);
        }
        if self.element.is_some() && contents.rmw_array_epoch != self.array_epoch {
            return Err(VarError::DeletedArray);
        }
        match (&self.element, contents.var.as_ref()) {
            (None, Some(Var::Scalar(value))) => Ok(Some(*value)),
            (_, Some(Var::PendingScalar(_))) => Err(VarError::NameProtocolUnavailable),
            (None, Some(Var::Array(_))) => Err(VarError::IsArray),
            (Some(key), Some(Var::Array(values))) => Ok(values.get(key).copied()),
            (Some(_), Some(Var::Scalar(_))) => Err(VarError::IsScalar),
            (_, None) => Ok(None),
            (_, Some(Var::Link(_))) => Ok(None),
        }
    }

    /// Read native initial contents, including the selected array's current default.
    /// Publication result reads use `read` and never substitute a default.
    pub(crate) fn read_initial(&self) -> Result<Option<*mut TclObj>, VarError> {
        let value = self.read()?;
        if value.is_some() || self.element.is_none() {
            return Ok(value);
        }
        if let Some(array) = &self.retained_array {
            return Ok(array.default_value());
        }
        let contents = self.contents.borrow();
        Ok(matches!(contents.var.as_ref(), Some(Var::Array(_)))
            .then_some(contents.array_default)
            .flatten())
    }

    pub(crate) fn check_current(&self) -> Result<(), VarError> {
        let contents = self.contents.borrow();
        if let Some(error) = contents.rmw_retirement {
            return Err(error);
        }
        if let Some(array) = &self.retained_array {
            return if array.is_live() {
                Ok(())
            } else {
                Err(VarError::DeletedArray)
            };
        }
        if self.element.is_some() && contents.rmw_array_epoch != self.array_epoch {
            return Err(VarError::DeletedArray);
        }
        Ok(())
    }

    pub(crate) fn is_element(&self) -> bool {
        self.element.is_some()
    }

    /// Publish the genuine rc0 C84 COW duplicate before releasing old cell +1.
    /// The returned retirement carrier must be finished outside every borrow.
    pub(crate) fn publish_c84_pending_scalar(
        &self,
        expected: *mut TclObj,
        duplicate: *mut TclObj,
    ) -> Result<(PendingC84Scalar, super::RetiredVariableParts), VarError> {
        // This function consumes the fresh allocation even when publication
        // refuses. Its pending-role cleanup never invents a native hold.
        let pending = super::PendingScalar::new(duplicate);
        let (prepared, displaced) = {
            let mut contents = self.contents.borrow_mut();
            if let Some(error) = contents.rmw_retirement {
                return Err(error);
            }
            if self.element.is_some() || self.retained_array.is_some() {
                return Err(VarError::NameProtocolUnavailable);
            }
            if contents.constant {
                return Err(VarError::IsConstant);
            }
            if !matches!(contents.var.as_ref(), Some(Var::Scalar(value)) if *value == expected) {
                return Err(VarError::NameProtocolUnavailable);
            }
            let prepared = PendingC84Scalar {
                role: pending.observe(),
                binding: contents.binding_id,
                epoch: contents.rmw_array_epoch,
            };
            let displaced = contents.replace_value(Var::PendingScalar(pending));
            (prepared, displaced)
        };
        let mut retirement = super::RetiredVariableParts::default();
        retirement.value(displaced);
        Ok((prepared, retirement))
    }

    pub(crate) fn check_c84_pending_scalar(
        &self,
        prepared: &PendingC84Scalar,
    ) -> Result<(), VarError> {
        let contents = self.contents.borrow();
        if let Some(error) = contents.rmw_retirement {
            return Err(error);
        }
        if self.element.is_some()
            || contents.binding_id != prepared.binding
            || contents.rmw_array_epoch != prepared.epoch
            || !prepared.role.is_published()
            || !matches!(contents.var.as_ref(), Some(Var::PendingScalar(pending))
                if pending.same_published(&prepared.role))
            || !obj::allocation_is_live(prepared.original())
        {
            return Err(VarError::NameProtocolUnavailable);
        }
        Ok(())
    }

    /// Mandatory refusal cleanup withdraws only the original pending ticket;
    /// replacement cells and callback-created owning references are untouched.
    pub(crate) fn discard_c84_pending_scalar(
        &self,
        prepared: &PendingC84Scalar,
    ) -> super::RetiredVariableParts {
        let displaced = {
            let mut contents = self.contents.borrow_mut();
            if matches!(contents.var.as_ref(), Some(Var::PendingScalar(pending))
                if pending.same_published(&prepared.role))
            {
                contents.take_value()
            } else {
                None
            }
        };
        let mut retired = super::RetiredVariableParts::default();
        retired.value(displaced);
        retired
    }

    /// Establish cell +1 only for the same live pending publication. Native
    /// increment and role transfer are callback-free while this cell is borrowed.
    pub(crate) fn settle_c84_pending_scalar(
        &self,
        prepared: &PendingC84Scalar,
    ) -> Result<*mut TclObj, VarError> {
        let (original, previous) = {
            let mut contents = self.contents.borrow_mut();
            if let Some(error) = contents.rmw_retirement {
                return Err(error);
            }
            if self.element.is_some()
                || contents.binding_id != prepared.binding
                || contents.rmw_array_epoch != prepared.epoch
                || !prepared.role.is_published()
            {
                return Err(VarError::NameProtocolUnavailable);
            }
            let Some(Var::PendingScalar(pending)) = contents.var.as_ref() else {
                return Err(VarError::NameProtocolUnavailable);
            };
            if !pending.same_published(&prepared.role)
                || !obj::allocation_is_live(prepared.original())
            {
                return Err(VarError::NameProtocolUnavailable);
            }
            let original = pending.settle_cell_reference();
            contents.undefined_shell = false;
            contents.undefined_root_home = None;
            let previous = contents.replace_value(Var::Scalar(original));
            (original, previous)
        };
        // The transferred ticket is CellOwned and therefore cannot retire the
        // cell's genuine reference when its pure-Rust observer goes away.
        drop(previous);
        Ok(original)
    }

    pub(crate) fn store(&self, value: *mut TclObj) -> Result<(), VarError> {
        if let Some(error) = self.contents.borrow().rmw_retirement {
            return Err(error);
        }
        if let Some(array) = &self.retained_array {
            return array.store(
                self.element.as_deref().expect("array element receiver"),
                value,
            );
        }
        let mut contents = self.contents.borrow_mut();
        if let Some(error) = contents.rmw_retirement {
            return Err(error);
        }
        if self.element.is_some() && contents.rmw_array_epoch != self.array_epoch {
            return Err(VarError::DeletedArray);
        }
        if contents.constant {
            return Err(VarError::IsConstant);
        }
        let retired = if let Some(key) = &self.element {
            match contents.var.as_mut() {
                Some(Var::Array(values)) => {
                    // SAFETY: the selected cell takes its owning hold before release.
                    unsafe { obj::incr_ref_count(value) };
                    values.insert(key.clone(), value).map(Var::Scalar)
                }
                Some(Var::Scalar(_) | Var::PendingScalar(_)) => return Err(VarError::IsScalar),
                None => return Err(VarError::DeletedArray),
                Some(Var::Link(_)) => unreachable!("receiver was resolved before capture"),
            }
        } else {
            if matches!(contents.var.as_ref(), Some(Var::Array(_))) {
                return Err(VarError::IsArray);
            }
            // SAFETY: retain the new owning contents before retiring the old value.
            unsafe { obj::incr_ref_count(value) };
            let retired = contents.replace_value(Var::Scalar(value));
            contents.undefined_shell = false;
            contents.rmw_shell_entry = None;
            retired
        };
        if let Some(key) = &self.element {
            contents.rmw_member_shells.remove(key);
        }
        // A mandatory native release can reenter this exact cell. Its new
        // contents and bookkeeping are already public, with no cell borrow.
        drop(contents);
        if let Some(retired) = retired {
            retired.release();
        }
        Ok(())
    }
}

impl Drop for VariableReceiver {
    fn drop(&mut self) {
        let mut old = super::RetiredVariableParts::default();
        let mut contents = self.contents.borrow_mut();
        contents.rmw_refs -= 1;
        if self.element.is_none() {
            contents.rmw_root_refs -= 1;
        }
        if let Some(key) = &self.element {
            if let Some(count) = contents.element_operation_refs.get_mut(key) {
                *count -= 1;
                if *count == 0 {
                    contents.element_operation_refs.remove(key);
                }
            }
        }
        if let Some(key) = &self.element {
            if contents.rmw_array_epoch == self.array_epoch
                && !contents.element_operation_refs.contains_key(key)
                && !contents.native_member_keys.has_aliases(key)
                && contents.rmw_member_shells.remove(key)
                && matches!(contents.var.as_ref(), Some(Var::Array(map)) if !map.contains_key(key))
            {
                contents.member_order.remove(key);
                old.key(contents.native_member_keys.take_key(key));
                contents.element_ids.remove(key);
            }
        }
        if contents.rmw_refs == 0
            && contents.operation_refs == 0
            && contents.native_alias_refs == 0
            && !contents.namespace_declared
            && contents.var.is_none()
        {
            old.hash_key(contents.retire_rmw_shell());
            if !contents.compiled_declaration {
                contents.binding_id = None;
            }
        }
        drop(contents);
        drop(old);
    }
}

impl VarTable {
    fn authored_counted_slot(&self, name: &[u8]) -> Result<Option<usize>, VarError> {
        if self
            .declared_slots
            .iter()
            .any(|slot| self.cells[*slot].name == name)
            || self.static_slots.contains_key(name)
            || self
                .statics
                .as_ref()
                .is_some_and(|statics| statics.cells.contains_key(name))
        {
            return Err(VarError::NameProtocolUnavailable);
        }
        let slot = self.slots.get(name).copied();
        if slot.is_some_and(|slot| {
            self.declared_slots.contains(&slot)
                || matches!(
                    self.cells[slot].contents.borrow().var.as_ref(),
                    Some(Var::Link(_))
                )
        }) {
            return Err(VarError::NameProtocolUnavailable);
        }
        Ok(slot)
    }

    /// An authored frame provider selects only exact counted dynamic bindings.
    /// Native compiler name comparison and retained static/link cells supply
    /// no receiver for this independent storage operation.
    pub(crate) fn capture_authored_counted_receiver(
        &mut self,
        name: &[u8],
        element: Option<Vec<u8>>,
        create: bool,
    ) -> Result<Option<VariableReceiver>, VarError> {
        let slot = match self.authored_counted_slot(name)? {
            Some(slot) => slot,
            None if create => self.counted_dynamic_slot(name),
            None => return Ok(None),
        };
        self.capture_receiver_at(slot, element, create)
    }

    pub(crate) fn authored_counted_binding_id(
        &self,
        name: &[u8],
    ) -> Result<Option<VarId>, VarError> {
        Ok(self
            .authored_counted_slot(name)?
            .and_then(|slot| self.cells[slot].contents.borrow().binding_id))
    }

    pub(crate) fn authored_counted_array_keys(
        &self,
        name: &[u8],
    ) -> Result<Option<Vec<Vec<u8>>>, VarError> {
        let Some(slot) = self.authored_counted_slot(name)? else {
            return Ok(None);
        };
        let cell = self.cells[slot].contents.borrow();
        Ok(match cell.var.as_ref() {
            Some(Var::Array(elements)) => Some(elements.keys().cloned().collect()),
            _ => None,
        })
    }

    /// Native object-variable GET retains an existing root and may create an
    /// element shell only inside an existing array.
    pub(crate) fn capture_get_receiver(
        &mut self,
        name: &[u8],
        element: Option<Vec<u8>>,
    ) -> Result<Option<VariableReceiver>, VarError> {
        let Some(contents) = self.contents(name) else {
            return Ok(None);
        };
        let cell = contents.borrow();
        if matches!(cell.var.as_ref(), Some(Var::PendingScalar(_))) {
            return Err(VarError::NameProtocolUnavailable);
        }
        if cell.binding_id.is_none() {
            return Ok(None);
        }
        if element.is_some() {
            match cell.var.as_ref() {
                Some(Var::Scalar(_) | Var::PendingScalar(_)) => return Err(VarError::IsScalar),
                Some(Var::Array(_)) => {}
                _ => return Ok(None),
            }
        }
        drop(cell);
        self.capture_receiver(name, element).map(Some)
    }

    pub(crate) fn capture_receiver(
        &mut self,
        name: &[u8],
        element: Option<Vec<u8>>,
    ) -> Result<VariableReceiver, VarError> {
        if element.is_some() {
            self.ensure_array(name)?;
        }
        let slot = self.slot_for(name);
        self.capture_receiver_at(slot, element, true)?
            .ok_or(VarError::NameProtocolUnavailable)
    }

    /// Capture the actual indexed cell; its name is reporting data only.
    pub(super) fn capture_receiver_at(
        &mut self,
        slot: usize,
        element: Option<Vec<u8>>,
        create: bool,
    ) -> Result<Option<VariableReceiver>, VarError> {
        let name = self
            .cells
            .get(slot)
            .ok_or(VarError::NameProtocolUnavailable)?
            .name
            .clone();
        if element.is_some() {
            let missing = {
                let contents = self.cells[slot].contents.borrow();
                match contents.var.as_ref() {
                    Some(Var::Array(_)) => false,
                    Some(Var::Scalar(_) | Var::PendingScalar(_)) => return Err(VarError::IsScalar),
                    Some(Var::Link(_)) => return Err(VarError::NameProtocolUnavailable),
                    None => true,
                }
            };
            if missing {
                if !create {
                    return Ok(None);
                }
                if let Some(old) = self.put_at(slot, Var::Array(Default::default())) {
                    old.release();
                }
            }
        }
        if !self.declared_slots.contains(&slot) {
            self.entry_order.borrow_mut().insert(&name);
        }
        let contents = self.cells[slot].contents.clone();
        {
            let mut cell = contents.borrow_mut();
            let binding = *cell.binding_id.get_or_insert_with(super::fresh_var_id);
            if element.is_none()
                && cell.var.is_none()
                && !self.declared_slots.contains(&slot)
                && cell.rmw_shell_entry.is_none()
            {
                cell.rmw_shell_entry = Some(RootShellEntry::new(
                    &self.entry_order,
                    &self.native_keys,
                    &name,
                    binding,
                ));
            }
        }
        Ok(Some(VariableReceiver::capture_contents(
            contents,
            element,
            Some(name),
        )))
    }
}

impl super::RetainedArrayCell {
    pub(crate) fn capture_receiver(&self, element: Vec<u8>) -> VariableReceiver {
        let mut cell = self.contents.borrow_mut();
        cell.rmw_refs += 1;
        *cell
            .element_operation_refs
            .entry(element.clone())
            .or_default() += 1;
        VariableReceiver {
            contents: self.contents.clone(),
            root_name: None,
            element: Some(element),
            array_epoch: cell.rmw_array_epoch,
            retained_array: Some(self.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obj::Owned;

    #[test]
    fn failed_receivers_retire_only_their_original_unused_entries() {
        let mut table = VarTable::default();
        let first = table.capture_receiver(b"missing", None).unwrap();
        let second = table.capture_receiver(b"missing", None).unwrap();
        drop(first);
        assert_eq!(
            table.entry_order.borrow().physical_keys(),
            vec![b"missing".as_slice()]
        );
        drop(second);
        assert!(table.entry_order.borrow().physical_keys().is_empty());

        table.ensure_array(b"a").unwrap();
        let first = table
            .capture_receiver(b"a", Some(b"unused".to_vec()))
            .unwrap();
        let second = table
            .capture_receiver(b"a", Some(b"unused".to_vec()))
            .unwrap();
        drop(first);
        let array = table.capture_array_cell(b"a").unwrap();
        assert_eq!(array.search_keys(), Some(vec![b"unused".to_vec()]));
        drop(second);
        assert_eq!(array.search_keys(), Some(vec![]));

        let receiver = table
            .capture_receiver(b"a", Some(b"traced".to_vec()))
            .unwrap();
        table.ensure_element_shell(b"a", b"traced").unwrap();
        drop(receiver);
        assert_eq!(array.search_keys(), Some(vec![b"traced".to_vec()]));
    }

    #[test]
    fn trace_shell_definition_survives_trace_removal_without_leaking() {
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            let link = super::super::Link {
                original_jim_target: None,
                native_scalar_entry: None,
                native_element_entry: None,
                array_identity: None,
                array_cell: None,
                home: super::super::VarHome::Frame(0),
                name: b"x".to_vec(),
                elem: None,
            };
            table.insert_link_with_origin(b"x", link, tcl_runtime_api::FrameLinkOrigin::Ordinary);
            table.mark_trace_shell(b"x", super::super::VarHome::Frame(0));
            let id = table.binding_id(b"x");
            let receiver = table.capture_receiver(b"x", None).unwrap();
            let value = Owned::fresh(obj::new_wide_int_obj(1));
            receiver.store(value.as_ptr()).unwrap();
            drop(receiver);
            table.cleanup_trace_shell(b"x", None, id);
            assert_eq!(table.load_scalar(b"x"), Some(value.as_ptr()));
        }
        assert_eq!(crate::counters::finalize(), 0);
    }

    #[test]
    fn selected_undefined_root_becomes_array_without_changing_its_binding() {
        // naming.variable.original-traced-array-root-materialisation
        // docs/design/analysis/name-resolution-proofs/variable-original-traced-array-root-materialisation.md
        // Rust receiver correspondence only; native public values are independent.
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            table.insert_link(
                b"x",
                super::super::Link {
                    original_jim_target: None,
                    native_scalar_entry: None,
                    native_element_entry: None,
                    array_identity: None,
                    array_cell: None,
                    home: super::super::VarHome::Frame(0),
                    name: b"x".to_vec(),
                    elem: None,
                },
            );
            table.mark_trace_shell(b"x", super::super::VarHome::Frame(0));
            let original = table.trace_binding_identity(b"x");
            let receiver = table.capture_receiver(b"x", None).unwrap();
            receiver.ensure_array().unwrap();
            assert_eq!(receiver.binding_id(), original);
            assert_eq!(table.trace_binding_identity(b"x"), original);
            assert!(!receiver.contents.borrow().undefined_shell);
            let selected = receiver.selected_array().unwrap();
            let member = selected.capture_receiver(b"k".to_vec());
            member.retain_original_element_key(None);
            let value = Owned::fresh(obj::new_string_bytes(b"VALUE"));
            member.store(value.as_ptr()).unwrap();
            assert_eq!(table.load_elem(b"x", b"k"), Some(value.as_ptr()));
            assert_eq!(member.binding_id(), original);
        }
        assert_eq!(crate::counters::finalize(), 0);
    }

    #[test]
    fn native_get_creates_elements_only_with_an_existing_array_root() {
        let mut table = VarTable::default();
        assert!(table
            .capture_get_receiver(b"absent", None)
            .unwrap()
            .is_none());
        assert!(table.binding_id(b"absent").is_none());
        table.slot_for(b"reserved");
        assert!(table
            .capture_get_receiver(b"reserved", None)
            .unwrap()
            .is_none());
        table.ensure_array(b"a").unwrap();
        let receiver = table
            .capture_get_receiver(b"a", Some(b"missing".to_vec()))
            .unwrap()
            .unwrap();
        assert!(receiver.read().unwrap().is_none());
        let array = table.capture_array_cell(b"a").unwrap();
        assert_eq!(array.search_keys(), Some(vec![b"missing".to_vec()]));
    }

    #[test]
    fn initial_default_is_dynamic_and_does_not_replace_publication_result() {
        let mut table = VarTable::default();
        table.ensure_array(b"a").unwrap();
        let first = Owned::fresh(obj::new_string_bytes(b"PRE"));
        let second = Owned::fresh(obj::new_string_bytes(b"NEXT"));
        table.set_array_default(b"a", first.as_ptr());
        let receiver = table
            .capture_get_receiver(b"a", Some(b"x".to_vec()))
            .unwrap()
            .unwrap();
        assert_eq!(receiver.read_initial().unwrap(), Some(first.as_ptr()));
        assert!(receiver.read().unwrap().is_none());
        assert!(obj::is_shared(first.as_ptr()));
        table.set_array_default(b"a", second.as_ptr());
        assert_eq!(receiver.read_initial().unwrap(), Some(second.as_ptr()));
        assert!(!obj::is_shared(first.as_ptr()));
        table.unset_array_default(b"a");
        assert!(receiver.read_initial().unwrap().is_none());
        assert!(!obj::is_shared(second.as_ptr()));
    }

    #[test]
    fn retired_array_default_cannot_follow_same_name_recreation() {
        let mut table = VarTable::default();
        table.ensure_array(b"a").unwrap();
        let old = table.capture_array_cell(b"a").unwrap();
        let first = Owned::fresh(obj::new_string_bytes(b"OLD"));
        let second = Owned::fresh(obj::new_string_bytes(b"NEW"));
        table.set_array_default(b"a", first.as_ptr());
        assert_eq!(old.default_value(), Some(first.as_ptr()));
        let detached = table.begin_array_destruction(b"a").unwrap();
        table.ensure_array(b"a").unwrap();
        table.set_array_default(b"a", second.as_ptr());
        assert!(old.default_value().is_none());
        assert_eq!(table.array_default(b"a"), Some(second.as_ptr()));
        detached.finish_destruction();
    }
}
