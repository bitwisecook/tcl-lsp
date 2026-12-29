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
//! `classmethod`, the method helpers `callback`, `mymethod`, `classvariable`
//! and `link`, `initialise`, and `oo::singleton`.

use tcl_runtime_api::{Code, Completion, OoId};

use super::{
    AfterMethod, Class, Method, OoFrame, OoState, active_method, after_method, display, display_oo,
    err_code, exported_by_default, factory, fresh_obj_name, install_object, resolve_class,
};
use crate::interp::{CommandSidecarKey, Vm, err_wrong_args, ok};
use crate::value::Value;

/// The classes of [`bootstrap`].
#[derive(Default)]
pub(super) struct SingletonRoots {
    /// `oo::singleton`.
    class: Option<OoId>,
    /// `oo::SingletonInstance`, mixed into a singleton's one object.
    instance: Option<OoId>,
}

const SINGLETON_METHODS: &[&str] = &["new"];
const SINGLETON_INSTANCE_METHODS: &[&str] = &["<cloned>", "destroy"];

impl SingletonRoots {
    /// The methods C gives `class`, if it is one of these.
    pub(super) fn methods_of(&self, class: OoId) -> &'static [&'static str] {
        match Some(class) {
            root if root == self.class => SINGLETON_METHODS,
            root if root == self.instance => SINGLETON_INSTANCE_METHODS,
            _ => &[],
        }
    }
}

/// Install `oo::singleton`, its helper class and the method helpers.
pub(super) fn bootstrap(vm: &mut Vm) {
    let singleton = super::install_root_class(vm, "oo::singleton", "oo::singleton");
    let root = vm.oo.class_root;
    if let Some(class) = vm.oo.classes.get_mut(&singleton) {
        class.supers = root.into_iter().collect();
        class
            .unexported
            .extend(["create", "createWithNamespace"].map(str::to_owned));
    }
    // The registry has no entry for the helper class: it goes with the other.
    let instance = super::install_root_class(vm, "oo::SingletonInstance", "oo::singleton");
    vm.oo.singletons = SingletonRoots {
        class: Some(singleton),
        instance: Some(instance),
    };
    let key = vm.register("oo::DelegateName", cmd_delegate_name);
    vm.restore_builtin_identity(&key, "oo::singleton".to_owned());

    vm.declare_namespace("::oo::Helpers");
    vm.register("oo::Helpers::callback", cmd_callback);
    vm.register("oo::Helpers::mymethod", cmd_callback);
    vm.register("oo::Helpers::classvariable", cmd_classvariable);
    vm.register("oo::Helpers::link", cmd_link);
    vm.register("oo::Helpers::self", super::cmd_self);
    vm.register("oo::Helpers::next", super::cmd_next);
    vm.register("oo::Helpers::nextto", super::cmd_nextto);
}

/// Run the singleton classes' built-in methods; `None` for any other step.
pub(super) fn singleton_method(
    vm: &mut Vm,
    frame: &OoFrame,
    head: &[Value],
    args: &[Value],
) -> Option<Completion<Value>> {
    let provider = Some(frame.chain[frame.index].provider);
    let refused = |what: &str| {
        Some(err_code(
            format!("may not {what} a singleton object"),
            &["TCL", "OO", "SINGLETON"],
        ))
    };
    if provider == vm.oo.singletons.class && frame.method == "new" {
        let class = frame.object;
        if let Some(object) = only_instance(&vm.oo, class) {
            return Some(ok(Value::string(display_oo(vm, object))));
        }
        let made = factory(vm, class, "new", head, args);
        return Some(after_method(vm, made, AfterMethod::Singleton(class)));
    }
    if provider == vm.oo.singletons.instance {
        return match frame.method.as_str() {
            "destroy" => refused("destroy"),
            _ => refused("clone"),
        };
    }
    None
}

fn only_instance(oo: &OoState, class: OoId) -> Option<OoId> {
    let mut objects = oo.objects.iter();
    objects.find_map(|(id, object)| (object.class == class).then_some(*id))
}

/// Keep the one object of `class` from being destroyed or copied easily.
pub(super) fn mark_as_singleton(vm: &mut Vm, class: OoId) {
    if let (Some(object), Some(instance)) =
        (only_instance(&vm.oo, class), vm.oo.singletons.instance)
        && let Some(object) = vm.oo.objects.get_mut(&object)
    {
        object.mixins.insert(0, instance);
    }
}

// Class delegates

/// The namespace that holds the delegate of `class`.
fn delegate_namespace(vm: &Vm, class: OoId) -> String {
    let namespace = vm.oo.objects.get(&class).map_or("", |object| &object.ns);
    format!("{}:: oo ", display(namespace))
}

/// The name of the class that holds the class methods of `class`.
fn delegate_name(vm: &Vm, class: OoId) -> String {
    delegate_namespace(vm, class) + "::delegate"
}

