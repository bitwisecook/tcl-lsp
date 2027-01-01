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

//! `oo::define` and `oo::objdefine`: the call frame a definition runs in and
//! the commands of the definition namespaces (`tclOODefineCmds.c`).

use std::rc::Rc;

use tcl_cmd_core::prefix::OptionTable;
use tcl_dialect::TclVersion;
use tcl_registry::usage::ArityError;
use tcl_runtime_api::{Code, CommandEvaluation, Completion, NsId, OoId};

use super::edit_methods::{delete_methods, rename_method};
use super::helpers;
use super::{
    Class, DefTarget, Method, MethodExit, define_properties, destroy_descendants, display,
    display_oo, err_code, exported_by_default, lookup_error, method_location, resolve_object,
};
use crate::arity::{Rewrite, texts};
use crate::cmd_frames::{CommandFrame, FrameOrigin};
use crate::exec::CommandExit;
use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// What a definition command changes: a class, or an object, which may be a
/// class too. The command's namespace decides, as each has its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Class,
    Object,
}

impl Side {
    const BOTH: [Self; 2] = [Self::Class, Self::Object];

    const fn namespace(self) -> &'static str {
        match self {
            Self::Class => "oo::define",
            Self::Object => "oo::objdefine",
        }
    }

    /// The namespace that a configurable class adds `property` in (TIP 558).
    const fn configurable_namespace(self) -> &'static str {
        match self {
            Self::Class => "oo::configuresupport::configurableclass",
            Self::Object => "oo::configuresupport::configurableobject",
        }
    }

    const fn noun(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Object => "object",
        }
    }
}

/// A definition that is being run.
pub(super) struct DefScope {
    object: OoId,
    /// Its call frame.
    frame: Option<u64>,
    /// The namespace the definition was given in, where class names resolve.
    outer: (String, NsId),
    /// Methods and variables are declared private (TIP 500).
    private: bool,
    /// The command that gave one definition command, and its word count.
    inline_command: Option<(Rc<CommandFrame>, usize)>,
}

type Failure = Completion<Value>;

fn misuse(message: &str) -> Failure {
    err_code(message, &["TCL", "OO", "MONKEY_BUSINESS"])
}

/// The definition whose frame the running command is in.
fn scope(vm: &Vm) -> Result<usize, Failure> {
    let frame = vm.current_frame_id();
    let index = vm
        .oo
        .def_stack
        .iter()
        .rposition(|scope| scope.frame == frame);
    let Some(index) = index else {
        return Err(misuse(
            "this command may only be called from within the context of an \
             ::oo::define or ::oo::objdefine command",
        ));
    };
    if vm.oo.objects.contains_key(&vm.oo.def_stack[index].object) {
        Ok(index)
    } else {
        Err(misuse(
            "this command cannot be called when the object has been deleted",
        ))
    }
}

/// The class or object that a command of `side` changes.
pub(super) fn target(vm: &Vm, side: Side) -> Result<DefTarget, Failure> {
    let object = vm.oo.def_stack[scope(vm)?].object;
    match side {
        Side::Object => Ok(DefTarget::Object(object)),
        Side::Class if vm.oo.classes.contains_key(&object) => Ok(DefTarget::Class(object)),
        Side::Class => Err(misuse("attempt to misuse API")),
    }
}

/// Whether the running definition declares privately.
pub(super) fn is_private(vm: &Vm) -> bool {
    scope(vm).is_ok_and(|index| vm.oo.def_stack[index].private)
}

/// The command that gave the running definition command, where it was written
/// as words of `oo::define` itself, and its word count.
pub(super) fn inline_command(vm: &Vm) -> Option<&(Rc<CommandFrame>, usize)> {
    let index = scope(vm).ok()?;
    vm.oo.def_stack[index].inline_command.as_ref()
}

/// Run `f` in the namespace that the running definition was given in.
fn outside<T>(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> T) -> T {
    let outer = scope(vm).map(|index| vm.oo.def_stack[index].outer.clone());
    let Ok((name, id)) = outer else {
        return f(vm);
    };
    vm.push_ns_token(name, id);
    let result = f(vm);
    vm.pop_ns();
    result
}

