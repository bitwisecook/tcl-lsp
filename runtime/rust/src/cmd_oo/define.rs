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

use tcl_cmd_core::prefix::OptionTable;
use tcl_core_types::OoId;
use tcl_dialect::TclVersion;
use tcl_registry::usage::ArityError;

use super::{
    definition_body_origin, edit_methods, exported_by_default, helpers, install_method_on,
    not_object, prop_define, Class, DefTarget, Method, MethodVis,
};
use crate::arity::Rewrite;
use crate::cmd_coro::without_yield;
use crate::interp::{error_code_list, obj_bytes, Code, Command, Interp};
use crate::namespace::NsId;
use crate::obj::{self, Owned, TclObj};
use crate::origin::ScriptOrigin;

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
            Self::Class => "::oo::define",
            Self::Object => "::oo::objdefine",
        }
    }

    /// The namespace that a configurable class adds `property` in (TIP 558).
    const fn configurable_namespace(self) -> &'static str {
        match self {
            Self::Class => "::oo::configuresupport::configurableclass",
            Self::Object => "::oo::configuresupport::configurableobject",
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
    /// Its variable frame.
    frame: usize,
    /// The namespace the definition was given in, where class names resolve.
    outer: NsId,
    /// Methods and variables are declared private (TIP 500).
    private: bool,
}

fn misuse(interp: &mut Interp, message: &str) -> Code {
    interp.error_with_code(message.as_bytes(), b"TCL OO MONKEY_BUSINESS")
}

fn done(interp: &mut Interp) -> Code {
    interp.set_result_bytes(b"");
    Code::Ok
}

impl Interp {
    fn definition_scope(&self) -> Option<usize> {
        let frame = self.frames.borrow().current_frame_index();
        let oo = self.oo.borrow();
        oo.def_stack.iter().rposition(|scope| scope.frame == frame)
    }
}

/// The definition whose frame the running command is in.
fn scope(interp: &mut Interp) -> Result<usize, Code> {
    let Some(index) = interp.definition_scope() else {
        return Err(misuse(
            interp,
            "this command may only be called from within the context of an \
             ::oo::define or ::oo::objdefine command",
        ));
    };
    let alive = {
        let oo = interp.oo.borrow();
        oo.objects.contains_key(&oo.def_stack[index].object)
    };
    if alive {
        Ok(index)
    } else {
        Err(misuse(
            interp,
            "this command cannot be called when the object has been deleted",
        ))
    }
}

fn scope_object(interp: &mut Interp) -> Result<OoId, Code> {
    let index = scope(interp)?;
    Ok(interp.oo.borrow().def_stack[index].object)
}

/// The class or object that a command of `side` changes.
pub(super) fn target(interp: &mut Interp, side: Side) -> Result<DefTarget, Code> {
    let object = scope_object(interp)?;
    let is_class = interp.oo.borrow().classes.contains_key(&object);
    match side {
        Side::Object => Ok(DefTarget::Object(object)),
        Side::Class if is_class => Ok(DefTarget::Class(object)),
        Side::Class => Err(misuse(interp, "attempt to misuse API")),
    }
}

pub(super) fn target_class(interp: &mut Interp) -> Result<OoId, Code> {
    match target(interp, Side::Class)? {
        DefTarget::Class(class) | DefTarget::Object(class) => Ok(class),
    }
}

/// Whether the running definition declares privately.
pub(super) fn is_private(interp: &Interp) -> bool {
    interp
        .definition_scope()
        .is_some_and(|index| interp.oo.borrow().def_stack[index].private)
}

/// Run `f` in the namespace that the running definition was given in.
fn outside<T>(interp: &mut Interp, f: impl FnOnce(&mut Interp) -> T) -> T {
    let outer = interp
        .definition_scope()
        .map(|index| interp.oo.borrow().def_stack[index].outer);
    let Some(outer) = outer else {
        return f(interp);
    };
    interp.in_namespace(outer, f)
}

