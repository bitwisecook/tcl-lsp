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

//! TIP 478's part of `TclOO` (Tcl 9.0): the class delegates behind
//! `classmethod`, `initialise`, `oo::singleton`, and the commands of
//! `::oo::Helpers`, which only method bodies find.

use tcl_core_types::OoId;

use super::{
    build_list, def_target, default_vis, err, install_method_on, not_object, obj_bytes, Class,
    DefTarget, Method, MethodVis, NativeMethod, Object,
};
use crate::interp::{Code, Command, Interp, OoCommandRole};
use crate::namespace::NsId;
use crate::obj::{self, TclObj};

/// The definition words that Tcl 9.0 added with this.
pub(super) const DEFINITION_WORDS: [&[u8]; 3] = [b"classmethod", b"initialise", b"initialize"];

/// Run one of [`DEFINITION_WORDS`].
pub(super) fn define(interp: &mut Interp, word: &[u8], argv: &[*mut TclObj]) -> Code {
    if word == b"classmethod" {
        def_classmethod(interp, argv)
    } else {
        def_initialise(interp, word, argv)
    }
}

/// Bind the commands of `::oo::Helpers`.
pub(super) fn install(interp: &mut Interp) {
    for (name, command) in [
        (
            "callback",
            callback_cmd as fn(&mut Interp, &[*mut TclObj]) -> Code,
        ),
        ("mymethod", callback_cmd),
        ("classvariable", classvariable_cmd),
        ("link", link_cmd),
        ("self", super::self_cmd),
        ("next", super::next_cmd),
        ("nextto", super::nextto_cmd),
    ] {
        let name = format!("oo::Helpers::{name}");
        interp.ensure_namespace(b"::oo::Helpers");
        interp.register_builtin(name.as_bytes(), command);
    }
    interp.register_builtin(b"oo::DelegateName", delegate_name_cmd);
}

/// Give `oo::singleton` and `oo::SingletonInstance` their methods.
pub(super) fn install_singleton_methods(interp: &mut Interp) {
    const NATIVE: &[(&[u8], &[u8], NativeMethod, bool)] = &[
        (b"::oo::singleton", b"new", singleton_new, true),
        (b"::oo::SingletonInstance", b"destroy", refuse_destroy, true),
        (b"::oo::SingletonInstance", b"<cloned>", refuse_clone, false),
    ];
    for &(class, name, method, exported) in NATIVE {
        let class = interp.oo_resolve_object(class);
        if let Some(class) = interp.oo.borrow_mut().classes.get_mut(&class) {
            class.methods.insert(name.to_vec(), Method::Builtin(method));
            if !exported {
                class.unexported.insert(name.to_vec());
            }
        }
    }
    // The registry has no entry for the helper class: it goes with the other.
    let instance = interp.oo_resolve_object(b"::oo::SingletonInstance");
    interp.declare_registry_object_root(instance, b"::oo::singleton");
    interp.oo.borrow_mut().singleton_instance = Some(instance);
}

/// Let the namespace of `object` find the helpers, and a class's those of
/// `::oo` as well.
pub(super) fn set_namespace_path(interp: &mut Interp, object: OoId, namespace: NsId) {
    let is_class = interp.oo.borrow().classes.contains_key(&object);
    let names: &[&[u8]] = &[b"::oo::Helpers", b"::oo"];
    let path = names[..=usize::from(is_class)]
        .iter()
        .filter_map(|name| interp.find_namespace_id(name))
        .collect();
    interp
        .namespaces_mut(super::NamespaceEvent::PathChanged)
        .set_path(namespace, path);
}

// The singleton classes

fn singleton_new(interp: &mut Interp, class: OoId, args: &[*mut TclObj]) -> Code {
    if let Some(object) = only_instance(interp, class) {
        let name = interp.oo_name(object);
        interp.set_result(obj::new_string_bytes(&name));
        return Code::Ok;
    }
    let code = interp.oo_factory(class, args, 0, b"");
    let instance = interp.oo.borrow().singleton_instance;
    if let (Code::Ok, Some(object), Some(instance)) = (code, only_instance(interp, class), instance)
    {
        if let Some(object) = interp.oo.borrow_mut().objects.get_mut(&object) {
            object.mixins.insert(0, instance);
        }
    }
    code
}

