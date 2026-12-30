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

//! `oo::Slot` and its instances, the definition commands that hold a list.
//!
//! A slot's operations are methods that read and write the list through the
//! slot's own `Get`, `Set` and `Resolve`, so a script's subclass of `oo::Slot`
//! can keep its list anywhere.

use tcl_cmd_core::tcloo_slot::{check_declared_variable, Slot, SlotOp};
use tcl_core_types::OoId;
use tcl_dialect::TclVersion;

use super::define::{is_private, not_a_class, outer_object, target, Side};
use super::{
    build_list, not_object, oo_object_cloned, read_property_set, write_property_set,
    wrong_call_args, Class, DefTarget, Method, MethodInvocation, NativeMethod, Object,
};
use crate::interp::{obj_bytes, Code, Command, Interp};
use crate::namespace::{NsId, GLOBAL};
use crate::obj::{self, TclObj};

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

/// `Get` or `Set` of a built-in slot.
#[derive(Clone, Copy)]
pub(super) struct Access {
    side: Side,
    field: Field,
    writes: bool,
}

/// The built-in slots in the order Tcl creates them.
const SLOTS: [(&str, Side, Field); 11] = [
    (
        "::oo::define::filter",
        Side::Class,
        Field::List(Slot::Filter),
    ),
    ("::oo::define::mixin", Side::Class, Field::List(Slot::Mixin)),
    (
        "::oo::define::superclass",
        Side::Class,
        Field::List(Slot::Superclass),
    ),
    (
        "::oo::define::variable",
        Side::Class,
        Field::List(Slot::Variable),
    ),
    (
        "::oo::objdefine::filter",
        Side::Object,
        Field::List(Slot::Filter),
    ),
    (
        "::oo::objdefine::mixin",
        Side::Object,
        Field::List(Slot::Mixin),
    ),
    (
        "::oo::objdefine::variable",
        Side::Object,
        Field::List(Slot::Variable),
    ),
    (
        "::oo::configuresupport::readableproperties",
        Side::Class,
        Field::Properties { writable: false },
    ),
    (
        "::oo::configuresupport::writableproperties",
        Side::Class,
        Field::Properties { writable: true },
    ),
    (
        "::oo::configuresupport::objreadableproperties",
        Side::Object,
        Field::Properties { writable: false },
    ),
    (
        "::oo::configuresupport::objwritableproperties",
        Side::Object,
        Field::Properties { writable: true },
    ),
];

/// The number in the namespace of the first class that Tcl makes after
/// `oo::object` and `oo::class`.
const FIRST_NUMBER: u64 = 3;

/// The methods of `oo::Slot`, whether each is exported, and the release that
/// introduced it.
const SLOT_METHODS: [(&[u8], NativeMethod, bool, TclVersion); 10] = [
    (b"Get", unimplemented, false, TclVersion::V8_6),
    (b"Set", unimplemented, false, TclVersion::V8_6),
    (b"Resolve", resolve, false, TclVersion::V9_0),
    (
        b"-append",
        |i, o, a| operate(i, o, a, SlotOp::Append),
        true,
        TclVersion::V8_6,
    ),
    (
        b"-appendifnew",
        |i, o, a| operate(i, o, a, SlotOp::AppendIfNew),
        true,
        TclVersion::V9_0,
    ),
    (
        b"-clear",
        |i, o, a| operate(i, o, a, SlotOp::Clear),
        true,
        TclVersion::V8_6,
    ),
    (
        b"-prepend",
        |i, o, a| operate(i, o, a, SlotOp::Prepend),
        true,
        TclVersion::V9_0,
    ),
    (
        b"-remove",
        |i, o, a| operate(i, o, a, SlotOp::Remove),
        true,
        TclVersion::V9_0,
    ),
    (
        b"-set",
        |i, o, a| operate(i, o, a, SlotOp::Set),
        true,
        TclVersion::V8_6,
    ),
    (b"unknown", unknown, false, TclVersion::V8_6),
];

const DEFAULT_OPERATION: &[u8] = b"--default-operation";