/// The object `written` names where the running definition was given.
pub(super) fn outer_object(interp: &mut Interp, written: &[u8]) -> Option<OoId> {
    let object = outside(interp, |interp| interp.oo_resolve_object(written));
    let known = interp.oo.borrow().objects.contains_key(&object);
    known.then_some(object)
}

fn text(word: *mut TclObj) -> String {
    String::from_utf8_lossy(&obj_bytes(word)).into_owned()
}

/// Raise the argument-count error of the definition command called as `argv`.
pub(super) fn usage(interp: &mut Interp, argv: &[*mut TclObj], operands: &str) -> Code {
    interp.raise_arity_error(ArityError::new(vec![text(argv[0])], operands))
}

/// A definition to run: `words`, a script or one command, for `object`.
struct Definition<'a> {
    object: OoId,
    side: Side,
    /// What an error in a script calls the object.
    kind: &'static str,
    /// All words of the command that gives it, `words` being the last.
    call: &'a [*mut TclObj],
    words: &'a [*mut TclObj],
    private: bool,
    /// Where a script begins.
    origin: Option<ScriptOrigin>,
}

/// The namespace of the commands that define `object`: what its classes say
/// with `definitionnamespace`, the first that exists.
fn definition_namespace(interp: &Interp, object: OoId, side: Side) -> Option<NsId> {
    let providers = interp.object_providers(object);
    providers
        .iter()
        .filter(|(_, is_object)| !is_object)
        .find_map(|(class, _)| {
            let name = {
                let oo = interp.oo.borrow();
                let class = oo.classes.get(class)?;
                match side {
                    Side::Class => class.class_def_ns.clone(),
                    Side::Object => class.def_ns.clone(),
                }
            }?;
            interp.find_namespace_id(&name)
        })
}

fn run(interp: &mut Interp, definition: &Definition<'_>) -> Code {
    let object = definition.object;
    let Some(namespace) = definition_namespace(interp, object, definition.side) else {
        return misuse(interp, "no definition namespace available");
    };
    let outer = match interp.definition_scope() {
        Some(index) => interp.oo.borrow().def_stack[index].outer,
        None => interp.current_ns(),
    };
    let name = interp.oo_name(object);
    let words = definition.words;
    let call: Vec<Owned> = definition
        .call
        .iter()
        .map(|&word| Owned::share(word))
        .collect();
    interp.with_namespace_frame(namespace, |interp| {
        let frame = {
            let mut frames = interp.frames.borrow_mut();
            frames.set_words(call.into());
            frames.current_frame_index()
        };
        interp.oo.borrow_mut().def_stack.push(DefScope {
            object,
            frame,
            outer,
            private: definition.private,
        });
        let code = match *words {
            [script] => {
                let body = obj_bytes(script);
                let origin = definition.origin.clone();
                without_yield(|| interp.eval_def_body(&body, origin))
            }
            _ => {
                let given = definition.call.len() - words.len();
                let head: Vec<Vec<u8>> = definition.call[..=given]
                    .iter()
                    .map(|&word| obj_bytes(word))
                    .collect();
                invoke(interp, &head, words)
            }
        };
        interp.oo.borrow_mut().def_stack.pop();
        if words.len() == 1 && code == Code::Error {
            interp.add_definition_frame(definition.kind, object, &name);
        }
        code
    })
}

/// `MagicDefinitionInvoke`: run the definition command `words`, whose name may
/// be a unique prefix, under its full name. The caller wrote `head` for it.
fn invoke(interp: &mut Interp, head: &[Vec<u8>], words: &[*mut TclObj]) -> Code {
    let written = obj_bytes(words[0]);
    let found = if written.is_empty() || written.windows(2).any(|pair| pair == b"::") {
        None
    } else {
        command_with_prefix(interp, &written)
    };
    let rewrite = || vec![Rewrite::new(head, 1)];
    let Some(name) = found else {
        interp.rewrites.replace(rewrite());
        return without_yield(|| interp.dispatch(words));
    };
    let namespace = interp.namespaces().qualified_name(interp.current_ns());
    let name = [&namespace[..], b"::", &name].concat();
    let native = !matches!(
        interp.resolve_dispatchable(interp.current_ns(), &name),
        Some(Command::Proc(_))
    );
    interp.rewrites.replace(rewrite());
    if native {
        // The words stay where the source location of a body is known.
        return without_yield(|| interp.dispatch_as(&name, words));
    }
    let full = Owned::fresh(obj::new_string_bytes(&name));
    let mut words = words.to_vec();
    words[0] = full.as_ptr();
    without_yield(|| interp.dispatch_as(&name, &words))
}

