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

//! Class methods. Each class keeps them on a delegate, a class mixed into the
//! class object, which inherits from the delegates of the superclasses. Also
//! the classes made by `oo::singleton`, which have one instance.

use super::copying::{copy_object, oo_object_cloned};
use super::definition::{def_forward, def_method, def_target};
use super::{method_invocation, native_context, wrong_args, DefTarget, Method};
use crate::interp::{Code, Interp};
use crate::obj;
use crate::obj::TclObj;
use tcl_core_types::OoId;
use tcl_native_model::native_tcloo_method_definition::NativeTclooMethodPayloadType;

/// The name of the class mixed into the class object `class` to hold its class
/// methods, awkward enough for no script to choose it by accident.
fn delegate_name(interp: &Interp, class: OoId) -> Vec<u8> {
    let namespace = interp.oo.borrow().objects.get(&class).map(|o| o.var_ns);
    let mut name = namespace.map_or_else(Vec::new, |ns| {
        interp.namespaces().qualified_name(ns).to_vec()
    });
    name.extend_from_slice(b":: oo ::delegate");
    name
}

impl Interp {
    fn oo_delegate_of(&self, class: OoId) -> Option<OoId> {
        let oo = self.oo.borrow();
        oo.delegates
            .get(&class)
            .copied()
            .filter(|delegate| oo.classes.contains_key(delegate))
    }

    /// The constructor of `oo::class`: make the delegate, run the definition
    /// script, then connect the delegate to the class and to the delegates of
    /// its superclasses, whether or not the script succeeded.
    pub(super) fn oo_construct_class(
        &mut self,
        class: OoId,
        args: &[*mut TclObj],
        words: Option<&[*mut TclObj]>,
    ) -> Code {
        if args.len() > 1 {
            return match words {
                Some(words) => self.wrong_args_for_prefix(
                    words,
                    words.len().saturating_sub(args.len()),
                    b"?definitionScript?",
                ),
                None => wrong_args(self, b"oo::class create ?definitionScript?"),
            };
        }
        native_context::with_original_arguments(self, args, |interp, originals| {
            let owner = oo_checked!(
                interp,
                native_context::OriginalOoTarget::capture(interp, class, true)
            );
            if interp.oo_has_delegates() && !interp.oo.borrow().installing {
                if let Err(code) = interp.make_delegate(class) {
                    return code;
                }
            }
            interp.set_result_bytes(b"");
            let code = if args.is_empty() {
                Code::Ok
            } else {
                let empty = oo_original_bytes!(interp, originals, 0).is_empty();
                oo_checked!(interp, owner.check(interp));
                if empty {
                    Code::Ok
                } else {
                    interp.oo_define_body(DefTarget::Class(class), args[0], None)
                }
            };
            oo_checked!(interp, interp.connect_delegate(class));
            code
        })
    }

    fn make_delegate(&mut self, class: OoId) -> Result<(), Code> {
        let maker = self.oo.borrow().class_root;
        let (Some(maker), None) = (maker, self.oo_delegate_of(class)) else {
            return Ok(());
        };
        let name = delegate_name(self, class);
        let publication = self.oo_publication(&name)?;
        let delegate = self.oo_allocate(maker, Some(publication), None)?;
        self.oo.borrow_mut().delegates.insert(class, delegate);
        Ok(())
    }

    fn connect_delegate(&mut self, class: OoId) -> Result<(), tcl_cmd_core::CmdError> {
        let Some(delegate) = self.oo_delegate_of(class) else {
            return Ok(());
        };
        let Some(supers) = self
            .oo
            .borrow()
            .classes
            .get(&class)
            .map(|c| c.supers.clone())
        else {
            return Ok(());
        };
        let inherited: Vec<OoId> = supers
            .into_iter()
            .filter_map(|parent| self.oo_delegate_of(parent))
            .collect();
        {
            let mut oo = self.oo.borrow_mut();
            if let Some(record) = oo.classes.get_mut(&delegate) {
                for parent in inherited {
                    if !record.supers.contains(&parent) {
                        record.supers.push(parent);
                    }
                }
            }
            if let Some(object) = oo.objects.get_mut(&class) {
                if !object.mixins.contains(&delegate) {
                    object.mixins.push(delegate);
                }
            }
        }
        self.native_property_structure_changed(delegate, true)?;
        self.oo_object_mixins_changed(class)
    }

    fn oo_object_mixins_changed(&mut self, object: OoId) -> Result<(), tcl_cmd_core::CmdError> {
        self.oo
            .borrow_mut()
            .recompute_native_method_class_cache(object);
        self.native_property_structure_changed(object, false)
    }

    /// Give `target`, a copy of the class `origin`, a copy of its delegate.
    fn copy_delegate(&mut self, origin: OoId, target: OoId) -> Result<(), Code> {
        let Some(source) = self.oo_delegate_of(origin) else {
            return Ok(());
        };
        let name = delegate_name(self, target);
        let publication = self.oo_publication(&name)?;
        let delegate = copy_object(self, source, Some(publication), None)?;
        {
            let mut oo = self.oo.borrow_mut();
            oo.delegates.insert(target, delegate);
            if let Some(object) = oo.objects.get_mut(&target) {
                for mixin in object.mixins.iter_mut().filter(|mixin| **mixin == source) {
                    *mixin = delegate;
                }
            }
        }
        self.oo_object_mixins_changed(target)
            .map_err(|error| self.report_cmd_error(error))
    }