/// The object `written` names where the running definition was given.
pub(super) fn outer_object(vm: &mut Vm, written: &str) -> Option<OoId> {
    outside(vm, |vm| resolve_object(vm, written))
}

/// Raise the argument-count error of the running definition command.
pub(super) fn usage(vm: &mut Vm, name: &str, operands: &str) -> Failure {
    let called = vm.invoked_name().unwrap_or(name).to_owned();
    vm.raise_arity_error(ArityError::new(vec![called], operands))
}

/// How a definition ends: its frame and namespace are left, and the error of a
/// script names what it defined.
pub(crate) struct DefinitionExit {
    /// What an error calls it, for a script: its kind and its name before.
    label: Option<(&'static str, String)>,
    object: OoId,
    entry: Entry,
    pub(crate) method: Option<MethodExit>,
}

/// What a definition script runs in.
enum Entry {
    Frame,
    /// The frame of the definition around it, whose `private` state was this.
    Private(bool),
}

/// The bytes of an object's name that an error trace shows.
const TRACE_NAME_LIMIT: usize = 30;

impl DefinitionExit {
    pub(crate) fn settle(self, vm: &mut Vm, mut c: Completion<Value>) -> Completion<Value> {
        match self.entry {
            Entry::Frame => {
                vm.oo.def_stack.pop();
                vm.leave_ns_script();
                vm.pop_ns();
                vm.pop_call_frame();
            }
            Entry::Private(before) => {
                if let Some(scope) = vm.oo.def_stack.last_mut() {
                    scope.private = before;
                }
            }
        }
        if c.code == Code::Error
            && let Some((kind, name)) = self.label
        {
            let name = if vm.oo.objects.contains_key(&self.object) {
                display_oo(vm, self.object)
            } else {
                name
            };
            let shown = cut(&name, TRACE_NAME_LIMIT);
            vm.clear_error_logged();
            vm.append_frame_line(&format!("in definition script for {kind} \"{shown}\""));
        }
        let Some(exit) = self.method else {
            return c;
        };
        // The class's constructor ran the script, and fails unless it is OK.
        if !c.code.is_ok() && c.code != Code::Error {
            c = err(c.result.to_str().to_string());
        }
        if c.code.is_ok() {
            helpers::mix_in_delegate(vm, self.object);
        }
        exit.settle(vm, c)
    }
}

/// `name`, or its first `limit` bytes and an ellipsis.
fn cut(name: &str, limit: usize) -> String {
    if name.len() <= limit {
        return name.to_owned();
    }
    format!("{}...", &name[..name.floor_char_boundary(limit)])
}

/// A definition to run: `words`, a script or one command, for `object`.
struct Definition<'a> {
    object: OoId,
    side: Side,
    /// What an error in a script calls the object.
    kind: &'static str,
    /// All words of the command that gives it, `words` being the last.
    call: Vec<Value>,
    words: &'a [Value],
    private: bool,
    location: Option<FrameOrigin>,
    /// It is what the class was created with.
    creates: bool,
}

/// The namespace of the commands that define `object`: what its classes say
/// with `definitionnamespace`, the first that exists.
fn definition_namespace(vm: &Vm, object: OoId, side: Side) -> Option<(String, NsId)> {
    let precedence = vm.oo.object_precedence(object);
    precedence
        .iter()
        .filter(|step| !step.is_object)
        .find_map(|step| {
            let class = vm.oo.classes.get(&step.provider)?;
            let root = match side {
                Side::Class => vm.oo.class_root,
                Side::Object => vm.oo.object_root,
            };
            let name = match class.definition_namespaces.of(side) {
                Some(name) => name.clone(),
                None if Some(step.provider) == root => display(side.namespace()),
                None => return None,
            };
            let id = vm.namespace_token_for_written(&name)?;
            super::live_namespace(vm, &name).then(|| (name[2..].to_owned(), id))
        })
}

/// The namespaces that a class gives for `oo::define` of its instances and for
/// `oo::objdefine` (TIP 524).
#[derive(Clone, Default)]
pub(super) struct DefinitionNamespaces {
    class: Option<String>,
    object: Option<String>,
}

