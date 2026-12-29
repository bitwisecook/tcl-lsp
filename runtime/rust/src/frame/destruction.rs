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

//! Retained array generations and staged physical member destruction.

use super::{Cell, CellContents, Var, VarError, VarTable};
use crate::obj::{self, TclObj};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt,
    rc::{Rc, Weak},
};
use tcl_runtime_api::VarId;

pub(super) struct DetachedArray {
    pub(super) values: BTreeMap<Vec<u8>, *mut TclObj>,
    pub(super) retired: BTreeSet<Vec<u8>>,
    pub(super) element_ids: BTreeMap<Vec<u8>, VarId>,
    pub(super) entry_order: tcl_core_types::NativeEntryLedger,
    pub(super) native_keys: super::native_element_entry::NativeElementEntries,
}

/// One actual C array generation retained independently of its current name.
#[derive(Clone)]
pub struct RetainedArrayCell {
    pub(super) contents: Rc<RefCell<CellContents>>,
    pub(super) id: VarId,
    pub(super) epoch: u64,
}

/// Non-owning access to one original array incarnation for a native search.
/// This receipt owns no variable or object reference and never resolves a name.
#[derive(Clone)]
pub struct WeakArraySearchCell {
    contents: Weak<RefCell<CellContents>>,
    id: VarId,
}

pub(crate) struct NativeArraySearchInput<'a> {
    pub(crate) handle: Option<*mut TclObj>,
    pub(crate) bytes: Option<&'a [u8]>,
    pub(crate) cache: Option<tcl_core_types::NativeArraySearchCache>,
    pub(crate) protocol: tcl_syntax::native_array_search::NativeArraySearchProtocol,
}

impl WeakArraySearchCell {
    /// Original never-reused variable identity; not a new lookup authority.
    #[must_use]
    pub fn identity(&self) -> VarId {
        self.id
    }

    /// Current dedicated search epoch, or absence after actual root retirement.
    #[must_use]
    pub fn revision(&self) -> Option<u64> {
        let contents = self.contents.upgrade()?;
        let contents = contents.borrow();
        (contents.binding_id == Some(self.id)
            && matches!(contents.var.as_ref(), Some(Var::Array(_))))
        .then_some(contents.array_search_epoch)
    }

    /// Exact native bucket inventory, including attached undefined entries.
    pub fn keys(&self) -> Result<Option<Vec<Vec<u8>>>, tcl_syntax::value::ValueError> {
        let Some(contents) = self.contents.upgrade() else {
            return Ok(None);
        };
        let contents = contents.borrow();
        if contents.binding_id != Some(self.id)
            || !matches!(contents.var.as_ref(), Some(Var::Array(_)))
        {
            return Ok(None);
        }
        let keys = contents.member_order.keys().ok_or(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("native array search table"),
        )?;
        Ok(Some(keys.into_iter().map(<[u8]>::to_vec).collect()))
    }

    /// Whether the exact current candidate has a value, without read traces.
    #[must_use]
    pub fn element_is_defined(&self, key: &[u8]) -> bool {
        let Some(contents) = self.contents.upgrade() else {
            return false;
        };
        let contents = contents.borrow();
        contents.binding_id == Some(self.id)
            && matches!(contents.var.as_ref(), Some(Var::Array(map)) if map.contains_key(key))
    }
}

impl fmt::Debug for RetainedArrayCell {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("RetainedArrayCell")
            .field(&self.id)
            .finish()
    }
}

impl PartialEq for RetainedArrayCell {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.epoch == other.epoch
            && Rc::ptr_eq(&self.contents, &other.contents)
    }
}
impl Eq for RetainedArrayCell {}

impl RetainedArrayCell {
    pub(crate) fn prepare_original_array_member(
        &self,
        element: Option<&[u8]>,
        original: Option<*mut TclObj>,
    ) -> Result<super::PreparedArrayMember, super::JimLinkStoreError> {
        {
            let cell = self.contents.borrow();
            if cell.detached_arrays.contains_key(&(self.id, self.epoch))
                || cell.binding_id != Some(self.id)
                || cell.rmw_array_epoch != self.epoch
                || !matches!(cell.var.as_ref(), Some(Var::Array(_)))
            {
                return Err(VarError::DeletedArray.into());
            }
        }
        super::PreparedArrayMember::selected(&self.contents, None, element, original)
    }

