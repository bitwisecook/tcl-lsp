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

//! Which implementations a method call runs, and which methods a caller sees.
//! `oo::Slot` and its instances, the definition commands that hold a list.
//!
//! A slot's operations are methods that read and write the list through the
//! slot's own `Get`, `Set` and `Resolve`, so a script's subclass of `oo::Slot`
//! can keep its list anywhere.

use std::rc::Rc;

use tcl_cmd_core::tcloo_slot::{Slot, SlotOp, check_declared_variable};
use tcl_dialect::TclVersion;
use tcl_registry::usage::ArityError;
use tcl_runtime_api::{Completion, OoId};

use super::define::{Side, is_private, outer_object, target};
use super::{
    Class, DefTarget, Method, NativeCall, Object, display, display_oo, err_code, lookup_error,
    not_an_object, oo_invoke, run_step,
};
use crate::arity::texts;
use crate::command::Command;
use crate::interp::{CommandSidecarKey, Vm, err, ok};
use crate::value::Value;

type Failure = Completion<Value>;

/// The list a built-in slot holds.
#[derive(Clone, Copy)]
pub(super) enum Field {
    List(Slot),
    /// Readable properties, or writable ones (TIP 558).
    Properties {
        writable: bool,
    },
}

impl Field {
    const fn holds_classes(self) -> bool {
        matches!(self, Self::List(Slot::Superclass | Slot::Mixin))
    }

    /// What the usage of `Set` calls its argument.
    const fn list_name(self, side: Side) -> &'static str {
        match self {
            Self::List(Slot::Superclass) => "superclassList",
            Self::List(Slot::Mixin) => "mixinList",
            Self::List(Slot::Variable) if matches!(side, Side::Object) => "variableList",
            Self::Properties { writable: true } => "propertyList",
            _ => "filterList",
        }
    }
}

/// The built-in slots in the order Tcl creates them.
const SLOTS: [(&str, Side, Field); 11] = [
    ("oo::define::filter", Side::Class, Field::List(Slot::Filter)),
    ("oo::define::mixin", Side::Class, Field::List(Slot::Mixin)),
    (
        "oo::define::superclass",
        Side::Class,
        Field::List(Slot::Superclass),
    ),
    (
        "oo::define::variable",
        Side::Class,
        Field::List(Slot::Variable),
    ),
    (
        "oo::objdefine::filter",
        Side::Object,
        Field::List(Slot::Filter),
    ),
    (
        "oo::objdefine::mixin",
        Side::Object,
        Field::List(Slot::Mixin),
    ),
    (
        "oo::objdefine::variable",
        Side::Object,
        Field::List(Slot::Variable),
    ),
    (
        "oo::configuresupport::readableproperties",
        Side::Class,
        Field::Properties { writable: false },
    ),
    (
        "oo::configuresupport::writableproperties",
        Side::Class,
        Field::Properties { writable: true },
    ),
    (
        "oo::configuresupport::objreadableproperties",
        Side::Object,
        Field::Properties { writable: false },
    ),
    (
        "oo::configuresupport::objwritableproperties",
        Side::Object,
        Field::Properties { writable: true },
    ),
];

/// The number in the namespace of the first class that Tcl makes after
/// `oo::object` and `oo::class`.
const FIRST_NUMBER: u64 = 3;