impl DefinitionNamespaces {
    /// The one that a configurable class adds `property` in.
    pub(super) fn configurable(side: Side) -> Self {
        let mut namespaces = Self::default();
        let name = Some(display(side.configurable_namespace()));
        match side {
            Side::Class => namespaces.class = name,
            Side::Object => namespaces.object = name,
        }
        namespaces
    }

    pub(super) const fn of(&self, side: Side) -> Option<&String> {
        match side {
            Side::Class => self.class.as_ref(),
            Side::Object => self.object.as_ref(),
        }
    }
}

fn run(vm: &mut Vm, definition: Definition<'_>) -> Completion<Value> {
    let object = definition.object;
    let Some((namespace, id)) = definition_namespace(vm, object, definition.side) else {
        return misuse("no definition namespace available");
    };
    if vm.recursion_depth() >= vm.recursion_limit() {
        return err("too many nested evaluations (infinite loop?)");
    }
    let words = definition.words;
    let outer = match scope(vm) {
        Ok(index) => vm.oo.def_stack[index].outer.clone(),
        Err(_) => (vm.current_ns().to_owned(), vm.current_ns_id()),
    };
    let inline_command = vm
        .command_frame
        .as_ref()
        .filter(|_| words.len() > 1)
        .map(|frame| (Rc::clone(frame), definition.call.len()));
    let head = texts(&definition.call[..=definition.call.len() - words.len()]);
    vm.push_ns_eval_frame(&namespace, definition.call);
    vm.push_ns_token(namespace, id);
    vm.enter_ns_script();
    let frame = vm.current_frame_id();
    vm.oo.def_stack.push(DefScope {
        object,
        frame,
        outer,
        private: definition.private,
        inline_command,
    });
    let mut exit = DefinitionExit {
        label: None,
        object,
        entry: Entry::Frame,
        method: definition.creates.then(MethodExit::replaced),
    };
    if let [script] = words {
        exit.label = Some((definition.kind, display_oo(vm, object)));
        let answer = vm.enter_script(
            &script.to_str(),
            CommandEvaluation::Compiled,
            definition.location,
            CommandExit::Definition(exit),
        );
        // C runs the script to its end: it can't yield.
        return vm.settle_native_invoke(answer);
    }
    let answer = invoke(vm, words);
    let answer = exit.settle(vm, answer);
    vm.rewritten_answer(
        vec![Rewrite {
            source: head,
            inserted: 1,
        }],
        answer,
    )
}

/// `MagicDefinitionInvoke`: run the definition command `words`, whose name may
/// be a unique prefix, under its full name.
fn invoke(vm: &mut Vm, words: &[Value]) -> Completion<Value> {
    let written = words[0].to_str();
    let found = if written.is_empty() || written.contains("::") {
        None
    } else {
        command_with_prefix(vm, &written)
    };
    let name = found.map_or_else(
        || written.to_string(),
        |name| format!("{}::{name}", display(vm.current_ns())),
    );
    vm.invoke_command(&name, &words[1..])
}

/// The command of the current namespace that `written` names, or is the only
/// one to begin with it.
fn command_with_prefix(vm: &Vm, written: &str) -> Option<String> {
    let exact = format!("{}::{written}", display(vm.current_ns()));
    if vm.lookup_command(&exact).is_some() {
        return Some(written.to_owned());
    }
    let mut names = vm.current_namespace_commands();
    names.retain(|name| name.starts_with(written));
    match names.as_slice() {
        [_] => names.pop(),
        _ => None,
    }
}

/// `::oo::UnknownDefinition`, what runs an abbreviated command of a definition
/// script.
fn unknown_definition(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((written, rest)) = args.split_first() else {
        return err_code("bad call of unknown handler", &["TCL", "OO", "BAD_UNKNOWN"]);
    };
    if let Err(error) = scope(vm) {
        return error;
    }
    let written = written.to_str();
    let found = (!written.is_empty())
        .then(|| command_with_prefix(vm, &written))
        .flatten();
    let Some(name) = found else {
        return crate::command::command_lookup_error(&written);
    };
    let mut words = vec![Value::string(name)];
    words.extend_from_slice(rest);
    vm.defer_words(words);
    ok(Value::empty())
}

