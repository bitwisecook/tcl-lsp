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
//! The list-valued definition slots `filter`, `mixin` and `superclass`, and the methods of `oo::Slot`.

use super::definition::{active_target, definition_wrong_args};
use super::method_invocation::oo_invoke;
use super::method_resolution::unknown_method;
use super::{
    display_oo_bytes, err_code, native_context, native_method_key, native_method_key_for_target,
    object_key, original_name_operands,
};
use crate::interp::{Vm, ok};
use crate::value::Value;
use tcl_core_types::NameBytes;
use tcl_dialect::TclVersion;
use tcl_runtime_api::native_oo::NativeOoSlotMethod;
use tcl_runtime_api::{Completion, OoId};
use tcl_syntax::naming::{
    NativeOoVariableSlotOperation as Operation, apply_native_oo_slot_records,
    native_oo_variable_slot,
};
use tcl_syntax::value::ValueOps;

/// Read the operation a slot command names, if any. `None` leaves the slot's
/// default to the caller.
fn written_operation(
    vm: &mut Vm,
    slot: &str,
    args: &[Value],
    names: &original_name_operands::OriginalOoNameScope,
) -> Result<Option<Operation>, Completion<Value>> {
    let first = args
        .first()
        .map(|first| names.read(vm, first))
        .transpose()
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
    let policy = vm
        .name_policy_protocol()
        .ok_or_else(|| vm.refuse_host_command("TclOO slot protocol is unavailable".into()))?;
    let selected = native_oo_variable_slot(policy.recipe(), first.as_deref())
        .map_err(|error| vm.refuse_host_command(format!("{error:?}")))?
        .map_err(super::declared_variables::declared_variable_error)?;
    if selected.operation == Operation::Clear && args.len() > 1 {
        return Err(definition_wrong_args(vm, &format!("{slot} -clear")));
    }
    Ok(selected.consumes_first.then_some(selected.operation))
}

/// Whether an operation leaves its slot alone when given no values.
fn needs_values(operation: Operation) -> bool {
    !matches!(operation, Operation::Set | Operation::Clear)
}

/// A slot value that should name a class.
struct ClassReference {
    written: Value,
    class: Option<OoId>,
    name: Vec<u8>,
}