    #[cfg(test)]
    #[cfg(debug_assertions)]
    pub(crate) fn prepare_original_native_element(
        &self,
        element: &[u8],
        original: Option<*mut TclObj>,
    ) -> Result<(), VarError> {
        let mut contents = self.contents.borrow_mut();
        if contents
            .detached_arrays
            .contains_key(&(self.id, self.epoch))
        {
            return Err(VarError::DeletedArray);
        }
        if contents.binding_id != Some(self.id)
            || contents.rmw_array_epoch != self.epoch
            || !matches!(contents.var.as_ref(), Some(Var::Array(_)))
        {
            return Err(VarError::DeletedArray);
        }
        contents.insert_member_entry(element);
        contents
            .element_ids
            .entry(element.to_vec())
            .or_insert_with(super::fresh_var_id);
        let id = contents.element_ids[element];
        contents.native_member_keys.ensure(id, element, original);
        Ok(())
    }
    pub(crate) fn search_is_current(&self) -> bool {
        let contents = self.contents.borrow();
        contents.binding_id == Some(self.id)
            && contents.rmw_array_epoch == self.epoch
            && matches!(contents.var.as_ref(), Some(Var::Array(_)))
    }
    /// The cursor chain belongs to the exact original array. Snapshot only
    /// allocation/header observations while its storage borrow is held; String
    /// and owning-handle retirement occur after that borrow ends.
    pub(crate) fn native_array_search(
        &self,
        sub: &str,
        name: &[u8],
        input: NativeArraySearchInput<'_>,
        current: &dyn Fn() -> Result<(), tcl_syntax::value::ValueError>,
    ) -> Result<
        Result<*mut TclObj, tcl_syntax::native_array_search::NativeArraySearchFailure>,
        tcl_syntax::value::ValueError,
    > {
        use tcl_syntax::value::ValueError;
        let NativeArraySearchInput {
            handle,
            bytes,
            cache,
            protocol,
        } = input;
        let check = || {
            current()?;
            if self.search_is_current() {
                Ok(())
            } else {
                Err(ValueError::CommandProtocolUnavailable(
                    "original array search cell",
                ))
            }
        };
        check()?;
        let snapshot = {
            let mut contents = self.contents.borrow_mut();
            if sub == "startsearch" {
                let keys = contents
                    .member_order
                    .keys()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "native array search table",
                    ))?
                    .into_iter()
                    .map(<[u8]>::to_vec)
                    .collect();
                let next = contents.array_searches.next_id().ok_or(
                    ValueError::CommandProtocolUnavailable("native array search id overflow"),
                )?;
                let value = obj::new_string_bytes(&protocol.handle(next, name));
                contents.array_searches.insert(
                    next,
                    (!protocol.caches_handle()).then(|| obj::Owned::retain(value)),
                    keys,
                );
                return Ok(Ok(value));
            }
            contents.array_searches.snapshot(|held| {
                (
                    held.as_ptr(),
                    obj::NativeObjectLifetime::retain(held.as_ptr()),
                )
            })
        };
        let handle = handle.ok_or(ValueError::CommandProtocolUnavailable(
            "original search handle",
        ))?;
        let check_birth = |id, birth: &Weak<()>| {
            check()?;
            if self
                .contents
                .borrow()
                .array_searches
                .has_original_birth(id, birth)
            {
                Ok(())
            } else {
                Err(ValueError::CommandProtocolUnavailable(
                    "original array search cursor",
                ))
            }
        };
        let reached =
            tcl_cmd_core::native_array_search::resolve(
                &snapshot,
                protocol,
                name,
                &tcl_cmd_core::native_array_search::NativeArraySearchOperand {
                    original: &handle,
                    bytes: bytes.unwrap_or_default(),
                    cache,
                },
                |held, original| held.0 == *original,
                |held| {
                    let id = snapshot
                        .find_handle::<ValueError>(|candidate| Ok(std::ptr::eq(candidate, held)))?
                        .ok_or(ValueError::CommandProtocolUnavailable(
                            "original array search snapshot",
                        ))?;
                    let birth = snapshot.original_birth(id).ok_or(
                        ValueError::CommandProtocolUnavailable("original array search snapshot"),
                    )?;
                    check_birth(id, &birth)?;
                    obj::check_native_liveness(held.0)?;
                    let reached = crate::dict::native_object_bytes(
                        held.0,
                        tcl_syntax::native_string::NativeStringProtocol::C(protocol.version()),
                    );
                    check_birth(id, &birth)?;
                    obj::check_native_liveness(held.0)?;
                    reached
                },
            );
        check()?;
        let search = match reached? {
            Ok(search) => search,
            Err(failure) => return Ok(Err(failure)),
        };
        let birth =
            snapshot
                .original_birth(search)
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original array search cursor",
                ))?;
        check_birth(search, &birth)?;
        if sub == "donesearch" {
            let retired = self
                .contents
                .borrow_mut()
                .array_searches
                .take_handle(search)
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original array search cursor",
                ))?;
            drop(retired);
            check()?;
            return Ok(Ok(obj::new_string_bytes(b"")));
        }
        let next = {
            let mut contents = self.contents.borrow_mut();
            let CellContents {
                array_searches,
                var,
                ..
            } = &mut *contents;
            array_searches.next_defined(
                search,
                sub == "nextelement",
                |key| matches!(var.as_ref(), Some(Var::Array(map)) if map.contains_key(key)),
            )
        };
        check_birth(search, &birth)?;
        Ok(Ok(if sub == "anymore" {
            obj::new_wide_int_obj(i64::from(next.is_some()))
        } else {
            obj::new_string_bytes(&next.unwrap_or_default())
        }))
    }

    /// Retain only a weak original-incarnation receipt for an array search.
    #[must_use]
    pub fn weak_search_cell(&self) -> WeakArraySearchCell {
        WeakArraySearchCell {
            contents: Rc::downgrade(&self.contents),
            id: self.id,
        }
    }

    /// The current member's key object, made now for an element that was stored
    /// by its bytes.
    pub(crate) fn original_member_key(&self, key: &[u8]) -> Option<*mut TclObj> {
        let mut contents = self.contents.borrow_mut();
        if contents.binding_id != Some(self.id)
            || contents.rmw_array_epoch != self.epoch
            || !matches!(contents.var.as_ref(),Some(Var::Array(map)) if map.contains_key(key))
        {
            return None;
        }
        let id = *contents.element_ids.get(key)?;
        if contents.native_member_keys.original_key(id, key).is_none() {
            let made = obj::Owned::fresh(obj::new_string_bytes(key));
            contents
                .native_member_keys
                .ensure(id, key, Some(made.as_ptr()));
        }
        contents.native_member_keys.original_key(id, key)
    }
    pub(crate) fn identity(&self) -> VarId {
        self.id
    }

    /// The member allocation belongs to this selected generation, even while
    /// its root name holds a replacement array with the same written key.
    pub(crate) fn trace_member_identity(&self, element: &[u8]) -> Option<VarId> {
        let contents = self.contents.borrow();
        if let Some(detached) = contents.detached_arrays.get(&(self.id, self.epoch)) {
            detached.element_ids.get(element).copied()
        } else if contents.binding_id == Some(self.id) && contents.rmw_array_epoch == self.epoch {
            contents.element_ids.get(element).copied()
        } else {
            None
        }
    }

    fn members<'a>(
        &self,
        contents: &'a CellContents,
    ) -> Option<&'a BTreeMap<Vec<u8>, *mut TclObj>> {
        if let Some(members) = contents.detached_arrays.get(&(self.id, self.epoch)) {
            return Some(&members.values);
        }
        match contents.var.as_ref() {
            Some(Var::Array(members))
                if contents.binding_id == Some(self.id)
                    && contents.rmw_array_epoch == self.epoch =>
            {
                Some(members)
            }
            _ => None,
        }
    }

    /// `Tcl_HashStats` over this incarnation's element table, or `None` once it
    /// is unset.
    pub(crate) fn statistics(&self, unguarded_empty_average: bool) -> Option<String> {
        let contents = self.contents.borrow();
        if contents
            .detached_arrays
            .contains_key(&(self.id, self.epoch))
        {
            return None;
        }
        self.members(&contents)?;
        contents.member_order.statistics(unguarded_empty_average)
    }

    /// Physical attached key inventory of this selected array incarnation.
    /// Undefined retained shells participate even when they have no value.
    pub(crate) fn search_keys(&self) -> Option<Vec<Vec<u8>>> {
        let contents = self.contents.borrow();
        if let Some(detached) = contents.detached_arrays.get(&(self.id, self.epoch)) {
            let keys: Vec<_> = match detached.entry_order.keys() {
                Some(keys) => keys.into_iter().map(<[u8]>::to_vec).collect(),
                None => detached
                    .entry_order
                    .physical_keys()
                    .into_iter()
                    .map(<[u8]>::to_vec)
                    .collect(),
            };
            return Some(
                keys.into_iter()
                    .filter(|key| !detached.retired.contains(key))
                    .collect(),
            );
        }
        self.members(&contents)?;
        Some(match contents.member_order.keys() {
            Some(keys) => keys.into_iter().map(<[u8]>::to_vec).collect(),
            None => contents
                .member_order
                .physical_keys()
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect(),
        })
    }

    pub(crate) fn is_live(&self) -> bool {
        self.members(&self.contents.borrow()).is_some()
    }

    pub(crate) fn read(&self, element: &[u8]) -> Option<*mut TclObj> {
        self.members(&self.contents.borrow())?.get(element).copied()
    }

    pub(crate) fn default_value(&self) -> Option<*mut TclObj> {
        let contents = self.contents.borrow();
        if contents.binding_id == Some(self.id)
            && contents.rmw_array_epoch == self.epoch
            && matches!(contents.var.as_ref(), Some(Var::Array(_)))
        {
            contents.array_default
        } else {
            None
        }
    }

    pub(crate) fn store(&self, element: &[u8], value: *mut TclObj) -> Result<(), VarError> {
        let mut contents = self.contents.borrow_mut();
        if contents.constant {
            return Err(VarError::IsConstant);
        }
        let detached = contents
            .detached_arrays
            .contains_key(&(self.id, self.epoch));
        let members = if detached {
            let selected = contents
                .detached_arrays
                .get_mut(&(self.id, self.epoch))
                .expect("selected detached generation");
            if selected.retired.contains(element) {
                return Err(VarError::DeletedArray);
            }
            selected.entry_order.insert(element);
            &mut selected.values
        } else if contents.binding_id == Some(self.id) && contents.rmw_array_epoch == self.epoch {
            match contents.var.as_mut() {
                Some(Var::Array(members)) => members,
                _ => return Err(VarError::DeletedArray),
            }
        } else {
            return Err(VarError::DeletedArray);
        };
        // SAFETY: the selected physical element owns its new reference.
        unsafe { obj::incr_ref_count(value) };
        let retired = members.insert(element.to_vec(), value);
        if !detached {
            contents.insert_member_entry(element);
            contents.rmw_member_shells.remove(element);
            contents
                .element_ids
                .entry(element.to_vec())
                .or_insert_with(super::fresh_var_id);
        }
        drop(contents);
        if let Some(retired) = retired {
            // SAFETY: balances the replaced selected element's owning hold,
            // outside the cell borrow and after its new entry is public.
            unsafe { obj::decr_ref_count(retired) };
        }
        Ok(())
    }

    pub(crate) fn remove(&self, element: &[u8]) -> bool {
        let (removed, old) = self.publish_remove(element, true);
        drop(old);
        removed
    }
    /// The entry of a traced element outlives its aliases.
    pub(crate) fn mark_trace_member(&self, element: &[u8]) {
        self.contents.borrow_mut().rmw_member_shells.remove(element);
    }

    pub(crate) fn publish_remove(
        &self,
        element: &[u8],
        ends_searches: bool,
    ) -> (bool, super::RetiredVariableParts) {
        let mut old = super::RetiredVariableParts::default();
        let mut contents = self.contents.borrow_mut();
        if contents.rmw_array_epoch != self.epoch
            && !contents
                .detached_arrays
                .contains_key(&(self.id, self.epoch))
        {
            return (false, old);
        }
        if ends_searches
            && contents.binding_id == Some(self.id)
            && contents.rmw_array_epoch == self.epoch
            && contents.member_order.contains_key(element)
        {
            contents.array_search_epoch = contents.array_search_epoch.wrapping_add(1);
            contents.array_searches.clear();
        }
        let value = if let Some(members) = contents.detached_arrays.get_mut(&(self.id, self.epoch))
        {
            members.entry_order.remove(element);
            members.values.remove(element)
        } else if contents.binding_id == Some(self.id) && contents.rmw_array_epoch == self.epoch {
            match contents.var.as_mut() {
                Some(Var::Array(members)) => members.remove(element),
                _ => None,
            }
        } else {
            None
        };
        if !contents
            .detached_arrays
            .contains_key(&(self.id, self.epoch))
        {
            if contents.element_operation_refs.contains_key(element)
                || contents.native_member_keys.has_aliases(element)
            {
                if value.is_some() {
                    contents.rmw_member_shells.insert(element.to_vec());
                }
            } else {
                contents.element_ids.remove(element);
                contents.member_order.remove(element);
                old.key(contents.native_member_keys.take_key(element));
            }
        }
        let removed = value.is_some();
        old.value(value.map(Var::Scalar));
        drop(contents);
        (removed, old)
    }

    pub(crate) fn begin_member_retirement(
        &self,
        element: &[u8],
        preserve_definition: bool,
        traced: bool,
    ) -> Option<super::native_element_entry::NativeElementRetirementTrace> {
        let cell = self.contents.borrow();
        let selected = cell.detached_arrays.get(&(self.id, self.epoch))?;
        selected.native_keys.retirement_trace(
            element,
            preserve_definition,
            selected.values.contains_key(element),
            traced,
        )
    }

    pub(crate) fn retire_member(&self, element: &[u8]) {
        self.remove(element);
        if let Some(selected) = self
            .contents
            .borrow_mut()
            .detached_arrays
            .get_mut(&(self.id, self.epoch))
        {
            selected.retired.insert(element.to_vec());
            selected.native_keys.retire(element);
        }
    }

    pub(crate) fn finish_member_retirement(&self, element: &[u8], object_table: bool) {
        if let Some(selected) = self
            .contents
            .borrow_mut()
            .detached_arrays
            .get_mut(&(self.id, self.epoch))
        {
            selected
                .native_keys
                .finish_member_retirement(element, object_table);
        }
    }

    pub(crate) fn elements(&self) -> Vec<Vec<u8>> {
        let contents = self.contents.borrow();
        let Some(members) = self.members(&contents) else {
            return Vec::new();
        };
        let order = contents
            .detached_arrays
            .get(&(self.id, self.epoch))
            .map_or(&contents.member_order, |selected| &selected.entry_order);
        match order.keys() {
            Some(keys) => keys
                .into_iter()
                .filter(|key| members.contains_key(*key))
                .map(<[u8]>::to_vec)
                .collect(),
            None => members.keys().cloned().collect(),
        }
    }

    pub(crate) fn finish_destruction(&self) {
        let _ = self.finish_destruction_with_check(|| Ok::<(), ()>(()));
    }
    pub(crate) fn finish_destruction_with_check<E>(
        &self,
        current: impl Fn() -> Result<(), E>,
    ) -> Result<(), E> {
        let selected = self
            .contents
            .borrow_mut()
            .detached_arrays
            .remove(&(self.id, self.epoch));
        let mut old = super::RetiredVariableParts::default();
        if let Some(selected) = selected {
            old.value(Some(Var::Array(selected.values)));
            old.elements(selected.native_keys);
        }
        old.finish(current)
    }
}

