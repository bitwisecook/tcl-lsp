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
//! The delegate class behind each class of Tcl 9.0: `classmethod`, the `oo::class` constructor, and `oo::singleton`.

use super::construction::{Naming, allocate_object, evaluate_class_definition, factory};
use super::definition::{def_forward, def_method, definition_wrong_args};
use super::{OoState, err_code, native_context};
use crate::exec::{CommandEntry, SuspendedCommand};
use crate::interp::{Vm, ok};
use crate::value::Value;
use tcl_dialect::TclVersion;
use tcl_runtime_api::{Code, Completion, Namespaces, OoId};

fn has_delegates(vm: &Vm) -> bool {
    vm.actual_native_invocation_dialect()
        .tcl_version
        .is_some_and(|version| version >= TclVersion::V9_0)
}

/// The name of the class mixed into the class object `class` to hold its
/// class methods, awkward enough for no script to choose it by accident.
pub(super) fn delegate_name(vm: &Vm, class: OoId) -> Vec<u8> {
    let mut name = vm.oo.objects[&class]
        .namespace_token
        .map_or_else(Vec::new, |namespace| Namespaces::name_bytes(vm, namespace));
    name.extend_from_slice(b":: oo ::delegate");
    name
}

fn delegate_of(oo: &OoState, class: OoId) -> Option<OoId> {
    oo.delegates
        .get(&class)
        .copied()
        .filter(|delegate| oo.classes.contains_key(delegate))
}

/// The constructor of `oo::class`: make the delegate, run the definition
/// script, then connect the delegate to the class and to the delegates of its
/// superclasses, whether or not the script succeeded.
pub(super) fn construct_class(
    vm: &mut Vm,
    class: OoId,
    args: &[Value],
    usage: &[Value],
) -> Completion<Value> {
    if args.len() > 1 {
        let mut header = match vm.native_argument_usage_header(usage) {
            Ok(header) => header,
            Err(completion) => return completion,
        };
        header.extend_from_slice(b" ?definitionScript?");
        return crate::command::native_wrong_args_bytes(vm, &header);
    }
    if has_delegates(vm)
        && delegate_of(&vm.oo, class).is_none()
        && let Some(maker) = vm.oo.class_root
    {
        let name = delegate_name(vm, class);
        match allocate_object(vm, maker, Some(name), None) {
            Ok(delegate) => {
                vm.oo.delegates.insert(class, delegate);
            }
            Err(completion) => return completion,
        }
    }
    let result = args.first().map_or_else(
        || ok(Value::empty()),
        |body| evaluate_class_definition(vm, class, body),
    );
    if let Err(error) = connect_delegate(vm, class) {
        return crate::command::completion_from_cmd_error(vm, error);
    }
    result
}

fn connect_delegate(vm: &mut Vm, class: OoId) -> Result<(), tcl_cmd_core::CmdError> {
    let Some(delegate) = delegate_of(&vm.oo, class) else {
        return Ok(());
    };
    let Some(record) = vm.oo.classes.get(&class) else {
        return Ok(());
    };
    let inherited: Vec<OoId> = record
        .supers
        .iter()
        .filter_map(|parent| delegate_of(&vm.oo, *parent))
        .collect();
    if let Some(record) = vm.oo.classes.get_mut(&delegate) {
        for parent in inherited {
            if !record.supers.contains(&parent) {
                record.supers.push(parent);
            }
        }
    }
    if let Some(object) = vm.oo.objects.get_mut(&class)
        && !object.mixins.contains(&delegate)
    {
        object.mixins.push(delegate);
    }
    object_mixins_changed(vm, class)
}

fn object_mixins_changed(vm: &mut Vm, object: OoId) -> Result<(), tcl_cmd_core::CmdError> {
    vm.oo.recompute_native_method_class_cache(object);
    vm.native_property_structure_changed(object, false)
}