    /// The instances of `class` in the order they were made, which count the
    /// objects mixing it in.
    pub(super) fn oo_instances(&self, class: OoId) -> Vec<OoId> {
        self.oo
            .borrow()
            .objects
            .iter()
            .filter(|(_, object)| object.class == class || object.mixins.contains(&class))
            .map(|(id, _)| *id)
            .collect()
    }
}

/// `<cloned>` of `oo::class`: as for any object, then copy the delegate.
pub(super) fn oo_class_cloned(interp: &mut Interp, copy: OoId, args: &[*mut TclObj]) -> Code {
    let code = oo_object_cloned(interp, copy, args);
    if code != Code::Ok {
        return code;
    }
    let origin = oo_checked!(interp, interp.oo_resolve_original_object(args[0]));
    if let Err(code) = interp.copy_delegate(origin, copy) {
        return code;
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `classmethod name ?args body?`: define the method on the class's delegate
/// and forward the same name on instances to their class.
pub(super) fn def_classmethod(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 && argv.len() != 4 {
        return wrong_args(interp, b"classmethod name ?args body?");
    }
    native_context::with_original_arguments(interp, argv, |interp, originals| {
        let class = match def_target(interp) {
            Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
            Err(code) => return code,
        };
        if argv.len() == 4 {
            let Some(delegate) = interp.oo_delegate_of(class) else {
                let name = delegate_name(interp, class);
                return super::introspection::not_object(interp, &name);
            };
            // A private class method is an unexported one of the delegate,
            // which the private forward can still reach.
            let private = std::mem::take(&mut interp.oo.borrow_mut().private_depth);
            let code = native_context::with_definition_target(
                interp,
                DefTarget::Class(delegate),
                |interp| def_method(interp, argv),
            );
            interp.oo.borrow_mut().private_depth = private;
            if code != Code::Ok {
                return code;
            }
            if private > 0 {
                let name = oo_original_bytes!(interp, originals, 1);
                if let Some(record) = interp.oo.borrow_mut().classes.get_mut(&delegate) {
                    record.unexported.insert(name);
                }
            }
        }
        let target = obj::Owned::fresh(obj::new_string_bytes(b"myclass"));
        def_forward(interp, &[argv[0], argv[1], target.as_ptr(), argv[1]])
    })
}

/// Fill in `oo::singleton` and the class its instances mix in to refuse
/// deletion.
pub(super) fn install_singleton(interp: &mut Interp, singleton: OoId, guard: OoId) {
    let builtin = |handler| Method::builtin(handler, NativeTclooMethodPayloadType::Procedure);
    let mut oo = interp.oo.borrow_mut();
    oo.singleton_instance = Some(guard);
    let mut install = |class: OoId, methods: Vec<(&[u8], Method)>, unexported: &[&[u8]]| {
        if let Some(class) = oo.classes.get_mut(&class) {
            for (name, method) in methods {
                drop(class.methods.insert_generated(name.to_vec(), method));
            }
            class
                .unexported
                .extend(unexported.iter().map(|name| name.to_vec()));
        }
    };
    install(
        singleton,
        vec![(b"new", builtin(singleton_new))],
        &[b"create", b"createWithNamespace"],
    );
    install(
        guard,
        vec![
            (
                b"destroy",
                builtin(|interp, _, _| singleton_refusal(interp, b"destroy")),
            ),
            (
                b"<cloned>",
                builtin(|interp, _, _| singleton_refusal(interp, b"clone")),
            ),
        ],
        &[b"<cloned>"],
    );
}

/// `new` of a class made by `oo::singleton`: its one instance, made on demand.
fn singleton_new(interp: &mut Interp, class: OoId, args: &[*mut TclObj]) -> Code {
    let existing = interp.oo_instances(class).first().copied();
    if let Some(instance) = existing {
        interp.set_result(interp.oo_original_name(instance));
        return Code::Ok;
    }
    let invocation = oo_checked!(
        interp,
        method_invocation(interp, class, None, b"new", args, true, None)
    );
    let code = interp.oo_new_ns(class, None, None, args, invocation);
    if code != Code::Ok {
        return code;
    }
    let instance = interp.oo_instances(class).first().copied();
    let guard = interp.oo.borrow().singleton_instance;
    if let (Some(instance), Some(guard)) = (instance, guard) {
        if let Some(object) = interp.oo.borrow_mut().objects.get_mut(&instance) {
            object.mixins.insert(0, guard);
        }
        oo_checked!(interp, interp.oo_object_mixins_changed(instance));
    }
    code
}

fn singleton_refusal(interp: &mut Interp, verb: &[u8]) -> Code {
    let message = [b"may not ", verb, b" a singleton object"].concat();
    interp.error_with_code(&message, b"TCL OO SINGLETON")
}

/// `oo::DelegateName class`: the name of the class holding its class methods.
pub(super) fn delegate_name_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return wrong_args(interp, b"oo::DelegateName class");
    }
    native_context::with_original_arguments(interp, argv, |interp, originals| {
        let class = oo_original_object!(interp, originals, 1);
        let written = oo_original_bytes!(interp, originals, 1);
        if !interp.oo.borrow().objects.contains_key(&class) {
            return super::introspection::not_object(interp, &written);
        }
        if !interp.oo.borrow().classes.contains_key(&class) {
            return super::introspection::not_class(interp, &written);
        }
        let name = delegate_name(interp, class);
        interp.set_result(obj::new_string_bytes(&name));
        Code::Ok
    })
}
