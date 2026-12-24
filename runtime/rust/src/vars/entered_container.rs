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

//! Reached variable-table continuations under the original operation.
//! Classification and link steps remain in the shared variable resolver.

use super::{
    classify_at_using, classify_using, exists_retained, follow_selected_link_using, read_retained,
    selected_link_using, selected_table, separate_element, table_mut, CapturedByteStore,
    FrameStack, Link, Namespaces, NsId, Place, Resolved, TclObj, TraceHome, VarError, VarHome,
    LINK_LIMIT,
};
use crate::{
    frame::{CapturedJimLinkRoot, JimLinkStoreError},
    interp::{native_operation_currency::NativeOperationCurrency, Interp},
};
use std::{cell::RefCell, rc::Weak};
use tcl_cmd_core::CmdError;
use tcl_syntax::value::ValueError;

#[derive(Clone, Debug)]
pub(super) struct TableObservation {
    ledger: Weak<RefCell<tcl_core_types::NativeEntryLedger>>,
    frame: Option<Weak<()>>,
}

impl TableObservation {
    pub(super) fn capture(
        frames: &FrameStack,
        namespaces: &Namespaces,
        home: VarHome,
    ) -> Option<Self> {
        let (table, frame) = match home {
            VarHome::Frame(level) => (
                frames.original_variable_table_at(level)?,
                Some(frames.original_activation_owner_at(level)?),
            ),
            VarHome::Namespace(namespace)
                if !namespaces.namespace_variables_are_deleted(namespace) =>
            {
                (namespaces.original_variable_table_at(namespace)?, None)
            }
            _ => return None,
        };
        Some(Self {
            ledger: table.original_table_ledger(),
            frame,
        })
    }
}

fn current(currency: &NativeOperationCurrency) -> Result<(), JimLinkStoreError> {
    currency
        .ensure_current_or_refuse()
        .map_err(|first| JimLinkStoreError::Command(CmdError::from_execution_refusal(first)))
}
pub(super) fn same_table(
    interpreter: &Interp,
    home: VarHome,
    original: &TableObservation,
) -> Result<(), ValueError> {
    let frames = interpreter.frames.borrow();
    let namespaces = interpreter.namespaces();
    let frame_current = match (home, original.frame.as_ref()) {
        (VarHome::Frame(level), Some(original)) => frames
            .original_activation_owner_at(level)
            .is_some_and(|current| {
                original.strong_count() != 0 && Weak::ptr_eq(original, &current)
            }),
        (VarHome::Namespace(_), None) => true,
        _ => false,
    };
    let live = frame_current
        && match home {
            VarHome::Frame(level) => frames.original_variable_table_at(level),
            VarHome::Namespace(namespace)
                if !namespaces.namespace_variables_are_deleted(namespace) =>
            {
                namespaces.original_variable_table_at(namespace)
            }
            _ => None,
        }
        .is_some_and(|table| {
            original.ledger.strong_count() != 0
                && Weak::ptr_eq(&original.ledger, &table.original_table_ledger())
        });
    if live {
        Ok(())
    } else {
        Err(ValueError::CommandProtocolUnavailable(
            "captured variable container table",
        ))
    }
}
fn prepare_table(
    interpreter: &Interp,
    home: VarHome,
    currency: &NativeOperationCurrency,
) -> Result<TableObservation, JimLinkStoreError> {
    current(currency)?;
    let (original, selected) = match home {
        VarHome::Frame(level) => {
            let frames = interpreter.frames.borrow();
            let (ledger, selected) = frames
                .capture_container_model_at(level)
                .ok_or(VarError::NameProtocolUnavailable)?;
            (
                TableObservation {
                    ledger,
                    frame: Some(
                        frames
                            .original_activation_owner_at(level)
                            .ok_or(VarError::NameProtocolUnavailable)?,
                    ),
                },
                selected,
            )
        }
        VarHome::Namespace(namespace) => {
            let (ledger, selected) = interpreter
                .namespaces()
                .capture_container_model_at(namespace)
                .ok_or(VarError::NameProtocolUnavailable)?;
            (
                TableObservation {
                    ledger,
                    frame: None,
                },
                selected,
            )
        }
    };
    if let Some(selected) = selected {
        let reached = selected.finish(|| {
            currency.ensure_current_or_refuse().map_err(|_| {
                ValueError::CommandProtocolUnavailable("entered variable container transition")
            })?;
            same_table(interpreter, home, &original)
        });
        current(currency)?;
        reached?;
    }
    same_table(interpreter, home, &original)?;
    current(currency)?;
    Ok(original)
}
struct EnteredLink {
    home: VarHome,
    table: TableObservation,
    root: CapturedJimLinkRoot,
    link: Link,
    source_name: Vec<u8>,
}
impl EnteredLink {
    fn check(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), JimLinkStoreError> {
        current(currency)?;
        same_table(interpreter, self.home, &self.table)?;
        self.root.check_link(&self.link, currency)
    }
}