/// Give `target`, a copy of the class `origin`, a copy of its delegate.
pub(super) fn copy_delegate(
    vm: &mut Vm,
    origin: OoId,
    target: OoId,
) -> Result<(), Completion<Value>> {
    let Some(source) = delegate_of(&vm.oo, origin) else {
        return Ok(());
    };
    let name = delegate_name(vm, target);
    let delegate = super::copying::copy_object(vm, source, Some(name), None)?;
    vm.oo.delegates.insert(target, delegate);
    if let Some(object) = vm.oo.objects.get_mut(&target)
        && let Some(mixin) = object.mixins.iter_mut().find(|mixin| **mixin == source)
    {
        *mixin = delegate;
    }
    object_mixins_changed(vm, target)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))
}

/// `classmethod name ?args body?`: define the method on the class's delegate
/// and forward the same name on instances to their class.
pub(super) fn def_classmethod(vm: &mut Vm, class: OoId, args: &[Value]) -> Completion<Value> {
    if args.len() != 1 && args.len() != 3 {
        return definition_wrong_args(vm, "classmethod name ?args body?");
    }
    if args.len() == 3 {
        let Some(delegate) = delegate_of(&vm.oo, class) else {
            let name = Value::from_native_string_bytes(delegate_name(vm, class));
            return match super::object_key(vm, &name) {
                Err(completion) => completion,
                Ok(_) => vm.refuse_host_command("class delegate is not a class".into()),
            };
        };
        // A private class method is an unexported one of the delegate, which
        // the private forward can still reach.
        let private = std::mem::take(&mut vm.oo.private_depth);
        let defined = def_method(vm, true, delegate, args);
        vm.oo.private_depth = private;
        if !defined.code.is_ok() {
            return defined;
        }
        if private > 0 {
            let name = match super::native_method_key(vm, &args[0]) {
                Ok(name) => name,
                Err(completion) => return completion,
            };
            if let Some(method) = vm
                .oo
                .classes
                .get(&delegate)
                .and_then(|class| class.methods.owner(&name))
            {
                method.borrow_mut().exported = false;
            }
        }
    }
    let forward = [args[0].clone(), Value::string("myclass"), args[0].clone()];
    def_forward(vm, true, class, &forward)
}

/// The instances of `class`, which count the objects mixing it in.
pub(super) fn instances(oo: &OoState, class: OoId) -> impl Iterator<Item = OoId> + '_ {
    oo.objects
        .iter()
        .filter(move |(_, object)| object.class == class || object.mixins.contains(&class))
        .map(|(id, _)| *id)
}

/// `new` of a class made by `oo::singleton`: its one instance, made on demand.
pub(super) fn singleton_new(
    vm: &mut Vm,
    class: OoId,
    usage: &[Value],
    args: &[Value],
) -> Completion<Value> {
    if let Some(instance) = instances(&vm.oo, class).next() {
        return ok(native_context::object_name(vm, instance));
    }
    let made = factory(vm, class, usage, Naming::Anonymous, args);
    vm.suspend_command(made, Box::new(SuspendedSingleton(class)))
}

/// A singleton whose constructor is running.
struct SuspendedSingleton(OoId);

impl SuspendedCommand for SuspendedSingleton {
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        let instance = instances(&vm.oo, self.0).next();
        if completion.code == Code::Ok
            && let (Some(instance), Some(guard)) = (instance, vm.oo.singleton_instance)
            && let Some(object) = vm.oo.objects.get_mut(&instance)
        {
            object.mixins.insert(0, guard);
            if let Err(error) = object_mixins_changed(vm, instance) {
                return crate::command::completion_from_cmd_error(vm, error).into();
            }
        }
        completion.into()
    }

    fn abandon(self: Box<Self>, _vm: &mut Vm) {}
}

/// What `oo::SingletonInstance` answers to `destroy` and `<cloned>`.
pub(super) fn singleton_refusal(verb: &str) -> Completion<Value> {
    err_code(
        format!("may not {verb} a singleton object"),
        &["TCL", "OO", "SINGLETON"],
    )
}
