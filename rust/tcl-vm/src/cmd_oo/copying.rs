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
//! `oo::copy` and the `<cloned>` methods it calls on the copy.

use super::class_delegates::copy_delegate;
use super::construction::allocate_object;
use super::destruction::oo_destroy;
use super::method_invocation::oo_invoke;
use super::native_method_cache::{MethodSlot, MethodTable};
use super::{OoId, Rc, err_code, err_code_bytes, native_context, object_key};
use crate::exec::{CommandEntry, SuspendedCommand};
use crate::interp::{Vm, ok};
use crate::value::Value;
use std::collections::BTreeSet;
use tcl_runtime_api::{Code, Completion, Namespaces};

/// `oo::copy sourceName ?targetName? ?targetNamespace?`
pub(super) fn cmd_oo_copy(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() || args.len() > 3 {
        return crate::command::native_wrong_args(
            vm,
            "oo::copy sourceName ?targetName? ?targetNamespace?",
        );
    }
    let source = match object_key(vm, &args[0]) {
        Ok(source) => source,
        Err(completion) => return completion,
    };
    if Some(source) == vm.oo.class_root {
        return err_code(
            "may not clone the class of classes",
            &["TCL", "OO", "CLONING_CLASS"],
        );
    }
    let mut names = Vec::with_capacity(2);
    for arg in &args[1..] {
        match vm.native_name_operand_bytes_checked(arg) {
            Ok(name) => names.push(Some(name.to_vec()).filter(|name| !name.is_empty())),
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        }
    }
    let mut names = names.into_iter();
    let (command, namespace) = (names.next().flatten(), names.next().flatten());
    if let Some(namespace) = &namespace {
        match Namespaces::find_namespace_bytes_checked(vm, vm.current_ns_id(), namespace) {
            Ok(None) => {}
            Ok(Some(_)) => {
                let mut message = namespace.clone();
                message.extend_from_slice(b" refers to an existing namespace");
                return err_code_bytes(&message, &["NONE"]);
            }
            Err(error) => return crate::command::completion_from_cmd_error(vm, error.into()),
        }
    }
    let copy = match copy_object(vm, source, command, namespace) {
        Ok(copy) => copy,
        Err(completion) => return completion,
    };
    let origin = native_context::object_name(vm, source);
    let invoked = native_context::object_name(vm, copy);
    let reached = oo_invoke(vm, copy, "<cloned>", &[origin], false, &invoked);
    vm.suspend_command(reached, Box::new(SuspendedCopy(copy)))
}

/// A copy whose `<cloned>` method is running.
struct SuspendedCopy(OoId);

impl SuspendedCopy {
    fn destroy(&self, vm: &mut Vm) {
        if vm.oo.objects.contains_key(&self.0) {
            let reached = oo_destroy(vm, self.0);
            drop(vm.settle_native_invoke(reached));
        }
    }
}

impl SuspendedCommand for SuspendedCopy {
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        if completion.code == Code::Error {
            vm.append_frame_text("while performing post-copy callback");
            let saved = vm.saved_error_state();
            self.destroy(vm);
            vm.restore_error_state(saved);
            return completion.into();
        }
        if completion.code != Code::Ok {
            return completion.into();
        }
        // A `<cloned>` method may destroy the copy it runs on.
        if !vm.oo.objects.contains_key(&self.0) {
            return ok(Value::empty()).into();
        }
        ok(native_context::object_name(vm, self.0)).into()
    }

    fn abandon(self: Box<Self>, vm: &mut Vm) {
        self.destroy(vm);
    }
}

/// Copy the definition of `source`, and of its class if it is one, to a new
/// object. No constructor runs, and declared properties stay behind.
pub(super) fn copy_object(
    vm: &mut Vm,
    source: OoId,
    command: Option<Vec<u8>>,
    namespace: Option<Vec<u8>>,
) -> Result<OoId, Completion<Value>> {
    let maker = vm.oo.objects[&source].class;
    let copy = allocate_object(vm, maker, command, namespace)?;
    let original = vm.oo.objects[&source].clone();
    if let Some(object) = vm.oo.objects.get_mut(&copy) {
        object.methods = copied_methods(original.methods);
        object.mixins = original.mixins;
        object.filters = original.filters;
        object.variables = original.variables;
        object.private_variables = original.private_variables;
        object.exported = original.exported;
        object.unexported = original.unexported;
    }
    let class = vm.oo.classes.get(&source).cloned();
    let is_class = class.is_some();
    if let Some(mut class) = class {
        class.birth = Rc::new(());
        class.methods = copied_methods(class.methods);
        class.constructor = MethodSlot::clone(&class.constructor);
        class.destructor = MethodSlot::clone(&class.destructor);
        class.readable_properties = BTreeSet::new();
        class.writable_properties = BTreeSet::new();
        vm.oo.classes.insert(copy, class);
    }
    vm.oo.recompute_native_method_class_cache(copy);
    vm.native_property_structure_changed(copy, is_class)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
    Ok(copy)
}

/// A copied true-private method keeps its body but is only unexported.
fn copied_methods(methods: MethodTable) -> MethodTable {
    for method in methods.values() {
        method.borrow_mut().private = false;
    }
    methods
}

/// The one argument of a `<cloned>` method: the object copied from.
fn cloned_origin(vm: &mut Vm, args: &[Value], usage: &[Value]) -> Result<OoId, Completion<Value>> {
    if let [origin] = args {
        return object_key(vm, origin);
    }
    let mut header = vm.native_argument_usage_header(usage)?;
    header.extend_from_slice(b" originObject");
    Err(crate::command::native_wrong_args_bytes(vm, &header))
}

/// `<cloned>` of `oo::object` from 9.0: copy the procedures and variables of the
/// original's namespace.
pub(super) fn object_cloned(
    vm: &mut Vm,
    copy: OoId,
    args: &[Value],
    usage: &[Value],
) -> Completion<Value> {
    let origin = match cloned_origin(vm, args, usage) {
        Ok(origin) => origin,
        Err(completion) => return completion,
    };
    let namespaces = (
        vm.oo.objects[&origin].namespace_token,
        vm.oo.objects[&copy].namespace_token,
    );
    if let (Some(source), Some(target)) = namespaces {
        vm.copy_namespace_procedures(source, target);
        if let Err(completion) = vm.copy_namespace_variables(source, target) {
            return completion;
        }
    }
    ok(Value::empty())
}

/// `<cloned>` of `oo::class`, after the object's own: copy the class delegate.
pub(super) fn class_cloned(vm: &mut Vm, copy: OoId, args: &[Value]) -> Completion<Value> {
    let origin = match cloned_origin(vm, args, &[]) {
        Ok(origin) => origin,
        Err(completion) => return completion,
    };
    match copy_delegate(vm, origin, copy) {
        Ok(()) => ok(Value::empty()),
        Err(completion) => completion,
    }
}