/// `oo::DelegateName class`
fn cmd_delegate_name(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name] = args else {
        return err_wrong_args("oo::DelegateName class");
    };
    let name = name.to_str();
    match super::resolve_object(vm, &name) {
        Some(object) => ok(Value::string(delegate_name(vm, object))),
        None => super::not_an_object(&name),
    }
}

fn delegate(vm: &Vm, class: OoId) -> Option<OoId> {
    resolve_class(vm, &delegate_name(vm, class))
}

/// Make the delegate of the new class `class`, in the releases that have them.
pub(super) fn make_delegate(vm: &mut Vm, class: OoId) {
    if vm.runtime_version().tcloo_objects_per_class() == 1 {
        return;
    }
    let Some(root) = vm.oo.class_root else { return };
    // The constructor can run again, for a definition script of its own.
    if delegate(vm, class).is_some() {
        return;
    }
    let name = delegate_name(vm, class);
    vm.declare_namespace(&delegate_namespace(vm, class));
    let namespace = fresh_obj_name(vm);
    install_object(vm, root, &name, &namespace);
}

/// Mix the delegate of `class` into it, below those of its superclasses, once
/// its definition has run.
pub(super) fn mix_in_delegate(vm: &mut Vm, class: OoId) {
    let Some(own) = delegate(vm, class) else {
        return;
    };
    let mut supers = vm.oo.superclasses(own);
    for superclass in vm.oo.superclasses(class) {
        if let Some(inherited) = delegate(vm, superclass)
            && !supers.contains(&inherited)
        {
            supers.push(inherited);
        }
    }
    if let Some(own) = vm.oo.classes.get_mut(&own) {
        own.supers = supers;
    }
    if let Some(object) = vm.oo.objects.get_mut(&class)
        && !object.mixins.contains(&own)
    {
        object.mixins.push(own);
    }
}

/// Give the copy `class` of the class `source` a copy of its delegate.
pub(super) fn clone_delegate(vm: &mut Vm, source: OoId, class: OoId) -> Completion<Value> {
    let Some(original) = delegate(vm, source) else {
        return ok(Value::empty());
    };
    let name = delegate_name(vm, class);
    vm.declare_namespace(&delegate_namespace(vm, class));
    let words = [display_oo(vm, original), name].map(Value::string);
    let copied = super::cmd_oo_copy(vm, &words);
    if !copied.code.is_ok() {
        return copied;
    }
    if let Some(copy) = delegate(vm, class)
        && let Some(object) = vm.oo.objects.get_mut(&class)
        && let Some(mixin) = object.mixins.iter_mut().find(|mixin| **mixin == original)
    {
        *mixin = copy;
    }
    ok(Value::empty())
}

/// `classmethod name ?args body?` in the definition of `class`.
pub(super) fn def_classmethod(vm: &mut Vm, class: OoId, args: &[Value]) -> Completion<Value> {
    let (name, definition) = match args {
        [name] => (name.to_str().to_string(), None),
        [name, params, body] => (name.to_str().to_string(), Some((params, body))),
        _ => return err_wrong_args("classmethod name ?args body?"),
    };
    let exported = exported_by_default(&name) && vm.oo.private_depth == 0;
    if let Some((params, body)) = definition {
        let mut method = match super::build_method(&params.to_str(), body, exported) {
            Ok(method) => method,
            Err(error) => return error,
        };
        method.body_location = super::method_location(vm, body, args.len() + 1);
        let holder = delegate_name(vm, class);
        let Some(delegate) = delegate(vm, class) else {
            return super::not_an_object(&holder);
        };
        if let Some(delegate) = vm.oo.classes.get_mut(&delegate) {
            delegate.methods.insert(name.clone(), method);
        }
    }
    let forward = Method {
        params: Vec::new(),
        has_args: true,
        compiled_body: None,
        body_src: Value::empty(),
        body_location: None,
        forward: Some(vec![Value::string("myclass"), Value::string(name.as_str())]),
        exported,
    };
    if let Some(Class { methods, .. }) = vm.oo.classes.get_mut(&class) {
        methods.insert(name, forward);
    }
    ok(Value::empty())
}

/// `initialise body` in the definition of `object`: run `body` as a procedure
/// of the object's namespace.
pub(super) fn def_initialise(
    vm: &mut Vm,
    verb: &str,
    object: OoId,
    args: &[Value],
) -> Completion<Value> {
    let [body] = args else {
        return err_wrong_args(&format!("{verb} body"));
    };
    let Some(namespace) = vm.oo.objects.get(&object).map(|object| display(&object.ns)) else {
        return ok(Value::empty());
    };
    let lambda = Value::list(vec![Value::empty(), body.clone(), Value::string(namespace)]);
    let words = vec![Value::string(verb), body.clone()];
    crate::command::call_lambda(vm, &lambda, &[], words)
}