/// The command of the current namespace that `written` names, or is the only
/// one to begin with it.
fn command_with_prefix(interp: &Interp, written: &[u8]) -> Option<Vec<u8>> {
    let mut names = interp.visible_command_names_in(interp.current_ns());
    if names.iter().any(|name| name == written) {
        return Some(written.to_vec());
    }
    names.retain(|name| name.starts_with(written));
    match names.as_slice() {
        [_] => names.pop(),
        _ => None,
    }
}

/// `::oo::UnknownDefinition`, what runs an abbreviated command of a definition
/// script.
fn unknown_definition(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(&written) = argv.get(1) else {
        return interp.error_with_code(b"bad call of unknown handler", b"TCL OO BAD_UNKNOWN");
    };
    if let Err(code) = scope(interp) {
        return code;
    }
    let written = obj_bytes(written);
    let found = (!written.is_empty())
        .then(|| command_with_prefix(interp, &written))
        .flatten();
    let Some(name) = found else {
        return interp.invalid_command(&written);
    };
    let head = Owned::fresh(obj::new_string_bytes(&name));
    let mut words = argv[1..].to_vec();
    words[0] = head.as_ptr();
    let code = interp.dispatch(&words);
    if code == Code::Error {
        interp.log_body_command(&words);
    }
    code
}

fn oo_define(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 3 {
        let operands = match side {
            Side::Class => "className arg ?arg ...?",
            Side::Object => "objectName arg ?arg ...?",
        };
        return usage(interp, argv, operands);
    }
    let written = obj_bytes(argv[1]);
    let object = interp.oo_resolve_object(&written);
    if !interp.oo.borrow().objects.contains_key(&object) {
        return not_object(interp, &written);
    }
    if side == Side::Class && !interp.oo.borrow().classes.contains_key(&object) {
        let message = [&written[..], b" does not refer to a class"].concat();
        let code = error_code_list(&[b"TCL", b"LOOKUP", b"CLASS", &written]);
        return interp.error_with_code(&message, &code);
    }
    let definition = Definition {
        object,
        side,
        kind: side.noun(),
        call: argv,
        words: &argv[2..],
        private: false,
        origin: script_origin(interp, argv, 2, 2),
    };
    run(interp, &definition)
}

pub(super) fn not_a_class(interp: &mut Interp, message: &str, written: &[u8]) -> Code {
    let code = error_code_list(&[b"TCL", b"LOOKUP", b"CLASS", written]);
    interp.error_with_code(message.as_bytes(), &code)
}

/// The word of a `self` or `private` command that C takes for the place of its
/// script: 8.6 passes the one `oo::define` has.
fn nested_script_word(interp: &Interp) -> usize {
    if interp.runtime_version() < tcl_dialect::TclVersion::V9_0 {
        2
    } else {
        1
    }
}

/// Where the script that is word `index`, the last, of the call `argv` begins:
/// C reads the line of the word at `written` of the command that was written,
/// which an alias may have given more words.
fn script_origin(
    interp: &Interp,
    argv: &[*mut TclObj],
    index: usize,
    written: usize,
) -> Option<ScriptOrigin> {
    if argv.len() != index + 1 {
        return None;
    }
    let folds = interp.value_folds(argv[index]);
    let mut origin = interp
        .original_arg_origin(argv, Some(written))
        .unwrap_or_default();
    origin.place.folds = folds;
    Some(origin)
}