fn default_operation(operation: &[u8]) -> Method {
    Method::Forward {
        prefix: vec![b"my".to_vec(), operation.to_vec()],
    }
}

/// Create `oo::Slot` and the slots.
pub(super) fn install(interp: &mut Interp) {
    let (object_root, class_root) = {
        let oo = interp.oo.borrow();
        (oo.object_root, oo.class_root)
    };
    let (Some(object_root), Some(class_root)) = (object_root, class_root) else {
        return;
    };
    let mut class = Class {
        supers: vec![object_root],
        ..Class::default()
    };
    class.unexported.insert(b"destroy".to_vec());
    let operation = default_operation(b"-append");
    class.methods.insert(DEFAULT_OPERATION.to_vec(), operation);
    class.unexported.insert(DEFAULT_OPERATION.to_vec());
    let slot = install_object(interp, "::oo::Slot", class_root, FIRST_NUMBER);
    {
        let mut oo = interp.oo.borrow_mut();
        oo.classes.insert(slot, class);
        oo.slot_class = Some(slot);
    }
    for ((name, side, field), number) in SLOTS.into_iter().zip(FIRST_NUMBER + 1..) {
        let id = install_object(interp, name, slot, number);
        let mut oo = interp.oo.borrow_mut();
        let Some(object) = oo.objects.get_mut(&id) else {
            continue;
        };
        for (method, writes) in [(b"Get", false), (b"Set", true)] {
            let access = Access {
                side,
                field,
                writes,
            };
            object.methods.insert(method.to_vec(), Method::Slot(access));
            object.unexported.insert(method.to_vec());
        }
        if field.holds_classes() {
            let operation = default_operation(b"-set");
            object.methods.insert(DEFAULT_OPERATION.to_vec(), operation);
            object.unexported.insert(DEFAULT_OPERATION.to_vec());
            oo.class_slots.push(id);
        }
    }
    interp.oo_select_slot_release();
}

/// Install the built-in object `name`, whose namespace has `number`.
pub(super) fn install_object(interp: &mut Interp, name: &str, class: OoId, number: u64) -> OoId {
    // A release without the object gives its number to a script's.
    let namespace = if number >= TclVersion::V8_6.first_tcloo_object() {
        format!("::oo::configuresupport::Obj{number}")
    } else {
        format!("::oo::Obj{number}")
    };
    let namespace = interp.ensure_namespace(namespace.as_bytes());
    let id = {
        let mut oo = interp.oo.borrow_mut();
        let id = oo.allocate(name.as_bytes().to_vec());
        let object = Object::new(class, namespace, number);
        oo.objects.insert(id, object);
        id
    };
    interp.ns_register(name.as_bytes(), Command::OoObject(id));
    interp.oo_register_my(id);
    id
}

impl Interp {
    /// Give the objects installed above their `myclass`, or take it, as
    /// `release` has it.
    fn oo_select_myclass(&mut self, release: TclVersion) {
        let first = TclVersion::V8_6.first_tcloo_object();
        let installed: Vec<(OoId, NsId)> = {
            let oo = self.oo.borrow();
            let objects = oo.objects.iter().filter(|(_, o)| o.creation_id < first);
            objects.map(|(&id, object)| (id, object.var_ns)).collect()
        };
        for (object, namespace) in installed {
            let mut name = self.namespaces().qualified_name(namespace);
            name.extend_from_slice(b"::myclass");
            let present = self.find_command_id(GLOBAL, &name).is_some();
            if release.tcloo_objects_per_class() > 1 {
                if !present {
                    self.ns_register(&name, Command::OoMyClass(object));
                }
            } else if present {
                self.delete_command(&name);
            }
        }
    }