fn oo_define(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let (written, words) = match args.split_first() {
        Some((written, words)) if !words.is_empty() => (written.to_str(), words),
        _ => {
            return usage(
                vm,
                side.namespace(),
                match side {
                    Side::Class => "className arg ?arg ...?",
                    Side::Object => "objectName arg ?arg ...?",
                },
            );
        }
    };
    let Some(object) = resolve_object(vm, &written) else {
        return super::not_an_object(&written);
    };
    if side == Side::Class && !vm.oo.classes.contains_key(&object) {
        return lookup_error(
            format!("{written} does not refer to a class"),
            "CLASS",
            &written,
        );
    }
    let location = script_location(vm, words, 2);
    run(
        vm,
        Definition {
            object,
            side,
            kind: side.noun(),
            call: called(vm, side.namespace(), args),
            words,
            private: false,
            location,
            creates: false,
        },
    )
}

/// The words of the running command, `name` where it was not recorded.
fn called(vm: &Vm, name: &str, args: &[Value]) -> Vec<Value> {
    let name = Value::string(vm.invoked_name().unwrap_or(name));
    std::iter::once(name).chain(args.iter().cloned()).collect()
}

/// The word of a `self` or `private` command that C takes for the place of its
/// script: 8.6 passes the one `oo::define` has.
fn nested_script_word(vm: &Vm) -> usize {
    if vm.runtime_version() < tcl_dialect::TclVersion::V9_0 {
        2
    } else {
        1
    }
}

/// Where the script `words` is given: C reads the line of the word at `index`
/// of the command that was written, which an alias may have given more words.
fn script_location(vm: &Vm, words: &[Value], index: usize) -> Option<FrameOrigin> {
    let [script] = words else {
        return None;
    };
    vm.command_frame
        .as_ref()
        .and_then(|frame| frame.literal_argument_at_index(vm.lexer_config(), index, index + 1))
        .map(|word| vm.located_by(word, script))
        .or_else(|| vm.folded_script(&script.to_str()))
}

/// Run `script`, given at `location`, as the definition that `class` is
/// created with. It ends the constructor of `oo::class`.
pub(super) fn define_new_class(
    vm: &mut Vm,
    class: OoId,
    script: &Value,
    location: Option<FrameOrigin>,
) -> Completion<Value> {
    let call = vec![
        Value::string("::oo::define"),
        Value::string(display_oo(vm, class)),
        script.clone(),
    ];
    run(
        vm,
        Definition {
            object: class,
            side: Side::Class,
            kind: "class",
            call,
            words: std::slice::from_ref(script),
            private: false,
            location,
            creates: true,
        },
    )
}

/// `self`: from 9.0 the name of what is defined, and in a class's definition
/// the definition commands for the class as an object.
fn define_self(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let names_target = vm.runtime_version() >= TclVersion::V9_0;
    if side == Side::Object && !args.is_empty() {
        return usage(vm, "self", "");
    }
    let index = match scope(vm) {
        Ok(index) => index,
        Err(error) => return error,
    };
    let DefScope {
        object, private, ..
    } = vm.oo.def_stack[index];
    if args.is_empty() {
        return if names_target {
            ok(Value::string(display_oo(vm, object)))
        } else {
            usage(vm, "self", "arg ?arg ...?")
        };
    }
    let location = script_location(vm, args, nested_script_word(vm));
    run(
        vm,
        Definition {
            object,
            side: Side::Object,
            kind: "class object",
            call: called(vm, "self", args),
            words: args,
            private,
            location,
            creates: false,
        },
    )
}

/// `private`: whether definitions are private now, or a definition command or
/// script whose methods and variables are.
fn define_private(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let index = match scope(vm) {
        Ok(index) => index,
        Err(error) => return error,
    };
    let scope = &mut vm.oo.def_stack[index];
    if args.is_empty() {
        return ok(Value::bool(scope.private));
    }
    let object = scope.object;
    let before = std::mem::replace(&mut scope.private, true);
    let mut exit = DefinitionExit {
        label: None,
        object,
        entry: Entry::Private(before),
        method: None,
    };
    if let [script] = args {
        exit.label = Some((side.noun(), display_oo(vm, object)));
        let location = script_location(vm, args, nested_script_word(vm));
        return vm.enter_script(
            &script.to_str(),
            CommandEvaluation::Compiled,
            location,
            CommandExit::Definition(exit),
        );
    }
    let head = texts(&called(vm, "private", &args[..1]));
    let answer = invoke(vm, args);
    let answer = exit.settle(vm, answer);
    vm.rewritten_answer(
        vec![Rewrite {
            source: head,
            inserted: 1,
        }],
        answer,
    )
}

