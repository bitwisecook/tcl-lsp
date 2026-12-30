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
//! The method helper commands of Tcl 9.0: `callback`, `mymethod`, `classvariable`, `link` and `myclass`, and `oo::DelegateName`.

use super::activation_commands::invoke_private;
use super::class_delegates::delegate_name;
use super::{OoFrame, OoId, display_oo_bytes, err_code, native_context, object_key};
use crate::command::NativeCommand;
use crate::interp::{CommandSidecarKey, Vm, ok};
use crate::value::Value;
use tcl_runtime_api::Completion;

/// The running method, or the error of a helper called outside one.
fn method_frame(vm: &mut Vm, helper: &str) -> Result<(OoId, Option<OoId>), Completion<Value>> {
    if let Some(OoFrame {
        object,
        chain,
        index,
        ..
    }) = native_context::current_method(vm)
    {
        let step = &chain[*index];
        return Ok((*object, (!step.is_object).then_some(step.provider)));
    }
    let head = match vm.invoked_name_value() {
        Some(head) => vm
            .native_name_operand_bytes_checked(&head)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?
            .to_vec(),
        None => helper.as_bytes().to_vec(),
    };
    Err(native_context::helper_context_error(vm, &head))
}

/// The present name of the object's private `my` command, wherever a script
/// moved it.
fn my_name(vm: &Vm, object: OoId) -> Option<Value> {
    let generation = vm.oo.my_commands.get(&object)?;
    vm.command_name_at_generation(*generation)
        .map(Value::from_native_string_bytes)
}

/// `callback method …` and `mymethod method …`: the words that call the method
/// on this object from anywhere.
pub(super) fn cmd_callback(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (object, _) = match method_frame(vm, "callback") {
        Ok(frame) => frame,
        Err(completion) => return completion,
    };
    if args.is_empty() {
        return crate::command::native_wrong_args(vm, "callback method ...");
    }
    let Some(my) = my_name(vm, object) else {
        return err_code(
            "no possible safe callback without my",
            &["TCL", "OO", "NO_MY"],
        );
    };
    ok(Value::list(
        std::iter::once(my).chain(args.iter().cloned()).collect(),
    ))
}

/// `classvariable name …`: link local variables to variables of the class that
/// defines the running method.
pub(super) fn cmd_classvariable(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() {
        return crate::command::native_wrong_args(vm, "classvariable name ...");
    }
    let (_, class) = match method_frame(vm, "classvariable") {
        Ok(frame) => frame,
        Err(completion) => return completion,
    };
    let Some(class) = class else {
        return err_code(
            "method not defined by a class",
            &["TCL", "OO", "UNMATCHED_CONTEXT"],
        );
    };
    let Some(protocol) =
        tcl_native_model::native_tcloo_method_definition::NativeTclooClassVariableProtocol::select(
            vm.native_invocation_dialect(),
        )
    else {
        return vm.refuse_host_command("class variable name rules unavailable".into());
    };
    let mut names = Vec::with_capacity(args.len());
    for arg in args {
        let name = match vm.native_name_operand_bytes_checked(arg) {
            Ok(name) => name.to_vec(),
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        };
        if let Err(failure) = protocol.validate_name(&name) {
            return super::err_code_bytes(
                &failure.message(&name),
                &["TCL", "UPVAR", "LOCAL_ELEMENT"],
            );
        }
        names.push(name);
    }
    let Some(namespace) = vm
        .oo
        .objects
        .get(&class)
        .and_then(|object| object.namespace_token)
    else {
        return vm.refuse_host_command("class variable namespace unavailable".into());
    };
    for (arg, name) in args.iter().zip(names) {
        if let Err(completion) = vm.link_original_c_oo_variable(arg, namespace, &name) {
            return completion;
        }
    }
    ok(Value::empty())
}

/// `link method …`, each a method or a `{command method}` pair: make commands
/// that call this object's methods, deleted along with it.
pub(super) fn cmd_link(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (object, _) = match method_frame(vm, "link") {
        Ok(frame) => frame,
        Err(completion) => return completion,
    };
    let Some(my) = my_name(vm, object) else {
        return err_code(
            "cannot link to non-existent callback handle",
            &["TCL", "OO", "MY_GONE"],
        );
    };
    let mut result = ok(Value::empty());
    for arg in args {
        let words = match tcl_syntax::value::ValueOps::list_elements(vm, arg) {
            Ok(words) => words,
            Err(error) => return crate::command::completion_from_cmd_error(vm, error.into()),
        };
        let (command, method) = match words.as_slice() {
            [method] => (method, method),
            [command, method] => (command, method),
            _ => {
                return err_code(
                    "bad link description; must only have one or two elements",
                    &["TCL", "OO", "CMDLINK_FORMAT"],
                );
            }
        };
        let written = match vm.native_name_operand_bytes_checked(command) {
            Ok(written) => written.to_vec(),
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        };
        let name = if tcl_syntax::naming::is_absolute_bytes(&written) {
            written
        } else {
            let holder =
                tcl_syntax::naming::root_unrooted_key_bytes(vm.oo.objects[&object].ns.as_bytes());
            tcl_syntax::naming::rooted_member_key_bytes(&holder, &written)
        };
        let command = Value::from_native_string_bytes(name);
        let here = Value::empty();
        result = vm.interp_alias_create(&here, &command, &here, vec![my.clone(), method.clone()]);
        if !result.code.is_ok() {
            return result;
        }
        let linked = match vm.lookup_original_command_at(tcl_core_types::ROOT_NS, &command) {
            Ok(linked) => linked,
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        };
        let generation = linked.and_then(|(key, _)| {
            vm.command_generation_for_cleanup(&CommandSidecarKey::visible(key))
        });
        if let Some(generation) = generation {
            vm.oo.links.entry(object).or_default().push(generation);
        }
    }
    result
}

/// `oo::DelegateName class`: the name of the class holding its class methods.
pub(super) fn cmd_delegate_name(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [class] = args else {
        return crate::command::native_wrong_args(vm, "oo::DelegateName class");
    };
    let id = match object_key(vm, class) {
        Ok(id) => id,
        Err(completion) => return completion,
    };
    if !vm.oo.classes.contains_key(&id) {
        let mut message = b"\"".to_vec();
        message.extend_from_slice(&display_oo_bytes(vm, id));
        message.extend_from_slice(b"\" is not a class");
        return super::err_code_bytes(&message, &["TCL", "LOOKUP", "CLASS", &class.to_str()]);
    }
    ok(Value::from_native_string_bytes(delegate_name(vm, id)))
}

/// An object's private `myclass` command, which calls any method of its class.
pub(super) struct ObjectMyClass(pub(super) OoId);

impl NativeCommand for ObjectMyClass {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        if args.is_empty() {
            return crate::command::native_wrong_args(vm, "myclass methodName ?arg ...?");
        }
        let Some(class) = vm.oo.objects.get(&self.0).map(|object| object.class) else {
            return err_code(
                "invalid command name \"myclass\"",
                &["TCL", "LOOKUP", "COMMAND", "myclass"],
            );
        };
        invoke_private(vm, class, args)
    }
}