impl VarTable {
    /// Retire only the selected namespace binding after its unset callbacks.
    /// A refill of that physical cell is discarded without another trace walk;
    /// a different same-spelled binding cannot be retired by this receipt.
    #[cfg(test)]
    pub(crate) fn retire_namespace_binding(&mut self, name: &[u8], identity: VarId) -> bool {
        let (retired, old) = self.publish_namespace_binding_retirement(name, identity);
        drop(old);
        retired
    }
    pub(crate) fn publish_namespace_binding_retirement(
        &mut self,
        name: &[u8],
        identity: VarId,
    ) -> (bool, super::RetiredVariableParts) {
        let mut old = super::RetiredVariableParts::default();
        let Some(slot) = self.lookup_slot(name) else {
            return (false, old);
        };
        if self.cells[slot].contents.borrow().binding_id != Some(identity) {
            return (false, old);
        }
        old.hash_key(self.take_native_entry(name));
        old.hash_key(self.take_jim_key(name));
        {
            let mut contents = self.cells[slot].contents.borrow_mut();
            contents.rmw_retirement = Some(VarError::DeletedNamespace);
            old.elements(std::mem::take(&mut contents.native_member_keys));
            old.value(contents.take_value());
            old.array_default(
                contents
                    .array_default
                    .take()
                    .map(super::RetiredArrayDefault::capture),
            );
        }
        old.cell(std::mem::replace(&mut self.cells[slot], Cell::empty(name)));
        (true, old)
    }