/// The export flags of `method` (9.0).
const EXPORT_FLAGS: OptionTable<'static> =
    OptionTable::abbreviating("export flag", &["-export", "-private", "-unexport"]);

fn define_method(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let flags = vm.runtime_version() >= TclVersion::V9_0;
    let (name, flag, params, body) = match args {
        [name, params, body] => (name, None, params, body),
        [name, flag, params, body] if flags => (name, Some(flag), params, body),
        _ if flags => return usage(vm, "method", "name ?option? args body"),
        _ => return usage(vm, "method", "name args body"),
    };
    let target = match target(vm, side) {
        Ok(target) => target,
        Err(error) => return error,
    };
    let name = name.to_str();
    let (exported, private) = match flag {
        None if is_private(vm) => (false, true),
        None => (exported_by_default(&name), false),
        Some(flag) => match EXPORT_FLAGS.index_of_str(&flag.to_str()) {
            Ok(index) => (index == 0, index == 1),
            Err(error) => return crate::command::completion_from_cmd_error(error),
        },
    };
    let mut method = match super::build_method(&params.to_str(), body, exported) {
        Ok(method) => method,
        Err(error) => return error,
    };
    method.private = private;
    method.body_location = method_location(vm, body, args.len() + 1);
    vm.oo.insert_method(&target, &name, method);
    ok(Value::empty())
}

fn define_forward(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let Some((name, prefix)) = args.split_first().filter(|(_, prefix)| !prefix.is_empty()) else {
        return usage(vm, "forward", "name cmdName ?arg ...?");
    };
    let target = match target(vm, side) {
        Ok(target) => target,
        Err(error) => return error,
    };
    let name = name.to_str();
    let private = is_private(vm);
    let method = Method {
        private,
        ..Method::forward(prefix.to_vec(), !private && exported_by_default(&name))
    };
    vm.oo.insert_method(&target, &name, method);
    ok(Value::empty())
}

fn define_export(vm: &mut Vm, side: Side, args: &[Value], export: bool) -> Completion<Value> {
    if args.is_empty() {
        let name = if export { "export" } else { "unexport" };
        return usage(vm, name, "name ?name ...?");
    }
    let target = match target(vm, side) {
        Ok(target) => target,
        Err(error) => return error,
    };
    for name in args {
        vm.oo.set_exported(&target, &name.to_str(), export);
    }
    ok(Value::empty())
}

/// `constructor arguments body` or `destructor body`. An empty body removes it.
fn define_lifecycle(
    vm: &mut Vm,
    params: Option<&Value>,
    body: &Value,
    argc: usize,
) -> Completion<Value> {
    let class = match target(vm, Side::Class) {
        Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
        Err(error) => return error,
    };
    let method = if body.to_str().is_empty() {
        None
    } else {
        let formals = params.map(Value::to_str);
        let formals = formals.as_deref().unwrap_or_default();
        match super::build_method(formals, body, true) {
            Ok(mut method) => {
                method.body_location = method_location(vm, body, argc);
                Some(method)
            }
            Err(error) => return error,
        }
    };
    if let Some(class) = vm.oo.classes.get_mut(&class) {
        if params.is_some() {
            class.constructor = method;
        } else {
            class.destructor = method;
        }
    }
    ok(Value::empty())
}

fn define_constructor(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if let Err(error) = target(vm, Side::Class) {
        return error;
    }
    match args {
        [params, body] => define_lifecycle(vm, Some(params), body, 3),
        _ => usage(vm, "constructor", "arguments body"),
    }
}

fn define_destructor(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if let Err(error) = target(vm, Side::Class) {
        return error;
    }
    match args {
        [body] => define_lifecycle(vm, None, body, 2),
        _ => usage(vm, "destructor", "body"),
    }
}