// Method helpers

/// The usual complaint of a helper that runs outside a method.
pub(super) fn outside_method(vm: &Vm, helper: &str) -> Completion<Value> {
    compiled_outside_method(vm.invoked_name().unwrap_or(helper))
}

/// [`outside_method`] for a call that C compiles, which names the command as
/// it was made.
pub(super) fn compiled_outside_method(helper: &str) -> Completion<Value> {
    err_code(
        format!("{helper} may only be called from inside a method"),
        &["TCL", "OO", "CONTEXT_REQUIRED"],
    )
}

/// The name of the `my` of `object`, wherever it is now.
fn my_name(vm: &Vm, object: OoId) -> Option<String> {
    let my = vm.oo.objects.get(&object)?.my.as_ref()?;
    vm.command_token_name(my)
}

/// `callback method ?arg ...?` and `mymethod`: the words that call a method of
/// the running object from anywhere.
fn cmd_callback(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(object) = active_method(vm).map(|frame| frame.object) else {
        return outside_method(vm, "callback");
    };
    if args.is_empty() {
        let helper = vm.invoked_name().unwrap_or("callback");
        return err_wrong_args(&format!("{helper} method ..."));
    }
    let Some(my) = my_name(vm, object) else {
        return err_code(
            "no possible safe callback without my",
            &["TCL", "OO", "NO_MY"],
        );
    };
    let mut words = vec![Value::string(my)];
    words.extend_from_slice(args);
    ok(Value::list(words))
}

/// `classvariable name ?name ...?`: link variables of the class that declares
/// the running method into its frame.
fn cmd_classvariable(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.is_empty() {
        let helper = vm.invoked_name().unwrap_or("classvariable");
        return err_wrong_args(&format!("{helper} name ..."));
    }
    let Some(frame) = active_method(vm) else {
        return outside_method(vm, "classvariable");
    };
    let step = &frame.chain[frame.index];
    if step.is_object {
        return super::unmatched_context("method not defined by a class");
    }
    let Some(namespace) = vm.oo.objects.get(&step.provider).map(|class| &class.ns) else {
        return super::unmatched_context("method not defined by a class");
    };
    let namespace = display(namespace);
    for name in args {
        let name = name.to_str();
        let reason = if tcl_syntax::glob::string_match("*(*)", &name) {
            "scalar variable that looks like an array element"
        } else if name.contains("::") {
            "local variable with a namespace separator in it"
        } else {
            continue;
        };
        return err_code(
            format!("bad variable name \"{name}\": can't create a {reason}"),
            &["TCL", "UPVAR", "LOCAL_ELEMENT"],
        );
    }
    for name in args {
        let name = name.to_str();
        let storage = format!("{namespace}::{name}");
        if let Err(error) = vm.link_namespace_variable(&name, &storage) {
            return crate::command::upvar_link_error(error, &storage, &name);
        }
    }
    ok(Value::empty())
}

/// `link ?methodName|{cmdName methodName} ...?`: commands of the object's
/// namespace that call its methods.
fn cmd_link(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(object) = active_method(vm).map(|frame| frame.object) else {
        return outside_method(vm, "link");
    };
    let Some(my) = my_name(vm, object) else {
        return err_code(
            "cannot link to non-existent callback handle",
            &["TCL", "OO", "MY_GONE"],
        );
    };
    let my = Value::string(my);
    let namespace = vm.oo.objects.get(&object).map(|object| display(&object.ns));
    let mut made = ok(Value::empty());
    for description in args {
        let words = match description.as_list() {
            Ok(words) => words,
            Err(error) => return crate::command::completion_from_tcl_error(error),
        };
        let (command, method) = match words.as_slice() {
            [name] => (name, name),
            [command, method] => (command, method),
            _ => {
                return err_code(
                    "bad link description; must only have one or two elements",
                    &["TCL", "OO", "CMDLINK_FORMAT"],
                );
            }
        };
        let command = command.to_str();
        let command = if command.starts_with("::") {
            command.to_string()
        } else {
            format!("{}::{command}", namespace.as_deref().unwrap_or_default())
        };
        made = vm.interp_alias_create("", &command, "", vec![my.clone(), method.clone()]);
        if made.code != Code::Ok {
            return made;
        }
        if let Some(object) = vm.oo.objects.get_mut(&object) {
            object.links.push(command);
        }
    }
    made
}

/// The `my` of `object` is gone, and what [`cmd_link`] tied to it goes too.
pub(super) fn my_deleted(vm: &mut Vm, object: OoId) {
    let Some(object) = vm.oo.objects.get_mut(&object) else {
        return;
    };
    object.my = None;
    for link in std::mem::take(&mut object.links) {
        if let Some(key) = vm.resolve_command_fqn("", &link) {
            vm.retire_command_lifecycle_key(&CommandSidecarKey::visible(key));
        }
    }
}