    pub(crate) fn capture_array_cell(&self, name: &[u8]) -> Option<RetainedArrayCell> {
        let contents = self.contents(name)?.clone();
        let borrowed = contents.borrow();
        if !matches!(borrowed.var.as_ref(), Some(Var::Array(_))) {
            return None;
        }
        let id = borrowed.binding_id?;
        drop(borrowed);
        let epoch = contents.borrow().rmw_array_epoch;
        Some(RetainedArrayCell {
            contents,
            id,
            epoch,
        })
    }

    /// Detach the root name while preserving the selected old member table.
    /// A protected root RMW shell remains refillable; its old elements use the
    /// separate retained generation until their individual retirement.
    #[cfg(test)]
    pub(crate) fn begin_array_destruction(&mut self, name: &[u8]) -> Option<RetainedArrayCell> {
        let (array, old) = self.publish_array_destruction(name);
        drop(old);
        array
    }
    pub(crate) fn publish_array_destruction(
        &mut self,
        name: &[u8],
    ) -> (Option<RetainedArrayCell>, super::RetiredVariableParts) {
        let mut old = super::RetiredVariableParts::default();
        let Some(slot) = self.lookup_slot(name) else {
            return (None, old);
        };
        let Some(selected) = self.capture_array_cell(name) else {
            return (None, old);
        };
        {
            let mut contents = selected.contents.borrow_mut();
            let Some(Var::Array(members)) = contents.take_value() else {
                unreachable!("selected array")
            };
            contents.namespace_declared = false;
            contents.undefined_shell = false;
            let recipe = self.hash_recipe.get();
            let mut entry_order = std::mem::take(&mut contents.member_order);
            entry_order.select_recipe(recipe);
            contents.member_order.select_recipe(recipe);
            let native_keys = std::mem::take(&mut contents.native_member_keys);
            let element_ids = std::mem::take(&mut contents.element_ids);
            contents.detached_arrays.insert(
                (selected.id, selected.epoch),
                DetachedArray {
                    values: members,
                    retired: BTreeSet::new(),
                    element_ids,
                    entry_order,
                    native_keys,
                },
            );
            contents.rmw_array_epoch = contents.rmw_array_epoch.wrapping_add(1);
            contents.array_search_epoch = contents.array_search_epoch.wrapping_add(1);
            contents.array_searches.clear();
            contents.element_ids.clear();
        }
        old.array_default(self.take_array_default(name));
        let preserve_root = {
            let contents = selected.contents.borrow();
            contents.rmw_root_refs != 0
                || contents.operation_refs != 0
                || contents.native_alias_refs != 0
        };
        if !preserve_root {
            old.hash_key(self.take_native_entry(name));
            old.cell(std::mem::replace(&mut self.cells[slot], Cell::empty(name)));
        }
        (Some(selected), old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obj::Owned;

    #[test]
    fn retained_array_epochs_keep_two_detached_tables_and_current_members_independent() {
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            let slot = table.declare_compiled_cell(b"a");
            let root = table
                .capture_receiver_at(slot, None, true)
                .unwrap()
                .unwrap();
            let values = [b"OLD".as_slice(), b"MIDDLE", b"CURRENT", b"REPLACEMENT"]
                .map(|bytes| Owned::fresh(obj::new_string_bytes(bytes)));
            root.ensure_array().unwrap();
            let member = table
                .capture_receiver_at(slot, Some(b"k".to_vec()), true)
                .unwrap()
                .unwrap();
            member.store(values[0].as_ptr()).unwrap();
            let first = root.begin_array_destruction().unwrap();
            let first_member = first.trace_member_identity(b"k").unwrap();
            root.ensure_array().unwrap();
            let member = table
                .capture_receiver_at(slot, Some(b"k".to_vec()), true)
                .unwrap()
                .unwrap();
            member.store(values[1].as_ptr()).unwrap();
            let middle = root.selected_array().unwrap();
            let middle_member = middle.trace_member_identity(b"k").unwrap();
            assert_ne!(first_member, middle_member);
            let second = root.begin_array_destruction().unwrap();
            assert_eq!(second, middle);
            root.ensure_array().unwrap();
            let member = table
                .capture_receiver_at(slot, Some(b"k".to_vec()), true)
                .unwrap()
                .unwrap();
            member.store(values[2].as_ptr()).unwrap();
            let current = root.selected_array().unwrap();
            let current_member = current.trace_member_identity(b"k").unwrap();
            assert_eq!(first.identity(), second.identity());
            assert_eq!(second.identity(), current.identity());
            assert_ne!(first, second);
            assert_ne!(second, current);
            assert_ne!(current_member, first_member);
            assert_ne!(current_member, middle_member);
            assert_eq!(first.read(b"k"), Some(values[0].as_ptr()));
            assert_eq!(second.read(b"k"), Some(values[1].as_ptr()));
            assert_eq!(current.read(b"k"), Some(values[2].as_ptr()));
            current.store(b"k", values[3].as_ptr()).unwrap();
            assert_eq!(first.read(b"k"), Some(values[0].as_ptr()));
            assert_eq!(second.read(b"k"), Some(values[1].as_ptr()));
            assert_eq!(current.read(b"k"), Some(values[3].as_ptr()));
            assert!(first.remove(b"k"));
            assert_eq!(second.read(b"k"), Some(values[1].as_ptr()));
            assert_eq!(current.read(b"k"), Some(values[3].as_ptr()));
            first.finish_destruction();
            assert!(!first.is_live());
            assert_eq!(second.trace_member_identity(b"k"), Some(middle_member));
            second.finish_destruction();
            assert!(!second.is_live());
            assert_eq!(current.trace_member_identity(b"k"), Some(current_member));
            assert_eq!(current.read(b"k"), Some(values[3].as_ptr()));
        }
        assert_eq!(crate::counters::finalize(), 0);
        assert_eq!(crate::counters::double_free_count(), 0);
    }

    #[test]
    fn namespace_retirement_discards_only_the_selected_actual_root() {
        // naming.variable.original-owner-array-trace-retirement-horizon
        // docs/design/analysis/name-resolution-proofs/variable-original-owner-array-trace-retirement-horizon.md
        // Rust physical receipt/refill control, not a native cell observation.
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            let value = Owned::fresh(obj::new_wide_int_obj(1));
            table.store_scalar(b"x", value.as_ptr()).unwrap();
            let receiver = table.capture_receiver(b"x", None).unwrap();
            let original = receiver.binding_id().unwrap();
            assert!(table.retire_namespace_binding(b"x", original));
            assert_eq!(receiver.read(), Err(VarError::DeletedNamespace));
            table.store_scalar(b"x", value.as_ptr()).unwrap();
            let replacement = table.binding_id(b"x").unwrap();
            assert_ne!(original, replacement);
            assert!(!table.retire_namespace_binding(b"x", original));
            assert_eq!(table.load_scalar(b"x"), Some(value.as_ptr()));
            assert!(table.retire_namespace_binding(b"x", replacement));
        }
        assert_eq!(crate::counters::finalize(), 0);
        assert_eq!(crate::counters::double_free_count(), 0);
    }