/// Run `script`, which begins at `src`, as the definition that `class` is
/// created with. It ends the constructor of `oo::class`.
pub(super) fn define_new_class(
    interp: &mut Interp,
    class: OoId,
    script: *mut TclObj,
    origin: Option<ScriptOrigin>,
) -> Code {
    let command = Owned::fresh(obj::new_string_bytes(b"::oo::define"));
    let name = Owned::fresh(obj::new_string_bytes(&interp.oo_name(class)));
    let call = [command.as_ptr(), name.as_ptr(), script];
    let definition = Definition {
        object: class,
        side: Side::Class,
        kind: "class",
        call: &call,
        words: &call[2..],
        private: false,
        origin,
    };
    match run(interp, &definition) {
        code @ (Code::Ok | Code::Error) => code,
        // The constructor ran the script, and fails unless it is OK.
        _ => {
            let message = interp.result_bytes();
            interp.clear_return_options();
            interp.set_error(&message)
        }
    }
}

/// `self`: from 9.0 the name of what is defined, and in a class's definition
/// the definition commands for the class as an object.
fn define_self(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    let names_target = interp.runtime_version() >= TclVersion::V9_0;
    if side == Side::Object && argv.len() > 1 {
        return usage(interp, argv, "");
    }
    let index = match scope(interp) {
        Ok(index) => index,
        Err(code) => return code,
    };
    let (object, private) = {
        let oo = interp.oo.borrow();
        (oo.def_stack[index].object, oo.def_stack[index].private)
    };
    if argv.len() == 1 {
        if !names_target {
            return usage(interp, argv, "arg ?arg ...?");
        }
        interp.set_result(obj::new_string_bytes(&interp.oo_name(object)));
        return Code::Ok;
    }
    let definition = Definition {
        object,
        side: Side::Object,
        kind: "class object",
        call: argv,
        words: &argv[1..],
        private,
        origin: script_origin(interp, argv, 1, nested_script_word(interp)),
    };
    run(interp, &definition)
}

/// `private`: whether definitions are private now, or a definition command or
/// script whose methods and variables are.
fn define_private(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    let index = match scope(interp) {
        Ok(index) => index,
        Err(code) => return code,
    };
    if argv.len() == 1 {
        let private = interp.oo.borrow().def_stack[index].private;
        interp.set_result_bytes(if private { b"1" } else { b"0" });
        return Code::Ok;
    }
    let (object, before) = {
        let mut oo = interp.oo.borrow_mut();
        let scope = &mut oo.def_stack[index];
        (scope.object, std::mem::replace(&mut scope.private, true))
    };
    let name = interp.oo_name(object);
    let code = if let [_, script] = *argv {
        let origin = script_origin(interp, argv, 1, nested_script_word(interp));
        interp.eval_def_body(&obj_bytes(script), origin)
    } else {
        let head = [obj_bytes(argv[0]), obj_bytes(argv[1])];
        invoke(interp, &head, &argv[1..])
    };
    if let Some(scope) = interp.oo.borrow_mut().def_stack.get_mut(index) {
        scope.private = before;
    }
    if argv.len() == 2 && code == Code::Error {
        interp.add_definition_frame(side.noun(), object, &name);
    }
    code
}

/// The bytes of an object's name that an error trace shows.
const TRACE_NAME_LIMIT: usize = 30;

impl Interp {
    /// Add the trace line of a definition script for `object`, whose name was
    /// `name` before it ran.
    fn add_definition_frame(&mut self, kind: &str, object: OoId, name: &[u8]) {
        let alive = self.oo.borrow().objects.contains_key(&object);
        let name = if alive {
            self.oo_name(object)
        } else {
            name.to_vec()
        };
        let shown = if name.len() > TRACE_NAME_LIMIT {
            [&name[..TRACE_NAME_LIMIT], b"..."].concat()
        } else {
            name
        };
        let line = [
            b"in definition script for ",
            kind.as_bytes(),
            b" \"",
            &shown,
            b"\"",
        ];
        self.append_frame_line(&line.concat());
        self.clear_error_logged();
    }
}

/// `oo::define … method`'s export flag (TIP 500).
const EXPORT_FLAGS: OptionTable<'static, &[u8]> =
    OptionTable::abbreviating("export flag", &[b"-export", b"-private", b"-unexport"]);