/// The class an entry of a class list names, looked up where the definition
/// was written.
pub(super) fn referenced_class(
    vm: &mut Vm,
    written: &Value,
    fault: &str,
) -> Result<OoId, Completion<Value>> {
    let object = object_key(vm, written)?;
    if vm.oo.classes.contains_key(&object) {
        return Ok(object);
    }
    Err(err_code(
        fault,
        &["TCL", "LOOKUP", "CLASS", &written.to_str()],
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClassSlot {
    Mixin,
    Superclass,
}

/// `mixin` and `superclass`, which replace the list by default.
pub(super) fn def_class_slot(
    vm: &mut Vm,
    slot: ClassSlot,
    is_class: bool,
    target: OoId,
    args: &[Value],
) -> Completion<Value> {
    let result = original_name_operands::run_result(vm, Some((is_class, target)), |vm, names| {
        let word = match slot {
            ClassSlot::Mixin => "mixin",
            ClassSlot::Superclass => "superclass",
        };
        let written = written_operation(vm, word, args, names)?;
        let values = &args[usize::from(written.is_some())..];
        let operation = written.unwrap_or(Operation::Set);
        if values.is_empty() && needs_values(operation) {
            return Ok(());
        }
        let mut incoming = Vec::with_capacity(values.len());
        for value in values {
            let class = super::resolve_class_value(vm, value)?;
            let name = match class {
                Some(class) => display_oo_bytes(vm, class),
                None => names
                    .read(vm, value)
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?
                    .to_vec(),
            };
            incoming.push(ClassReference {
                written: value.clone(),
                class,
                name,
            });
        }
        names
            .check_target(vm)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
        let existing = class_references(vm, slot, is_class, target);
        let list = apply_native_oo_slot_records(existing, incoming, operation, |entry| &entry.name);
        let selected = if slot == ClassSlot::Superclass {
            checked_superclasses(vm, target, &list)?
        } else {
            checked_mixins(vm, is_class.then_some(target), &list)?
        };
        store_classes(vm, slot, is_class, target, selected)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))
    });
    result.map_or_else(|completion| completion, |()| ok(Value::empty()))
}

fn class_references(vm: &Vm, slot: ClassSlot, is_class: bool, target: OoId) -> Vec<ClassReference> {
    let classes = if is_class {
        vm.oo.classes.get(&target).map(|class| match slot {
            ClassSlot::Mixin => &class.mixins,
            ClassSlot::Superclass => &class.supers,
        })
    } else {
        vm.oo.objects.get(&target).map(|object| &object.mixins)
    };
    classes
        .into_iter()
        .flatten()
        .map(|class| {
            let name = display_oo_bytes(vm, *class);
            ClassReference {
                written: Value::from_native_string_bytes(name.clone()),
                class: Some(*class),
                name,
            }
        })
        .collect()
}

fn entry_class(
    vm: &mut Vm,
    entry: &ClassReference,
    fault: &str,
) -> Result<OoId, Completion<Value>> {
    match entry.class {
        Some(class) => Ok(class),
        None => referenced_class(vm, &entry.written, fault),
    }
}

/// Whether instances of `class` have `ancestor` among their classes.
pub(super) fn reaches(vm: &Vm, class: OoId, ancestor: OoId) -> bool {
    vm.oo
        .class_linear_of(class)
        .iter()
        .any(|step| step.provider == ancestor)
}

fn checked_superclasses(
    vm: &mut Vm,
    target: OoId,
    list: &[ClassReference],
) -> Result<Vec<OoId>, Completion<Value>> {
    if Some(target) == vm.oo.object_root {
        return Err(err_code(
            "may not modify the superclass of the root object",
            &["TCL", "OO", "MONKEY_BUSINESS"],
        ));
    }
    if list.is_empty() {
        let root = vm
            .oo
            .class_root
            .filter(|root| reaches(vm, target, *root))
            .or(vm.oo.object_root);
        return Ok(root.into_iter().collect());
    }
    let mut selected = Vec::with_capacity(list.len());
    for entry in list {
        let class = entry_class(vm, entry, "only a class can be a superclass")?;
        if selected.contains(&class) {
            return Err(err_code(
                "class should only be a direct superclass once",
                &["TCL", "OO", "REPETITIOUS"],
            ));
        }
        if reaches(vm, class, target) {
            return Err(err_code(
                "attempt to form circular dependency graph",
                &["TCL", "OO", "CIRCULARITY"],
            ));
        }
        selected.push(class);
    }
    Ok(selected)
}

fn checked_mixins(
    vm: &mut Vm,
    receiver: Option<OoId>,
    list: &[ClassReference],
) -> Result<Vec<OoId>, Completion<Value>> {
    let unique = vm.runtime_version() >= TclVersion::V9_0;
    let mut selected = Vec::with_capacity(list.len());
    for entry in list {
        let class = entry_class(vm, entry, "may only mix in classes")?;
        if unique && selected.contains(&class) {
            return Err(err_code(
                "class should only be a direct mixin once",
                &["TCL", "OO", "REPETITIOUS"],
            ));
        }
        if receiver.is_some_and(|receiver| reaches(vm, class, receiver)) {
            return Err(err_code(
                "may not mix a class into itself",
                &["TCL", "OO", "SELF_MIXIN"],
            ));
        }
        selected.push(class);
    }
    Ok(selected)
}

fn store_classes(
    vm: &mut Vm,
    slot: ClassSlot,
    is_class: bool,
    target: OoId,
    selected: Vec<OoId>,
) -> Result<(), tcl_cmd_core::CmdError> {
    if is_class {
        if let Some(entry) = vm.oo.classes.get_mut(&target) {
            match slot {
                ClassSlot::Mixin => entry.mixins = selected,
                ClassSlot::Superclass => entry.supers = selected,
            }
        }
    } else {
        if let Some(entry) = vm.oo.objects.get_mut(&target) {
            entry.mixins = selected;
        }
        vm.oo.recompute_native_method_class_cache(target);
    }
    vm.native_property_structure_changed(target, is_class)
}

/// The `filter` slot: methods wrapping every call. Duplicates are stored as
/// given; dispatch collapses them.
pub(super) fn def_filter(
    vm: &mut Vm,
    is_class: bool,
    target: OoId,
    args: &[Value],
) -> Completion<Value> {
    let result = original_name_operands::run_result(vm, Some((is_class, target)), |vm, names| {
        let written = written_operation(vm, "filter", args, names)?;
        let values = &args[usize::from(written.is_some())..];
        let mut incoming = Vec::with_capacity(values.len());
        for value in values {
            let key = native_method_key_for_target(vm, value, Some((is_class, target)))?;
            incoming.push(NameBytes::from(vm.oo.method_name_bytes(&key)));
        }
        let list = if is_class {
            vm.oo.classes.get_mut(&target).map(|c| &mut c.filters)
        } else {
            vm.oo.objects.get_mut(&target).map(|o| &mut o.filters)
        };
        if let Some(list) = list {
            *list = apply_native_oo_slot_records(
                std::mem::take(list),
                incoming,
                written.unwrap_or(Operation::Append),
                NameBytes::as_bytes,
            );
        }
        Ok(())
    });
    result.map_or_else(|completion| completion, |()| ok(Value::empty()))
}

/// Run one of the methods of `oo::Slot` on `slot`, which reads and stores its
/// list through its own `Get`, `Set` and `Resolve`.
pub(super) fn slot_method(
    vm: &mut Vm,
    slot: OoId,
    method: NativeOoSlotMethod,
    args: &[Value],
    usage: &[Value],
) -> Completion<Value> {
    let operation = match method {
        NativeOoSlotMethod::Append => Operation::Append,
        NativeOoSlotMethod::AppendIfNew => Operation::AppendIfNew,
        NativeOoSlotMethod::Prepend => Operation::Prepend,
        NativeOoSlotMethod::Remove => Operation::Remove,
        NativeOoSlotMethod::Set => Operation::Set,
        NativeOoSlotMethod::Clear if args.is_empty() => Operation::Clear,
        NativeOoSlotMethod::Clear => return slot_usage(vm, usage, b""),
        NativeOoSlotMethod::Resolve => {
            return match args {
                [value] => ok(value.clone()),
                _ => slot_usage(vm, usage, b" list"),
            };
        }
        NativeOoSlotMethod::Unimplemented => {
            return err_code("unimplemented", &["TCL", "OO", "ABSTRACT_SLOT"]);
        }
        NativeOoSlotMethod::Unknown => return slot_unknown(vm, slot, args),
    };
    if args.is_empty() && needs_values(operation) {
        return ok(Value::empty());
    }
    slot_operation(vm, slot, operation, args).unwrap_or_else(|completion| completion)
}

fn slot_usage(vm: &mut Vm, usage: &[Value], formals: &[u8]) -> Completion<Value> {
    let mut header = match vm.native_argument_usage_header(usage) {
        Ok(header) => header,
        Err(completion) => return completion,
    };
    header.extend_from_slice(formals);
    crate::command::native_wrong_args_bytes(vm, &header)
}

fn my(vm: &mut Vm, slot: OoId, method: &str, args: &[Value]) -> Result<Value, Completion<Value>> {
    let reached = oo_invoke(vm, slot, method, args, false, &Value::string("my"));
    let completion = vm.settle_native_invoke(reached);
    if completion.code.is_ok() {
        Ok(completion.result)
    } else {
        Err(completion)
    }
}

fn slot_operation(
    vm: &mut Vm,
    slot: OoId,
    operation: Operation,
    args: &[Value],
) -> Result<Completion<Value>, Completion<Value>> {
    let resolves = vm.runtime_version() >= TclVersion::V9_0;
    let mut incoming = Vec::with_capacity(args.len());
    for arg in args {
        incoming.push(if resolves {
            my(vm, slot, "Resolve", std::slice::from_ref(arg))?
        } else {
            arg.clone()
        });
    }
    let existing = if needs_values(operation) {
        let list = my(vm, slot, "Get", &[])?;
        vm.list_elements(&list)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error.into()))?
    } else {
        Vec::new()
    };
    let mut keyed = |values: Vec<Value>| {
        values
            .into_iter()
            .map(|value| {
                let key = vm
                    .native_name_operand_bytes_checked(&value)
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?
                    .to_vec();
                Ok((key, value))
            })
            .collect::<Result<Vec<_>, Completion<Value>>>()
    };
    let (existing, incoming) = (keyed(existing)?, keyed(incoming)?);
    let list = apply_native_oo_slot_records(existing, incoming, operation, |(key, _)| key)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    my(vm, slot, "Set", &[Value::list(list)]).map(ok)
}