/// The methods of `oo::Slot`, whether each is exported, and the release that
/// introduced it.
fn slot_methods() -> [(&'static str, bool, TclVersion, Method); 11] {
    let operation = |op| Method::native(false, move |vm, call| operate(vm, call, op));
    let (old, new) = (TclVersion::V8_6, TclVersion::V9_0);
    [
        ("Get", false, old, Method::native(false, unimplemented)),
        ("Set", false, old, Method::native(false, unimplemented)),
        ("Resolve", false, new, Method::native(false, resolve)),
        ("-append", true, old, operation(SlotOp::Append)),
        ("-appendifnew", true, new, operation(SlotOp::AppendIfNew)),
        ("-clear", true, old, operation(SlotOp::Clear)),
        ("-prepend", true, new, operation(SlotOp::Prepend)),
        ("-remove", true, new, operation(SlotOp::Remove)),
        ("-set", true, old, operation(SlotOp::Set)),
        ("unknown", false, old, Method::native(false, unknown)),
        (
            "--default-operation",
            false,
            old,
            default_operation("-append"),
        ),
    ]
}

fn default_operation(operation: &str) -> Method {
    Method::forward(vec![Value::string("my"), Value::string(operation)], false)
}

/// Create `oo::Slot` and the slots.
pub(super) fn bootstrap(vm: &mut Vm) {
    let (Some(object_root), Some(class_root)) = (vm.oo.object_root, vm.oo.class_root) else {
        return;
    };
    let mut class = Class {
        supers: vec![object_root],
        ..Class::default()
    };
    class.unexported.insert("destroy".to_owned());
    for (name, exported, _, method) in slot_methods() {
        class
            .methods
            .insert(name.to_owned(), Method { exported, ..method });
    }
    let slot = install(vm, "oo::Slot", class_root, FIRST_NUMBER);
    vm.oo.classes.insert(slot, class);
    vm.oo.slot_class = Some(slot);
    for ((name, side, field), number) in SLOTS.into_iter().zip(FIRST_NUMBER + 1..) {
        let id = install(vm, name, slot, number);
        let get = Method::native(false, move |vm, call| get(vm, call, side, field));
        let set = Method::native(false, move |vm, call| set(vm, call, side, field));
        let Some(object) = vm.oo.objects.get_mut(&id) else {
            continue;
        };
        object.methods.insert("Get".to_owned(), get);
        object.methods.insert("Set".to_owned(), set);
        if field.holds_classes() {
            object
                .methods
                .insert("--default-operation".to_owned(), default_operation("-set"));
        }
        vm.oo.slots.push((id, field));
    }
    select_release(vm);
}

/// Install the built-in object `name`, whose namespace has `number`.
fn install(vm: &mut Vm, name: &str, class: OoId, number: u64) -> OoId {
    // A release without the object gives its number to a script's.
    let namespace = if name.starts_with("oo::configuresupport::") {
        format!("oo::configuresupport::Obj{number}")
    } else {
        format!("oo::Obj{number}")
    };
    let id = vm.oo.allocate(name.to_owned());
    vm.declare_namespace(&namespace);
    vm.oo
        .insert_object(id, Object::new(class, namespace.clone(), number));
    let key = vm.register_command(name, Command::Object(id));
    vm.oo
        .command_keys
        .insert(id, CommandSidecarKey::visible(key));
    vm.declare_registry_object_root(name);
    let my = Command::Native(Rc::new(super::ObjectMy(id)));
    vm.register_written_command(&format!("{}::my", display(&namespace)), my);
    id
}

/// Give `oo::Slot` and the slots the methods they have in the interpreter's release.
pub(super) fn select_release(vm: &mut Vm) {
    let release = vm.runtime_version();
    let Some(slot) = vm.oo.slot_class else {
        return;
    };
    let Some(class) = vm.oo.classes.get_mut(&slot) else {
        return;
    };
    for (name, exported, since, method) in slot_methods() {
        if since == TclVersion::V8_6 {
            continue;
        }
        if release >= since {
            class
                .methods
                .entry(name.to_owned())
                .or_insert(Method { exported, ..method });
        } else {
            class.methods.remove(name);
        }
    }
    let super::OoState { slots, objects, .. } = &mut vm.oo;
    for (id, _) in slots.iter().filter(|(_, field)| field.holds_classes()) {
        let Some(object) = objects.get_mut(id) else {
            continue;
        };
        if release >= TclVersion::V9_0 {
            object
                .methods
                .entry("Resolve".to_owned())
                .or_insert_with(|| Method::native(false, resolve_class));
        } else {
            object.methods.remove("Resolve");
        }
    }
}

/// The argument-count error of the running method.
fn usage(vm: &mut Vm, call: &NativeCall<'_>, operands: &str) -> Failure {
    vm.raise_arity_error(ArityError::new(texts(call.head), operands))
}

fn unimplemented(vm: &mut Vm, _: &NativeCall<'_>) -> Completion<Value> {
    if vm.runtime_version() < TclVersion::V9_0 {
        return err("unimplemented");
    }
    err_code("unimplemented", &["TCL", "OO", "ABSTRACT_SLOT"])
}

fn resolve(vm: &mut Vm, call: &NativeCall<'_>) -> Completion<Value> {
    match call.args {
        [value] => ok(value.clone()),
        _ => usage(vm, call, "list"),
    }
}

/// The full name of the class an element names, or the element as it is: only
/// a value that stays in the slot has to be a class.
fn resolve_class(vm: &mut Vm, call: &NativeCall<'_>) -> Completion<Value> {
    if let Err(error) = target(vm, Side::Object) {
        return error;
    }
    let [value] = call.args else {
        return usage(vm, call, "slotElement");
    };
    match outer_object(vm, &value.to_str()) {
        Some(class) if vm.oo.classes.contains_key(&class) => {
            ok(Value::string(display_oo(vm, class)))
        }
        _ => ok(value.clone()),
    }
}

/// `my method arg…` on `slot`, run to its end.
fn call_my(vm: &mut Vm, slot: OoId, method: &str, args: &[Value]) -> Result<Value, Failure> {
    let answer = oo_invoke(vm, slot, Some(method), args, false, "my");
    let answer = vm.settle_native_invoke(answer);
    if answer.code.is_ok() {
        Ok(answer.result)
    } else {
        Err(answer)
    }
}

/// The slot operations: change the list and put it back.
fn operate(vm: &mut Vm, call: &NativeCall<'_>, op: SlotOp) -> Completion<Value> {
    let clears = matches!(op, SlotOp::Clear);
    if clears && !call.args.is_empty() {
        return usage(vm, call, "");
    }
    if call.args.is_empty() && !clears && !matches!(op, SlotOp::Set) {
        return ok(Value::empty());
    }
    edit(vm, call, op).unwrap_or_else(|error| error)
}

fn edit(vm: &mut Vm, call: &NativeCall<'_>, op: SlotOp) -> Result<Completion<Value>, Failure> {
    let slot = call.object;
    let mut values = call.args.to_vec();
    if vm.runtime_version() >= TclVersion::V9_0 {
        for value in &mut values {
            *value = call_my(vm, slot, "Resolve", std::slice::from_ref(value))?;
        }
    }
    let current = if matches!(op, SlotOp::Set | SlotOp::Clear) {
        Vec::new()
    } else {
        list_of(&call_my(vm, slot, "Get", &[])?)?
    };
    let same_text = |list: Vec<Value>| list.into_iter().map(Element).collect::<Vec<_>>();
    let list = op.apply(&same_text(current), &same_text(values));
    let list = Value::list(list.into_iter().map(|element| element.0).collect());
    call_my(vm, slot, "Set", &[list]).map(ok)
}

/// A slot's element, compared by its text.
#[derive(Clone)]
struct Element(Value);

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_str() == other.0.to_str()
    }
}