/// `oo::objdefine … class className`, which may make an object a class or a
/// class a plain object.
fn define_class(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let object = match scope(vm) {
        Ok(index) => vm.oo.def_stack[index].object,
        Err(error) => return error,
    };
    if Some(object) == vm.oo.object_root {
        return misuse("may not modify the class of the root object class");
    }
    if Some(object) == vm.oo.class_root {
        return misuse("may not modify the class of the class of classes");
    }
    let [written] = args else {
        return usage(vm, "class", "className");
    };
    let written = written.to_str();
    let class = match outer_object(vm, &written) {
        Some(class) if vm.oo.classes.contains_key(&class) => class,
        Some(_) => {
            return lookup_error(
                "the class of an object must be a class".to_owned(),
                "CLASS",
                &written,
            );
        }
        None => return super::not_an_object(&written),
    };
    if class == object {
        return misuse("may not change classes into an instance of themselves");
    }
    if vm.oo.objects[&object].class == class {
        return ok(Value::empty());
    }
    let is_class = vm.oo.classes.contains_key(&object);
    let becomes_class = vm.oo.is_metaclass(class);
    if let Some(object) = vm.oo.objects.get_mut(&object) {
        object.class = class;
    }
    if is_class && !becomes_class {
        destroy_descendants(vm, object);
        vm.oo.classes.remove(&object);
    } else if !is_class && becomes_class {
        vm.oo.classes.insert(object, Class::default());
    }
    ok(Value::empty())
}

const NAMESPACE_KINDS: OptionTable<'static> =
    OptionTable::abbreviating("kind", &["-class", "-instance"]);

/// The namespace `kind` of a class: by default the one for its own definition.
fn namespace_kind(kind: Option<&Value>) -> Result<Side, Completion<Value>> {
    match kind.map(|kind| NAMESPACE_KINDS.index_of_str(&kind.to_str())) {
        None | Some(Ok(0)) => Ok(Side::Class),
        Some(Ok(_)) => Ok(Side::Object),
        Some(Err(error)) => Err(crate::command::completion_from_cmd_error(error)),
    }
}

/// `info class definitionnamespace class ?kind?`.
pub(super) fn info_namespace(vm: &Vm, class: OoId, kind: Option<&Value>) -> Completion<Value> {
    let side = match namespace_kind(kind) {
        Ok(side) => side,
        Err(error) => return error,
    };
    let root = match side {
        Side::Class => (vm.oo.class_root, "::oo::define"),
        Side::Object => (vm.oo.object_root, "::oo::objdefine"),
    };
    let namespace = if root.0 == Some(class) {
        Some(root.1)
    } else {
        let namespaces = &vm.oo.classes[&class].definition_namespaces;
        namespaces.of(side).map(String::as_str)
    };
    ok(namespace.map_or_else(Value::empty, Value::string))
}

/// `definitionnamespace ?kind? namespace` (TIP 524).
fn define_namespace(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let class = match target(vm, Side::Class) {
        Ok(DefTarget::Class(class) | DefTarget::Object(class)) => class,
        Err(error) => return error,
    };
    if [vm.oo.object_root, vm.oo.class_root].contains(&Some(class)) {
        return misuse("may not modify the definition namespace of the root classes");
    }
    let (kind, written) = match args {
        [written] => (None, written),
        [kind, written] => (Some(kind), written),
        _ => return usage(vm, "definitionnamespace", "?kind? namespace"),
    };
    let side = match namespace_kind(kind) {
        Ok(side) => side,
        Err(error) => return error,
    };
    let written = written.to_str();
    let namespace = if written.is_empty() {
        None
    } else {
        let found = outside(vm, |vm| {
            if super::live_namespace(vm, &written) {
                Ok(display(&vm.namespace_display_for_written(&written)))
            } else {
                Err(crate::cmd_namespace::namespace_not_found(vm, &written))
            }
        });
        match found {
            Ok(name) => Some(name),
            Err(error) => return error,
        }
    };
    if let Some(class) = vm.oo.classes.get_mut(&class) {
        let namespaces = &mut class.definition_namespaces;
        match side {
            Side::Class => namespaces.class = namespace,
            Side::Object => namespaces.object = namespace,
        }
    }
    ok(Value::empty())
}

fn define_property(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    match target(vm, side) {
        Ok(DefTarget::Class(class)) => define_properties(vm, true, class, args),
        Ok(DefTarget::Object(object)) => define_properties(vm, false, object, args),
        Err(error) => error,
    }
}