fn only_instance(interp: &Interp, class: OoId) -> Option<OoId> {
    let oo = interp.oo.borrow();
    let mut objects = oo.objects.iter();
    objects.find_map(|(id, object)| (object.class == class).then_some(*id))
}

fn refuse_destroy(interp: &mut Interp, _object: OoId, _args: &[*mut TclObj]) -> Code {
    interp.error_with_code(b"may not destroy a singleton object", b"TCL OO SINGLETON")
}

fn refuse_clone(interp: &mut Interp, _object: OoId, _args: &[*mut TclObj]) -> Code {
    interp.error_with_code(b"may not clone a singleton object", b"TCL OO SINGLETON")
}

// Class delegates

/// The namespace that holds the delegate of `class`.
fn delegate_namespace(interp: &Interp, class: OoId) -> Vec<u8> {
    let namespace = interp.oo.borrow().objects.get(&class).map(|o| o.var_ns);
    let mut name = namespace.map_or_else(Vec::new, |ns| interp.namespaces().qualified_name(ns));
    name.extend_from_slice(b":: oo ");
    name
}

/// The name of the class that holds the class methods of `class`.
fn delegate_name(interp: &Interp, class: OoId) -> Vec<u8> {
    let mut name = delegate_namespace(interp, class);
    name.extend_from_slice(b"::delegate");
    name
}

/// `oo::DelegateName class`
fn delegate_name_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return interp.wrong_args(b"oo::DelegateName class");
    }
    let written = obj_bytes(argv[1]);
    let class = interp.oo_resolve_object(&written);
    if !interp.oo.borrow().objects.contains_key(&class) {
        return not_object(interp, &written);
    }
    let name = delegate_name(interp, class);
    interp.set_result(obj::new_string_bytes(&name));
    Code::Ok
}

fn delegate(interp: &Interp, class: OoId) -> Option<OoId> {
    let delegate = interp.oo_resolve_object(&delegate_name(interp, class));
    let found = interp.oo.borrow().classes.contains_key(&delegate);
    found.then_some(delegate)
}

/// Make the delegate of the new class `class`, in the releases that have them.
pub(super) fn make_delegate(interp: &mut Interp, class: OoId) {
    let modern = interp.runtime_version().tcloo_objects_per_class() > 1;
    // The constructor can run again, for a definition script of its own.
    if !modern || !interp.oo.borrow().installed || delegate(interp, class).is_some() {
        return;
    }
    let (object_root, class_root) = {
        let oo = interp.oo.borrow();
        (oo.object_root, oo.class_root)
    };
    let Some(class_root) = class_root else {
        return;
    };
    let holder = delegate_namespace(interp, class);
    interp.ensure_namespace(&holder);
    let name = delegate_name(interp, class);
    let namespace = interp.fresh_object_namespace();
    let namespace = interp.ensure_namespace(&namespace);
    let creation_id = interp.creation_id();
    let delegate = {
        let mut oo = interp.oo.borrow_mut();
        let delegate = oo.allocate(name.clone());
        let object = Object::new(class_root, namespace, creation_id);
        oo.objects.insert(delegate, object);
        let supers = object_root.into_iter().collect();
        oo.classes.insert(
            delegate,
            Class {
                supers,
                ..Class::default()
            },
        );
        delegate
    };
    interp.ns_register(&name, Command::OoObject(delegate));
    interp.oo_register_my(delegate);
}

/// Mix the delegate of `class` into it, below those of its superclasses, once
/// its definition has run.
pub(super) fn mix_in_delegate(interp: &mut Interp, class: OoId) {
    let Some(own) = delegate(interp, class) else {
        return;
    };
    let supers_of = |id: OoId| {
        let oo = interp.oo.borrow();
        oo.classes
            .get(&id)
            .map_or_else(Vec::new, |c| c.supers.clone())
    };
    let mut supers = supers_of(own);
    for superclass in supers_of(class) {
        if let Some(inherited) = delegate(interp, superclass) {
            if !supers.contains(&inherited) {
                supers.push(inherited);
            }
        }
    }
    let mut oo = interp.oo.borrow_mut();
    if let Some(own) = oo.classes.get_mut(&own) {
        own.supers = supers;
    }
    if let Some(object) = oo.objects.get_mut(&class) {
        if !object.mixins.contains(&own) {
            object.mixins.push(own);
        }
    }
}

