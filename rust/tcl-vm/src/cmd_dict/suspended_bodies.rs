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

//! The `dict` commands that run a script: `dict for` and `dict map` for each pair, `dict with` and `dict update` around one body.

use super::{
    VmDictionaryObjects, each_body_error, reflect_dictionary_scope_leaf, scope_body_error,
    store_pair_variables, writeback_jim_dict_with, writeback_tcl_dict_with,
};
use crate::command::settle_control_options;
use crate::exec::{CommandEntry, ScriptLoop, SuspendedCommand};
use crate::interp::{Vm, ok};
use crate::value::Value;
use std::rc::Rc;
use tcl_native_model::native_eval_object::EvalObjectPurpose;
use tcl_registry::dictionary_scope::DictionaryWriteback;
use tcl_runtime_api::completion_options::ControlOptionPolicy;
use tcl_runtime_api::{Code, Completion};

/// A running `dict for`, or a `dict map` with the pairs it collected and its
/// body's last options.
pub(super) struct DictLoop {
    pub(super) names: [Rc<[u8]>; 2],
    pub(super) pairs: std::vec::IntoIter<(Value, Value)>,
    pub(super) body: Value,
    pub(super) compiled: bool,
    pub(super) collected: Option<(crate::value::PreparedNativeDictionary, Value)>,
}

fn empty_result(vm: &mut Vm) -> Completion<Value> {
    settle_control_options(vm, ok(Value::empty()), ControlOptionPolicy::FRESH_SETTLED)
}

impl DictLoop {
    fn finish(&mut self, vm: &mut Vm) -> Completion<Value> {
        match self.collected.take() {
            Some((output, options)) => settle_control_options(
                vm,
                Completion::new(Code::Ok, output.into_value(), options),
                ControlOptionPolicy::FRESH_FORWARDED,
            ),
            None => empty_result(vm),
        }
    }

    /// Add a `dict map` body's value under the key its variable now holds.
    fn collect(&mut self, vm: &mut Vm, completion: Completion<Value>) -> Option<Completion<Value>> {
        let (output, options) = self.collected.as_mut()?;
        if completion.code == Code::Ok {
            let key = match vm.read_variable_result_bytes(&self.names[0], None) {
                Ok(key) => key,
                Err(error) => return Some(error),
            };
            if let Err(error) = output.set_member(key, completion.result) {
                return Some(crate::command::completion_from_cmd_error(vm, error.into()));
            }
        }
        *options = completion.options;
        None
    }
}

impl ScriptLoop for DictLoop {
    fn next(&mut self, vm: &mut Vm) -> Option<Completion<Value>> {
        let Some((key, value)) = self.pairs.next() else {
            return Some(self.finish(vm));
        };
        let names = [&*self.names[0], &*self.names[1]];
        store_pair_variables(vm, names, [key, value], self.compiled)
            .err()
            .map(|(_, error)| error)
    }

    fn accept(&mut self, vm: &mut Vm, completion: Completion<Value>) -> Option<Completion<Value>> {
        if let Some(refusal) = vm.refused_completion() {
            return Some(refusal);
        }
        match completion.code {
            Code::Ok | Code::Continue => self.collect(vm, completion),
            Code::Break => Some(empty_result(vm)),
            Code::Error => {
                let command = if self.collected.is_some() {
                    "dict map"
                } else {
                    "dict for"
                };
                Some(each_body_error(vm, self.compiled, command, completion))
            }
            _ => Some(completion),
        }
    }

    fn body(&self) -> &Value {
        &self.body
    }
}

/// Run `body` in the caller's frame, then complete `command`.
pub(super) fn defer(
    vm: &mut Vm,
    body: &Value,
    command: impl SuspendedCommand + 'static,
) -> Completion<Value> {
    let body = body.clone().into_native_reference();
    vm.defer_entry(move |vm| {
        vm.enter_original_script_value(
            &body,
            EvalObjectPurpose::ControlBody,
            body.source_location(),
            None,
            Box::new(command),
        )
    })
}

/// A `dict with` whose body is running.
pub(super) struct DictWith {
    pub(super) variable: Value,
    pub(super) name: Rc<[u8]>,
    pub(super) path: Vec<Value>,
    pub(super) mappings: Vec<(Value, Value)>,
    pub(super) plan: tcl_registry::dictionary_scope::DictionaryScopePlan,
    pub(super) compiled: bool,
}

impl DictWith {
    fn write_back(self, vm: &mut Vm, mut outcome: Completion<Value>) -> Completion<Value> {
        if let Some(refusal) = vm.refused_completion() {
            return refusal;
        }
        if outcome.code == Code::Error {
            scope_body_error(vm, self.compiled, b"body of \"dict with\"");
        }
        let normal_only = self.plan.writeback == DictionaryWriteback::NormalOnly;
        if normal_only && outcome.code != Code::Ok {
            return outcome;
        }
        // The saved body result owns a native reference while writeback invokes
        // commands that can replace the interpreter's current result.
        outcome.result = outcome.result.into_native_reference();
        if !normal_only {
            return writeback_tcl_dict_with(
                vm,
                &self.name,
                &self.path,
                &self.mappings,
                self.plan.writeback_failure,
                outcome,
            );
        }
        let names = match crate::interp::native_name_consumers::OriginalNameConsumerScope::enter(vm)
        {
            Ok(names) => names,
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        };
        let reached = writeback_jim_dict_with(
            vm,
            (&self.variable, &self.name),
            &self.path,
            self.mappings,
            &self.plan,
            &names,
            outcome,
        );
        match names.finish(vm) {
            Ok(()) => reached,
            Err(error) => crate::command::completion_from_cmd_error(vm, error),
        }
    }
}

impl SuspendedCommand for DictWith {
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        self.write_back(vm, completion).into()
    }

    fn abandon(self: Box<Self>, _vm: &mut Vm) {}
}

/// A `dict update` whose body is running.
pub(super) struct DictUpdate {
    pub(super) name: Rc<[u8]>,
    pub(super) objects: VmDictionaryObjects,
    pub(super) mappings: Vec<(Value, Value)>,
    pub(super) compiled: bool,
}

impl SuspendedCommand for DictUpdate {
    fn settle(self: Box<Self>, vm: &mut Vm, mut completion: Completion<Value>) -> CommandEntry {
        if let Some(refusal) = vm.refused_completion() {
            return refusal.into();
        }
        if completion.code == Code::Error {
            scope_body_error(vm, self.compiled, b"body of \"dict update\"");
        }
        completion.result = completion.result.into_native_reference();
        let written = vm.dictionary_scope_writeback_bytes(
            &self.name,
            crate::interp::native_dictionary::DictionaryVariablePublication::CommandName,
            &self.objects,
            |vm, root| {
                reflect_dictionary_scope_leaf(vm, root, &self.mappings)
                    .map(Some)
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error))
            },
        );
        match written {
            Ok(()) => completion.into(),
            Err(error) => error.into(),
        }
    }

    fn abandon(self: Box<Self>, _vm: &mut Vm) {}
}