/// `deletemethod name ?name ...?`.
fn define_deletion(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    if args.is_empty() {
        return usage(vm, "deletemethod", "name ?name ...?");
    }
    match target(vm, side) {
        Ok(target) => delete_methods(vm, &target, args),
        Err(error) => error,
    }
}

/// `renamemethod oldName newName`.
fn define_renaming(vm: &mut Vm, side: Side, args: &[Value]) -> Completion<Value> {
    let [from, to] = args else {
        return usage(vm, "renamemethod", "oldName newName");
    };
    match target(vm, side) {
        Ok(target) => rename_method(vm, &target, from, to),
        Err(error) => error,
    }
}

/// Register the definition commands. Those of a later release than the
/// interpreter's are hidden by [`command_exists`].
pub(super) fn register(vm: &mut Vm) {
    vm.register("oo::define", |vm, args| oo_define(vm, Side::Class, args));
    vm.register("oo::objdefine", |vm, args| {
        oo_define(vm, Side::Object, args)
    });
    vm.register("oo::UnknownDefinition", unknown_definition);

    vm.register("oo::define::classmethod", helpers::def_classmethod);
    vm.register("oo::define::initialise", |vm, args| {
        helpers::def_initialise(vm, "initialise", args)
    });
    vm.register("oo::define::initialize", |vm, args| {
        helpers::def_initialise(vm, "initialize", args)
    });
    vm.register("oo::define::constructor", define_constructor);
    vm.register("oo::define::definitionnamespace", define_namespace);
    vm.register("oo::define::deletemethod", |vm, args| {
        define_deletion(vm, Side::Class, args)
    });
    vm.register("oo::define::destructor", define_destructor);
    vm.register("oo::define::export", |vm, args| {
        define_export(vm, Side::Class, args, true)
    });
    vm.register("oo::define::forward", |vm, args| {
        define_forward(vm, Side::Class, args)
    });
    vm.register("oo::define::method", |vm, args| {
        define_method(vm, Side::Class, args)
    });
    vm.register("oo::define::private", |vm, args| {
        define_private(vm, Side::Class, args)
    });
    vm.register("oo::define::renamemethod", |vm, args| {
        define_renaming(vm, Side::Class, args)
    });
    vm.register("oo::define::self", |vm, args| {
        define_self(vm, Side::Class, args)
    });
    vm.register("oo::define::unexport", |vm, args| {
        define_export(vm, Side::Class, args, false)
    });

    vm.register("oo::objdefine::class", define_class);
    vm.register("oo::objdefine::deletemethod", |vm, args| {
        define_deletion(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::export", |vm, args| {
        define_export(vm, Side::Object, args, true)
    });
    vm.register("oo::objdefine::forward", |vm, args| {
        define_forward(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::method", |vm, args| {
        define_method(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::private", |vm, args| {
        define_private(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::renamemethod", |vm, args| {
        define_renaming(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::self", |vm, args| {
        define_self(vm, Side::Object, args)
    });
    vm.register("oo::objdefine::unexport", |vm, args| {
        define_export(vm, Side::Object, args, false)
    });

    for name in ["property", "properties"] {
        vm.register(
            &format!("{}::{name}", Side::Class.configurable_namespace()),
            |vm, args| define_property(vm, Side::Class, args),
        );
        vm.register(
            &format!("{}::{name}", Side::Object.configurable_namespace()),
            |vm, args| define_property(vm, Side::Object, args),
        );
    }

    for side in Side::BOTH {
        let handler = vec![Value::string("::oo::UnknownDefinition")];
        in_namespace(vm, side.namespace(), |vm| vm.ns_unknown_set(handler));
        let path = vm.namespace_token_for_written(&display(side.namespace()));
        let configurable = side.configurable_namespace();
        in_namespace(vm, configurable, |vm| {
            vm.ns_path_set(path.into_iter().collect());
        });
        vm.declare_namespace_exports(configurable, &["property"]);
    }
}

fn in_namespace(vm: &mut Vm, namespace: &str, f: impl FnOnce(&mut Vm)) {
    vm.push_ns(namespace.to_owned());
    f(vm);
    vm.pop_ns();
}