/// The visibility that a method `name` gets in the running definition.
pub(super) fn default_visibility(interp: &Interp, name: &[u8]) -> MethodVis {
    if is_private(interp) {
        MethodVis::Private
    } else if exported_by_default(name) {
        MethodVis::Public
    } else {
        MethodVis::Unexported
    }
}

fn define_method(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    let flags = interp.runtime_version() >= TclVersion::V9_0;
    let (name, flag, params, body) = match *argv {
        [_, name, params, body] => (name, None, params, body),
        [_, name, flag, params, body] if flags => (name, Some(flag), params, body),
        _ if flags => return usage(interp, argv, "name ?option? args body"),
        _ => return usage(interp, argv, "name args body"),
    };
    let target = match target(interp, side) {
        Ok(target) => target,
        Err(code) => return code,
    };
    let name = obj_bytes(name);
    let vis = match flag.map(|flag| EXPORT_FLAGS.index_of_cmd(&obj_bytes(flag))) {
        None => default_visibility(interp, &name),
        Some(Ok(0)) => MethodVis::Public,
        Some(Ok(1)) => MethodVis::Private,
        Some(Ok(_)) => MethodVis::Unexported,
        Some(Err(error)) => return interp.report_cmd_error(error),
    };
    let params = match crate::cmd_proc::parse_params(&obj_bytes(params)) {
        Ok(params) => params,
        Err(error) => return interp.set_error(&error),
    };
    let method = Method::Body {
        params,
        body: obj_bytes(body),
        origin: definition_body_origin(interp, argv),
    };
    install_method_on(interp, &target, name, method, vis)
}

fn define_forward(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 3 {
        return usage(interp, argv, "name cmdName ?arg ...?");
    }
    let target = match target(interp, side) {
        Ok(target) => target,
        Err(code) => return code,
    };
    let name = obj_bytes(argv[1]);
    let prefix = argv[2..].iter().map(|&word| obj_bytes(word)).collect();
    let vis = default_visibility(interp, &name);
    install_method_on(interp, &target, name, Method::Forward { prefix }, vis)
}

fn define_export(interp: &mut Interp, side: Side, argv: &[*mut TclObj], export: bool) -> Code {
    if argv.len() < 2 {
        return usage(interp, argv, "name ?name ...?");
    }
    let target = match target(interp, side) {
        Ok(target) => target,
        Err(code) => return code,
    };
    {
        let mut oo = interp.oo.borrow_mut();
        let sets = match &target {
            DefTarget::Class(class) => oo
                .classes
                .get_mut(class)
                .map(|c| (&mut c.exported, &mut c.unexported, &mut c.private)),
            DefTarget::Object(object) => oo
                .objects
                .get_mut(object)
                .map(|o| (&mut o.exported, &mut o.unexported, &mut o.private)),
        };
        let Some((exported, unexported, private)) = sets else {
            return Code::Ok;
        };
        let (into, from) = if export {
            (exported, unexported)
        } else {
            (unexported, exported)
        };
        for &name in &argv[1..] {
            let name = obj_bytes(name);
            private.remove(&name);
            from.remove(&name);
            into.insert(name);
        }
    }
    done(interp)
}

/// `constructor arguments body` or `destructor body`. An empty body removes it.
fn define_lifecycle(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let class = match target_class(interp) {
        Ok(class) => class,
        Err(code) => return code,
    };
    let (params, body) = match *argv {
        [_, params, body] => (Some(params), obj_bytes(body)),
        [_, body] => (None, obj_bytes(body)),
        _ => return Code::Ok,
    };
    let formals = params.map(obj_bytes).unwrap_or_default();
    let method = if body.is_empty() {
        None
    } else {
        match crate::cmd_proc::parse_params(&formals) {
            Ok(params) => Some(Method::Body {
                params,
                body,
                origin: definition_body_origin(interp, argv),
            }),
            Err(error) => return interp.set_error(&error),
        }
    };
    if let Some(class) = interp.oo.borrow_mut().classes.get_mut(&class) {
        if params.is_some() {
            class.constructor = method;
        } else {
            class.destructor = method;
        }
    }
    done(interp)
}