/// A slot called without an operation runs its default one; a word that looks
/// like an operation is a real unknown method.
fn slot_unknown(vm: &mut Vm, slot: OoId, args: &[Value]) -> Completion<Value> {
    if let Some(first) = args.first() {
        let key = match native_method_key(vm, first) {
            Ok(key) => key,
            Err(completion) => return completion,
        };
        if vm.oo.method_name_bytes(&key).starts_with(b"-") {
            return unknown_method(vm, slot, &key, true);
        }
    }
    oo_invoke(
        vm,
        slot,
        "--default-operation",
        args,
        false,
        &Value::string("my"),
    )
}

/// `class className`: make the target an instance of another class. One that
/// starts or stops being an instance of a metaclass gains or loses its class.
pub(super) fn def_class(vm: &mut Vm, target: OoId, args: &[Value]) -> Completion<Value> {
    if Some(target) == vm.oo.object_root || Some(target) == vm.oo.class_root {
        let kind = if Some(target) == vm.oo.object_root {
            "root object class"
        } else {
            "class of classes"
        };
        return err_code(
            format!("may not modify the class of the {kind}"),
            &["TCL", "OO", "MONKEY_BUSINESS"],
        );
    }
    let [class] = args else {
        return definition_wrong_args(vm, "class className");
    };
    let class = match referenced_class(vm, class, "the class of an object must be a class") {
        Ok(class) => class,
        Err(completion) => return completion,
    };
    if class == target {
        return err_code(
            "may not change classes into an instance of themselves",
            &["TCL", "OO", "MONKEY_BUSINESS"],
        );
    }
    let makes_class = vm.oo.is_metaclass(class);
    let Some(object) = vm.oo.objects.get_mut(&target) else {
        return ok(Value::empty());
    };
    if std::mem::replace(&mut object.class, class) == class {
        return ok(Value::empty());
    }
    let was_class = vm.oo.classes.contains_key(&target);
    if was_class && !makes_class {
        super::destruction::retire_class_facet(vm, target);
    } else if makes_class && !was_class {
        let supers = vm.oo.object_root.into_iter().collect();
        vm.oo.classes.insert(
            target,
            super::Class {
                supers,
                ..super::Class::default()
            },
        );
    }
    vm.oo.recompute_native_method_class_cache(target);
    match vm.native_property_structure_changed(target, makes_class) {
        Ok(()) => ok(Value::empty()),
        Err(error) => crate::command::completion_from_cmd_error(vm, error),
    }
}