    /// Give `oo::Slot` and the slots the methods they have in the
    /// interpreter's release.
    pub(crate) fn oo_select_slot_release(&mut self) {
        let release = self.runtime_version();
        self.oo_select_myclass(release);
        let mut oo = self.oo.borrow_mut();
        let root = oo.class_root;
        if let Some(class) = root.and_then(|root| oo.classes.get_mut(&root)) {
            if release >= TclVersion::V9_0 {
                let cloned = Method::Builtin(oo_object_cloned);
                class.methods.insert(b"<cloned>".to_vec(), cloned);
                class.unexported.insert(b"<cloned>".to_vec());
            } else {
                class.methods.remove(&b"<cloned>"[..]);
                class.unexported.remove(&b"<cloned>"[..]);
            }
        }
        let slot = oo.slot_class;
        if let Some(class) = slot.and_then(|slot| oo.classes.get_mut(&slot)) {
            for (name, method, exported, since) in SLOT_METHODS {
                if release < since && since > TclVersion::V8_6 {
                    class.methods.remove(name);
                    class.unexported.remove(name);
                    continue;
                }
                let entry = class.methods.entry(name.to_vec());
                entry.or_insert(Method::Builtin(method));
                if !exported {
                    class.unexported.insert(name.to_vec());
                }
            }
        }
        for id in oo.class_slots.clone() {
            let Some(object) = oo.objects.get_mut(&id) else {
                continue;
            };
            if release >= TclVersion::V9_0 {
                let entry = object.methods.entry(b"Resolve".to_vec());
                entry.or_insert(Method::Builtin(resolve_class));
                object.unexported.insert(b"Resolve".to_vec());
            } else {
                object.methods.remove(&b"Resolve"[..]);
                object.unexported.remove(&b"Resolve"[..]);
            }
        }
    }
}

/// The argument-count error of the running method.
fn usage(interp: &mut Interp, operands: &str) -> Code {
    let (head, _) = interp.native_call();
    wrong_call_args(interp, &head, operands.as_bytes())
}

fn unimplemented(interp: &mut Interp, _: OoId, _: &[*mut TclObj]) -> Code {
    if interp.runtime_version() < TclVersion::V9_0 {
        return interp.set_error(b"unimplemented");
    }
    interp.error_with_code(b"unimplemented", b"TCL OO ABSTRACT_SLOT")
}

fn resolve(interp: &mut Interp, _: OoId, args: &[*mut TclObj]) -> Code {
    let &[value] = args else {
        return usage(interp, "list");
    };
    interp.set_result(value);
    Code::Ok
}

/// The full name of the class an element names, or the element as it is: only
/// a value that stays in the slot has to be a class.
fn resolve_class(interp: &mut Interp, _: OoId, args: &[*mut TclObj]) -> Code {
    if let Err(code) = target(interp, Side::Object) {
        return code;
    }
    let &[value] = args else {
        return usage(interp, "slotElement");
    };
    let class = outer_object(interp, &obj_bytes(value))
        .filter(|class| interp.oo.borrow().classes.contains_key(class));
    match class {
        Some(class) => interp.set_result(obj::new_string_bytes(&interp.oo_name(class))),
        None => interp.set_result(value),
    }
    Code::Ok
}

/// `my method arg…` on `slot`.
fn call_my(
    interp: &mut Interp,
    slot: OoId,
    method: &[u8],
    args: &[Vec<u8>],
) -> Result<Vec<u8>, Code> {
    let code = super::helpers::with_words(args, |args| {
        interp.oo_invoke(slot, method, args, false, None)
    });
    if code == Code::Ok {
        Ok(interp.result_bytes())
    } else {
        Err(code)
    }
}

fn list_of(interp: &mut Interp, list: &[u8]) -> Result<Vec<Vec<u8>>, Code> {
    crate::parse::split_list(list).map_err(|error| interp.set_error(error.message()))
}

/// The slot operations: change the list and put it back.
fn operate(interp: &mut Interp, slot: OoId, args: &[*mut TclObj], op: SlotOp) -> Code {
    let clears = matches!(op, SlotOp::Clear);
    if clears && !args.is_empty() {
        return usage(interp, "");
    }
    if args.is_empty() && !clears && !matches!(op, SlotOp::Set) {
        interp.set_result_bytes(b"");
        return Code::Ok;
    }
    let values = args.iter().map(|&value| obj_bytes(value)).collect();
    edit(interp, slot, values, op).unwrap_or_else(|code| code)
}