fn list_of(value: &Value) -> Result<Vec<Value>, Failure> {
    match value.as_list() {
        Ok(list) => Ok(list.iter().cloned().collect()),
        Err(error) => Err(crate::command::completion_from_tcl_error(error)),
    }
}

/// `oo::Slot`'s `unknown`: words that name no operation go to the default one.
fn unknown(vm: &mut Vm, call: &NativeCall<'_>) -> Completion<Value> {
    let names_operation = call
        .args
        .first()
        .is_some_and(|word| word.to_str().starts_with('-'));
    if !names_operation {
        let default = "--default-operation";
        return oo_invoke(vm, call.object, Some(default), call.args, false, "my");
    }
    if call.index + 1 >= call.chain.len() {
        return ok(Value::empty());
    }
    run_step(
        vm,
        call.object,
        call.chain,
        call.index + 1,
        call.method.to_owned(),
        call.args,
        call.external,
        call.invoked.to_owned(),
        call.head,
    )
}

/// The property slots change a class or an object as their name says.
fn get(vm: &mut Vm, call: &NativeCall<'_>, side: Side, field: Field) -> Completion<Value> {
    let target = match target(vm, side) {
        Ok(target) => target,
        Err(error) => return error,
    };
    if !call.args.is_empty() {
        return usage(vm, call, "");
    }
    let private = is_private(vm);
    let names = |names: &mut dyn Iterator<Item = &String>| names.cloned().collect::<Vec<_>>();
    let ids = |ids: &[OoId]| ids.iter().map(|id| display_oo(vm, *id)).collect();
    let list: Vec<String> = match (target, field) {
        (DefTarget::Class(id), _) => {
            let Some(class) = vm.oo.classes.get(&id) else {
                return ok(Value::empty());
            };
            match field {
                Field::List(Slot::Superclass) => ids(&vm.oo.superclasses(id)),
                Field::List(Slot::Mixin) => ids(&class.mixins),
                Field::List(Slot::Filter) => class.filters.clone(),
                Field::List(Slot::Variable) if private => class.private_variables.clone(),
                Field::List(Slot::Variable) => class.variables.clone(),
                Field::Properties { writable } => {
                    names(&mut super::slot_ref_class(class, writable).iter())
                }
            }
        }
        (DefTarget::Object(id), _) => {
            let Some(object) = vm.oo.objects.get(&id) else {
                return ok(Value::empty());
            };
            match field {
                Field::List(Slot::Superclass) => Vec::new(),
                Field::List(Slot::Mixin) => ids(&object.mixins),
                Field::List(Slot::Filter) => object.filters.clone(),
                Field::List(Slot::Variable) if private => object.private_variables.clone(),
                Field::List(Slot::Variable) => object.variables.clone(),
                Field::Properties { writable } => {
                    names(&mut super::slot_ref_obj(object, writable).iter())
                }
            }
        }
    };
    ok(super::name_list(&list))
}

fn set(vm: &mut Vm, call: &NativeCall<'_>, side: Side, field: Field) -> Completion<Value> {
    let target = match target(vm, side) {
        Ok(target) => target,
        Err(error) => return error,
    };
    let [list] = call.args else {
        return usage(vm, call, field.list_name(side));
    };
    let list = match list_of(list) {
        Ok(list) => texts(&list),
        Err(error) => return error,
    };
    match put(vm, &target, field, list) {
        Ok(()) => ok(Value::empty()),
        Err(error) => error,
    }
}