fn define_constructor(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match (target_class(interp), argv.len()) {
        (Err(code), _) => code,
        (Ok(_), 3) => define_lifecycle(interp, argv),
        _ => usage(interp, argv, "arguments body"),
    }
}

fn define_destructor(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match (target_class(interp), argv.len()) {
        (Err(code), _) => code,
        (Ok(_), 2) => define_lifecycle(interp, argv),
        _ => usage(interp, argv, "body"),
    }
}

/// `oo::objdefine … class className`, which may make an object a class or a
/// class a plain object.
fn define_class(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let object = match scope_object(interp) {
        Ok(object) => object,
        Err(code) => return code,
    };
    let (object_root, class_root) = {
        let oo = interp.oo.borrow();
        (oo.object_root, oo.class_root)
    };
    if Some(object) == object_root {
        return misuse(interp, "may not modify the class of the root object class");
    }
    if Some(object) == class_root {
        return misuse(interp, "may not modify the class of the class of classes");
    }
    let &[_, written] = argv else {
        return usage(interp, argv, "className");
    };
    let written = obj_bytes(written);
    let Some(class) = outer_object(interp, &written) else {
        return not_object(interp, &written);
    };
    if !interp.oo.borrow().classes.contains_key(&class) {
        return not_a_class(interp, "the class of an object must be a class", &written);
    }
    if class == object {
        return misuse(
            interp,
            "may not change classes into an instance of themselves",
        );
    }
    let before = interp.oo.borrow().objects.get(&object).map(|o| o.class);
    if before == Some(class) {
        return done(interp);
    }
    let becomes_class = interp.creates_classes(class);
    if let Some(object) = interp.oo.borrow_mut().objects.get_mut(&object) {
        object.class = class;
    }
    let is_class = interp.oo.borrow().classes.contains_key(&object);
    if is_class && !becomes_class {
        interp.oo_destroy_class_descendants(object);
        interp.oo.borrow_mut().classes.remove(&object);
    } else if !is_class && becomes_class {
        let class = Class {
            supers: object_root.into_iter().collect(),
            ..Class::default()
        };
        interp.oo.borrow_mut().classes.insert(object, class);
    }
    done(interp)
}

pub(super) const NAMESPACE_KINDS: OptionTable<'static, &[u8]> =
    OptionTable::abbreviating("kind", &[b"-class", b"-instance"]);

/// `definitionnamespace ?kind? namespace` (TIP 524).
fn define_namespace(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let class = match target_class(interp) {
        Ok(class) => class,
        Err(code) => return code,
    };
    let is_root = {
        let oo = interp.oo.borrow();
        [oo.object_root, oo.class_root].contains(&Some(class))
    };
    if is_root {
        return misuse(
            interp,
            "may not modify the definition namespace of the root classes",
        );
    }
    let (kind, written) = match *argv {
        [_, written] => (None, written),
        [_, kind, written] => (Some(kind), written),
        _ => return usage(interp, argv, "?kind? namespace"),
    };
    let side = match kind.map(|kind| NAMESPACE_KINDS.index_of_cmd(&obj_bytes(kind))) {
        None | Some(Ok(0)) => Side::Class,
        Some(Ok(_)) => Side::Object,
        Some(Err(error)) => return interp.report_cmd_error(error),
    };
    let written = obj_bytes(written);
    let namespace = if written.is_empty() {
        None
    } else {
        let found = outside(interp, |interp| {
            interp
                .resolve_namespace_name(&written)
                .ok_or_else(|| crate::cmd_namespace::ns_not_found(interp, &written))
        });
        match found {
            Ok(name) => Some(name),
            Err(code) => return code,
        }
    };
    if let Some(class) = interp.oo.borrow_mut().classes.get_mut(&class) {
        match side {
            Side::Class => class.class_def_ns = namespace,
            Side::Object => class.def_ns = namespace,
        }
    }
    done(interp)
}

/// `deletemethod name ?name ...?`.
fn define_deletion(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return usage(interp, argv, "name ?name ...?");
    }
    match target(interp, side) {
        Ok(target) => edit_methods::delete_methods(interp, &target, &argv[1..]),
        Err(code) => code,
    }
}