fn edit(
    interp: &mut Interp,
    slot: OoId,
    mut values: Vec<Vec<u8>>,
    op: SlotOp,
) -> Result<Code, Code> {
    if interp.runtime_version() >= TclVersion::V9_0 {
        for value in &mut values {
            *value = call_my(interp, slot, b"Resolve", std::slice::from_ref(value))?;
        }
    }
    let current = if matches!(op, SlotOp::Set | SlotOp::Clear) {
        Vec::new()
    } else {
        let list = call_my(interp, slot, b"Get", &[])?;
        list_of(interp, &list)?
    };
    let list = build_list(&op.apply(&current, &values));
    call_my(interp, slot, b"Set", &[list]).map(|_| Code::Ok)
}

/// `oo::Slot`'s `unknown`: words that name no operation go to the default one.
fn unknown(interp: &mut Interp, slot: OoId, args: &[*mut TclObj]) -> Code {
    let names_operation = args
        .first()
        .is_some_and(|&word| obj_bytes(word).starts_with(b"-"));
    if !names_operation {
        return interp.oo_invoke(slot, DEFAULT_OPERATION, args, false, None);
    }
    let running = interp.oo.borrow().call_stack.last().cloned();
    let Some(running) = running.filter(|call| call.index + 1 < call.chain.len()) else {
        interp.set_result_bytes(b"");
        return Code::Ok;
    };
    let head: Vec<&[u8]> = running.head.iter().map(Vec::as_slice).collect();
    let invocation = MethodInvocation::new(running.external, &head);
    let next = running.index + 1;
    interp.oo_run(slot, running.chain, next, &running.target, args, invocation)
}