fn put(vm: &mut Vm, target: &DefTarget, field: Field, list: Vec<String>) -> Result<(), Failure> {
    match field {
        Field::List(Slot::Superclass) => {
            if matches!(target, DefTarget::Class(class) if Some(*class) == vm.oo.object_root) {
                return Err(err_code(
                    "may not modify the superclass of the root object",
                    &["TCL", "OO", "MONKEY_BUSINESS"],
                ));
            }
            let classes = classes_of(vm, Slot::Superclass, &list)?;
            if let DefTarget::Class(class) = target {
                set_superclasses(vm, *class, classes)?;
            }
        }
        Field::List(Slot::Mixin) => {
            let classes = classes_of(vm, Slot::Mixin, &list)?;
            match target {
                DefTarget::Class(class) if classes.contains(class) => {
                    return Err(err_code(
                        "may not mix a class into itself",
                        &["TCL", "OO", "SELF_MIXIN"],
                    ));
                }
                DefTarget::Class(class) => {
                    if let Some(class) = vm.oo.classes.get_mut(class) {
                        class.mixins = classes;
                    }
                }
                DefTarget::Object(object) => {
                    if let Some(object) = vm.oo.objects.get_mut(object) {
                        object.mixins = classes;
                    }
                }
            }
        }
        Field::List(Slot::Filter) => {
            if let Some(filters) = match target {
                DefTarget::Class(id) => vm.oo.classes.get_mut(id).map(|c| &mut c.filters),
                DefTarget::Object(id) => vm.oo.objects.get_mut(id).map(|o| &mut o.filters),
            } {
                *filters = list;
            }
        }
        Field::List(Slot::Variable) => {
            for name in &list {
                check_declared_variable(name.as_bytes())
                    .map_err(crate::command::completion_from_cmd_error)?;
            }
            let private = is_private(vm);
            // A variable is declared once.
            let list = SlotOp::AppendIfNew.apply(&[], &list);
            match target {
                DefTarget::Class(id) => {
                    if let Some(class) = vm.oo.classes.get_mut(id) {
                        if private {
                            class.private_variables = list;
                        } else {
                            class.variables = list;
                        }
                    }
                }
                DefTarget::Object(id) => {
                    if let Some(object) = vm.oo.objects.get_mut(id) {
                        if private {
                            object.private_variables = list;
                        } else {
                            object.variables = list;
                        }
                    }
                }
            }
        }
        Field::Properties { writable } => {
            let properties = match target {
                DefTarget::Class(id) => {
                    let class = vm.oo.classes.get_mut(id);
                    class.map(|class| super::slot_of_class(class, writable))
                }
                DefTarget::Object(id) => {
                    let object = vm.oo.objects.get_mut(id);
                    object.map(|object| super::slot_of_obj(object, writable))
                }
            };
            if let Some(properties) = properties {
                *properties = list.into_iter().collect();
            }
        }
    }
    Ok(())
}

/// The classes that `names`, the new value of `slot`, stand for.
fn classes_of(vm: &mut Vm, slot: Slot, names: &[String]) -> Result<Vec<OoId>, Failure> {
    let mut classes = Vec::with_capacity(names.len());
    for name in names {
        match outer_object(vm, name) {
            Some(class) if vm.oo.classes.contains_key(&class) => classes.push(class),
            None => return Err(not_an_object(name)),
            Some(_) => {
                let message = if slot == Slot::Mixin {
                    "may only mix in classes"
                } else {
                    "only a class can be a superclass"
                };
                return Err(lookup_error(message.to_owned(), "CLASS", name));
            }
        }
    }
    slot.check_unique(&classes, vm.runtime_version())
        .map_err(crate::command::completion_from_cmd_error)?;
    Ok(classes)
}

fn set_superclasses(vm: &mut Vm, class: OoId, supers: Vec<OoId>) -> Result<(), Failure> {
    let circular = supers.iter().any(|above| {
        let lineage = vm.oo.class_linear_of(*above);
        lineage.iter().any(|step| step.provider == class)
    });
    if circular {
        return Err(err_code(
            "attempt to form circular dependency graph",
            &["TCL", "OO", "CIRCULARITY"],
        ));
    }
    // No superclass means the root that the class had.
    let root = if vm.oo.is_metaclass(class) {
        vm.oo.class_root
    } else {
        vm.oo.object_root
    };
    if let Some(class) = vm.oo.classes.get_mut(&class) {
        class.supers = supers;
        if class.supers.is_empty() {
            class.supers.extend(root);
        }
    }
    Ok(())
}