    #[test]
    fn weak_search_tracks_native_invalidation_without_retaining_the_array() {
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            table.set_hash_recipe(Some(tcl_core_types::NativeHashRecipe::Tcl {
                promotion: tcl_core_types::NativeHashBytePromotion::Unsigned,
                width: tcl_core_types::NativeHashWordWidth::Bits64,
            }));
            let value = Owned::fresh(obj::new_wide_int_obj(1));
            table.store_elem(b"a", b"existing", value.as_ptr()).unwrap();
            table.ensure_element_shell(b"a", b"undefined").unwrap();
            let array = table.capture_array_cell(b"a").unwrap();
            let weak = array.weak_search_cell();
            let revision = weak.revision().unwrap();
            table.cleanup_trace_shell(b"a", Some(b"undefined"), Some(array.identity()));
            assert_eq!(weak.revision(), Some(revision));
            table.store_elem(b"a", b"existing", value.as_ptr()).unwrap();
            assert_eq!(weak.revision(), Some(revision));
            assert!(weak.element_is_defined(b"existing"));
            assert_eq!(weak.keys().unwrap(), Some(vec![b"existing".to_vec()]));
            table.store_elem(b"a", b"new", value.as_ptr()).unwrap();
            assert_ne!(weak.revision(), Some(revision));
            let revision = weak.revision().unwrap();
            table.remove_elem(b"a", b"new");
            assert_ne!(weak.revision(), Some(revision));
            let id = weak.identity();
            drop(array);
            table.remove(b"a");
            assert!(weak.revision().is_none());
            table
                .store_elem(b"a", b"replacement", value.as_ptr())
                .unwrap();
            let replacement = table.capture_array_cell(b"a").unwrap();
            assert_ne!(replacement.identity(), id);
            assert_eq!(weak.keys().unwrap(), None);
            drop(replacement);
            let live = table.capture_array_cell(b"a").unwrap().weak_search_cell();
            drop(table);
            assert!(live.revision().is_none());
        }
        assert_eq!(crate::counters::finalize(), 0);
    }

    #[test]
    fn search_keys_keep_undefined_members_and_selected_incarnation() {
        crate::counters::reset();
        {
            let mut table = VarTable::default();
            let old_value = Owned::fresh(obj::new_wide_int_obj(7));
            table
                .store_elem(b"array", b"old\0\xff", old_value.as_ptr())
                .unwrap();
            let undefined = table
                .capture_receiver(b"array", Some(b"undefined\xc0\x80".to_vec()))
                .unwrap();
            let selected = table.capture_array_cell(b"array").unwrap();
            assert_eq!(
                selected.search_keys().unwrap(),
                [b"old\0\xff".to_vec(), b"undefined\xc0\x80".to_vec()]
            );
            assert_eq!(selected.read(b"undefined\xc0\x80"), None);
            assert_eq!(selected.read(b"old\0\xff"), Some(old_value.as_ptr()));
            let detached = table.begin_array_destruction(b"array").unwrap();
            let replacement = Owned::fresh(obj::new_wide_int_obj(9));
            table
                .store_elem(b"array", b"replacement", replacement.as_ptr())
                .unwrap();
            assert_eq!(
                selected.search_keys().unwrap(),
                [b"old\0\xff".to_vec(), b"undefined\xc0\x80".to_vec()]
            );
            assert_eq!(selected.read(b"replacement"), None);
            detached.retire_member(b"old\0\xff");
            assert_eq!(
                selected.search_keys().unwrap(),
                [b"undefined\xc0\x80".to_vec()]
            );
            detached.finish_destruction();
            assert_eq!(selected.search_keys(), None);
            assert_eq!(
                table.array_names(b"array").unwrap(),
                [b"replacement".to_vec()]
            );
            drop(undefined);
        }
        assert_eq!(crate::counters::finalize(), 0);
    }
}