/// `renamemethod oldName newName`.
fn define_renaming(interp: &mut Interp, side: Side, argv: &[*mut TclObj]) -> Code {
    let &[_, from, to] = argv else {
        return usage(interp, argv, "oldName newName");
    };
    match target(interp, side) {
        Ok(target) => edit_methods::rename_method(interp, &target, from, to),
        Err(code) => code,
    }
}

type Definer = fn(&mut Interp, &[*mut TclObj]) -> Code;

/// Register the definition commands. Those of a later release than the
/// interpreter's are hidden by [`tcl_cmd_core::tcloo_define::command_exists`].
pub(super) fn register(interp: &mut Interp) {
    use Side::{Class, Object};
    const COMMANDS: &[(&str, Definer)] = &[
        ("oo::define", |i, a| oo_define(i, Class, a)),
        ("oo::objdefine", |i, a| oo_define(i, Object, a)),
        ("oo::UnknownDefinition", unknown_definition),
        ("oo::define::classmethod", helpers::def_classmethod),
        ("oo::define::constructor", define_constructor),
        ("oo::define::definitionnamespace", define_namespace),
        ("oo::define::deletemethod", |i, a| {
            define_deletion(i, Class, a)
        }),
        ("oo::define::destructor", define_destructor),
        ("oo::define::export", |i, a| {
            define_export(i, Class, a, true)
        }),
        ("oo::define::forward", |i, a| define_forward(i, Class, a)),
        ("oo::define::initialise", helpers::def_initialise),
        ("oo::define::initialize", helpers::def_initialise),
        ("oo::define::method", |i, a| define_method(i, Class, a)),
        ("oo::define::private", |i, a| define_private(i, Class, a)),
        ("oo::define::renamemethod", |i, a| {
            define_renaming(i, Class, a)
        }),
        ("oo::define::self", |i, a| define_self(i, Class, a)),
        ("oo::define::unexport", |i, a| {
            define_export(i, Class, a, false)
        }),
        ("oo::objdefine::class", define_class),
        ("oo::objdefine::deletemethod", |i, a| {
            define_deletion(i, Object, a)
        }),
        ("oo::objdefine::export", |i, a| {
            define_export(i, Object, a, true)
        }),
        ("oo::objdefine::forward", |i, a| {
            define_forward(i, Object, a)
        }),
        ("oo::objdefine::method", |i, a| define_method(i, Object, a)),
        ("oo::objdefine::private", |i, a| {
            define_private(i, Object, a)
        }),
        ("oo::objdefine::renamemethod", |i, a| {
            define_renaming(i, Object, a)
        }),
        ("oo::objdefine::self", |i, a| define_self(i, Object, a)),
        ("oo::objdefine::unexport", |i, a| {
            define_export(i, Object, a, false)
        }),
        (
            "oo::configuresupport::configurableclass::property",
            |i, a| prop_define(i, Class, a),
        ),
        (
            "oo::configuresupport::configurableclass::properties",
            |i, a| prop_define(i, Class, a),
        ),
        (
            "oo::configuresupport::configurableobject::property",
            |i, a| prop_define(i, Object, a),
        ),
        (
            "oo::configuresupport::configurableobject::properties",
            |i, a| prop_define(i, Object, a),
        ),
    ];
    for side in Side::BOTH {
        for namespace in [side.namespace(), side.configurable_namespace()] {
            interp.ensure_namespace(namespace.as_bytes());
        }
    }
    for &(name, command) in COMMANDS {
        interp.register_builtin(name.as_bytes(), command);
    }
    for side in Side::BOTH {
        let commands = interp.ensure_namespace(side.namespace().as_bytes());
        let configurable = interp.ensure_namespace(side.configurable_namespace().as_bytes());
        let mut namespaces = interp.namespaces_mut(super::NamespaceEvent::PathChanged);
        namespaces.set_unknown_handler(commands, b"::oo::UnknownDefinition");
        namespaces.set_path(configurable, vec![commands]);
    }
}