/// Give the copy `class` of the class `source` a copy of its delegate.
pub(super) fn clone_delegate(interp: &mut Interp, source: OoId, class: OoId) -> Code {
    let Some(original) = delegate(interp, source) else {
        return Code::Ok;
    };
    let holder = delegate_namespace(interp, class);
    interp.ensure_namespace(&holder);
    let words = [
        b"oo::copy".to_vec(),
        interp.oo_name(original),
        delegate_name(interp, class),
    ];
    let code = with_words(&words, |argv| super::oo_copy_cmd(interp, argv));
    if code != Code::Ok {
        return code;
    }
    if let Some(copy) = delegate(interp, class) {
        if let Some(object) = interp.oo.borrow_mut().objects.get_mut(&class) {
            for mixin in object.mixins.iter_mut().filter(|mixin| **mixin == original) {
                *mixin = copy;
            }
        }
    }
    Code::Ok
}

/// Call `run` with objects of `words`.
fn with_words<T>(words: &[Vec<u8>], run: impl FnOnce(&[*mut TclObj]) -> T) -> T {
    let argv: Vec<*mut TclObj> = words
        .iter()
        .map(|word| {
            let word = obj::new_string_bytes(word);
            unsafe { obj::incr_ref_count(word) };
            word
        })
        .collect();
    let result = run(&argv);
    for word in argv {
        unsafe { obj::decr_ref_count(word) };
    }
    result
}

/// `classmethod name ?args body?`
fn def_classmethod(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 && argv.len() != 4 {
        return super::wrong_args(interp, b"classmethod name ?args body?");
    }
    let class = match def_target(interp) {
        Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
        Err(code) => return code,
    };
    let name = obj_bytes(argv[1]);
    let vis = match default_vis(interp, &name) {
        MethodVis::Private => MethodVis::Unexported,
        vis => vis,
    };
    if argv.len() == 4 {
        let params = match crate::cmd_proc::parse_params(&obj_bytes(argv[2])) {
            Ok(params) => params,
            Err(error) => return err(interp, &error),
        };
        let method = Method::Body {
            params,
            body: obj_bytes(argv[3]),
            src: super::definition_body_src(interp, argv),
        };
        let Some(delegate) = delegate(interp, class) else {
            let holder = delegate_name(interp, class);
            return not_object(interp, &holder);
        };
        let target = DefTarget::Class(delegate);
        let code = install_method_on(interp, &target, name.clone(), method, vis);
        if code != Code::Ok {
            return code;
        }
    }
    let prefix = vec![b"myclass".to_vec(), name.clone()];
    super::install_method_vis(interp, name, Method::Forward { prefix }, vis)
}

/// `initialise body`: run `body` as a procedure of the class's namespace.
fn def_initialise(interp: &mut Interp, word: &[u8], argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return super::wrong_args(interp, &[word, b" body"].concat());
    }
    let class = match def_target(interp) {
        Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
        Err(code) => return code,
    };
    let Some(namespace) = interp.oo.borrow().objects.get(&class).map(|o| o.var_ns) else {
        return Code::Ok;
    };
    let namespace = interp.namespaces().qualified_name(namespace);
    let lambda = build_list(&[Vec::new(), obj_bytes(argv[1]), namespace]);
    with_words(&[b"apply".to_vec(), lambda], |argv| {
        crate::cmd_proc::apply_cmd(interp, argv)
    })
}

// Method helpers

/// The complaint of a helper that runs outside a method.
pub(super) fn outside_method(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = obj_bytes(argv[0]);
    outside(interp, &name)
}

/// [`outside_method`] for a call that C compiles, which names the command as
/// it was made.
pub(super) fn compiled_outside_method(interp: &mut Interp, name: &str) -> Code {
    outside(interp, name.as_bytes())
}

fn outside(interp: &mut Interp, name: &[u8]) -> Code {
    interp.error_with_code(
        &[name, b" may only be called from inside a method"].concat(),
        b"TCL OO CONTEXT_REQUIRED",
    )
}

/// The name of the `my` of `object`, wherever it is now.
fn my_name(interp: &Interp, object: OoId) -> Option<Vec<u8>> {
    let mut locations = interp.oo_command_locations(object, Some(OoCommandRole::My));
    locations.pop().map(|(name, _)| name)
}