/// Run `Get` or `Set` of a built-in slot. The property slots change a class or
/// an object as their name says.
pub(super) fn access(interp: &mut Interp, access: Access, args: &[*mut TclObj]) -> Code {
    let Access {
        side,
        field,
        writes,
    } = access;
    let target = match target(interp, side) {
        Ok(target) => target,
        Err(code) => return code,
    };
    if !writes {
        if !args.is_empty() {
            return usage(interp, "");
        }
        let list = get(interp, &target, field);
        super::set_list(interp, &list);
        return Code::Ok;
    }
    let &[list] = args else {
        return usage(interp, field.list_name(side));
    };
    let list = match list_of(interp, &obj_bytes(list)) {
        Ok(list) => list,
        Err(code) => return code,
    };
    if let Err(code) = put(interp, &target, field, list) {
        return code;
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

fn get(interp: &Interp, target: &DefTarget, field: Field) -> Vec<Vec<u8>> {
    let private = is_private(interp);
    let slot = match field {
        Field::List(slot) => slot,
        Field::Properties { writable } => {
            let of_object = matches!(target, DefTarget::Object(_));
            return read_property_set(interp, target, of_object, writable);
        }
    };
    let oo = interp.oo.borrow();
    let names = |ids: &[OoId]| ids.iter().map(|id| oo.name(*id).to_vec()).collect();
    match target {
        DefTarget::Class(id) => oo.classes.get(id).map(|class| match slot {
            Slot::Superclass => names(&class.supers),
            Slot::Mixin => names(&class.mixins),
            Slot::Filter => class.filters.clone(),
            Slot::Variable if private => class.private_variables.clone(),
            Slot::Variable => class.variables.clone(),
        }),
        DefTarget::Object(id) => oo.objects.get(id).map(|object| match slot {
            Slot::Superclass => Vec::new(),
            Slot::Mixin => names(&object.mixins),
            Slot::Filter => object.filters.clone(),
            Slot::Variable if private => object.private_variables.clone(),
            Slot::Variable => object.variables.clone(),
        }),
    }
    .unwrap_or_default()
}

fn put(
    interp: &mut Interp,
    target: &DefTarget,
    field: Field,
    list: Vec<Vec<u8>>,
) -> Result<(), Code> {
    // A variable or property is declared once.
    let unique = |list: Vec<Vec<u8>>| SlotOp::AppendIfNew.apply(&[], &list);
    let slot = match field {
        Field::List(slot) => slot,
        Field::Properties { writable } => {
            let of_object = matches!(target, DefTarget::Object(_));
            write_property_set(interp, target, of_object, writable, unique(list));
            return Ok(());
        }
    };
    match slot {
        Slot::Superclass => {
            let object_root = interp.oo.borrow().object_root;
            if matches!(target, DefTarget::Class(class) if Some(*class) == object_root) {
                return Err(interp.error_with_code(
                    b"may not modify the superclass of the root object",
                    b"TCL OO MONKEY_BUSINESS",
                ));
            }
            let classes = classes_of(interp, slot, &list)?;
            if let DefTarget::Class(class) = target {
                set_superclasses(interp, *class, classes)?;
            }
        }
        Slot::Mixin => {
            let classes = classes_of(interp, slot, &list)?;
            if matches!(target, DefTarget::Class(class) if classes.contains(class)) {
                return Err(interp
                    .error_with_code(b"may not mix a class into itself", b"TCL OO SELF_MIXIN"));
            }
            let mut oo = interp.oo.borrow_mut();
            let mixins = match target {
                DefTarget::Class(id) => oo.classes.get_mut(id).map(|c| &mut c.mixins),
                DefTarget::Object(id) => oo.objects.get_mut(id).map(|o| &mut o.mixins),
            };
            if let Some(mixins) = mixins {
                *mixins = classes;
            }
        }
        Slot::Filter => {
            let mut oo = interp.oo.borrow_mut();
            let filters = match target {
                DefTarget::Class(id) => oo.classes.get_mut(id).map(|c| &mut c.filters),
                DefTarget::Object(id) => oo.objects.get_mut(id).map(|o| &mut o.filters),
            };
            if let Some(filters) = filters {
                *filters = list;
            }
        }
        Slot::Variable => {
            for name in &list {
                check_declared_variable(name).map_err(|error| interp.report_cmd_error(error))?;
            }
            let private = is_private(interp);
            let mut oo = interp.oo.borrow_mut();
            let variables = match target {
                DefTarget::Class(id) if private => {
                    oo.classes.get_mut(id).map(|c| &mut c.private_variables)
                }
                DefTarget::Class(id) => oo.classes.get_mut(id).map(|c| &mut c.variables),
                DefTarget::Object(id) if private => {
                    oo.objects.get_mut(id).map(|o| &mut o.private_variables)
                }
                DefTarget::Object(id) => oo.objects.get_mut(id).map(|o| &mut o.variables),
            };
            if let Some(variables) = variables {
                *variables = unique(list);
            }
        }
    }
    Ok(())
}

/// The classes that `names`, the new value of `slot`, stand for.
fn classes_of(interp: &mut Interp, slot: Slot, names: &[Vec<u8>]) -> Result<Vec<OoId>, Code> {
    let mut classes = Vec::with_capacity(names.len());
    for name in names {
        let Some(class) = outer_object(interp, name) else {
            return Err(not_object(interp, name));
        };
        if !interp.oo.borrow().classes.contains_key(&class) {
            let message = if slot == Slot::Mixin {
                "may only mix in classes"
            } else {
                "only a class can be a superclass"
            };
            return Err(not_a_class(interp, message, name));
        }
        classes.push(class);
    }
    slot.check_unique(&classes, interp.runtime_version())
        .map_err(|error| interp.report_cmd_error(error))?;
    Ok(classes)
}

fn set_superclasses(interp: &mut Interp, class: OoId, supers: Vec<OoId>) -> Result<(), Code> {
    let circular = supers
        .iter()
        .any(|&above| interp.class_descends_from(above, class));
    if circular {
        return Err(interp.error_with_code(
            b"attempt to form circular dependency graph",
            b"TCL OO CIRCULARITY",
        ));
    }
    // No superclass means the root that the class had.
    let creates_classes = interp.creates_classes(class);
    let mut oo = interp.oo.borrow_mut();
    let root = if creates_classes {
        oo.class_root
    } else {
        oo.object_root
    };
    if let Some(class) = oo.classes.get_mut(&class) {
        class.supers = supers;
        if class.supers.is_empty() {
            class.supers.extend(root);
        }
    }
    Ok(())
}