/// `definitionnamespace ?-class|-instance? namespace`.
pub(super) fn def_definition_namespace(
    vm: &mut Vm,
    class: OoId,
    args: &[Value],
) -> Completion<Value> {
    const KINDS: &[&str] = &["-class", "-instance"];
    if Some(class) == vm.oo.object_root || Some(class) == vm.oo.class_root {
        return err_code(
            "may not modify the definition namespace of the root classes",
            &["TCL", "OO", "MONKEY_BUSINESS"],
        );
    }
    let (kind, written) = match args {
        [written] => (None, written),
        [kind, written] => (Some(kind), written),
        _ => return definition_wrong_args(vm, "definitionnamespace ?kind? namespace"),
    };
    let instance = match kind {
        None => false,
        Some(kind) => match vm.native_static_option_index_checked(kind, KINDS, false, "kind") {
            Ok(index) => index == 1,
            Err(error) => return crate::command::completion_from_cmd_error(vm, error),
        },
    };
    let namespace = match outer_namespace_operand(vm, written) {
        Ok(namespace) => namespace,
        Err(completion) => return completion,
    };
    debug_assert!(active_target(vm).is_some());
    if let Some(entry) = vm.oo.classes.get_mut(&class) {
        if instance {
            entry.object_definition_namespace = namespace;
        } else {
            entry.definition_namespace = namespace;
        }
    }
    ok(Value::empty())
}

fn outer_namespace_operand(
    vm: &mut Vm,
    written: &Value,
) -> Result<Option<tcl_runtime_api::NsId>, Completion<Value>> {
    let bytes = vm
        .native_name_operand_bytes_checked(written)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?
        .to_vec();
    if bytes.is_empty() {
        return Ok(None);
    }
    let outer = native_context::outer_namespace(vm);
    let found = tcl_runtime_api::Namespaces::find_namespace_bytes_checked(vm, outer, &bytes)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error.into()))?;
    if found.is_some() {
        return Ok(found);
    }
    let mut message = b"namespace \"".to_vec();
    message.extend_from_slice(&bytes);
    message.extend_from_slice(b"\" not found");
    if !tcl_syntax::naming::is_absolute_bytes(&bytes) {
        message.extend_from_slice(b" in \"");
        message.extend_from_slice(&tcl_runtime_api::Namespaces::name_bytes(vm, outer));
        message.push(b'"');
    }
    Err(super::err_code_bytes(
        &message,
        &["TCL", "LOOKUP", "NAMESPACE", &written.to_str()],
    ))
}

/// `initialise body`: run the script in the class's own namespace, in a frame
/// of its own.
pub(super) fn def_initialise(
    vm: &mut Vm,
    verb: &str,
    target: OoId,
    args: &[Value],
) -> Completion<Value> {
    let [body] = args else {
        return definition_wrong_args(vm, &format!("{verb} body"));
    };
    let namespace = match super::object_namespace_name(vm, target) {
        Ok(namespace) => namespace,
        Err(completion) => return completion,
    };
    let lambda = Value::list(vec![Value::empty(), body.clone(), namespace]);
    crate::command::cmd_apply(vm, &[lambda])
}