/// `callback method ?arg ...?` and `mymethod`: the words that call a method of
/// the running object from anywhere.
fn callback_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(object) = interp.running_method().map(|frame| frame.object) else {
        return outside_method(interp, argv);
    };
    if argv.len() < 2 {
        let usage = [&obj_bytes(argv[0])[..], b" method ..."].concat();
        return interp.wrong_args(&usage);
    }
    let Some(my) = my_name(interp, object) else {
        return interp.error_with_code(b"no possible safe callback without my", b"TCL OO NO_MY");
    };
    let mut words = vec![my];
    words.extend(argv[1..].iter().map(|&word| obj_bytes(word)));
    super::set_list(interp, &words);
    Code::Ok
}

/// `classvariable name ?name ...?`: link variables of the class that declares
/// the running method into its frame.
fn classvariable_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        let usage = [&obj_bytes(argv[0])[..], b" name ..."].concat();
        return interp.wrong_args(&usage);
    }
    let Some(step) = interp.running_method().map(|frame| frame.step().clone()) else {
        return outside_method(interp, argv);
    };
    let class = interp
        .oo
        .borrow()
        .objects
        .get(&step.provider)
        .map(|o| o.var_ns);
    let (false, Some(class)) = (step.is_object, class) else {
        return super::unmatched_context(interp, b"method not defined by a class");
    };
    let names: Vec<Vec<u8>> = argv[1..].iter().map(|&name| obj_bytes(name)).collect();
    for name in &names {
        let reason: &[u8] = if tcl_syntax::glob::string_match_bytes(b"*(*)", name) {
            b"scalar variable that looks like an array element"
        } else if name.windows(2).any(|pair| pair == b"::") {
            b"local variable with a namespace separator in it"
        } else {
            continue;
        };
        let message = [
            b"bad variable name \"",
            &name[..],
            b"\": can't create a ",
            reason,
        ]
        .concat();
        return interp.error_with_code(&message, b"TCL UPVAR LOCAL_ELEMENT");
    }
    for name in &names {
        let code = super::variables::link_one(interp, class, name, name);
        if code != Code::Ok {
            return code;
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `link ?methodName|{cmdName methodName} ...?`: commands of the object's
/// namespace that call its methods.
fn link_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(object) = interp.running_method().map(|frame| frame.object) else {
        return outside_method(interp, argv);
    };
    let Some(my) = my_name(interp, object) else {
        let message = b"cannot link to non-existent callback handle";
        return interp.error_with_code(message, b"TCL OO MY_GONE");
    };
    let namespace = interp.oo.borrow().objects.get(&object).map(|o| o.var_ns);
    let namespace = namespace.map_or_else(Vec::new, |ns| interp.namespaces().qualified_name(ns));
    interp.set_result_bytes(b"");
    for &description in &argv[1..] {
        let words = match crate::parse::split_list(&obj_bytes(description)) {
            Ok(words) => words,
            Err(error) => return interp.set_error(error.message()),
        };
        let (command, method) = match words.as_slice() {
            [name] => (name, name),
            [command, method] => (command, method),
            _ => {
                let message = b"bad link description; must only have one or two elements";
                return interp.error_with_code(message, b"TCL OO CMDLINK_FORMAT");
            }
        };
        let command = if command.starts_with(b"::") {
            command.clone()
        } else {
            [&namespace[..], b"::", command].concat()
        };
        let code = with_words(std::slice::from_ref(method), |method| {
            crate::cmd_alias::alias_create(interp, &[], &command, &[], my.clone(), method)
        });
        if code != Code::Ok {
            return code;
        }
        if let Some(object) = interp.oo.borrow_mut().objects.get_mut(&object) {
            object.links.push(command);
        }
    }
    Code::Ok
}

impl Interp {
    /// The `my` of `object` is gone, and what [`link_cmd`] tied to it goes too.
    pub(crate) fn oo_my_deleted(&mut self, object: OoId) {
        let links = match self.oo.borrow_mut().objects.get_mut(&object) {
            Some(object) => std::mem::take(&mut object.links),
            None => return,
        };
        for link in links {
            self.delete_command(&link);
        }
    }
}
