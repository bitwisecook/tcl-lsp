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

//! Original Jim update lookup, with root publication before member conversion.

use super::{Completion, Local, PreparedIncrementAmount, Value, Vm};
use crate::NativeObjectLifetimeLease;
use tcl_syntax::native_string::NativeStringProtocol;

impl Vm {
    pub(super) fn is_original_jim_dictionary_name(original: &Value, bytes: &[u8]) -> bool {
        original
            .with_native_jim_dictionary_substitution(|_, _| ())
            .is_some()
            || (bytes.last() == Some(&b')')
                && bytes
                    .split(|byte| *byte == 0)
                    .next()
                    .unwrap_or_default()
                    .contains(&b'('))
    }

    fn original_jim_dictionary_children(
        &mut self,
        original: &Value,
    ) -> Result<(NativeObjectLifetimeLease, NativeObjectLifetimeLease), Completion<Value>> {
        let original_names =
            super::native_name_consumers::OriginalNameConsumerScope::enter(self)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        let reached = self
            .original_jim_tuple_children_in_context(original, &original_names)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error));
        original_names
            .finish(self)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        reached
    }

    fn read_original_jim_update(
        &mut self,
        original: &Value,
    ) -> Result<Option<NativeObjectLifetimeLease>, Completion<Value>> {
        let original_names =
            crate::interp::native_name_consumers::OriginalNameConsumerScope::enter(self)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        let reached = (|| {
            if let Some(cell) = self
                .current_jim_variable_cell(original)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error.into()))?
                && let Some(Local::Scalar(value)) =
                    self.var_arena.get(cell).map(crate::vars::VarCell::state)
            {
                return Ok(Some(value.native_lifetime_lease()));
            }
            if let Some((target, level)) = self.original_jim_alias_target(original) {
                let frame = self.select_execution_frame(level).map_err(super::err)?;
                let result = self.read_original_jim_update(target.value());
                self.restore_execution_frame(frame);
                return result;
            }
            let bytes = original_names
                .read(self, original)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
            if Self::is_original_jim_dictionary_name(original, &bytes) {
                let (name, key) = self
                    .original_jim_tuple_children_in_context(original, &original_names)
                    .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
                let found = match self.read_native_jim_dictionary_member(
                    name.value(),
                    key.value(),
                    &original_names,
                ) {
                    Ok(found) => found,
                    Err(error) if self.refused_completion().is_some() => return Err(error),
                    Err(_) => return Ok(None),
                };
                let member = found.native_lifetime_lease();
                drop(found);
                // Remove the ordinary getter's temporary native reference before
                // testing genuine root sharing. Only the variable/aliases own it.
                let root = self.read_original_named_variable(name.value())?;
                let root_lease = root.native_lifetime_lease();
                drop(root);
                if root_lease.value().native_object_is_shared() {
                    let duplicate = root_lease
                        .value()
                        .duplicate_native_object_in(NativeStringProtocol::Jim084);
                    drop(self.store_original_named_variable(name.value(), duplicate)?);
                }
                return Ok(Some(member));
            }
            self.install_original_jim_variable(original, &bytes, &original_names)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
            if let Some((target, level)) = self.original_jim_alias_target(original) {
                let frame = self.select_execution_frame(level).map_err(super::err)?;
                let result = self.read_original_jim_update(target.value());
                self.restore_execution_frame(frame);
                return result;
            }
            let raw = self
                .current_jim_variable_cell(original)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error.into()))?;
            Ok(raw.and_then(|cell| {
                match self.var_arena.get(cell).map(crate::vars::VarCell::state) {
                    Some(Local::Scalar(value)) => Some(value.native_lifetime_lease()),
                    _ => None,
                }
            }))
        })();
        original_names
            .finish(self)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        reached
    }

    pub(super) fn store_original_jim_dictionary_name(
        &mut self,
        original: &Value,
        value: Value,
    ) -> Result<Value, Completion<Value>> {
        let (name, key) = self.original_jim_dictionary_children(original)?;
        let existing = match self.read_original_named_variable(name.value()) {
            Ok(root) => {
                let lease = root.native_lifetime_lease();
                drop(root);
                Some(lease)
            }
            Err(error) if self.refused_completion().is_some() => return Err(error),
            Err(_) => None,
        };
        let fresh = if existing.is_none() {
            let root = Value::native_dictionary_constructor(
                Vec::new(),
                None,
                NativeStringProtocol::Jim084,
            )
            .map_err(|error| crate::command::completion_from_cmd_error(self, error.into()))?;
            let lease = root.native_lifetime_lease();
            drop(self.store_original_named_variable(name.value(), root)?);
            Some(lease)
        } else {
            None
        };
        let root = existing
            .as_ref()
            .or(fresh.as_ref())
            .expect("native dictionary root");
        let result = value.native_lifetime_lease();
        let updated = root
            .value()
            .native_dictionary_set_member(key.value().clone(), value, NativeStringProtocol::Jim084)
            .map_err(|error| {
                if error.native_access_refusal().is_some() {
                    return crate::command::completion_from_cmd_error(self, error.into());
                }
                let spelling = original.string_bytes();
                self.variable_access_error_input(
                    "set",
                    tcl_syntax::naming::NativeVariableInputForm::Combined(&spelling),
                    "variable isn't array",
                )
            })?;
        drop(self.store_original_named_variable(name.value(), updated)?);
        Ok(result.into_value())
    }

    pub(super) fn unset_original_jim_dictionary_name(
        &mut self,
        original: &Value,
    ) -> Result<(), Completion<Value>> {
        let original_names =
            crate::interp::native_name_consumers::OriginalNameConsumerScope::enter(self)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        let reached = (|| {
            let (name, key) = self
                .original_jim_tuple_children_in_context(original, &original_names)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
            if let Some(root) = self.read_original_jim_update(name.value())? {
                // The real dictionary getter supplies this interpreter context to
                // the SAME stored object before its native conversion or COW test.
                // A variable may contain a fresh result with no previous Source.
                let context = self.native_jim_object_context().map_err(|error| {
                    crate::command::completion_from_cmd_error(self, error.into())
                })?;
                root.value()
                    .bind_native_jim_context(&context)
                    .map_err(|error| {
                        crate::command::completion_from_cmd_error(self, error.into())
                    })?;

                let outcome = (|| -> Result<Option<Value>, tcl_syntax::value::ValueError> {
                    // The getter's lifetime view adds no native pin: duplication
                    // observes only the actual variable and alias owners.
                    let mut working = root
                        .value()
                        .prepare_native_dictionary(NativeStringProtocol::Jim084)?;
                    if working.remove_member(key.value())? {
                        Ok(Some(working.into_value()))
                    } else {
                        Ok(None)
                    }
                })();
                match outcome {
                    Ok(Some(working)) => {
                        drop(self.store_original_named_variable(name.value(), working)?);
                        return Ok(());
                    }
                    Err(error) if error.native_access_refusal().is_some() => {
                        return Err(crate::command::completion_from_cmd_error(
                            self,
                            error.into(),
                        ));
                    }
                    Ok(None) | Err(_) => {}
                }
            }
            // JimDictSugarSet retries the SAME parent with JIM_NONE, even when
            // conversion or member removal failed on a malformed existing value.
            let parent_exists = self.read_original_jim_update(name.value())?.is_some();
            let bytes = original_names
                .read(self, original)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
            let recipe = self
                .actual_native_invocation_dialect()
                .native_jim_lookup_protocol()
                .expect("selected Jim original unset");
            let message = recipe
                .dictionary_unset_error(&bytes, parent_exists)
                .map_err(|error| {
                    self.refuse_host_command(format!("Jim unset diagnostic: {error:?}"))
                })?;
            Err(super::err(message))
        })();
        original_names
            .finish(self)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        reached
    }

    pub(crate) fn increment_original_jim_name(
        &mut self,
        original: &Value,
        amount: &Value,
    ) -> Completion<Value> {
        let prepared = match self.prepare_increment_amount(amount) {
            Ok(prepared) => prepared,
            Err(error) => return error,
        };
        let PreparedIncrementAmount::Native(prepared) = prepared else {
            return self.refuse_host_command("original Jim increment amount issuer".into());
        };
        let current = match self.read_original_jim_update(original) {
            Ok(current) => current,
            Err(error) => return error,
        };
        let reached = (|| {
            let objects = crate::value_ops::VmLegacyIncrementObjects::entered(self)?;
            let result = tcl_cmd_core::native_increment::increment_legacy(
                &objects,
                current.as_ref().map(NativeObjectLifetimeLease::value),
                prepared,
            );
            objects.complete(result)
        })();
        let sum = match reached {
            Ok(sum) => sum,
            Err(error) => return crate::command::completion_from_cmd_error(self, error),
        };
        match self.store_original_named_variable(original, sum) {
            Ok(value) => super::ok(value),
            Err(error) => error,
        }
    }
}