struct VariableCaptureOptions<'a> {
    element: Option<&'a [u8]>,
    create: bool,
    trace_registration: bool,
}

pub(crate) struct EnteredVariablePlace {
    place: Place,
    table: TableObservation,
    links: Vec<EnteredLink>,
    root: Option<CapturedJimLinkRoot>,
    trace_registration: bool,
}
impl EnteredVariablePlace {
    pub(crate) fn capture(
        interpreter: &Interp,
        current_ns: NsId,
        level: Option<usize>,
        name: &[u8],
        element: Option<&[u8]>,
        create: bool,
        currency: &NativeOperationCurrency,
    ) -> Result<Self, JimLinkStoreError> {
        Self::capture_using(
            interpreter,
            current_ns,
            level,
            name,
            VariableCaptureOptions {
                element,
                create,
                trace_registration: false,
            },
            currency,
        )
    }
    pub(crate) fn capture_trace(
        interpreter: &Interp,
        current_ns: NsId,
        level: Option<usize>,
        name: &[u8],
        currency: &NativeOperationCurrency,
    ) -> Result<Self, JimLinkStoreError> {
        Self::capture_using(
            interpreter,
            current_ns,
            level,
            name,
            VariableCaptureOptions {
                element: None,
                create: false,
                trace_registration: true,
            },
            currency,
        )
    }
    fn capture_using(
        interpreter: &Interp,
        current_ns: NsId,
        level: Option<usize>,
        name: &[u8],
        options: VariableCaptureOptions<'_>,
        currency: &NativeOperationCurrency,
    ) -> Result<Self, JimLinkStoreError> {
        let VariableCaptureOptions {
            element,
            create,
            trace_registration,
        } = options;
        current(currency)?;
        let key = element
            .map(|key| separate_element(&interpreter.namespaces(), name, key))
            .transpose()?;
        let mut place = {
            let frames = interpreter.frames.borrow();
            let ns = interpreter.namespaces();
            match level.map_or_else(
                || classify_using(&frames, &ns, current_ns, name, true),
                |level| classify_at_using(&frames, &ns, name, level, true),
            ) {
                Resolved::Place(place) => place,
                Resolved::Error(error) => return Err(error.into()),
            }
        };
        let mut links = Vec::new();
        let mut selected = prepare_table(interpreter, place.home, currency)?;
        for _ in 0..LINK_LIMIT {
            if place.array_cell.is_some() || place.scalar_entry.is_some() {
                break;
            }
            for link in &links {
                EnteredLink::check(link, interpreter, currency)?;
            }
            let link = {
                let frames = interpreter.frames.borrow();
                let ns = interpreter.namespaces();
                selected_link_using(&frames, &ns, &place, true)
            };
            let Some(link) = link else { break };
            let root = {
                let frames = interpreter.frames.borrow();
                let ns = interpreter.namespaces();
                selected_table(&frames, &ns, place.home, true)
                    .ok_or(VarError::NameProtocolUnavailable)?
                    .capture_jim_link_root(&place.name, place.elem.clone())?
            };
            let observation = EnteredLink {
                home: place.home,
                table: selected.clone(),
                root,
                link: link.clone(),
                source_name: place.name.clone(),
            };
            if link.array_cell.is_none() && link.array_identity.is_some() {
                prepare_table(interpreter, link.home, currency)?;
            }
            observation.check(interpreter, currency)?;
            let self_link =
                link.home == place.home && link.name == place.name && link.elem.is_none();
            let next = {
                let frames = interpreter.frames.borrow();
                let ns = interpreter.namespaces();
                follow_selected_link_using(
                    &frames,
                    &ns,
                    Place {
                        home: place.home,
                        name: place.name.clone(),
                        elem: place.elem.clone(),
                        array_cell: place.array_cell.clone(),
                        scalar_entry: place.scalar_entry.clone(),
                    },
                    link,
                    trace_registration,
                    true,
                )?
            };
            if self_link {
                break;
            }
            links.push(observation);
            place = next.expect("non-self original variable link");
            selected = prepare_table(interpreter, place.home, currency)?;
        }
        if let Some(key) = key {
            if place.elem.is_some() {
                return Err(VarError::IsScalar.into());
            }
            place.elem = Some(key);
        }
        let root = if place.array_cell.is_some() || place.scalar_entry.is_some() {
            None
        } else {
            let mut frames = interpreter.frames.borrow_mut();
            let mut ns = interpreter.namespaces_mut();
            let table = table_mut(&mut frames, &mut ns, place.home);
            if create {
                Some(table.capture_byte_store_root(&place.name, place.elem.clone())?)
            } else if table.cell(&place.name).is_some() {
                Some(table.capture_jim_link_root(&place.name, place.elem.clone())?)
            } else {
                None
            }
        };
        let result = Self {
            place,
            table: selected,
            links,
            root,
            trace_registration,
        };
        result.check(interpreter, currency)?;
        Ok(result)
    }
    pub(crate) fn check(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), JimLinkStoreError> {
        let reached = self.check_current(interpreter, currency);
        if self.trace_registration {
            if let Err(JimLinkStoreError::Command(error)) = &reached {
                if let Some(first) = error.native_execution_refusal() {
                    interpreter.clone().refuse_native_execution(first.clone());
                }
            }
        }
        reached
    }
    fn check_current(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), JimLinkStoreError> {
        current(currency)?;
        same_table(interpreter, self.place.home, &self.table)?;
        for link in &self.links {
            link.check(interpreter, currency)?;
            if self.trace_registration {
                // Recheck this retained link with the same existing trace
                // permission worker; no name is classified or looked up anew.
                let frames = interpreter.frames.borrow();
                let namespaces = interpreter.namespaces();
                follow_selected_link_using(
                    &frames,
                    &namespaces,
                    Place {
                        home: link.home,
                        name: link.source_name.clone(),
                        elem: None,
                        array_cell: None,
                        scalar_entry: None,
                    },
                    link.link.clone(),
                    true,
                    true,
                )?;
            }
        }
        if let Some(root) = &self.root {
            root.check(currency)?;
        }
        if self.trace_registration {
            self.check_retained_value_role()?;
        }
        Ok(())
    }
    pub(crate) fn check_owner(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), JimLinkStoreError> {
        current(currency)?;
        same_table(interpreter, self.place.home, &self.table)?;
        for link in &self.links {
            link.check(interpreter, currency)?;
        }
        Ok(())
    }
    pub(crate) fn check_removal_current(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.check_owner(interpreter, currency).map_err(|error| {
            if let JimLinkStoreError::Command(error) = &error {
                if let Some(first) = error.native_execution_refusal() {
                    return first.clone();
                }
            }
            interpreter.clone().refuse_completion_value_access(
                ValueError::CommandProtocolUnavailable("original variable removal owner"),
            )
        })
    }
    pub(crate) fn trace_home(&self, interpreter: &Interp) -> TraceHome {
        let frames = interpreter.frames.borrow();
        let ns = interpreter.namespaces();
        let table = selected_table(&frames, &ns, self.place.home, true);
        let (namespace, level) = match self.place.home {
            VarHome::Namespace(namespace) => (Some(namespace), None),
            VarHome::Frame(level) => (None, Some(level)),
        };
        let binding = self
            .place
            .array_cell
            .as_ref()
            .map(crate::frame::RetainedArrayCell::identity)
            .or_else(|| {
                self.place
                    .scalar_entry
                    .as_ref()
                    .map(|entry| entry.identity())
            })
            .or_else(|| table.and_then(|table| table.trace_binding_identity(&self.place.name)));
        let selected_member = self.place.elem.as_ref().and_then(|element| {
            let identity = if let Some(array) = &self.place.array_cell {
                array.trace_member_identity(element)
            } else if let Some(entry) = &self.place.scalar_entry {
                entry.trace_member_identity(element)
            } else {
                table.and_then(|table| table.native_trace_element_identity(binding?, element))
            }?;
            Some((element.clone(), identity))
        });
        TraceHome {
            binding_id: binding,
            selected_member,
            ns: namespace,
            level,
            base: self.place.name.clone(),
            link_elem: self.place.elem.clone(),
        }
    }
    /// Materialise the selected registration shell, then return its actual
    /// home. The retained selection never resolves the name after retirement.
    pub(crate) fn prepare_trace_registration(
        &mut self,
        interpreter: &Interp,
        element: Option<&[u8]>,
        currency: &NativeOperationCurrency,
    ) -> Result<TraceHome, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.check_retained_value_role()?;
        if self.place.elem.is_some() && element.is_some() {
            return Err(VarError::IsScalar.into());
        }
        let element = self.place.elem.as_deref().or(element).map(<[u8]>::to_vec);
        if let Some(array) = &self.place.array_cell {
            let element = element.as_ref().ok_or(VarError::IsScalar)?;
            array
                .trace_member_identity(element)
                .ok_or(VarError::DeletedArray)?;
            array.mark_trace_member(element);
        } else if let Some(element) = &element {
            let prepared = if let Some(entry) = &self.place.scalar_entry {
                entry.prepare_original_array_member(Some(element), None)?
            } else {
                let mut frames = interpreter.frames.borrow_mut();
                let mut namespaces = interpreter.namespaces_mut();
                let table = match self.place.home {
                    VarHome::Frame(level) => frames
                        .original_variable_table_at_mut(level)
                        .ok_or(VarError::NameProtocolUnavailable)?,
                    VarHome::Namespace(namespace) => namespaces
                        .original_variable_table_at_mut(namespace)
                        .ok_or(VarError::NameProtocolUnavailable)?,
                };
                let prepared =
                    table.prepare_original_array_member(&self.place.name, Some(element), None)?;
                // This is the actual worker's publication before callbacks,
                // not a lookup that accepts a callback's replacement.
                self.root =
                    Some(table.capture_jim_link_root(&self.place.name, self.place.elem.clone())?);
                prepared
            };
            let observation = prepared.observation();
            let epoch = prepared.array_epoch();
            let refuse = |error| {
                JimLinkStoreError::Command(CmdError::from_execution_refusal(
                    interpreter.clone().refuse_completion_value_access(error),
                ))
            };
            prepared.finish(|| self.check(interpreter, currency), refuse)?;
            self.check(interpreter, currency)?;
            observation
                .mark_trace_member(epoch, element)
                .map_err(refuse)?;
        } else {
            if self.place.elem.is_some() {
                return Err(VarError::IsScalar.into());
            }
            let (root, old) = {
                let mut frames = interpreter.frames.borrow_mut();
                let mut namespaces = interpreter.namespaces_mut();
                let table = match self.place.home {
                    VarHome::Frame(level) => frames
                        .original_variable_table_at_mut(level)
                        .ok_or(VarError::NameProtocolUnavailable)?,
                    VarHome::Namespace(namespace) => namespaces
                        .original_variable_table_at_mut(namespace)
                        .ok_or(VarError::NameProtocolUnavailable)?,
                };
                if let Some(entry) = &self.place.scalar_entry {
                    entry.check_trace_root(table, &self.place.name)?;
                }
                table.prepare_trace_undefined(&self.place.name, self.place.home)?
            };
            self.root = Some(root);
            old.finish(|| self.check(interpreter, currency))?;
        }
        self.place.elem = element;
        self.check(interpreter, currency)?;
        Ok(self.trace_home(interpreter))
    }
    /// Refuse a change a confined interpreter may not make: every removal,
    /// array creation and store through an entered place passes here, and only
    /// a place in the running procedure's own frame is its to change.
    fn refuse_confined(&self, interpreter: &Interp) -> Result<(), JimLinkStoreError> {
        if !interpreter.stores_confined() {
            return Ok(());
        }
        let frames = interpreter.frames.borrow();
        if frames.in_proc() && self.place.home == VarHome::Frame(frames.current_level()) {
            Ok(())
        } else {
            Err(VarError::Confined.into())
        }
    }
    pub(crate) fn begin_array_destruction(
        &mut self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<Option<crate::frame::RetainedArrayCell>, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.refuse_confined(interpreter)?;
        if self.place.elem.is_some() {
            return Ok(None);
        }
        let (array, old) = if let Some(entry) = &self.place.scalar_entry {
            let receiver = entry.capture_receiver(None, false)?;
            let result = receiver.as_ref().map_or_else(
                || (None, crate::frame::RetiredVariableParts::default()),
                |receiver| receiver.publish_array_destruction(),
            );
            drop(receiver);
            result
        } else {
            let mut frames = interpreter.frames.borrow_mut();
            let mut ns = interpreter.namespaces_mut();
            table_mut(&mut frames, &mut ns, self.place.home)
                .publish_array_destruction(&self.place.name)
        };
        let reached = old.finish(|| self.check_owner(interpreter, currency));
        if let Err(first) = reached {
            // This already selected detached generation must be retired on
            // refusal. It cannot be abandoned while optional traces stop.
            if let Some(array) = array {
                array.finish_destruction();
            }
            self.check_owner(interpreter, currency)?;
            return Err(first);
        }
        Ok(array)
    }
    pub(crate) fn remove(
        &mut self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
        require_defined_root: bool,
    ) -> Result<bool, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.refuse_confined(interpreter)?;
        let defined = !require_defined_root
            || self.place.elem.is_some()
            || self.exists(interpreter, currency)?;
        let removed = if let Some(entry) = &self.place.scalar_entry {
            let receiver = entry.capture_receiver(self.place.elem.clone(), false)?;
            let reached = receiver
                .as_ref()
                .map_or(Ok(false), |receiver| receiver.unset_checked(currency));
            drop(receiver);
            self.check_owner(interpreter, currency)?;
            reached?
        } else if let (Some(array), Some(element)) = (&self.place.array_cell, &self.place.elem) {
            let (removed, old) = array.publish_remove(element, true);
            old.finish(|| self.check_owner(interpreter, currency))?;
            removed
        } else if let Some(root) = self
            .root
            .as_mut()
            .filter(|root| root.is_dictionary_element())
        {
            let reached = root.remove_dictionary_element(currency);
            self.check_owner(interpreter, currency)?;
            reached?
        } else if self.root.is_none() {
            false
        } else {
            if self.place.elem.is_none() {
                let old = {
                    let mut frames = interpreter.frames.borrow_mut();
                    let mut ns = interpreter.namespaces_mut();
                    table_mut(&mut frames, &mut ns, self.place.home)
                        .take_array_default(&self.place.name)
                };
                drop(old);
                // Default retirement is an earlier actual stage; a callback may
                // withdraw the original receiver before the removal is reached.
                self.check(interpreter, currency)?;
            }
            let (removed, old) = {
                let mut frames = interpreter.frames.borrow_mut();
                let mut ns = interpreter.namespaces_mut();
                let table = table_mut(&mut frames, &mut ns, self.place.home);
                match self.place.elem.as_deref() {
                    Some(element) => table.publish_remove_elem(&self.place.name, element),
                    None => table.publish_remove_after_default(&self.place.name),
                }
            };
            old.finish(|| self.check_owner(interpreter, currency))?;
            removed
        };
        let removed = removed && defined;
        if removed && self.place.elem.is_none() {
            interpreter
                .frames
                .borrow_mut()
                .invalidate_jim_variable_frame(self.place.home);
        }
        self.check_owner(interpreter, currency)?;
        Ok(removed)
    }
    pub(crate) fn remove_jim_primary(
        &mut self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<bool, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        if self.place.elem.is_some() {
            return Ok(false);
        }
        let primary = {
            let frames = interpreter.frames.borrow();
            let ns = interpreter.namespaces();
            selected_table(&frames, &ns, self.place.home, true)
                .is_some_and(|table| table.has_jim_primary(&self.place.name))
        };
        if primary {
            self.remove(interpreter, currency, false)
        } else {
            Ok(false)
        }
    }
    fn check_retained_value_role(&self) -> Result<(), JimLinkStoreError> {
        if let Some(entry) = &self.place.scalar_entry {
            entry.check_owned_value_role()?;
        }
        Ok(())
    }
    pub(crate) fn read(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
        default: bool,
    ) -> Result<Option<*mut TclObj>, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.check_retained_value_role()?;
        let reached = match read_retained(&self.place) {
            Some(reached) => reached.map_err(Into::into),
            None => self
                .root
                .as_ref()
                .map_or(Ok(None), |root| root.read(currency, default)),
        };
        self.check(interpreter, currency)?;
        reached
    }
    pub(crate) fn exists(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<bool, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.check_retained_value_role()?;
        let reached = match exists_retained(&self.place) {
            Some(defined) => Ok(defined),
            None => self
                .root
                .as_ref()
                .map_or(Ok(false), |root| root.exists(currency)),
        };
        self.check(interpreter, currency)?;
        reached
    }
    pub(crate) fn is_array(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<bool, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.check_retained_value_role()?;
        let reached = if self.place.elem.is_some() {
            Ok(false)
        } else if let Some(array) = &self.place.array_cell {
            Ok(array.is_live())
        } else if let Some(entry) = &self.place.scalar_entry {
            entry
                .capture_receiver(None, false)
                .map(|value| value.is_some_and(|cell| cell.is_array()))
                .map_err(Into::into)
        } else {
            self.root
                .as_ref()
                .map_or(Ok(false), |root| root.is_array(currency))
        };
        self.check(interpreter, currency)?;
        reached
    }
    pub(crate) fn array_names(
        &self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<Option<Vec<Vec<u8>>>, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.check_retained_value_role()?;
        let reached = if self.place.elem.is_some() {
            Ok(None)
        } else if let Some(entry) = &self.place.scalar_entry {
            entry.array_names().map_err(Into::into)
        } else if let Some(array) = &self.place.array_cell {
            Ok(Some(array.elements()))
        } else {
            self.root
                .as_ref()
                .map_or(Ok(None), |root| root.array_names(currency))
        };
        self.check(interpreter, currency)?;
        reached
    }
    pub(crate) fn ensure_array(
        &mut self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<(), JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.refuse_confined(interpreter)?;
        self.check_retained_value_role()?;
        if self.place.elem.is_some() {
            return Err(VarError::IsScalar.into());
        }
        let reached = if let Some(array) = &self.place.array_cell {
            if array.is_live() {
                Ok(())
            } else {
                Err(VarError::DeletedArray.into())
            }
        } else if let Some(entry) = &self.place.scalar_entry {
            entry.ensure_array().map_err(Into::into)
        } else {
            self.root
                .as_mut()
                .ok_or(VarError::NameProtocolUnavailable)?
                .ensure_array(currency)
        };
        self.check(interpreter, currency)?;
        reached
    }
    pub(crate) fn into_store(
        self,
        interpreter: &Interp,
        currency: &NativeOperationCurrency,
    ) -> Result<CapturedByteStore, JimLinkStoreError> {
        self.check(interpreter, currency)?;
        self.refuse_confined(interpreter)?;
        if let (Some(array), Some(element)) = (&self.place.array_cell, &self.place.elem) {
            return Ok(CapturedByteStore::Retained(
                array.capture_receiver(element.clone()),
            ));
        }
        if let Some(entry) = self.place.scalar_entry {
            return Ok(CapturedByteStore::Retained(
                entry
                    .capture_receiver(self.place.elem, true)?
                    .ok_or(VarError::NameProtocolUnavailable)?,
            ));
        }
        Ok(CapturedByteStore::Generic {
            home: self.place.home,
            root: self.root.ok_or(VarError::NameProtocolUnavailable)?,
        })
    }
}
pub(crate) fn capture_byte_store_entered(
    interpreter: &Interp,
    current_ns: NsId,
    level: Option<usize>,
    name: &[u8],
    element: Option<&[u8]>,
    currency: &NativeOperationCurrency,
) -> Result<CapturedByteStore, JimLinkStoreError> {
    EnteredVariablePlace::capture(
        interpreter,
        current_ns,
        level,
        name,
        element,
        true,
        currency,
    )?
    .into_store(interpreter, currency)
}
