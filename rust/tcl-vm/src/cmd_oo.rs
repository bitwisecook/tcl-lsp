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

//! `TclOO` for the bytecode VM.
//!
//! The object system the tree-walking WASM runtime already backs
//! (`runtime/rust/src/cmd_oo.rs`), ported to the VM's `Rc`-value / bytecode
//! model so `oo::class create C {…}`, method dispatch, inheritance (`next`),
//! `self`/`my`, constructors/destructors, and `oo::define`/`oo::objdefine` work
//! in the VM as they do under WASM and native tclsh 9.
//!
//! Design (mirrors the runtime, simplified where the VM's common-case parity
//! target allows):
//!
//! - Objects and classes are commands ([`Command::Object`](crate::command::Command::Object)),
//!   keyed into [`OoState`]. **Every class is also an object** (an instance of
//!   `::oo::class`): a class FQN appears in both `classes` and `objects`.
//! - A method runs as a proc activation in the object's private namespace
//!   (`::oo::ObjN`), with the declared instance variables linked in and an
//!   [`OoFrame`] pushed so `self`/`my`/`next` can consult the resolved method
//!   chain ([`Vm::oo_enter_method`](crate::interp::Vm)).
//! - Method resolution walks a keep-last linearisation (object mixins → the
//!   object → the class MRO), so a diamond defers a shared base until after
//!   everything deriving from it — the same order `next` follows.
//!
//! Names are stored canonically (no leading `::`, the VM's command-table
//! convention); [`display`] renders the `::`-qualified form used in results and
//! messages.

mod edit_methods;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use std::rc::Rc;
use tcl_syntax::mro::{MroError, tcloo_linearise};

use tcl_cmd_core::tcloo_slot::{Slot, SlotError, SlotOp, check_declared_variable};
use tcl_registry::commands::tcl::{
    InfoOoEnsembleKind, InfoOoMethodScope, InfoOoPropertiesOption, TclOoPropertyKind,
    TclOoPropertyOption, info_oo_method_options, info_oo_private_option, info_oo_subcommands,
    info_oo_unavailable, resolve_info_oo_properties_option, resolve_tcloo_property_kind,
    resolve_tcloo_property_option,
};
use tcl_runtime_api::{Code, Completion, OoId};

use crate::command::{Command, Param, ProcDef, lookup_error, parse_params};
use crate::interp::{CommandSidecarKey, Vm, err, err_wrong_args, ok};
use crate::value::Value;

/// A method (or constructor/destructor) body: a proc-like parameter list plus
/// an exact-object-namespace compiled body, and whether it is exported for public
/// (`$obj m`) dispatch. A class method has no single procedure namespace at
/// definition time, so compilation is deferred until an exact object-private
/// namespace is known. The cache is deliberately one bounded exact entry: an
/// object method is stable, while a shared class method recompiles when calls
/// move between object-private namespaces instead of retaining dead objects.
#[derive(Clone)]
struct Method {
    params: Vec<Param>,
    has_args: bool,
    compiled_body: Option<(String, crate::compiled::CompiledUnit)>,
    body_src: Value,
    body_location: Option<crate::cmd_frames::FrameOrigin>,
    /// `None` for an ordinary method; `Some(prefix)` for a `forward` (invoking
    /// the method evaluates `prefix args…`).
    forward: Option<Vec<Value>>,
    /// Default public visibility (from the name / definition flags). The
    /// per-class/object `exported`/`unexported` override sets take precedence.
    exported: bool,
}

/// The class facet of an entity: what its *instances* inherit.
#[derive(Clone, Default)]
struct Class {
    /// Superclass FQNs (canonical). Empty means `::oo::object`.
    supers: Vec<OoId>,
    methods: BTreeMap<String, Method>,
    constructor: Option<Method>,
    destructor: Option<Method>,
    /// Declared instance-variable names, auto-linked into method frames.
    variables: Vec<String>,
    /// TIP 500 private instance variables (`private variable`).
    ///
    /// Auto-linked into the frames of methods this class declares, but to a
    /// *mangled* storage name rather than the bare one, so two classes in one
    /// hierarchy may each declare `X` without sharing a slot. Hidden from the
    /// plain `info class variables`, reported by its `-private` form.
    private_variables: Vec<String>,
    mixins: Vec<OoId>,
    /// Filter method names applied to instances' method calls (`filter`).
    filters: Vec<String>,
    /// `export`/`unexport` overrides applied to instance methods.
    exported: BTreeSet<String>,
    unexported: BTreeSet<String>,
    /// TIP 558 property slots — the readable/writable property names declared
    /// on this class via `::oo::configuresupport::{readable,writable}properties`
    /// (a `BTreeSet` keeps them sorted and unique, as `info class properties`
    /// reports them).
    readable_properties: BTreeSet<String>,
    writable_properties: BTreeSet<String>,
    /// Set when the class was created by `oo::configurable` (TIP 558): enables
    /// the `property` definition command in its body and the `configure`
    /// instance method on its objects.
    configurable: bool,
}

/// What of an object went first.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Deletion {
    /// Its command, which then goes after the namespace's variables.
    Command,
    /// Its namespace: the command goes ahead of the variables.
    Namespace,
}

/// The object facet of an entity: its own (per-instance) state.
#[derive(Clone)]
struct Object {
    /// FQN of the object's class (canonical).
    class: OoId,
    /// The namespace holding this object's instance variables (canonical).
    ns: String,
    /// Monotonic id (`info object creationid`), stable across rename.
    creation_id: u64,
    /// Per-object methods (`oo::objdefine … method`), incl. class-side methods
    /// (`oo::define C self method`) since a class is an object too.
    methods: BTreeMap<String, Method>,
    variables: Vec<String>,
    /// TIP 500 per-object private instance variables
    /// (`oo::objdefine … private variable`). See `Class::private_variables`;
    /// here the declaring provider is the object itself.
    private_variables: Vec<String>,
    mixins: Vec<OoId>,
    exported: BTreeSet<String>,
    unexported: BTreeSet<String>,
    /// TIP 558 per-object property slots
    /// (`::oo::configuresupport::obj{readable,writable}properties`).
    readable_properties: BTreeSet<String>,
    writable_properties: BTreeSet<String>,
    /// Set once the destructor chain has started (re-entrancy guard).
    destroyed: bool,
    /// Set once its command or namespace goes: nothing starts that again.
    deletion: Option<Deletion>,
    /// Set once its destructor is done: its methods can't be called.
    torn_down: bool,
    /// The identities of its [`PRIVATE_COMMANDS`], which it outlives by none.
    private_commands: [Option<u64>; PRIVATE_COMMANDS.len()],
    /// Per-object filter method names (`oo::objdefine … filter`).
    filters: Vec<String>,
    /// Set while one of this object's filters runs, so the filter's own calls
    /// on the object are not re-filtered (C's `FILTER_HANDLING`).
    filter_handling: bool,
}

/// The methods `oo::object` defines in C.
const OBJECT_METHODS: &[&str] = &[
    "<cloned>", "destroy", "eval", "unknown", "variable", "varname",
];
/// The methods `oo::class` defines in C.
const CLASS_METHODS: &[&str] = &["create", "createWithNamespace", "new"];

/// One resolved step in a method-call chain: the providing entity plus which
/// facet (object-side per-instance method, or class-side instance method).
#[derive(Clone)]
struct Step {
    provider: OoId,
    is_object: bool,
    /// Set on a filter step: the filter it runs on behalf of.
    filter: Option<Rc<FilterTag>>,
    /// Set on every step of a chain built while one of the object's filters
    /// was running: the whole chain keeps filtering suppressed (C's
    /// `FILTER_HANDLING` call-chain flag).
    under_filter: bool,
}

/// Which classes a filter-collection pass takes declarations from: C walks a
/// class hierarchy twice, mixed-in classes first, so their filters run first.
#[derive(Clone, Copy)]
enum FilterPass {
    Any,
    Mixins,
    Plain,
}

/// The filter a filter step runs: its method name and the class or object
/// whose `filter` declaration put it in the chain (`self filter`).
struct FilterTag {
    name: String,
    declarer: OoId,
    declarer_is_object: bool,
}

impl Step {
    fn new(provider: OoId, is_object: bool) -> Self {
        Self {
            provider,
            is_object,
            filter: None,
            under_filter: false,
        }
    }

    /// The method this step runs: its filter's name, else the invoked one.
    fn method_name<'a>(&'a self, invoked: &'a str) -> &'a str {
        self.filter.as_ref().map_or(invoked, |f| f.name.as_str())
    }
}

/// What a running method's `self`/`my`/`next` operate on: the object, the
/// resolved chain of providers for the invoked method, the current index into
/// it, the public method name, and whether it was an external (`$obj m`) call.
pub(crate) struct OoFrame {
    object: OoId,
    chain: Vec<Step>,
    index: usize,
    /// The invoked method name (empty for a constructor, `<destructor>` for a
    /// destructor).
    method: String,
    external: bool,
    /// The object as the caller named it (`obj`, `::oo::Obj7`, …), reused by
    /// `my`/`next` to build a `wrong # args` usage that echoes the call site.
    invoked: String,
    /// The call frame the body runs in, `None` for a forward.
    pub(crate) frame_id: Option<u64>,
}

impl OoFrame {
    pub(crate) fn command_frame_owner(&self) -> crate::cmd_frames::FrameOwner {
        let step = &self.chain[self.index];
        let name = step.method_name(&self.method);
        let name = if name.is_empty() {
            "<constructor>"
        } else {
            name
        };
        crate::cmd_frames::FrameOwner::Method {
            name: name.to_owned(),
            declaring_key: if step.is_object { "object" } else { "class" },
            declaring: step.provider,
        }
    }
}

/// The current `oo::define`/`oo::objdefine` target and the call-frame level it
/// is active at (so a `method`/`variable` in a proc called from a body is not
/// mistaken for a definition directive).
enum DefTarget {
    Class(OoId),
    Object(OoId),
}

impl DefTarget {
    const fn new(is_class: bool, target: OoId) -> Self {
        if is_class {
            Self::Class(target)
        } else {
            Self::Object(target)
        }
    }
}

/// The whole object system's runtime state, held by the [`Vm`].
#[derive(Default)]
pub(crate) struct OoState {
    classes: BTreeMap<OoId, Class>,
    objects: BTreeMap<OoId, Object>,
    /// The object that owns each instance namespace.
    namespace_owners: HashMap<String, OoId>,
    /// Current Tcl-facing command spelling, indexed one-way by stable token.
    names: BTreeMap<OoId, String>,
    /// Private command-table key, also one-way from the stable token. It is
    /// opaque and is never rendered or parsed as a Tcl name.
    command_keys: BTreeMap<OoId, CommandSidecarKey>,
    object_root: Option<OoId>,
    class_root: Option<OoId>,
    configurable_root: Option<OoId>,
    /// Monotonic counter for creation ids.
    counter: u64,
    /// The `::oo::ObjN` namespaces given out so far.
    object_namespaces: u64,
    /// Active method invocations (innermost last) — drives `self`/`my`/`next`.
    pub(crate) call_stack: Vec<OoFrame>,
    /// Non-zero while a `private { … }` definition block is being evaluated,
    /// so `variable` and `method` inside it declare privately (TIP 500).
    pub(crate) private_depth: usize,
    /// Active definition targets (innermost last), each tagged with its level.
    def_stack: Vec<DefScope>,
}

/// The per-flow OO execution stacks — the subset of [`OoState`] that a coroutine
/// owns and that is swapped in/out on suspend/resume (the class/object
/// registries stay shared). Mirrors `runtime/rust/src/cmd_oo.rs`'s `OoExec`.
#[derive(Default)]
pub(crate) struct OoExec {
    call_stack: Vec<OoFrame>,
    def_stack: Vec<DefScope>,
    private_depth: usize,
}

struct DefScope {
    target: DefTarget,
    level: usize,
    /// The words of the call ahead of a definition command given in it.
    command: Option<String>,
    inline_command: Option<(Rc<crate::cmd_frames::CommandFrame>, usize)>,
}

impl Object {
    fn new(class: OoId, ns: String, creation_id: u64) -> Self {
        Self {
            class,
            ns,
            creation_id,
            methods: BTreeMap::new(),
            variables: Vec::new(),
            private_variables: Vec::new(),
            mixins: Vec::new(),
            exported: BTreeSet::new(),
            unexported: BTreeSet::new(),
            readable_properties: BTreeSet::new(),
            writable_properties: BTreeSet::new(),
            destroyed: false,
            deletion: None,
            torn_down: false,
            private_commands: [None; PRIVATE_COMMANDS.len()],
            filters: Vec::new(),
            filter_handling: false,
        }
    }
}

impl OoState {
    fn allocate(&mut self, name: String) -> OoId {
        let id = OoId(self.counter);
        self.counter += 1;
        self.names.insert(id, name);
        id
    }

    fn insert_object(&mut self, id: OoId, object: Object) {
        self.namespace_owners.insert(object.ns.clone(), id);
        self.objects.insert(id, object);
    }

    fn name(&self, id: OoId) -> &str {
        self.names.get(&id).map_or("", String::as_str)
    }

    /// Exchange this interpreter's live OO execution stacks with `e` — one half
    /// of a coroutine context switch. The registries are shared and untouched.
    pub(crate) fn swap_exec(&mut self, e: &mut OoExec) {
        std::mem::swap(&mut self.call_stack, &mut e.call_stack);
        std::mem::swap(&mut self.def_stack, &mut e.def_stack);
        std::mem::swap(&mut self.private_depth, &mut e.private_depth);
    }
}

/// Render a canonical FQN in display (`::`-qualified) form.
fn display(canonical: &str) -> String {
    format!("::{canonical}")
}

/// Resolve a class *reference* (`superclass`, `mixin`, `nextto`, `info … isa`)
/// to its canonical class key, honouring command-style scoping: an absolute
/// `::a::b` name as-is, else the current namespace then the global one. Unlike
/// [`Vm::qualify_name`] this does not blindly prepend the current namespace —
/// inside a method the current namespace is the object's private one, where the
/// class does not live.
fn resolve_object(vm: &Vm, name: &str) -> Option<OoId> {
    match vm.lookup_command(name) {
        Some(Command::Object(id)) if vm.oo.objects.contains_key(&id) => Some(id),
        _ => None,
    }
}

fn resolve_class(vm: &Vm, name: &str) -> Option<OoId> {
    let id = resolve_object(vm, name)?;
    vm.oo.classes.contains_key(&id).then_some(id)
}

fn display_oo(vm: &Vm, id: OoId) -> String {
    match vm.oo.name(id) {
        // A deleted object, in a method that still runs.
        "" => String::new(),
        name => display(name),
    }
}

/// The current name of an object, empty once it is destroyed.
pub(crate) fn live_display_name(vm: &Vm, id: OoId) -> String {
    vm.oo.names.get(&id).map_or_default(|name| display(name))
}

/// A method is exported by default iff its name begins with an ASCII lowercase
/// letter (C's `TclOO` visibility default: `alpha` is public, `Cap`/`_priv` are
/// not).
fn exported_by_default(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
}

/// Format a sorted method-name set as `must be a, b or c` — `TclOO`'s own list
/// style, which drops the Oxford comma `Tcl_GetIndexFromObj` keeps. The rule
/// lives in `tcl_cmd_core::prefix::tcloo_choice_list_bytes`; this is the
/// `String` adapter over it.
fn oxford_or(names: &BTreeSet<String>) -> String {
    let v: Vec<&str> = names.iter().map(String::as_str).collect();
    String::from_utf8_lossy(&tcl_cmd_core::prefix::tcloo_choice_list_bytes(&v)).into_owned()
}

pub(crate) fn register(vm: &mut Vm) {
    // Definition-body commands: global builtins that consult the active
    // definition target. Outside a body they error (or, for `variable`, fall
    // back to the ordinary command).
    vm.register("oo::define", cmd_oo_define);
    vm.register("oo::objdefine", cmd_oo_objdefine);
    vm.register("oo::copy", cmd_oo_copy);
    vm.register("method", |v, a| def_body_cmd(v, "method", a));
    vm.register("constructor", |v, a| def_body_cmd(v, "constructor", a));
    vm.register("destructor", |v, a| def_body_cmd(v, "destructor", a));
    vm.register("superclass", |v, a| def_body_cmd(v, "superclass", a));
    vm.register("export", |v, a| def_body_cmd(v, "export", a));
    vm.register("unexport", |v, a| def_body_cmd(v, "unexport", a));
    vm.register("mixin", |v, a| def_body_cmd(v, "mixin", a));
    vm.register("forward", |v, a| def_body_cmd(v, "forward", a));
    vm.register("filter", |v, a| def_body_cmd(v, "filter", a));
    vm.register("deletemethod", |v, a| def_body_cmd(v, "deletemethod", a));
    vm.register("renamemethod", |v, a| def_body_cmd(v, "renamemethod", a));
    // The method-context commands. tclsh exposes these only inside a method
    // body; the VM registers them globally but each reports the tclsh
    // `invalid command name "…"` when invoked with no active method (the call
    // stack is empty), so top-level use matches (`oo-1.x`).
    vm.register("self", cmd_self);
    vm.register("next", cmd_next);
    vm.register("nextto", cmd_nextto);
    // TIP 558 property slots — the low-level readable/writable property setters
    // used inside `oo::define` / `oo::objdefine` bodies. `(obj, writable)`:
    // `obj` targets the per-object slot (`obj*properties`), else the class slot.
    vm.register("::oo::configuresupport::readableproperties", |v, a| {
        property_slot(v, a, false, false)
    });
    vm.register("::oo::configuresupport::writableproperties", |v, a| {
        property_slot(v, a, false, true)
    });
    vm.register("::oo::configuresupport::objreadableproperties", |v, a| {
        property_slot(v, a, true, false)
    });
    vm.register("::oo::configuresupport::objwritableproperties", |v, a| {
        property_slot(v, a, true, true)
    });
    // TIP 558 configurable layer: the `property` definition command (valid only
    // inside a configurable class's `oo::define`/`oo::objdefine` body) and the
    // `private` prefix that forwards to it (and the other def commands).
    vm.register("property", cmd_property);
    vm.register("private", cmd_private);
    bootstrap(vm);
}

/// A TIP 558 property slot (`::oo::configuresupport::{obj,}{readable,writable}properties`).
///
/// Callable only inside an `oo::define`/`oo::objdefine` body; applies a slot
/// operation to the target's readable or writable property set. Supported ops
/// are `-set` (replace, also the default for bare names), `-append`, `-remove`,
/// and `-clear`; every op keeps the set sorted and duplicate-free.
fn property_slot(vm: &mut Vm, args: &[Value], obj: bool, writable: bool) -> Completion<Value> {
    let Some((is_class, target)) = active_target(vm) else {
        return err("this command can only be called from within the body of a definition");
    };
    let (op, names): (String, &[Value]) = match args.split_first() {
        Some((first, rest)) if first.to_str().starts_with('-') => {
            (first.to_str().to_string(), rest)
        }
        _ => ("-set".to_owned(), args),
    };
    let new_names: Vec<String> = names.iter().map(|v| v.to_str().to_string()).collect();

    // Resolve the target set: the per-object slot writes the object facet, the
    // class slot writes the class facet (a class is also an object).
    let set = if obj || !is_class {
        vm.oo
            .objects
            .get_mut(&target)
            .map(|o| slot_of_obj(o, writable))
    } else {
        vm.oo
            .classes
            .get_mut(&target)
            .map(|c| slot_of_class(c, writable))
    };
    let Some(set) = set else {
        return err(format!(
            "{} does not refer to an object",
            display_oo(vm, target)
        ));
    };
    match op.as_str() {
        "-set" => {
            set.clear();
            set.extend(new_names);
        }
        "-append" => set.extend(new_names),
        "-remove" => {
            for n in &new_names {
                set.remove(n);
            }
        }
        "-clear" => set.clear(),
        other => return err(format!("unsupported slot operation \"{other}\"")),
    }
    ok(Value::empty())
}

fn slot_of_class(c: &mut Class, writable: bool) -> &mut BTreeSet<String> {
    if writable {
        &mut c.writable_properties
    } else {
        &mut c.readable_properties
    }
}

fn slot_of_obj(o: &mut Object, writable: bool) -> &mut BTreeSet<String> {
    if writable {
        &mut o.writable_properties
    } else {
        &mut o.readable_properties
    }
}

// TIP 558 configurable layer: the `property` definition command, `private`
// prefix, and the `configure` instance method.

/// Build an `ERROR` completion carrying an explicit `-errorcode` list (the
/// `Tcl_GetIndexFromObj` / `TclOO` tags the `ooProp-4.x` tests check).
fn err_code(message: impl Into<String>, code: &[&str]) -> Completion<Value> {
    let ec = Value::list(
        code.iter()
            .map(|w| Value::string((*w).to_string()))
            .collect(),
    );
    let opts = Value::list(vec![Value::string("-errorcode"), ec]);
    Completion::new(Code::Error, Value::string(message.into()), opts)
}

/// The readable (`writable == false`) or writable property names visible to
/// `configure` on `obj_key`: the union of the object's own slots and every
/// class slot along its MRO (`info object properties -all`), sorted & unique.
fn configure_props(vm: &Vm, obj_key: OoId, writable: bool) -> Vec<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for step in vm.oo.object_precedence(obj_key) {
        if step.is_object {
            if let Some(o) = vm.oo.objects.get(&step.provider) {
                names.extend(slot_ref_obj(o, writable).iter().cloned());
            }
        } else if let Some(c) = vm.oo.classes.get(&step.provider) {
            names.extend(slot_ref_class(c, writable).iter().cloned());
        }
    }
    names.into_iter().collect()
}

/// `property name ?-kind K? ?-get body? ?-set body? …` inside a configurable
/// class's (or its object's) definition body. Each spec is a property name
/// followed by its options; options bind to the preceding name.
fn cmd_property(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // Only a configurable definition target exposes `property`; anywhere else it
    // is simply not a command (C keeps it in the configurable define namespace).
    let Some((is_class, target)) = active_target(vm) else {
        return err("invalid command name \"property\"");
    };
    let allowed = if is_class {
        // The class must itself have been built by `oo::configurable` (a plain
        // subclass of a configurable class does *not* inherit the command).
        vm.oo.classes.get(&target).is_some_and(|c| c.configurable)
    } else {
        vm.oo.object_is_configurable(target)
    };
    if !allowed {
        return err("invalid command name \"property\"");
    }
    define_properties(vm, is_class, target, args)
}

/// `private <def-command> …` — for `property`, the accessors are already
/// private; for the other definition commands, force unexported visibility.
fn cmd_private(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((verb, rest)) = args.split_first() else {
        return ok(Value::empty());
    };
    // TIP 500 block form: a lone argument is a definition *script*, not a
    // command name, so `private {variable X}` declares X privately. Raise the
    // private depth for its evaluation; `variable` and `method` inside consult
    // it. The depth is restored on every path, including an error unwinding
    // out of the script.
    if rest.is_empty() {
        vm.oo.private_depth += 1;
        let result = match vm.eval_source(&verb.to_str()) {
            Ok(c) if c.code == Code::Return => ok(c.result),
            Ok(c) => c,
            Err(e) => err(e.message),
        };
        vm.oo.private_depth = vm.oo.private_depth.saturating_sub(1);
        return result;
    }
    match verb.to_str().as_ref() {
        "property" => cmd_property(vm, rest),
        "method" => {
            let mut v = vec![Value::string("-private")];
            v.extend_from_slice(rest);
            def_body_cmd(vm, "method", &v)
        }
        // `private variable` is not the ordinary declaration with a visibility
        // flag: it declares into a separate set whose storage is mangled per
        // declaring provider (TIP 500), so it cannot route through the generic
        // definition-command switch the way the method forms do.
        "variable" => def_private_variable(vm, rest),
        other => def_body_cmd(vm, other, rest),
    }
}

/// Parse and apply a `property` argument sequence to `target`.
fn define_properties(
    vm: &mut Vm,
    is_class: bool,
    target: OoId,
    args: &[Value],
) -> Completion<Value> {
    let mut i = 0;
    while i < args.len() {
        let name = args[i].to_str().to_string();
        if let Err(e) = validate_prop_name(&name) {
            return e;
        }
        i += 1;
        let mut kind = TclOoPropertyKind::ReadWrite;
        let mut getter: Option<Value> = None;
        let mut setter: Option<Value> = None;
        // Options bind to the preceding name; a bare word (property names cannot
        // begin with `-`) starts the next spec.
        while i < args.len() && args[i].to_str().starts_with('-') {
            let opt = args[i].to_str().to_string();
            i += 1;
            match resolve_tcloo_property_option(opt.as_bytes()) {
                Ok(TclOoPropertyOption::Kind) => {
                    let Some(v) = args.get(i) else {
                        return err_code(
                            "missing kind value to go with -kind option",
                            &["TCL", "WRONGARGS"],
                        );
                    };
                    kind = match resolve_tcloo_property_kind(v.to_str().as_bytes()) {
                        Ok(k) => k,
                        Err(message) => {
                            return err_code(
                                String::from_utf8_lossy(&message).into_owned(),
                                &["TCL", "LOOKUP", "INDEX", "kind", &v.to_str()],
                            );
                        }
                    };
                    i += 1;
                }
                Ok(TclOoPropertyOption::Get) => {
                    let Some(v) = args.get(i) else {
                        return err_code(
                            "missing body to go with -get option",
                            &["TCL", "WRONGARGS"],
                        );
                    };
                    getter = Some(v.clone());
                    i += 1;
                }
                Ok(TclOoPropertyOption::Set) => {
                    let Some(v) = args.get(i) else {
                        return err_code(
                            "missing body to go with -set option",
                            &["TCL", "WRONGARGS"],
                        );
                    };
                    setter = Some(v.clone());
                    i += 1;
                }
                Err(message) => {
                    return err_code(
                        String::from_utf8_lossy(&message).into_owned(),
                        &["TCL", "LOOKUP", "INDEX", "option", &opt],
                    );
                }
            }
        }
        if let Err(e) = apply_property(vm, is_class, target, &name, kind, getter, setter) {
            return e;
        }
    }
    ok(Value::empty())
}

/// Validate a property name (must be a plain word, no leading `-`, no namespace
/// separators or parentheses). Errors are tagged `TCL OO PROPERTY_FORMAT`.
fn validate_prop_name(name: &str) -> Result<(), Completion<Value>> {
    let fail = |why: &str| {
        Err(err_code(
            format!("bad property name \"{name}\": {why}"),
            &["TCL", "OO", "PROPERTY_FORMAT"],
        ))
    };
    if name.starts_with('-') {
        return fail("must not begin with -");
    }
    if name.is_empty() || name.chars().any(char::is_whitespace) {
        return fail("must be a simple word");
    }
    if name.contains("::") {
        return fail("must not contain namespace separators");
    }
    if name.contains(['(', ')']) {
        return fail("must not contain parentheses");
    }
    Ok(())
}

/// Install property `name` on `target` (fully replacing any prior definition of
/// the same name): recompute its slot membership from `kind`, and (re)install or
/// clear its custom `<ReadProp-name>` / `<WriteProp-name>` accessor methods.
fn apply_property(
    vm: &mut Vm,
    is_class: bool,
    target: OoId,
    name: &str,
    kind: TclOoPropertyKind,
    getter: Option<Value>,
    setter: Option<Value>,
) -> Result<(), Completion<Value>> {
    let dashed = format!("-{name}");
    let (readable, writable) = match kind {
        TclOoPropertyKind::Readable => (true, false),
        TclOoPropertyKind::Writable => (false, true),
        TclOoPropertyKind::ReadWrite => (true, true),
    };
    let read_method = format!("<ReadProp-{name}>");
    let write_method = format!("<WriteProp-{name}>");
    let get_m = match getter {
        Some(body) => Some(build_method("", &body, false)?),
        None => None,
    };
    let set_m = match setter {
        Some(body) => Some(build_method("value", &body, false)?),
        None => None,
    };
    let apply = |methods: &mut BTreeMap<String, Method>,
                 rset: &mut BTreeSet<String>,
                 wset: &mut BTreeSet<String>| {
        rset.remove(&dashed);
        wset.remove(&dashed);
        if readable {
            rset.insert(dashed.clone());
        }
        if writable {
            wset.insert(dashed.clone());
        }
        match get_m {
            Some(m) => {
                methods.insert(read_method.clone(), m);
            }
            None => {
                methods.remove(&read_method);
            }
        }
        match set_m {
            Some(m) => {
                methods.insert(write_method.clone(), m);
            }
            None => {
                methods.remove(&write_method);
            }
        }
    };
    if is_class {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            let Class {
                methods,
                readable_properties,
                writable_properties,
                ..
            } = c;
            apply(methods, readable_properties, writable_properties);
        }
    } else if let Some(o) = vm.oo.objects.get_mut(&target) {
        let Object {
            methods,
            readable_properties,
            writable_properties,
            ..
        } = o;
        apply(methods, readable_properties, writable_properties);
    }
    Ok(())
}

/// The `configure` instance method of a configurable object. Forms:
/// `configure` (list every readable property as `-name value`), `configure
/// -name` (read one), `configure -name value …` (write pairs).
fn configure_method(vm: &mut Vm, obj_key: OoId, args: &[Value]) -> Completion<Value> {
    match args.len() {
        0 => {
            let mut out = Vec::new();
            for dashed in configure_props(vm, obj_key, false) {
                let val = match read_property(vm, obj_key, &dashed) {
                    Ok(v) => v,
                    Err(e) => return e,
                };
                out.push(Value::string(dashed));
                out.push(val);
            }
            ok(Value::list(out))
        }
        1 => {
            let dashed = match gate_property(vm, obj_key, &args[0].to_str(), false) {
                Ok(name) => name,
                Err(e) => return e,
            };
            match read_property(vm, obj_key, &dashed) {
                Ok(v) => ok(v),
                Err(e) => e,
            }
        }
        n if n % 2 == 0 => {
            let mut i = 0;
            while i < n {
                let dashed = match gate_property(vm, obj_key, &args[i].to_str(), true) {
                    Ok(name) => name,
                    Err(e) => return e,
                };
                if let Err(e) = write_property(vm, obj_key, &dashed, args[i + 1].clone()) {
                    return e;
                }
                i += 2;
            }
            ok(Value::empty())
        }
        _ => err_code(
            format!(
                "wrong # args: should be \"{} configure ?-option value ...?\"",
                display_oo(vm, obj_key)
            ),
            &["TCL", "WRONGARGS"],
        ),
    }
}

/// Resolve `dashed` to a property valid for the requested access, producing
/// the `bad`/`ambiguous property`/`is write only`/`is read only` errors
/// otherwise.
///
/// C's `oo::configuresupport` reaches this through
/// `tcl::prefix match -message property`, so an abbreviation resolves
/// (`-ye` → `-yellow`) and a word prefixing several — `""` and a lone `-`
/// included — is `ambiguous property`. The resolved *canonical* name is what
/// the accessor then reads or writes.
fn gate_property(
    vm: &Vm,
    obj_key: OoId,
    dashed: &str,
    for_write: bool,
) -> Result<String, Completion<Value>> {
    let wanted = configure_props(vm, obj_key, for_write);
    let miss = match tcl_cmd_core::prefix::OptionTable::abbreviating("property", &wanted)
        .index_of(dashed.as_bytes())
    {
        Ok(index) => return Ok(wanted[index].clone()),
        Err(message) => message,
    };
    // Present but in the opposite slot → a directionality error.
    let other = configure_props(vm, obj_key, !for_write);
    if tcl_cmd_core::prefix::OptionTable::abbreviating("property", &other)
        .index_of(dashed.as_bytes())
        .is_ok()
    {
        let why = if for_write { "read only" } else { "write only" };
        return Err(err(format!("property \"{dashed}\" is {why}")));
    }
    Err(err_code(
        String::from_utf8_lossy(&miss).into_owned(),
        &["TCL", "LOOKUP", "INDEX", "property", dashed],
    ))
}

/// Read property `dashed` from `obj_key`: invoke its `<ReadProp-name>` accessor
/// if one is defined, else read the backing instance variable directly.
fn read_property(vm: &mut Vm, obj_key: OoId, dashed: &str) -> Result<Value, Completion<Value>> {
    let name = dashed.strip_prefix('-').unwrap_or(dashed).to_string();
    let accessor = format!("<ReadProp-{name}>");
    if method_resolves(vm, obj_key, &accessor) {
        let invoked = display_oo(vm, obj_key);
        let comp = oo_invoke(vm, obj_key, &accessor, &[], false, &invoked);
        let comp = vm.settle_native_invoke(comp);
        return accessor_result(comp, dashed, false);
    }
    // Default getter: read the instance variable in the object's namespace.
    let ns = vm.oo.objects.get(&obj_key).map(|o| o.ns.clone());
    let Some(ns) = ns else {
        return Err(err(format!(
            "invalid command name \"{}\"",
            display_oo(vm, obj_key)
        )));
    };
    match vm.get_var(&format!("::{ns}::{name}")) {
        Some(v) => Ok(v),
        None => Err(err(format!("can't read \"{name}\": no such variable"))),
    }
}

/// Write `value` to property `dashed` on `obj_key`: invoke its `<WriteProp-name>`
/// accessor if defined, else set the backing instance variable directly.
fn write_property(
    vm: &mut Vm,
    obj_key: OoId,
    dashed: &str,
    value: Value,
) -> Result<(), Completion<Value>> {
    let name = dashed.strip_prefix('-').unwrap_or(dashed).to_string();
    let accessor = format!("<WriteProp-{name}>");
    if method_resolves(vm, obj_key, &accessor) {
        let invoked = display_oo(vm, obj_key);
        let comp = oo_invoke(vm, obj_key, &accessor, &[value], false, &invoked);
        let comp = vm.settle_native_invoke(comp);
        accessor_result(comp, dashed, true)?;
        return Ok(());
    }
    let ns = vm.oo.objects.get(&obj_key).map(|o| o.ns.clone());
    let Some(ns) = ns else {
        return Err(err(format!(
            "invalid command name \"{}\"",
            display_oo(vm, obj_key)
        )));
    };
    vm.set_var(&format!("::{ns}::{name}"), value)
}

/// Map a custom accessor's completion into a value (or propagate its error).
/// A `break`/`continue` from the accessor body becomes the `TclOO` diagnostic
/// `property {getter,setter} for -name did a {break,continue}`; other non-ok
/// codes (errors, `return -level N`) propagate unchanged.
fn accessor_result(
    comp: Completion<Value>,
    dashed: &str,
    is_set: bool,
) -> Result<Value, Completion<Value>> {
    match comp.code {
        Code::Ok => Ok(comp.result),
        Code::Break | Code::Continue => {
            let role = if is_set { "setter" } else { "getter" };
            let verb = if comp.code == Code::Break {
                "break"
            } else {
                "continue"
            };
            Err(err(format!("property {role} for {dashed} did a {verb}")))
        }
        // A residual `return -level N` (N>1 in the body) or an error propagates
        // unchanged, so `configure` transparently forwards it to its caller.
        _ => Err(comp),
    }
}

/// Whether `method` resolves on `obj_key` (any provider along its precedence
/// chain), without invoking it — used to detect custom property accessors.
fn method_resolves(vm: &Vm, obj_key: OoId, method: &str) -> bool {
    vm.oo
        .object_precedence(obj_key)
        .iter()
        .any(|s| vm.oo.step_method(s, method).is_some())
}

/// Seed the two root classes `::oo::object` and `::oo::class`. Each is a class,
/// an object (instance of `::oo::class`), and a command.
fn bootstrap(vm: &mut Vm) {
    // TclOO is compiled into the VM, so — like C Tcl's core at startup — provide
    // the `tcl::oo` package and seed the `::oo` version variables. Without the
    // package the `package require tcl::oo` at the top of every `oo*` test file
    // (and any real TclOO script) aborts with `can't find package tcl::oo`.
    vm.provide_package("tcl::oo", "1.3.1");
    vm.declare_namespace("::oo");
    write_versions(vm);

    let object_root = vm.oo.allocate("oo::object".to_string());
    let class_root = vm.oo.allocate("oo::class".to_string());
    vm.oo.object_root = Some(object_root);
    vm.oo.class_root = Some(class_root);
    for (root, root_id) in [("oo::object", object_root), ("oo::class", class_root)] {
        vm.oo.classes.insert(root_id, Class::default());
        vm.oo.insert_object(
            root_id,
            Object::new(class_root, root.to_string(), root_id.0),
        );
        let command_key = vm.register_command(root, Command::Object(root_id));
        vm.oo
            .command_keys
            .insert(root_id, CommandSidecarKey::visible(command_key));
        // Engine-installed, not script-created: the registry dates these
        // (TCL86_PLUS) and the availability gate must honour that.
        vm.declare_registry_object_root(root);
    }
    // `::oo::class` hides its own `new`.
    if let Some(class) = vm.oo.objects.get_mut(&class_root) {
        class.unexported.insert("new".to_owned());
    }
    // `oo::object`'s only super is nothing (it is the root); `oo::class` extends
    // `oo::object`.
    if let Some(c) = vm.oo.classes.get_mut(&class_root) {
        c.supers = vec![object_root];
    }

    // `oo::configurable` (TIP 558): a metaclass (subclass of `oo::class`, so
    // `oo::configurable create C {…}` builds a *class*) whose `configurable`
    // flag propagates to the classes it creates — enabling their `property`
    // definition command and their instances' `configure` method.
    let configurable_root = vm.oo.allocate("oo::configurable".to_string());
    vm.oo.configurable_root = Some(configurable_root);
    vm.oo.classes.insert(
        configurable_root,
        Class {
            supers: vec![class_root],
            ..Class::default()
        },
    );
    vm.oo.insert_object(
        configurable_root,
        Object::new(
            class_root,
            "oo::configurable".to_string(),
            configurable_root.0,
        ),
    );
    vm.declare_namespace("oo::configurable");
    let command_key = vm.register_command("oo::configurable", Command::Object(configurable_root));
    vm.oo
        .command_keys
        .insert(configurable_root, CommandSidecarKey::visible(command_key));
    // TIP 558 is Tcl 9.0: real tclsh 8.6.16 has no `oo::configurable`.
    vm.declare_registry_object_root("oo::configurable");
}

// Dispatch entry (called from the engine for a `Command::Object`).

/// Dispatch `argv` against the object/class `key` (canonical). `invoked` is the
/// word the command was called under (for the `wrong # args` usage).
pub(crate) fn oo_dispatch(
    vm: &mut Vm,
    key: OoId,
    invoked: &str,
    argv: &[Value],
) -> Completion<Value> {
    let Some((method, rest)) = argv.split_first() else {
        return vm.raise_arity_error(tcl_registry::usage::ArityError::new(
            vec![invoked.to_owned()],
            "method ?arg ...?",
        ));
    };
    oo_invoke(vm, key, &method.to_str(), rest, true, invoked)
}

// Object / class creation.

/// The factory built-ins of a class: `create objectName ?arg…?`, `new ?arg…?`
/// and `createWithNamespace objectName namespaceName ?arg…?`. `head` is the
/// words that reached it, ahead of `args`.
fn factory(
    vm: &mut Vm,
    class_key: OoId,
    method: &str,
    head: &[Value],
    args: &[Value],
) -> Completion<Value> {
    let named = match method {
        "new" => 0,
        "create" => 1,
        _ => 2,
    };
    if args.len() < named {
        let operands = if named == 1 {
            "objectName ?arg ...?"
        } else {
            "objectName namespaceName ?arg ...?"
        };
        return err_wrong_args(&format!("{} {operands}", words_text(head)));
    }
    let (new_names, rest) = args.split_at(named);
    let mut head = head.to_vec();
    head.extend_from_slice(new_names);
    if let Some(empty) = new_names.iter().position(|name| name.to_str().is_empty()) {
        let what = if empty == 0 { "object" } else { "namespace" };
        return err_code(
            format!("{what} name must not be empty"),
            &["TCL", "OO", "EMPTY_NAME"],
        );
    }
    // An object's instance namespace is a fresh `::oo::ObjN` whatever namespace
    // the call runs in, and names an anonymous object.
    let object_name = new_names.first().map(|name| name.to_str().to_string());
    if let Some(name) = &object_name
        && vm.lookup_command(&vm.qualify_name(name)).is_some()
    {
        return name_taken(name);
    }
    let namespace = match new_names.get(1) {
        Some(written) => {
            let written = written.to_str();
            if live_namespace(vm, &written) {
                return err_code(
                    format!("can't create namespace \"{written}\": already exists"),
                    &["TCL", "OPERATION", "NAMESPACE", "CREATEEXISTING"],
                );
            }
            vm.oo.object_namespaces += 1;
            vm.namespace_display_for_written(&written)
        }
        None => fresh_obj_name(vm),
    };
    let object_name = object_name.unwrap_or_else(|| format!("::{namespace}"));
    oo_new(vm, class_key, &object_name, &namespace, rest, &head)
}

/// The next object's instance namespace, which also names an anonymous object.
fn fresh_obj_name(vm: &mut Vm) -> String {
    loop {
        let number = vm.runtime_version().first_tcloo_object() + vm.oo.object_namespaces;
        vm.oo.object_namespaces += 1;
        let name = format!("oo::Obj{number}");
        if vm
            .namespace_token_for_written(&format!("::{name}"))
            .is_none()
        {
            return name;
        }
    }
}

/// `words` as a usage message writes them.
fn words_text(words: &[Value]) -> String {
    let words: Vec<_> = words.iter().map(Value::to_str).collect();
    words.join(" ")
}

/// Create object `obj_key` as an instance of `class_key`, run its constructor
/// chain, and register its command. On a constructor error the half-built
/// object is torn down and the error re-raised.
fn oo_new(
    vm: &mut Vm,
    class_key: OoId,
    obj_key: &str,
    obj_ns: &str,
    ctor_args: &[Value],
    ctor_head: &[Value],
) -> Completion<Value> {
    let object_id = install_object(vm, class_key, obj_key, obj_ns);
    // Constructor chain: classes in the linearisation with a constructor,
    // most-derived first.
    let chain = vm.oo.impl_chain(&vm.oo.class_linear_of(class_key), "");
    if !chain.is_empty() {
        let res = run_step(
            vm,
            object_id,
            &chain,
            0,
            String::new(),
            ctor_args,
            false,
            display_oo(vm, object_id),
            ctor_head,
        );
        return after_method(vm, res, AfterMethod::Constructed(object_id));
    }
    ok(Value::string(display_oo(vm, object_id)))
}

/// Add an instance of `class_key`, a class itself where that is a metaclass,
/// with its command `obj_key` and its namespace `obj_ns`.
fn install_object(vm: &mut Vm, class_key: OoId, obj_key: &str, obj_ns: &str) -> OoId {
    let creation_id = vm.runtime_version().first_tcloo_object() + vm.oo.object_namespaces - 1;
    let display_name = vm.namespace_display_for_written(obj_key);
    let object_id = vm.oo.allocate(display_name);
    vm.declare_namespace(obj_ns);
    vm.oo.insert_object(
        object_id,
        Object::new(class_key, obj_ns.to_owned(), creation_id),
    );
    let lineage = vm.oo.class_linear_of(class_key);
    let descends = |root: Option<OoId>| lineage.iter().any(|step| Some(step.provider) == root);
    let configurable = descends(vm.oo.configurable_root);
    if descends(vm.oo.class_root) {
        vm.oo.classes.insert(
            object_id,
            Class {
                // Its metaclass makes it configurable, unlike its superclasses.
                configurable,
                ..Class::default()
            },
        );
    }
    let command_key = vm.register_written_command(obj_key, Command::Object(object_id));
    vm.oo
        .command_keys
        .insert(object_id, CommandSidecarKey::visible(command_key));
    register_private_commands(vm, object_id, obj_ns);
    object_id
}

/// `oo::copy sourceName ?targetName? ?targetNamespace?`.
fn cmd_oo_copy(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (source, name, namespace) = match args {
        [source] => (source, None, None),
        [source, name] => (source, Some(name), None),
        [source, name, namespace] => (source, Some(name), Some(namespace)),
        _ => return err_wrong_args("oo::copy sourceName ?targetName? ?targetNamespace?"),
    };
    let written = source.to_str();
    let Some(source) = resolve_object(vm, &written) else {
        return not_an_object(&written);
    };
    if Some(source) == vm.oo.class_root {
        return err_code(
            "may not clone the class of classes",
            &["TCL", "OO", "CLONING_CLASS"],
        );
    }
    let given = |word: Option<&Value>| word.map(Value::to_str).filter(|word| !word.is_empty());
    let name = given(name);
    if let Some(name) = &name
        && vm.lookup_command(&vm.qualify_name(name)).is_some()
    {
        return name_taken(name);
    }
    let namespace = match given(namespace) {
        Some(written) => {
            if live_namespace(vm, &written) {
                return err(format!("{written} refers to an existing namespace"));
            }
            vm.oo.object_namespaces += 1;
            vm.namespace_display_for_written(&written)
        }
        None => fresh_obj_name(vm),
    };
    let name = name.map_or_else(|| format!("::{namespace}"), |name| name.to_string());
    let original = vm.oo.objects[&source].clone();
    let copy = install_object(vm, original.class, &name, &namespace);
    let object = vm.oo.objects.get_mut(&copy).expect("just installed");
    let (ns, creation_id) = (std::mem::take(&mut object.ns), object.creation_id);
    *object = Object {
        ns,
        creation_id,
        destroyed: false,
        deletion: None,
        filter_handling: false,
        ..original
    };
    if let Some(class) = vm.oo.classes.get(&source).cloned() {
        vm.oo.classes.insert(copy, class);
        count_class_delegate(vm);
    }
    let argument = Value::string(display_oo(vm, source));
    let invoked = display_oo(vm, copy);
    let cloned = oo_invoke(vm, copy, "<cloned>", &[argument], false, &invoked);
    let cloned = vm.settle_native_invoke(cloned);
    AfterMethod::Copied(copy).settle(vm, cloned)
}

fn name_taken(name: &str) -> Completion<Value> {
    err_code(
        format!("can't create object \"{name}\": command already exists with that name"),
        &["TCL", "OO", "OVERWRITE_OBJECT"],
    )
}

fn live_namespace(vm: &Vm, written: &str) -> bool {
    vm.namespace_token_for_written(written)
        .is_some_and(|id| tcl_runtime_api::Namespaces::namespace_is_live(vm, id))
}

/// A class takes a further object number from 9.0, for its delegate.
fn count_class_delegate(vm: &mut Vm) {
    vm.oo.object_namespaces += vm.runtime_version().tcloo_objects_per_class() - 1;
}

/// What a method call's caller does with its completion.
enum AfterMethod {
    /// Put back whether the object runs one of its filters.
    Filtering(OoId, bool),
    /// The constructor's: the object's name, or its removal after a failure.
    Constructed(OoId),
    /// `<cloned>`'s: the copy's name, or its removal after a failure.
    Copied(OoId),
    /// The destructor's: the object's removal.
    Destroyed(OoId),
    /// The forward's: an argument-count error names the words of the call in
    /// place of the forward's own, whose number is given.
    Forwarded(Vec<String>, usize),
}

impl AfterMethod {
    fn settle(self, vm: &mut Vm, c: Completion<Value>) -> Completion<Value> {
        let failed = !c.code.is_ok() && c.code != Code::Return;
        match self {
            Self::Filtering(object, was) => {
                if let Some(object) = vm.oo.objects.get_mut(&object) {
                    object.filter_handling = was;
                }
                c
            }
            Self::Constructed(object) | Self::Copied(object) if failed => {
                if matches!(self, Self::Copied(_)) && c.code == Code::Error {
                    vm.seed_error_info_frame(
                        &c.result.to_str(),
                        "\n    (while performing post-copy callback)",
                    );
                }
                vm.keeping_error_trace(|vm| {
                    let _ = vm.take_error_info();
                    destroy_in_background(vm, object, Deletion::Command);
                    ((), true)
                });
                c
            }
            Self::Constructed(object) if !vm.oo.objects.contains_key(&object) => err_code(
                "object deleted in constructor".to_owned(),
                &["TCL", "OO", "STILLBORN"],
            ),
            Self::Constructed(object) | Self::Copied(object) => {
                ok(Value::string(display_oo(vm, object)))
            }
            Self::Destroyed(object) => {
                teardown(vm, object);
                if failed { c } else { ok(c.result) }
            }
            Self::Forwarded(words, inserted) => vm.redirected_answer(words, inserted, c),
        }
    }
}

/// How a method's activation ends: its context is popped, then its callers'
/// work done, innermost first.
#[derive(Default)]
pub(crate) struct MethodExit {
    /// The object's namespace was entered for a forward's target.
    forward: bool,
    /// The method's context is gone already: a `tailcall` ended it.
    replaced: bool,
    /// The frames above the one that called the method that ran this one with
    /// `next`, set aside meanwhile.
    callee: Option<Box<crate::interp::LevelShift>>,
    after: Vec<AfterMethod>,
}

impl MethodExit {
    pub(crate) fn forward() -> Self {
        Self {
            forward: true,
            ..Self::default()
        }
    }

    /// Go back to the frame of the method that ran this one with `next`, once
    /// this one's own is gone and before the call is logged there.
    pub(crate) fn leave_callee(&mut self, vm: &mut Vm) {
        if let Some(shift) = self.callee.take() {
            vm.leave_level(*shift);
        }
    }

    /// End a method that issued a `tailcall`, leaving what waits for the
    /// result of the command that replaces it.
    pub(crate) fn pass_on(self, vm: &mut Vm) -> Option<Self> {
        vm.oo.call_stack.pop();
        let (filters, after): (Vec<_>, Vec<_>) = self.after.into_iter().partition(|after| {
            matches!(
                after,
                AfterMethod::Filtering(..) | AfterMethod::Forwarded(..)
            )
        });
        for filter in filters {
            let _ = filter.settle(vm, ok(Value::empty()));
        }
        (!after.is_empty() || self.callee.is_some()).then_some(Self {
            replaced: true,
            callee: self.callee,
            after,
            ..Self::default()
        })
    }

    pub(crate) fn settle(mut self, vm: &mut Vm, c: Completion<Value>) -> Completion<Value> {
        if self.forward {
            vm.pop_ns();
        }
        if !self.replaced {
            vm.oo.call_stack.pop();
        }
        self.leave_callee(vm);
        self.after
            .into_iter()
            .fold(c, |c, after| after.settle(vm, c))
    }
}

/// Do `after` once the method call that returned `c` completes: now, unless
/// it left an activation to run.
fn after_method(vm: &mut Vm, c: Completion<Value>, after: AfterMethod) -> Completion<Value> {
    match vm.pending_method_exit() {
        Some(exit) => {
            exit.after.push(after);
            c
        }
        None => after.settle(vm, c),
    }
}

// Method resolution + execution.

impl OoState {
    /// Build the `(supers, mixins)` maps `tcloo_linearise` consumes from the
    /// live class registry, injecting `oo::object` as the implicit root of any
    /// class with no declared superclass (mirroring `TclOO`, where every class
    /// ultimately derives from `oo::object`).
    fn linearise_maps(&self) -> (HashMap<OoId, Vec<OoId>>, HashMap<OoId, Vec<OoId>>) {
        let mut supers = HashMap::with_capacity(self.classes.len());
        let mut mixins = HashMap::with_capacity(self.classes.len());
        for (name, c) in &self.classes {
            supers.insert(*name, self.superclasses(*name));
            mixins.insert(*name, c.mixins.clone());
        }
        (supers, mixins)
    }

    /// Whether a definition that `object` follows declares the variable `name`.
    fn declares_variable(&self, object: OoId, name: &str) -> bool {
        self.object_precedence(object).iter().any(|step| {
            let declared = if step.is_object {
                self.objects.get(&step.provider).map(|o| &o.variables)
            } else {
                self.classes.get(&step.provider).map(|c| &c.variables)
            };
            declared.is_some_and(|names| names.iter().any(|declared| declared == name))
        })
    }

    /// The direct superclasses of `class`, the root one where it declares none.
    fn superclasses(&self, class: OoId) -> Vec<OoId> {
        let declared = self
            .classes
            .get(&class)
            .map_or_default(|c| c.supers.clone());
        if declared.is_empty() && Some(class) != self.object_root {
            return self.object_root.into_iter().collect();
        }
        declared
    }

    /// The class-side linearisation, delegated to the compiler's faithful
    /// `TclOO` algorithm ([`tcloo_linearise`]: the two-pass mixin/super split with
    /// late-placement dedup from `tclOOCall.c`, correct for nested mixins and
    /// diamonds where a naive per-class DFS is not). Used for constructor /
    /// destructor chains and `info class properties -all`.
    fn class_linear_of(&self, class_key: OoId) -> Vec<Step> {
        let (supers, mixins) = self.linearise_maps();
        class_steps(tcloo_linearise(&class_key, &supers, &mixins), class_key)
    }

    /// The full method-search precedence for an object: its per-object mixins
    /// (each linearised as a class), then the object's own methods, then its
    /// class MRO — keep-last deduped so a shared class defers to its
    /// most-derived position.
    fn object_precedence(&self, obj_key: OoId) -> Vec<Step> {
        let Some(obj) = self.objects.get(&obj_key) else {
            return Vec::new();
        };
        let (supers, mixins) = self.linearise_maps();
        let mut out: Vec<Step> = Vec::new();
        for mx in &obj.mixins {
            out.extend(class_steps(tcloo_linearise(mx, &supers, &mixins), *mx));
        }
        out.push(Step::new(obj_key, true));
        out.extend(class_steps(
            tcloo_linearise(&obj.class, &supers, &mixins),
            obj.class,
        ));
        keep_last(&out)
    }

    /// The `Method` a step provides for `name`, if any.
    fn step_method(&self, step: &Step, name: &str) -> Option<Method> {
        if step.is_object {
            self.objects.get(&step.provider)?.methods.get(name).cloned()
        } else {
            self.classes.get(&step.provider)?.methods.get(name).cloned()
        }
    }

    /// Whether `step` is one of the built-in methods `oo::object` and
    /// `oo::class` define in C, the terminus of that method's chain (`next`
    /// from an override reaches it, and a filter wraps it).
    fn is_terminus(&self, step: &Step, name: &str) -> bool {
        if step.is_object || self.step_method(step, name).is_some() {
            return false;
        }
        let provider = Some(step.provider);
        (provider == self.object_root && OBJECT_METHODS.contains(&name))
            // The empty name is the constructor's.
            || (provider == self.class_root && (CLASS_METHODS.contains(&name) || name.is_empty()))
    }

    /// `chain` behind the object's active filters, or, while one of its
    /// filters runs, marked so that the whole chain stays unfiltered.
    fn with_filters(&self, obj_key: OoId, precedence: &[Step], chain: Vec<Step>) -> Vec<Step> {
        if self
            .objects
            .get(&obj_key)
            .is_some_and(|o| o.filter_handling)
        {
            return chain
                .into_iter()
                .map(|s| Step {
                    under_filter: true,
                    ..s
                })
                .collect();
        }
        let mut full = self.filter_steps(obj_key, precedence);
        full.extend(chain);
        full
    }

    /// The implementations of `name` along `precedence`, most specific first.
    fn impl_chain(&self, precedence: &[Step], name: &str) -> Vec<Step> {
        precedence
            .iter()
            .filter(|s| {
                let constructs = |c: &Class| c.constructor.is_some();
                self.step_method(s, name).is_some()
                    || self.is_terminus(s, name)
                    || (name.is_empty() && self.classes.get(&s.provider).is_some_and(constructs))
            })
            .cloned()
            .collect()
    }

    /// The filter steps wrapping a call on `obj_key`: each distinct filter name
    /// (object mixins' filters, the object's own, then its class hierarchy's,
    /// mixed-in classes ahead of plain ones), expanded into the
    /// implementations of that name along `precedence`.
    fn filter_steps(&self, obj_key: OoId, precedence: &[Step]) -> Vec<Step> {
        let Some(obj) = self.objects.get(&obj_key) else {
            return Vec::new();
        };
        if obj.filter_handling {
            return Vec::new();
        }
        let mut names: Vec<(String, OoId, bool)> = Vec::new();
        let mut seen = BTreeSet::new();
        for mx in &obj.mixins {
            self.class_filters(*mx, FilterPass::Any, true, &mut names, &mut seen);
        }
        for f in &obj.filters {
            if !names.iter().any(|(n, ..)| n == f) {
                names.push((f.clone(), obj_key, true));
            }
        }
        for pass in [FilterPass::Mixins, FilterPass::Plain] {
            seen.clear();
            self.class_filters(obj.class, pass, false, &mut names, &mut seen);
        }
        self.steps_of_filters(names, precedence)
    }

    /// The filter steps a call on an instance of `class` always has.
    fn class_filter_steps(&self, class: OoId, precedence: &[Step]) -> Vec<Step> {
        let mut names = Vec::new();
        for pass in [FilterPass::Mixins, FilterPass::Plain] {
            self.class_filters(class, pass, false, &mut names, &mut BTreeSet::new());
        }
        self.steps_of_filters(names, precedence)
    }

    /// The implementations along `precedence` of each filter in `names`, given
    /// with its declarer and whether that is an object.
    fn steps_of_filters(&self, names: Vec<(String, OoId, bool)>, precedence: &[Step]) -> Vec<Step> {
        let mut out = Vec::new();
        for (name, declarer, declarer_is_object) in names {
            let tag = Rc::new(FilterTag {
                name,
                declarer,
                declarer_is_object,
            });
            for s in precedence {
                if self.step_method(s, &tag.name).is_some() {
                    out.push(Step {
                        filter: Some(Rc::clone(&tag)),
                        ..s.clone()
                    });
                }
            }
        }
        out
    }

    /// `AddClassFiltersToCallContext`: `cls`'s mixins, its own filters when
    /// `pass` admits a class reached `via_mixin`, then its superclasses.
    fn class_filters(
        &self,
        cls: OoId,
        pass: FilterPass,
        via_mixin: bool,
        names: &mut Vec<(String, OoId, bool)>,
        seen: &mut BTreeSet<(OoId, bool)>,
    ) {
        if !seen.insert((cls, via_mixin)) {
            return;
        }
        let Some(c) = self.classes.get(&cls) else {
            return;
        };
        for mx in &c.mixins {
            self.class_filters(*mx, pass, true, names, seen);
        }
        let admitted = match pass {
            FilterPass::Any => true,
            FilterPass::Mixins => via_mixin,
            FilterPass::Plain => !via_mixin,
        };
        if admitted {
            for f in &c.filters {
                if !names.iter().any(|(n, ..)| n == f) {
                    names.push((f.clone(), cls, false));
                }
            }
        }
        let root = self
            .object_root
            .filter(|r| c.supers.is_empty() && *r != cls);
        for s in c.supers.iter().copied().chain(root) {
            self.class_filters(s, pass, via_mixin, names, seen);
        }
    }

    /// Whether a public call of `name` on `obj_key` finds it exported: the
    /// first entity along `precedence` that says anything of the name decides.
    fn exported(&self, precedence: &[Step], name: &str) -> bool {
        precedence
            .iter()
            .find_map(|step| self.step_exported(step, name))
            .unwrap_or(false)
    }

    /// What `step` says of the export state of `name`, its `export` and
    /// `unexport` overrides ahead of its method's own.
    fn step_exported(&self, step: &Step, name: &str) -> Option<bool> {
        let (exported, unexported, methods) = if step.is_object {
            let o = self.objects.get(&step.provider)?;
            (&o.exported, &o.unexported, &o.methods)
        } else {
            let c = self.classes.get(&step.provider)?;
            (&c.exported, &c.unexported, &c.methods)
        };
        if unexported.contains(name) {
            Some(false)
        } else if exported.contains(name) {
            Some(true)
        } else if let Some(method) = methods.get(name) {
            Some(method.exported)
        } else {
            self.is_terminus(step, name)
                .then_some(matches!(name, "destroy" | "create" | "new"))
        }
    }

    fn visible_methods(
        &self,
        obj_key: OoId,
        precedence: &[Step],
        internal: bool,
    ) -> BTreeSet<String> {
        let declared = precedence
            .iter()
            .flat_map(|step| self.declared_methods(step));
        let mut names: BTreeSet<String> = declared.collect();
        names.retain(|name| internal || self.exported(precedence, name));
        // A configurable object also exposes the public `configure` method.
        if self.object_is_configurable(obj_key) {
            names.insert("configure".to_string());
        }
        names
    }

    /// The methods `step` declares, built-in ones included.
    fn declared_methods(&self, step: &Step) -> BTreeSet<String> {
        let methods = if step.is_object {
            self.objects.get(&step.provider).map(|o| &o.methods)
        } else {
            self.classes.get(&step.provider).map(|c| &c.methods)
        };
        let builtin = match Some(step.provider) {
            _ if step.is_object => &[],
            root if root == self.object_root => OBJECT_METHODS,
            root if root == self.class_root => CLASS_METHODS,
            _ => &[],
        };
        let builtin = builtin.iter().map(|name| (*name).to_owned());
        methods
            .into_iter()
            .flat_map(BTreeMap::keys)
            .cloned()
            .chain(builtin)
            .collect()
    }
}

/// Map a [`tcloo_linearise`] result into class-facet [`Step`]s, degrading to the
/// class itself when linearisation fails (a superclass cycle involving it, or a
/// pathological depth `tcloo_linearise` refuses to expand).
fn class_steps(chain: Result<Vec<OoId>, MroError>, fallback: OoId) -> Vec<Step> {
    match chain {
        Ok(classes) => classes.into_iter().map(|c| Step::new(c, false)).collect(),
        Err(_) => vec![Step::new(fallback, false)],
    }
}

/// Keep-last dedup of a step list on `(provider, is_object)`: each entry
/// survives only at its last position (deferring shared bases past their
/// descendants), preserving order otherwise.
fn keep_last(steps: &[Step]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        let later = steps[i + 1..]
            .iter()
            .any(|t| t.provider == s.provider && t.is_object == s.is_object);
        if !later {
            out.push(s.clone());
        }
    }
    out
}

/// Invoke `method` on object `obj_key`. `external` is a public `$obj m` call
/// (export-enforced); `false` is a `my m` internal call.
fn oo_invoke(
    vm: &mut Vm,
    obj_key: OoId,
    method: &str,
    args: &[Value],
    external: bool,
    invoked: &str,
) -> Completion<Value> {
    if !vm.oo.objects.contains_key(&obj_key) {
        return crate::command::command_lookup_error(invoked);
    }
    if vm.oo.objects.get(&obj_key).is_some_and(|o| o.torn_down) {
        return lookup_error(
            format!(
                "impossible to invoke method \"{method}\": no defined method or unknown method"
            ),
            "METHOD",
            method,
        );
    }
    let precedence = vm.oo.object_precedence(obj_key);
    let chain = vm.oo.impl_chain(&precedence, method);
    let reachable = !chain.is_empty() && (!external || vm.oo.exported(&precedence, method));
    // `configure` with no user override is TIP 558's property accessor.
    if chain.is_empty() && method == "configure" && vm.oo.object_is_configurable(obj_key) {
        return configure_method(vm, obj_key, args);
    }
    let mut head = vec![Value::string(invoked)];
    let (chain, method, args) = if reachable {
        head.push(Value::string(method));
        (chain, method, args.to_vec())
    } else {
        // A miss (or an unexported method called publicly) goes to the object's
        // `unknown` method, with the method name prepended to the arguments.
        // The `unknown` chain is reached whatever its export state, and always
        // ends in `oo::object`'s built-in, which raises the unknown-method error.
        let mut uargs = Vec::with_capacity(args.len() + 1);
        uargs.push(Value::string(method));
        uargs.extend_from_slice(args);
        (vm.oo.impl_chain(&precedence, "unknown"), "unknown", uargs)
    };
    let full = vm.oo.with_filters(obj_key, &precedence, chain);
    run_step(
        vm,
        obj_key,
        &full,
        0,
        method.to_string(),
        &args,
        external,
        invoked.to_string(),
        &head,
    )
}

/// The `unknown method "X": must be …` error (or "no visible methods").
fn unknown_method(vm: &Vm, obj_key: OoId, method: &str, external: bool) -> Completion<Value> {
    let precedence = vm.oo.object_precedence(obj_key);
    let names = vm.oo.visible_methods(obj_key, &precedence, !external);
    let message = if names.is_empty() {
        format!(
            "object \"{}\" has no visible methods",
            display_oo(vm, obj_key)
        )
    } else {
        format!("unknown method \"{method}\": must be {}", oxford_or(&names))
    };
    lookup_error(message, "METHOD", method)
}

/// Execute step `index` of `chain` on `obj_key`, for the invoked `method`
/// (empty = constructor, `<destructor>` = destructor). Pushes an [`OoFrame`] so
/// `self`/`next` see the chain. `head` is the words of the call ahead of `args`.
///
/// A method or forward is left prepared for the caller to push
/// ([`Vm::oo_enter_method`]): the command that called it hands it to the
/// trampoline, and a caller that needs its result runs it
/// ([`Vm::settle_native_invoke`]). Work to do on its completion goes through
/// [`after_method`].
#[allow(clippy::too_many_arguments)] // A method activation genuinely carries this context.
fn run_step(
    vm: &mut Vm,
    obj_key: OoId,
    chain: &[Step],
    index: usize,
    method: String,
    args: &[Value],
    external: bool,
    invoked: String,
    head: &[Value],
) -> Completion<Value> {
    if vm.oo.call_stack.len() >= vm.recursion_limit() {
        return err("too many nested evaluations (infinite loop?)");
    }
    let filtering = chain[index].filter.is_some() || chain[index].under_filter;
    let was_filtering = vm
        .oo
        .objects
        .get_mut(&obj_key)
        .map(|o| std::mem::replace(&mut o.filter_handling, filtering));
    let result = run_step_inner(
        vm, obj_key, chain, index, method, args, external, invoked, head,
    );
    match was_filtering {
        Some(was) => after_method(vm, result, AfterMethod::Filtering(obj_key, was)),
        None => result,
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // A method activation genuinely carries this context and persistence seam.
fn run_step_inner(
    vm: &mut Vm,
    obj_key: OoId,
    chain: &[Step],
    index: usize,
    method: String,
    args: &[Value],
    external: bool,
    invoked: String,
    head: &[Value],
) -> Completion<Value> {
    let step = chain[index].clone();
    // Resolve the method body for this step.
    let m = if method.is_empty() {
        vm.oo
            .classes
            .get(&step.provider)
            .and_then(|c| c.constructor.clone())
    } else if method == "<destructor>" {
        vm.oo
            .classes
            .get(&step.provider)
            .and_then(|c| c.destructor.clone())
    } else {
        vm.oo.step_method(&step, step.method_name(&method))
    };
    let Some(m) = m else {
        let frame = OoFrame {
            object: obj_key,
            chain: chain.to_vec(),
            index,
            method,
            external,
            invoked,
            frame_id: None,
        };
        return run_terminus(vm, frame, args, head);
    };
    let impl_name = step.method_name(&method).to_string();

    // A forward: evaluate `prefix args…` with the OBJECT's namespace current,
    // so the target resolves object-ns → global exactly as C TclOO does —
    // never in the dispatch site's namespace (tclsh 8.6.16 / 9.0.4-pinned:
    // `$obj fw` called from a namespace that has its own same-named proc
    // still dispatches the global target).
    if let Some(prefix) = &m.forward {
        let mut words: Vec<Value> = prefix.clone();
        words.extend_from_slice(args);
        let ns = vm.oo.objects.get(&obj_key).map(|o| o.ns.clone());
        let frame = OoFrame {
            object: obj_key,
            chain: chain.to_vec(),
            index,
            method: method.clone(),
            external,
            invoked: invoked.clone(),
            frame_id: None,
        };
        vm.oo.call_stack.push(frame);
        vm.push_ns(ns.unwrap_or_default());
        let source = head.iter().map(|word| word.to_str().to_string()).collect();
        vm.oo_enter_forward(words);
        return after_method(
            vm,
            ok(Value::empty()),
            AfterMethod::Forwarded(source, prefix.len()),
        );
    }

    let obj_ns = vm.oo.objects.get(&obj_key).map_or_default(|o| o.ns.clone());
    // Instance variables to auto-link belong to the method's declaring
    // provider. An object-defined method sees the object's declarations; a
    // class-defined method sees that class's declarations.
    let mut decl: Vec<String> = Vec::new();
    let mut private_decl: Vec<String> = Vec::new();
    if step.is_object {
        if let Some(o) = vm.oo.objects.get(&step.provider) {
            decl.extend(o.variables.iter().cloned());
            private_decl.extend(o.private_variables.iter().cloned());
        }
    } else if let Some(c) = vm.oo.classes.get(&step.provider) {
        decl.extend(c.variables.iter().cloned());
        private_decl.extend(c.private_variables.iter().cloned());
    }
    // A class is an object too, so the declaring provider's creation id is in
    // `objects` either way; it names the private storage slot below.
    let provider_creation_id = vm
        .oo
        .objects
        .get(&step.provider)
        .map_or(0, |o| o.creation_id);
    // TclOO's automatic instance-variable resolver yields to a method formal of
    // the same name. Explicit `my variable x` still reaches the ordinary link
    // installer and reports the collision.
    let shadowed = |v: &String| m.params.iter().any(|param| param.name == *v);
    // Privates first: a same-named public declaration must not displace the
    // declaring provider's mangled mapping.
    let mut link_vars: Vec<(String, String)> = Vec::new();
    for v in private_decl {
        if shadowed(&v) || link_vars.iter().any(|(l, _)| *l == v) {
            continue;
        }
        let storage = format!(
            "{obj_ns}::{}",
            private_storage_name(provider_creation_id, &v)
        );
        link_vars.push((v, storage));
    }
    for v in decl {
        if shadowed(&v) || link_vars.iter().any(|(l, _)| *l == v) {
            continue;
        }
        let storage = format!("{obj_ns}::{v}");
        link_vars.push((v, storage));
    }

    let body = match &m.compiled_body {
        Some((namespace, body)) if namespace == &obj_ns => body.clone(),
        _ => match vm.prepare_procedure_body(None, &m.params, &obj_ns, &m.body_src.to_str()) {
            Ok(body) => body,
            Err(error) => return crate::command::completion_from_tcl_error(error),
        },
    };
    let ns_id = vm.definition_namespace_token(&obj_ns);
    let proc = ProcDef {
        identity: Rc::default(),
        name: format!("{obj_ns}::{impl_name}"),
        command_ns_id: ns_id,
        simple_name: impl_name.clone(),
        namespace: obj_ns.clone(),
        ns_id,
        params: m.params.clone(),
        has_args: m.has_args,
        body,
        body_src: m.body_src.clone(),
        body_location: m.body_location.clone(),
        usage_name: Some(words_text(head)),
        call_identity: Some(head.iter().chain(args).cloned().collect()),
        lambda_term: None,
    };
    // Refresh through the shared proc owner, then persist the replacement on
    // its defining facet.  Recompiling on every method call after a profile
    // switch is both wasteful and makes the class cache lie about its body.
    let proc = match vm.ensure_proc_traced(Rc::new(proc)) {
        Ok(proc) => proc,
        Err(error) => return crate::command::completion_from_tcl_error(error),
    };
    let cache_is_current = m.compiled_body.as_ref().is_some_and(|(namespace, cached)| {
        namespace == &obj_ns
            && Rc::ptr_eq(&proc.body.asm, &cached.asm)
            && proc.body.command_epoch == cached.command_epoch
            && proc.body.profile_generation == cached.profile_generation
            && proc.body.compiler == cached.compiler
    });
    if !cache_is_current {
        let mut refreshed = m.clone();
        refreshed.compiled_body = Some((obj_ns, proc.body.clone()));
        if method.is_empty() {
            if let Some(class) = vm.oo.classes.get_mut(&step.provider) {
                class.constructor = Some(refreshed);
            }
        } else if method == "<destructor>" {
            if let Some(class) = vm.oo.classes.get_mut(&step.provider) {
                class.destructor = Some(refreshed);
            }
        } else if step.is_object {
            if let Some(object) = vm.oo.objects.get_mut(&step.provider) {
                object.methods.insert(impl_name, refreshed);
            }
        } else if let Some(class) = vm.oo.classes.get_mut(&step.provider) {
            class.methods.insert(impl_name, refreshed);
        }
    }
    let frame = OoFrame {
        object: obj_key,
        chain: chain.to_vec(),
        index,
        method,
        external,
        invoked,
        frame_id: None,
    };
    vm.oo_enter_method(&proc, args, &link_vars, frame)
}

/// A built-in method of `oo::object` or `oo::class`, reached at the end of
/// its chain, by the words `head` ahead of `args`.
fn run_terminus(vm: &mut Vm, frame: OoFrame, args: &[Value], head: &[Value]) -> Completion<Value> {
    let obj_key = frame.object;
    let external = frame.external;
    if !vm.oo.is_terminus(&frame.chain[frame.index], &frame.method) {
        return err("no such method");
    }
    let Some(object) = vm.oo.objects.get(&obj_key) else {
        return crate::command::command_lookup_error(&display_oo(vm, obj_key));
    };
    let ns = object.ns.clone();
    let wrong_args = |operands: &str| {
        let head = words_text(head);
        err_wrong_args(format!("{head} {operands}").trim_end())
    };
    match (frame.method.as_str(), args) {
        ("destroy", []) => oo_destroy(vm, obj_key),
        ("destroy", _) => wrong_args(""),
        ("variable", _) => link_variables(vm, &ns, args),
        ("varname", [name]) => {
            let storage = frame_storage_name(vm, &ns, &name.to_str());
            ok(Value::string(display(&storage)))
        }
        ("varname", _) => wrong_args("varName"),
        ("eval", []) => wrong_args("arg ?arg ...?"),
        ("eval", _) => {
            let name = if external {
                display_oo(vm, obj_key)
            } else {
                "my".to_owned()
            };
            eval_in_object(vm, &ns, &name, frame, head, args)
        }
        ("unknown", [missing, ..]) => unknown_method(vm, obj_key, &missing.to_str(), external),
        ("unknown", []) => wrong_args("method ?arg ...?"),
        ("<cloned>", [source]) => clone_namespace(vm, &ns, source),
        ("<cloned>", _) => wrong_args("originObject"),
        ("", [] | [_]) => class_constructor(vm, obj_key, args.first()),
        ("", _) => wrong_args("?definitionScript?"),
        (factory_method, _) => factory(vm, obj_key, factory_method, head, args),
    }
}

/// `oo::object`'s `<cloned>`: copy the procedures and variables of `source`'s
/// namespace to `ns`.
fn clone_namespace(vm: &mut Vm, ns: &str, source: &Value) -> Completion<Value> {
    const BODY: &str = r"
        set from [info object namespace $originObject]
        foreach p [info procs ${from}::*] {
            set args {}
            foreach a [info args $p] {
                lappend args [if {[info default $p $a d]} {list $a $d} {list $a}]
            }
            proc [namespace tail $p] $args [info body $p]
        }
        foreach v [info vars ${from}::*] {
            upvar 0 $v vOrigin
            namespace upvar [namespace current] [namespace tail $v] vNew
            if {[array exists vOrigin]} {
                array set vNew [array get vOrigin]
            } elseif {[info exists vOrigin]} {
                set vNew $vOrigin
            }
        }";
    let lambda = Value::list(vec![
        Value::string("originObject"),
        Value::string(BODY),
        Value::string(display(ns)),
    ]);
    let words = Value::list(vec![Value::string("::apply"), lambda, source.clone()]);
    match vm.eval_source(&words.to_str()) {
        Ok(completion) if completion.code.is_ok() => ok(Value::empty()),
        Ok(completion) => completion,
        Err(error) => crate::command::completion_from_tcl_error(error),
    }
}

/// `my variable name…`: link the object's variables into the calling frame.
fn link_variables(vm: &mut Vm, ns: &str, names: &[Value]) -> Completion<Value> {
    for name in names {
        let name = name.to_str();
        if name.contains("::") {
            return err(format!(
                "variable name \"{name}\" illegal: must not contain namespace separator"
            ));
        }
        let key = frame_storage_name(vm, ns, &name);
        let in_current = key.strip_prefix(ns).and_then(|k| k.strip_prefix("::"));
        let storage = match in_current {
            // Relative, which finds a deleted namespace that still runs.
            Some(relative) if vm.current_ns() == ns => relative.to_owned(),
            _ => display(&key),
        };
        if let Err(error) = vm.link_namespace_variable(&name, &storage) {
            return crate::command::upvar_link_error(error, &storage, &name);
        }
    }
    ok(Value::empty())
}

/// `my eval arg ?arg…?`: run a script in a namespace frame of the object, never
/// in the calling procedure's frame, with `frame` as its method context. An
/// error names the object as `name`.
fn eval_in_object(
    vm: &mut Vm,
    ns: &str,
    name: &str,
    frame: OoFrame,
    head: &[Value],
    args: &[Value],
) -> Completion<Value> {
    let body = if let [single] = args {
        single.to_str().to_string()
    } else {
        let texts: Vec<_> = args.iter().map(Value::to_str).collect();
        tcl_cmd_core::list::concat_strings(texts.iter().map(|text| &**text))
    };
    let evaluation = vm.script_evaluation_for("eval", args);
    let location = match args {
        [body] => vm.literal_body_location(body),
        _ => None,
    };
    vm.oo.call_stack.push(frame);
    let result = crate::cmd_namespace::eval_in_ns(
        vm,
        crate::cmd_namespace::ScriptLabel::Method(format!("in \"{name} eval\" script")),
        &display(ns),
        &body,
        evaluation,
        head.iter().chain(args).cloned().collect(),
        location,
    );
    if vm.pending_method_exit().is_some() {
        let id = vm.current_frame_id();
        if let Some(frame) = vm.oo.call_stack.last_mut() {
            frame.frame_id = id;
        }
    }
    result
}

// self / my / next / nextto

/// The `my` of one object, a command of its namespace.
struct ObjectMy(OoId);

impl crate::command::NativeCommand for ObjectMy {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        call_my(vm, self.0, args)
    }
}

/// The `myclass` of one object (9.0): the `my` of its class.
struct ObjectMyClass(OoId);

impl crate::command::NativeCommand for ObjectMyClass {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        match vm.oo.objects.get(&self.0).map(|object| object.class) {
            Some(class) => call_my(vm, class, args),
            None => crate::command::command_lookup_error("myclass"),
        }
    }
}

/// The commands every object's namespace gets.
pub(crate) const PRIVATE_COMMANDS: [&str; 2] = ["my", "myclass"];

/// Set `::oo::version` and `::oo::patchlevel`, once `TclOO` is installed.
pub(crate) fn write_versions(vm: &mut Vm) {
    let installed = live_namespace(vm, "::oo");
    let versions = vm.runtime_version().tcloo_versions();
    if let Some((version, patchlevel)) = versions.filter(|_| installed) {
        let _ = vm.set_var("::oo::version", Value::string(version));
        let _ = vm.set_var("::oo::patchlevel", Value::string(patchlevel));
    }
}

/// Whether `key` names one of [`PRIVATE_COMMANDS`] in an object's namespace.
pub(crate) fn is_private_command(vm: &Vm, key: &str) -> bool {
    key.rsplit_once("::").is_some_and(|(namespace, name)| {
        PRIVATE_COMMANDS.contains(&name) && vm.oo.namespace_owners.contains_key(namespace)
    })
}

fn register_private_commands(vm: &mut Vm, object: OoId, namespace: &str) {
    let namespace = display(namespace);
    let my = Command::Native(Rc::new(ObjectMy(object)));
    let my = vm.register_written_command(&format!("{namespace}::my"), my);
    let mut generations = [vm.command_generation(&my), None];
    if vm.runtime_version().tcloo_objects_per_class() > 1 {
        let myclass = Command::Native(Rc::new(ObjectMyClass(object)));
        let myclass = vm.register_written_command(&format!("{namespace}::myclass"), myclass);
        generations[1] = vm.command_generation(&myclass);
    }
    if let Some(object) = vm.oo.objects.get_mut(&object) {
        object.private_commands = generations;
    }
}

/// Delete those private commands of an object that a script has moved out of
/// its namespace `ns`; the others go with the namespace.
fn delete_moved_private_commands(vm: &mut Vm, object: OoId, ns: &str) {
    let Some(generations) = vm.oo.objects.get(&object).map(|o| o.private_commands) else {
        return;
    };
    for (name, generation) in PRIVATE_COMMANDS.iter().zip(generations) {
        if let Some(generation) = generation
            && vm.command_generation(&format!("{ns}::{name}")) != Some(generation)
        {
            vm.delete_command_of_generation(generation);
        }
    }
}

fn call_my(vm: &mut Vm, obj: OoId, args: &[Value]) -> Completion<Value> {
    let Some((method, rest)) = args.split_first() else {
        return err("wrong # args: should be \"my method ?arg ...?\"");
    };
    let method = method.to_str().to_string();
    oo_invoke(vm, obj, &method, rest, false, "my")
}

/// The object a method frame reports as `self` — its command name (C's
/// `TclOOObjectName`).
fn frame_object_name(vm: &Vm, fr: &OoFrame) -> Value {
    Value::string(display_oo(vm, fr.object))
}

/// The running method's object as `self` / `self object` reports it — `None`
/// outside a method. The `tclooSelf` opcode's core.
pub(crate) fn current_object_name(vm: &Vm) -> Option<Value> {
    active_method(vm).map(|frame| frame_object_name(vm, frame))
}

/// Whether a method invocation is running — the context `self`/`next`/`nextto`
/// (and their opcodes) need.
pub(crate) fn in_method(vm: &Vm) -> bool {
    active_method(vm).is_some()
}

/// The running method as `errorInfo` names it (C's `CommonMethErrorHandler`):
/// the object or class that declares it, and what it is.
pub(crate) fn method_frame_text(vm: &Vm) -> String {
    let Some(frame) = vm.oo.call_stack.last() else {
        return String::new();
    };
    let step = &frame.chain[frame.index];
    let kind = if step.is_object { "object" } else { "class" };
    let declarer = if vm.oo.objects.contains_key(&step.provider) {
        Vm::frame_name(&display_oo(vm, step.provider))
    } else {
        "unknown or deleted".to_owned()
    };
    let method = match step.method_name(&frame.method) {
        "" => "constructor".to_owned(),
        "<destructor>" => "destructor".to_owned(),
        name => format!("method \"{}\"", Vm::frame_name(name)),
    };
    format!("{kind} \"{declarer}\" {method}")
}

/// The subcommands of `self` in a method.
const SELF_SUBCOMMANDS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating(
        "subcommand",
        &[
            "call",
            "caller",
            "class",
            "filter",
            "method",
            "namespace",
            "next",
            "object",
            "target",
        ],
    );

fn unmatched_context(message: &str) -> Completion<Value> {
    err_code(message, &["TCL", "OO", "UNMATCHED_CONTEXT"])
}

/// The name of the running method `method` as `self` reports it.
fn method_display(method: &str) -> &str {
    if method.is_empty() {
        "<constructor>"
    } else {
        method
    }
}

fn cmd_self(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if let Some((is_class, target)) = active_target(vm) {
        return define_self(vm, is_class, target, args);
    }
    let Some(fr) = active_method(vm) else {
        return crate::command::command_lookup_error("self");
    };
    let Some(sub) = args.first() else {
        return ok(frame_object_name(vm, fr));
    };
    let sub = match SELF_SUBCOMMANDS.index_of_str(&sub.to_str()) {
        Ok(index) => SELF_SUBCOMMANDS.names()[index],
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    let step = &fr.chain[fr.index];
    let name = |id: OoId| Value::string(display_oo(vm, id));
    match sub {
        "object" => ok(frame_object_name(vm, fr)),
        // The namespace of the method's frame, which outlives the object.
        "namespace" => ok(Value::string(display(vm.current_ns()))),
        // The class that declares the running method (its step provider).
        "class" if step.is_object => unmatched_context("method not defined by a class"),
        "class" => ok(name(step.provider)),
        "method" => ok(Value::string(method_display(step.method_name(&fr.method)))),
        "call" => ok(Value::list(vec![
            chain_report(vm, &fr.chain, &fr.method),
            Value::int(i64::try_from(fr.index).unwrap_or(0)),
        ])),
        "next" => ok(fr
            .chain
            .get(fr.index + 1)
            .map_or_else(Value::empty, |next| {
                Value::list(vec![
                    name(next.provider),
                    Value::string(method_display(next.method_name(&fr.method))),
                ])
            })),
        "caller" => {
            let caller = vm
                .current_level()
                .checked_sub(1)
                .and_then(|level| method_frame(vm, vm.frame_id_at(level)));
            let Some(caller) = caller else {
                return err_code(
                    "caller is not an object",
                    &["TCL", "OO", "CONTEXT_REQUIRED"],
                );
            };
            let step = &caller.chain[caller.index];
            ok(Value::list(vec![
                name(step.provider),
                name(caller.object),
                Value::string(method_display(step.method_name(&caller.method))),
            ]))
        }
        "target" => {
            // The first implementation past the filters, seen from a filter.
            let target = fr.chain.iter().find(|s| s.filter.is_none());
            match (&step.filter, target) {
                (Some(_), Some(target)) => ok(Value::list(vec![
                    name(target.provider),
                    Value::string(fr.method.as_str()),
                ])),
                _ => unmatched_context("not inside a filtering context"),
            }
        }
        _ => match &step.filter {
            Some(tag) => ok(Value::list(vec![
                name(tag.declarer),
                Value::string(if tag.declarer_is_object {
                    "object"
                } else {
                    "class"
                }),
                Value::string(tag.name.as_str()),
            ])),
            None => unmatched_context("not inside a filtering context"),
        },
    }
}

/// The method whose frame the running command is in. A procedure it calls, or a
/// script that another command runs elsewhere, is outside it.
fn active_method(vm: &Vm) -> Option<&OoFrame> {
    method_frame(vm, vm.current_frame_id())
}

/// The method whose body runs in the call frame `id`.
fn method_frame(vm: &Vm, id: Option<u64>) -> Option<&OoFrame> {
    let id = id?;
    vm.oo
        .call_stack
        .iter()
        .rev()
        .find(|frame| frame.frame_id == Some(id))
}

/// The type of the method `name` that `step` declares.
fn method_type(vm: &Vm, step: &Step, name: &str) -> String {
    match vm.oo.step_method(step, name) {
        Some(method) if method.forward.is_some() => "forward".to_owned(),
        _ if vm.oo.is_terminus(step, name) => {
            format!("core method: \"{}\"", method_display(name))
        }
        _ => "method".to_owned(),
    }
}

/// A call chain of `method` as `self call` and `info object call` list it: for
/// each step its role, the method's name, what declares it and its type.
fn chain_report(vm: &Vm, chain: &[Step], method: &str) -> Value {
    let steps = chain.iter().map(|step| {
        let name = step.method_name(method);
        let role = if step.filter.is_some() {
            "filter"
        } else if name == "unknown" {
            "unknown"
        } else {
            "method"
        };
        let declarer = if step.is_object {
            "object".to_owned()
        } else {
            display_oo(vm, step.provider)
        };
        let kind = method_type(vm, step, name);
        Value::list(vec![
            Value::string(role),
            Value::string(method_display(name)),
            Value::string(declarer),
            Value::string(kind),
        ])
    });
    Value::list(steps.collect())
}

/// The chain a public call of `method` runs along `precedence`, for
/// `info object call` and `info class call`.
fn call_report(vm: &Vm, target: OoId, precedence: &[Step], method: &str) -> Value {
    let chain = vm.oo.impl_chain(precedence, method);
    let (chain, method) = if chain.is_empty() || !vm.oo.exported(precedence, method) {
        (vm.oo.impl_chain(precedence, "unknown"), "unknown")
    } else {
        (chain, method)
    };
    let full = if precedence.iter().any(|step| step.is_object) {
        vm.oo.with_filters(target, precedence, chain)
    } else {
        let mut full = vm.oo.class_filter_steps(target, precedence);
        full.extend(chain);
        full
    };
    chain_report(vm, &full, method)
}

/// `next ?arg…?` — run the next implementation on the method chain. Also the
/// `tclooNext` opcode's core (which checks the method context itself, so it can
/// report C's `INST_TCLOO_NEXT` message instead of the command's
/// `invalid command name`).
pub(crate) fn cmd_next(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = active_method(vm) else {
        return crate::command::command_lookup_error("next");
    };
    let position = fr.index + 1;
    if position >= fr.chain.len() {
        // Past the end there is no further implementation of this kind.
        return err_code(
            format!("no next {} implementation", chain_kind(fr)),
            &["TCL", "OO", "NOTHING_NEXT"],
        );
    }
    run_next(vm, position, &[Value::string("next")], args)
}

/// What a message calls the implementations on the running method's chain.
fn chain_kind(frame: &OoFrame) -> &'static str {
    match frame.method.as_str() {
        "" => "constructor",
        "<destructor>" => "destructor",
        _ => "method",
    }
}

/// Run step `position` of the running method's chain in the frame that called
/// the method, as `TclNRObjectContextInvokeNext` does.
fn run_next(vm: &mut Vm, position: usize, head: &[Value], args: &[Value]) -> Completion<Value> {
    let fr = active_method(vm).expect("checked by the caller");
    let (object, chain) = (fr.object, fr.chain.clone());
    let (method, external, invoked) = (fr.method.clone(), fr.external, fr.invoked.clone());
    let shift = vm.enter_calling_frame();
    let result = run_step(
        vm, object, &chain, position, method, args, external, invoked, head,
    );
    match vm.pending_method_exit() {
        Some(exit) => exit.callee = Some(Box::new(shift)),
        None => vm.leave_level(shift),
    }
    result
}

/// `nextto class ?arg…?` — resume the method chain at `class`. Also the
/// `tclooNextClass` opcode's core (see [`cmd_next`]).
pub(crate) fn cmd_nextto(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = active_method(vm) else {
        return crate::command::command_lookup_error("nextto");
    };
    let Some((class, rest)) = args.split_first() else {
        return err_wrong_args("nextto class ?arg...?");
    };
    let written = class.to_str();
    let Some(target) = resolve_object(vm, &written) else {
        return not_an_object(&written);
    };
    if !vm.oo.classes.contains_key(&target) {
        let message = format!("\"{written}\" is not a class");
        return if vm.runtime_version() >= tcl_dialect::TclVersion::V9_1 {
            lookup_error(message, "CLASS", &written)
        } else {
            err_code(message, &["TCL", "OO", "CLASS_REQUIRED"])
        };
    }
    let provides =
        |step: &Step| step.filter.is_none() && !step.is_object && step.provider == target;
    let index = fr.index;
    if let Some(ahead) = fr.chain[index + 1..].iter().position(provides) {
        let head = vec![Value::string("nextto"), class.clone()];
        return run_next(vm, index + 1 + ahead, &head, rest);
    }
    let kind = chain_kind(fr);
    if fr.chain[..=index].iter().any(provides) {
        err_code(
            format!("{kind} implementation by \"{written}\" not reachable from here"),
            &["TCL", "OO", "CLASS_NOT_REACHABLE"],
        )
    } else {
        err_code(
            format!("{kind} has no non-filter implementation by \"{written}\""),
            &["TCL", "OO", "CLASS_NOT_THERE"],
        )
    }
}

// destroy / destructor

/// Run the destructor chain, then tear the object (and, if a class, its
/// descendants) down.
fn oo_destroy(vm: &mut Vm, obj_key: OoId) -> Completion<Value> {
    match vm.oo.objects.get_mut(&obj_key) {
        Some(o) if o.deletion.is_some() && o.destroyed => return ok(Value::empty()),
        Some(o) if o.destroyed => {
            // Called again by its own destructor.
            teardown(vm, obj_key);
            return ok(Value::empty());
        }
        Some(o) => o.destroyed = true,
        None => return ok(Value::empty()),
    }
    let class = vm.oo.objects.get(&obj_key).map(|o| o.class);
    if let Some(class) = class {
        let chain: Vec<Step> = vm
            .oo
            .class_linear_of(class)
            .into_iter()
            .filter(|s| {
                vm.oo
                    .classes
                    .get(&s.provider)
                    .is_some_and(|c| c.destructor.is_some())
            })
            .collect();
        if !chain.is_empty() {
            let d = display_oo(vm, obj_key);
            let head = vec![Value::string(d.as_str()), Value::string("destroy")];
            let res = run_step(
                vm,
                obj_key,
                &chain,
                0,
                "<destructor>".to_string(),
                &[],
                false,
                d,
                &head,
            );
            return after_method(vm, res, AfterMethod::Destroyed(obj_key));
        }
    }
    teardown(vm, obj_key);
    ok(Value::empty())
}

/// Destroy an object where no command waits for its destructor, whose failure
/// is then a background error.
fn destroy_in_background(vm: &mut Vm, object: OoId, deletion: Deletion) {
    // A class can descend from itself: `oo::object` is an `oo::class`, which
    // inherits from it.
    match vm.oo.objects.get_mut(&object) {
        Some(o) if o.deletion.is_none() => o.deletion = Some(deletion),
        _ => return,
    }
    // Here, unlike under `destroy`, the descendants go first.
    destroy_descendants(vm, object);
    if vm.oo.objects.get(&object).is_some_and(|o| o.destroyed) {
        // Its destructor is running and has deleted the command or namespace.
        teardown(vm, object);
        return;
    }
    let destroyed = oo_destroy(vm, object);
    let completion = vm.settle_native_invoke(destroyed);
    report_destructor(vm, completion);
}

/// Destroy what a class leaves behind: the classes that mix it in or inherit
/// from it, its instances and the objects that mix it in.
fn destroy_descendants(vm: &mut Vm, class: OoId) {
    if !vm.oo.classes.contains_key(&class) {
        return;
    }
    let derives = |c: &Class| c.supers.contains(&class) || c.mixins.contains(&class);
    let classes = vm.oo.classes.iter().filter(|(_, c)| derives(c));
    let mut descendants: Vec<OoId> = classes.map(|(id, _)| *id).collect();
    let instances = vm.oo.objects.iter();
    let instances = instances.filter(|(_, o)| o.class == class || o.mixins.contains(&class));
    descendants.extend(instances.map(|(id, _)| *id));
    for object in descendants {
        if object != class {
            destroy_in_background(vm, object, Deletion::Command);
        }
    }
}

/// Destroy the object whose namespace `namespace` is going.
pub(crate) fn oo_namespace_deleting(vm: &mut Vm, namespace: &str) {
    if let Some(&object) = vm.oo.namespace_owners.get(namespace) {
        destroy_in_background(vm, object, Deletion::Namespace);
    }
}

/// Remove an object's namespace, command and records (no destructor run).
fn teardown(vm: &mut Vm, obj_key: OoId) {
    if let Some(object) = vm.oo.objects.get_mut(&obj_key) {
        object.deletion.get_or_insert(Deletion::Command);
        object.torn_down = true;
    }
    destroy_descendants(vm, obj_key);
    let object = vm.oo.objects.get(&obj_key);
    let Some((ns, deletion)) = object.map(|o| (o.ns.clone(), o.deletion)) else {
        return;
    };
    if deletion == Some(Deletion::Namespace) {
        delete_object_command(vm, obj_key);
    }
    delete_moved_private_commands(vm, obj_key, &ns);
    if vm.oo.namespace_owners.get(&ns) == Some(&obj_key) {
        vm.oo.namespace_owners.remove(&ns);
        vm.delete_namespace_written(&display(&ns));
    }
    delete_object_command(vm, obj_key);
    vm.oo.objects.remove(&obj_key);
    vm.oo.classes.remove(&obj_key);
    vm.oo.names.remove(&obj_key);
}

fn delete_object_command(vm: &mut Vm, object: OoId) {
    if let Some(command_key) = vm.oo.command_keys.remove(&object) {
        vm.retire_command_lifecycle_key(&command_key);
    }
}

/// Move the mutable command-name projection attached to one stable `TclOO`
/// token. All class/object/provider relationships remain on [`OoId`].
pub(crate) fn oo_command_renamed(vm: &mut Vm, object: OoId, new_key: String, new_display: String) {
    vm.oo
        .command_keys
        .insert(object, CommandSidecarKey::visible(new_key));
    vm.oo.names.insert(object, new_display);
}

/// Relocate the command-table sidecar without changing `TclOO`'s public object
/// name. Hiding is not a Tcl command rename: `self object` continues to report
/// the visible name the object had before it became hidden.
pub(crate) fn oo_command_hidden(vm: &mut Vm, object: OoId, token: String) {
    vm.oo
        .command_keys
        .insert(object, CommandSidecarKey::hidden(token));
}

pub(crate) fn oo_command_exposed(vm: &mut Vm, object: OoId, new_key: String) {
    vm.oo
        .command_keys
        .insert(object, CommandSidecarKey::visible(new_key));
}

/// Run the `TclOO` delete lifecycle after the command mutation owner's delete
/// trace. The ordinary command mutation owner removes the table entry through
/// [`Vm::remove_command_exact`]; [`teardown`] reaches that same exact-key seam.
pub(crate) fn oo_command_deleted(vm: &mut Vm, object: OoId) {
    vm.oo.command_keys.remove(&object);
    destroy_in_background(vm, object, Deletion::Command);
}

/// Report a destructor's failure in the background, where no command waits for
/// it.
fn report_destructor(vm: &mut Vm, completion: Completion<Value>) {
    if completion.code != Code::Ok {
        crate::cmd_event::queue_bg_error(vm, completion, None);
    }
}

/// Run the `TclOO` lifecycle for a command implementation being replaced in
/// place. Tcl keeps the command-table token for the new implementation, while
/// the old object/class is destroyed (including descendants and destructors).
/// Detaching only this root key makes [`teardown`] leave that table entry to
/// the registration owner; cascaded objects retain their keys and are deleted
/// normally.
pub(crate) fn oo_command_replaced(vm: &mut Vm, object: OoId) {
    oo_command_deleted(vm, object);
}

// oo::define / oo::objdefine and the definition-body commands.

fn cmd_oo_define(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    run_define(vm, args, true)
}

fn cmd_oo_objdefine(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    run_define(vm, args, false)
}

/// `oo::define target …` / `oo::objdefine target …` — both the script form
/// (`target {body}`) and the single-command form (`target sub args…`).
fn run_define(vm: &mut Vm, args: &[Value], is_class: bool) -> Completion<Value> {
    let (written, words) = match args.split_first() {
        Some((target, words)) if !words.is_empty() => (target.to_str(), words),
        _ => {
            return err_wrong_args(if is_class {
                "oo::define className arg ?arg ...?"
            } else {
                "oo::objdefine objectName arg ?arg ...?"
            });
        }
    };
    let Some(target) = resolve_object(vm, &written) else {
        return not_an_object(&written);
    };
    if is_class && !vm.oo.classes.contains_key(&target) {
        return lookup_error(
            format!("{written} does not refer to a class"),
            "CLASS",
            &written,
        );
    }
    let (target_kind, kind) = if is_class {
        (DefTarget::Class(target), "class")
    } else {
        (DefTarget::Object(target), "object")
    };
    let head = format!(
        "{} {written}",
        if is_class {
            "oo::define"
        } else {
            "oo::objdefine"
        }
    );
    run_definition(vm, target_kind, kind, words, &head, args.len() + 1)
}

fn not_an_object(written: &str) -> Completion<Value> {
    lookup_error(
        format!("{written} does not refer to an object"),
        "OBJECT",
        written,
    )
}

/// Run `words`, a script or one definition command, against `target`, which an
/// error calls a `kind`. The command that gave them has `argc` words, `head`
/// the ones ahead of them.
fn run_definition(
    vm: &mut Vm,
    target: DefTarget,
    kind: &str,
    words: &[Value],
    head: &str,
    argc: usize,
) -> Completion<Value> {
    let (DefTarget::Class(entity) | DefTarget::Object(entity)) = target;
    let level = vm.current_level();
    let inline_command = vm
        .command_frame
        .as_ref()
        .filter(|_| words.len() > 1)
        .map(|frame| (Rc::clone(frame), argc));
    vm.oo.def_stack.push(DefScope {
        target,
        level,
        command: (words.len() > 1).then(|| head.to_owned()),
        inline_command,
    });
    let result = if let [body] = words {
        // Script form: evaluate the body with the def target active. An error
        // unwinding out of it gains the `(in definition script for …)` frame.
        match vm.eval_located_body(body) {
            Ok(c) if c.code == Code::Return => ok(c.result),
            Ok(c) if c.code == Code::Error => {
                append_define_frame(vm, kind, entity, &c.result.to_str());
                c
            }
            Ok(c) => c,
            Err(e) => {
                append_define_frame(vm, kind, entity, &e.message);
                err(e.message)
            }
        }
    } else {
        // Single-command form: dispatch `sub args…` as one definition directive
        // (no definition-script frame — the directive is the command itself).
        let name = words[0].to_str().to_string();
        vm.invoke_command(&name, &words[1..])
    };
    vm.oo.def_stack.pop();
    result
}

/// `self` in a definition: from 9.0 the name of what is being defined, and in
/// a class's, definition commands for the class as an object.
fn define_self(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    let names_target = vm.runtime_version() >= tcl_dialect::TclVersion::V9_0;
    match (is_class, args) {
        (_, []) if names_target => ok(Value::string(display_oo(vm, target))),
        (true, []) => err_wrong_args("self arg ?arg ...?"),
        (true, _) => {
            let written = args.len() + 1;
            run_definition(
                vm,
                DefTarget::Object(target),
                "class object",
                args,
                "self",
                written,
            )
        }
        (false, _) if names_target => {
            let command = vm
                .oo
                .def_stack
                .last()
                .and_then(|scope| scope.command.clone());
            err_wrong_args(
                &command.map_or_else(|| "self".to_owned(), |command| format!("{command} self")),
            )
        }
        (false, _) => crate::command::command_lookup_error("self"),
    }
}

/// Append the `(in definition script for {class,object} "::NAME" line N)` frame
/// to `errorInfo` as an error unwinds out of an `oo::define`/`oo::objdefine`
/// *script* body — the context frame C's `TclOODefineObjCmd` adds. `line` is the
/// body-relative source line of the failing directive (C's `iPtr->errorLine`).
fn append_define_frame(vm: &mut Vm, kind: &str, target: OoId, msg: &str) {
    let line = vm.error_line();
    let frame = format!(
        "\n    (in definition script for {kind} \"{}\" line {line})",
        display_oo(vm, target)
    );
    vm.seed_error_info_frame(msg, &frame);
}

/// The active definition target, iff evaluation is directly at its level.
fn active_target(vm: &Vm) -> Option<(bool, OoId)> {
    let scope = vm.oo.def_stack.last()?;
    if scope.level != vm.current_level() {
        return None;
    }
    Some(match scope.target {
        DefTarget::Class(c) => (true, c),
        DefTarget::Object(o) => (false, o),
    })
}

/// If evaluation is directly inside an `oo::define`/`oo::objdefine` body,
/// declare `args` as instance variables of the target and return `Some`;
/// otherwise `None` so the ordinary `variable` command runs. The `variable`
/// builtin calls this first (C's `TclOODefineVariablesObjCmd` vs the core
/// `variable`).
pub(crate) fn maybe_declare_variable(vm: &mut Vm, args: &[Value]) -> Option<Completion<Value>> {
    active_target(vm)?;
    // Inside a `private { … }` block this declaration is private (TIP 500).
    let private = vm.oo.private_depth > 0;
    Some(declare_variable(vm, args, private))
}

/// Write one `variable` declaration into the target's public or private slot.
fn declare_variable(vm: &mut Vm, args: &[Value], private: bool) -> Completion<Value> {
    let Some((is_class, target)) = active_target(vm) else {
        return err("this command can only be called from within the body of a definition");
    };
    let (op, names) = match slot_operation(vm, Slot::Variable, args) {
        Ok(operation) => operation,
        Err(error) => return error,
    };
    if let Some(Err(error)) = names
        .iter()
        .map(|name| check_declared_variable(name.as_bytes()))
        .find(Result::is_err)
    {
        return crate::command::completion_from_cmd_error(error);
    }
    let list = if is_class {
        vm.oo.classes.get_mut(&target).map(|c| {
            if private {
                &mut c.private_variables
            } else {
                &mut c.variables
            }
        })
    } else {
        vm.oo.objects.get_mut(&target).map(|o| {
            if private {
                &mut o.private_variables
            } else {
                &mut o.variables
            }
        })
    };
    if let Some(list) = list {
        // A variable is declared once.
        *list = SlotOp::AppendIfNew.apply(&[], &op.apply(list, &names));
    }
    ok(Value::empty())
}

/// `private variable name …` inside a definition body.
///
/// The public analogue is [`maybe_declare_variable`], which the `variable`
/// builtin consults first; `private` has no such builtin to fall back to, so
/// this owns both the target resolution and the declaration.
fn def_private_variable(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    declare_variable(vm, args, true)
}

/// The storage name a TIP 500 private variable occupies in the object's
/// namespace: C's `PRIVATE_VARIABLE_PATTERN`, `"<creation id> : <name>"`,
/// where the id is the *declaring provider's*.
///
/// That is what keeps a `Base` and a `Derived` each declaring `X` from sharing
/// one slot — measured on tclsh 9.0.4 and 9.1b0, an object of such a `Derived`
/// holds both `20 : X` and `22 : X`.
fn private_storage_name(creation_id: u64, name: &str) -> String {
    format!("{creation_id} : {name}")
}

/// The object-namespace storage name for `name` as seen from the running
/// method, mangled when the method's own provider declares it private.
///
/// `my variable X` and `my varname X` must reach the same slot ordinary `$X`
/// access does. Without this they target the unmangled `{ns}::X`, so
/// `my variable X` would replace the private mapping with a public one and
/// `my varname X` would hand back a path to a different variable (#1933).
fn frame_storage_name(vm: &Vm, ns: &str, name: &str) -> String {
    let running = method_frame(vm, vm.current_frame_id());
    let is_private = running.is_some_and(|fr| {
        fr.chain.get(fr.index).is_some_and(|step| {
            let declared = if step.is_object {
                vm.oo
                    .objects
                    .get(&step.provider)
                    .map(|o| &o.private_variables)
            } else {
                vm.oo
                    .classes
                    .get(&step.provider)
                    .map(|c| &c.private_variables)
            };
            declared.is_some_and(|d| d.iter().any(|v| v == name))
        })
    });
    if !is_private {
        return format!("{ns}::{name}");
    }
    let creation_id = running
        .and_then(|fr| fr.chain.get(fr.index))
        .and_then(|step| vm.oo.objects.get(&step.provider))
        .map_or(0, |o| o.creation_id);
    format!("{ns}::{}", private_storage_name(creation_id, name))
}

/// A definition-body command (`method`, `superclass`, …). Resolves the active
/// target and applies the directive.
fn def_body_cmd(vm: &mut Vm, verb: &str, args: &[Value]) -> Completion<Value> {
    let Some((is_class, target)) = active_target(vm) else {
        return err("this command can only be called from within the body of a definition");
    };
    if !is_class && matches!(verb, "constructor" | "destructor" | "superclass") {
        return crate::command::command_lookup_error(verb);
    }
    match verb {
        "method" => def_method(vm, is_class, target, args),
        "constructor" => def_constructor(vm, target, args),
        "destructor" => def_destructor(vm, target, args),
        "superclass" => def_superclass(vm, target, args),
        "export" => def_export(vm, is_class, target, args, true),
        "unexport" => def_export(vm, is_class, target, args, false),
        "mixin" => def_mixin(vm, is_class, target, args),
        "forward" => def_forward(vm, is_class, target, args),
        "filter" => def_filter(vm, is_class, target, args),
        "deletemethod" => match args {
            [] => err_wrong_args("deletemethod name ?name ...?"),
            names => edit_methods::delete_methods(vm, &DefTarget::new(is_class, target), names),
        },
        "renamemethod" => match args {
            [from, to] => {
                edit_methods::rename_method(vm, &DefTarget::new(is_class, target), from, to)
            }
            _ => err_wrong_args("renamemethod oldName newName"),
        },
        _ => err(format!("unknown definition command \"{verb}\"")),
    }
}

/// Compile a method/constructor body and build a [`Method`].
fn build_method(
    params_spec: &str,
    body: &Value,
    exported: bool,
) -> Result<Method, Completion<Value>> {
    let (params, has_args) = parse_params(params_spec).map_err(err)?;
    Ok(Method {
        params,
        has_args,
        compiled_body: None,
        body_src: body.clone(),
        body_location: None,
        forward: None,
        exported,
    })
}

fn method_location(vm: &Vm, body: &Value, argc: usize) -> Option<crate::cmd_frames::FrameOrigin> {
    if vm.runtime_version() == tcl_dialect::TclVersion::V8_6 {
        // Tcl 8.6 reads word 3 of the original definition command.
        let frame = vm.command_frame.as_ref()?;
        let argc = vm
            .oo
            .def_stack
            .last()
            .and_then(|scope| scope.inline_command.as_ref())
            .filter(|(original, _)| Rc::ptr_eq(original, frame))
            .map_or(argc, |(_, argc)| *argc);
        return frame.literal_argument_at_index(vm.lexer_config(), 3, argc);
    }
    vm.literal_body_location(body)
}

fn def_method(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    // `method name ?-export|-unexport? args body` (a subset of the flag set).
    let mut idx = 0;
    let mut vis: Option<bool> = None;
    while let Some(a) = args.get(idx) {
        match a.to_str().as_ref() {
            "-export" => vis = Some(true),
            "-unexport" | "-private" => vis = Some(false),
            _ => break,
        }
        idx += 1;
    }
    let (Some(name), Some(params), Some(body)) =
        (args.get(idx), args.get(idx + 1), args.get(idx + 2))
    else {
        return err_wrong_args(if vm.runtime_version() >= tcl_dialect::TclVersion::V9_0 {
            "method name ?option? args body"
        } else {
            "method name args body"
        });
    };
    let name = name.to_str().to_string();
    let exported = vis.unwrap_or_else(|| exported_by_default(&name));
    let mut method = match build_method(&params.to_str(), body, exported) {
        Ok(m) => m,
        Err(e) => return e,
    };
    method.body_location = method_location(vm, body, args.len() + 1);
    if is_class {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            c.methods.insert(name, method);
        }
    } else if let Some(o) = vm.oo.objects.get_mut(&target) {
        o.methods.insert(name, method);
    }
    ok(Value::empty())
}

fn def_constructor(vm: &mut Vm, target: OoId, args: &[Value]) -> Completion<Value> {
    let [params, body] = args else {
        return err("wrong # args: should be \"constructor arguments body\"");
    };
    // An empty (whitespace-only) body installs *no* constructor — C TclOO's
    // optimisation, so `C new <extra args>` is then silently accepted.
    if body.to_str().trim().is_empty() {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            c.constructor = None;
        }
        return ok(Value::empty());
    }
    let mut method = match build_method(&params.to_str(), body, true) {
        Ok(m) => m,
        Err(e) => return e,
    };
    method.body_location = method_location(vm, body, args.len() + 1);
    if let Some(c) = vm.oo.classes.get_mut(&target) {
        c.constructor = Some(method);
    }
    ok(Value::empty())
}

fn def_destructor(vm: &mut Vm, target: OoId, args: &[Value]) -> Completion<Value> {
    let [body] = args else {
        return err("wrong # args: should be \"destructor body\"");
    };
    if body.to_str().trim().is_empty() {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            c.destructor = None;
        }
        return ok(Value::empty());
    }
    let mut method = match build_method("", body, true) {
        Ok(m) => m,
        Err(e) => return e,
    };
    method.body_location = method_location(vm, body, args.len() + 1);
    if let Some(c) = vm.oo.classes.get_mut(&target) {
        c.destructor = Some(method);
    }
    ok(Value::empty())
}

/// The operation that a slot command's `words` ask for and its values.
fn slot_operation(
    vm: &Vm,
    slot: Slot,
    words: &[Value],
) -> Result<(SlotOp, Vec<String>), Completion<Value>> {
    let name = match slot {
        Slot::Superclass => "superclass",
        Slot::Mixin => "mixin",
        Slot::Filter => "filter",
        Slot::Variable => "variable",
    };
    let words: Vec<String> = words.iter().map(|word| word.to_str().to_string()).collect();
    match slot.operation(&words, vm.runtime_version()) {
        Ok((op, values)) => Ok((op, values.to_vec())),
        Err(SlotError::ClearWords) => {
            let command = vm
                .oo
                .def_stack
                .last()
                .and_then(|scope| scope.command.as_deref());
            let command = command.map_or_default(|words| format!("{words} "));
            Err(err_wrong_args(&format!("{command}{name} -clear")))
        }
        Err(SlotError::Failed(error)) => Err(crate::command::completion_from_cmd_error(error)),
    }
}

/// The new value of the class slot `slot`, now `current`, that `words` make.
fn edit_class_slot(
    vm: &Vm,
    slot: Slot,
    current: &[OoId],
    words: &[Value],
) -> Result<Vec<OoId>, Completion<Value>> {
    let (op, names) = slot_operation(vm, slot, words)?;
    let mut values = Vec::with_capacity(names.len());
    for name in &names {
        match resolve_object(vm, name) {
            Some(class) if vm.oo.classes.contains_key(&class) => values.push(class),
            _ if !op.adds() => {}
            None => return Err(not_an_object(name)),
            Some(_) => {
                return Err(lookup_error(
                    if slot == Slot::Mixin {
                        "may only mix in classes"
                    } else {
                        "only a class can be a superclass"
                    },
                    "CLASS",
                    name,
                ));
            }
        }
    }
    let list = op.apply(current, &values);
    slot.check_unique(&list, vm.runtime_version())
        .map_err(crate::command::completion_from_cmd_error)?;
    Ok(list)
}

fn def_superclass(vm: &mut Vm, target: OoId, args: &[Value]) -> Completion<Value> {
    if Some(target) == vm.oo.object_root {
        return err_code(
            "may not modify the superclass of the root object",
            &["TCL", "OO", "MONKEY_BUSINESS"],
        );
    }
    let supers = match edit_class_slot(vm, Slot::Superclass, &vm.oo.superclasses(target), args) {
        Ok(supers) => supers,
        Err(error) => return error,
    };
    let circular = supers.iter().any(|class| {
        let lineage = vm.oo.class_linear_of(*class);
        lineage.iter().any(|step| step.provider == target)
    });
    if circular {
        return err_code(
            "attempt to form circular dependency graph",
            &["TCL", "OO", "CIRCULARITY"],
        );
    }
    // No superclass means the root that the class had.
    let root = if vm.oo.is_metaclass(target) {
        vm.oo.class_root
    } else {
        vm.oo.object_root
    };
    if let Some(c) = vm.oo.classes.get_mut(&target) {
        c.supers = supers;
        if c.supers.is_empty() {
            c.supers.extend(root);
        }
    }
    ok(Value::empty())
}

fn def_export(
    vm: &mut Vm,
    is_class: bool,
    target: OoId,
    args: &[Value],
    export: bool,
) -> Completion<Value> {
    for a in args {
        let name = a.to_str().to_string();
        if is_class {
            if let Some(c) = vm.oo.classes.get_mut(&target) {
                if export {
                    c.unexported.remove(&name);
                    c.exported.insert(name);
                } else {
                    c.exported.remove(&name);
                    c.unexported.insert(name);
                }
            }
        } else if let Some(o) = vm.oo.objects.get_mut(&target) {
            if export {
                o.unexported.remove(&name);
                o.exported.insert(name);
            } else {
                o.exported.remove(&name);
                o.unexported.insert(name);
            }
        }
    }
    ok(Value::empty())
}

fn def_mixin(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    let current = if is_class {
        vm.oo.classes.get(&target).map(|c| &c.mixins)
    } else {
        vm.oo.objects.get(&target).map(|o| &o.mixins)
    };
    let current = current.cloned().unwrap_or_default();
    let mixins = match edit_class_slot(vm, Slot::Mixin, &current, args) {
        Ok(mixins) => mixins,
        Err(error) => return error,
    };
    if is_class && mixins.contains(&target) {
        return err_code(
            "may not mix a class into itself",
            &["TCL", "OO", "SELF_MIXIN"],
        );
    }
    if is_class {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            c.mixins = mixins;
        }
    } else if let Some(o) = vm.oo.objects.get_mut(&target) {
        o.mixins = mixins;
    }
    ok(Value::empty())
}

/// A list of names as a Tcl list value.
fn name_list(names: &[String]) -> Value {
    Value::list(names.iter().map(|n| Value::string(n.as_str())).collect())
}

fn def_filter(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    let (op, names) = match slot_operation(vm, Slot::Filter, args) {
        Ok(operation) => operation,
        Err(error) => return error,
    };
    let list = if is_class {
        vm.oo.classes.get_mut(&target).map(|c| &mut c.filters)
    } else {
        vm.oo.objects.get_mut(&target).map(|o| &mut o.filters)
    };
    if let Some(list) = list {
        *list = op.apply(list, &names);
    }
    ok(Value::empty())
}

fn def_forward(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    let Some((name, prefix)) = args.split_first().filter(|(_, prefix)| !prefix.is_empty()) else {
        return err("wrong # args: should be \"forward name cmdName ?arg ...?\"");
    };
    let name = name.to_str().to_string();
    let exported = exported_by_default(&name);
    let method = Method {
        params: Vec::new(),
        has_args: true,
        compiled_body: None,
        body_src: Value::empty(),
        body_location: None,
        forward: Some(prefix.to_vec()),
        exported,
    };
    if is_class {
        if let Some(c) = vm.oo.classes.get_mut(&target) {
            c.methods.insert(name, method);
        }
    } else if let Some(o) = vm.oo.objects.get_mut(&target) {
        o.methods.insert(name, method);
    }
    ok(Value::empty())
}

// oo::class create — the metaclass factory, handled specially so the new
// class's definition body runs with a Class def target.

// info object / info class introspection (a common subset).

impl OoState {
    /// Whether `class_key` is reachable in the linearisation of object `obj`'s
    /// class (i.e. `obj` is an instance of `class_key`, honouring inheritance).
    fn is_a(&self, obj_key: OoId, class_key: OoId) -> bool {
        self.objects.get(&obj_key).is_some_and(|o| {
            self.class_linear_of(o.class)
                .iter()
                .any(|s| s.provider == class_key)
        })
    }

    /// Whether `class_key` is a metaclass (its instances are classes — its
    /// linearisation includes `::oo::class`).
    fn is_metaclass(&self, class_key: OoId) -> bool {
        self.classes.contains_key(&class_key)
            && self
                .class_linear_of(class_key)
                .iter()
                .any(|s| Some(s.provider) == self.class_root)
    }

    /// Whether `class_key`'s linearisation includes any `configurable` class —
    /// i.e. it was built by `oo::configurable` or inherits from such a class
    /// (TIP 558). Gates the `property` definition command.
    fn class_is_configurable(&self, class_key: OoId) -> bool {
        self.class_linear_of(class_key).iter().any(|s| {
            self.classes
                .get(&s.provider)
                .is_some_and(|c| c.configurable)
        })
    }

    /// Whether object `obj_key` should carry the `configure` method: its class
    /// (via the MRO) is configurable, or it has per-object property slots.
    fn object_is_configurable(&self, obj_key: OoId) -> bool {
        self.objects.get(&obj_key).is_some_and(|o| {
            !o.readable_properties.is_empty()
                || !o.writable_properties.is_empty()
                || self.class_is_configurable(o.class)
        })
    }
}

/// Whether `name` (as written at the call site) resolves to a `TclOO` object —
/// `info object isa object` and the `tclooIsObject` opcode, neither of which
/// ever errors.
pub(crate) fn is_object(vm: &Vm, name: &Value) -> bool {
    resolve_object(vm, &name.to_str()).is_some()
}

/// Resolve an object *command name* to its canonical registry key, or C's
/// `… does not refer to an object` error. The lookup `info object` and the
/// `tclooClass`/`tclooNamespace` opcodes share, so the compiled and dispatched
/// forms resolve and complain identically.
pub(crate) fn object_key(vm: &Vm, name: &Value) -> Result<OoId, Completion<Value>> {
    let name = name.to_str();
    resolve_object(vm, &name).ok_or_else(|| not_an_object(&name))
}

/// The class command name of the object `key` (`info object class`, the
/// `tclooClass` opcode). `key` must be a resolved object key — see
/// [`object_key`].
pub(crate) fn object_class_name(vm: &Vm, key: OoId) -> Value {
    Value::string(display_oo(vm, vm.oo.objects[&key].class))
}

/// The instance namespace of the object `key` (`info object namespace`, the
/// `tclooNamespace` opcode). `key` must be a resolved object key — see
/// [`object_key`].
pub(crate) fn object_namespace_name(vm: &Vm, key: OoId) -> Value {
    Value::string(display(&vm.oo.objects[&key].ns))
}

/// `info object subcommand object ?arg…?`.
pub(crate) fn info_object(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"info object subcommand ?arg ...?\"");
    };
    let sub = sub.to_str();
    let subcommands = info_oo_subcommands(InfoOoEnsembleKind::Object, vm.runtime_version());
    let sub = match subcommands.resolve(sub.as_bytes()) {
        Ok(sub) => sub,
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    if let Some(usage) = subcommands.usage_against(sub, rest.len()) {
        return err_wrong_args(&usage);
    }
    // `isa` is the odd one out: `info object isa category object ?arg?` — the
    // object comes *after* the category.
    if sub == "isa" {
        return info_object_isa(vm, rest);
    }
    let obj = match object_key(vm, &rest[0]) {
        Ok(k) => k,
        Err(c) => return c,
    };
    let extra = &rest[1..];
    match sub {
        "class" => {
            if let Some(cls) = extra.first() {
                match class_named(vm, &cls.to_str()) {
                    Ok(class) => ok(Value::bool(vm.oo.is_a(obj, class))),
                    Err(error) => error,
                }
            } else {
                ok(object_class_name(vm, obj))
            }
        }
        "namespace" => ok(object_namespace_name(vm, obj)),
        "creationid" => ok(Value::int(
            i64::try_from(vm.oo.objects[&obj].creation_id).unwrap_or(0),
        )),
        "filters" => ok(name_list(&vm.oo.objects[&obj].filters)),
        "mixins" => ok(Value::list(
            vm.oo.objects[&obj]
                .mixins
                .iter()
                .map(|m| Value::string(display_oo(vm, *m)))
                .collect(),
        )),
        "variables" => {
            let object = &vm.oo.objects[&obj];
            info_variables(extra, &object.variables, &object.private_variables)
        }
        "vars" => {
            let pat = extra.first().map(|v| v.to_str().to_string());
            let mut names = vm.set_variables(&display(&vm.oo.objects[&obj].ns), |name| {
                vm.oo.declares_variable(obj, name)
            });
            names.retain(|n| {
                pat.as_ref()
                    .is_none_or(|p| tcl_syntax::glob::string_match(p, n))
            });
            names.sort();
            ok(Value::list(names.into_iter().map(Value::string).collect()))
        }
        "methods" => info_methods(vm, obj, true, extra),
        "call" => {
            let precedence = vm.oo.object_precedence(obj);
            ok(call_report(vm, obj, &precedence, &extra[0].to_str()))
        }
        "properties" => info_object_properties(vm, obj, extra),
        "definition" | "forward" | "methodtype" => {
            info_method(vm, &Step::new(obj, true), sub, &extra[0].to_str())
        }
        _ => err(format!("unsupported info object subcommand \"{sub}\"")),
    }
}

/// `info object properties object ?-all? ?-readable|-writable?` (TIP 558).
///
/// Reports the readable (default) or writable properties declared directly on
/// the object; `-all` unions in the object's full precedence (its mixins, then
/// its class MRO). Sorted and duplicate-free.
fn info_object_properties(vm: &mut Vm, obj: OoId, extra: &[Value]) -> Completion<Value> {
    let (all, writable) = match info_properties_options(extra) {
        Ok(flags) => flags,
        Err(error) => return error,
    };
    let mut names: BTreeSet<String> = BTreeSet::new();
    if all {
        for step in vm.oo.object_precedence(obj) {
            if step.is_object {
                if let Some(o) = vm.oo.objects.get(&step.provider) {
                    names.extend(slot_ref_obj(o, writable).iter().cloned());
                }
            } else if let Some(c) = vm.oo.classes.get(&step.provider) {
                names.extend(slot_ref_class(c, writable).iter().cloned());
            }
        }
    } else if let Some(o) = vm.oo.objects.get(&obj) {
        names.extend(slot_ref_obj(o, writable).iter().cloned());
    }
    ok(Value::list(names.into_iter().map(Value::string).collect()))
}

/// `info object isa`'s category word, in C table order (`categories[]`,
/// `tclOOInfo.c`): `Tcl_GetIndexFromObj(…, "category", 0)`, so `cl`/`ob`/`t`
/// abbreviate, `m` is ambiguous (metaclass/mixin), and the empty word — a
/// prefix of all five — is `ambiguous category ""`. The Oxford comma before
/// `or` is `Tcl_GetIndexFromObj`'s, not `TclOO`'s method-list style.
const ISA_CATEGORIES: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating(
        "category",
        &["class", "metaclass", "mixin", "object", "typeof"],
    );

/// `info object isa category object ?arg?`.
fn info_object_isa(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    // C checks the arity in two stages (`InfoObjectIsACmd`, tclOOInfo.c).
    // First, `category objName` must both be present — *before* the category
    // word is resolved, so `info object isa object` is this message and not a
    // category error.
    let (Some(kind), Some(obj_arg)) = (rest.first(), rest.get(1)) else {
        return err("wrong # args: should be \"info object isa category objName ?arg ...?\"");
    };
    let kind = match ISA_CATEGORIES.index_of_str(&kind.to_str()) {
        Ok(i) => ISA_CATEGORIES.names()[i],
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    // Then each category pins an *exact* count — C's second stage,
    // `Tcl_WrongNumArgs(interp, 2, objv, …)`, whose noun carries the resolved
    // category word (an index-typed argument prints as its table entry). So
    // `info object isa t o` is `"info object isa typeof objName className"`,
    // and a trailing extra word is an error rather than being ignored.
    let (want, tail) = match kind {
        "mixin" | "typeof" => (3, " objName className"),
        // class / metaclass / object.
        _ => (2, " objName"),
    };
    if rest.len() != want {
        return err(format!(
            "wrong # args: should be \"info object isa {kind}{tail}\""
        ));
    }
    let obj = resolve_object(vm, &obj_arg.to_str());
    // `isa object` on a non-object is a plain false, not an error — the same
    // test the `tclooIsObject` opcode this form compiles to performs.
    if kind == "object" {
        return ok(Value::bool(is_object(vm, obj_arg)));
    }
    let Some(obj) = obj else {
        return ok(Value::bool(false));
    };
    let res = match kind {
        "class" => vm.oo.classes.contains_key(&obj),
        "metaclass" => vm.oo.is_metaclass(obj),
        "typeof" => rest
            .get(2)
            .and_then(|c| resolve_class(vm, &c.to_str()))
            .is_some_and(|class| vm.oo.is_a(obj, class)),
        "mixin" => rest.get(2).is_some_and(|c| {
            resolve_class(vm, &c.to_str())
                .is_some_and(|class| vm.oo.objects[&obj].mixins.contains(&class))
        }),
        // Unreachable: `ISA_CATEGORIES` has exactly these five names.
        _ => false,
    };
    ok(Value::bool(res))
}

/// The class `written` names (C's `TclOOGetClassFromObj`).
fn class_named(vm: &Vm, written: &str) -> Result<OoId, Completion<Value>> {
    let Some(class) = resolve_object(vm, written) else {
        return Err(not_an_object(written));
    };
    if vm.oo.classes.contains_key(&class) {
        Ok(class)
    } else {
        let message = format!("\"{written}\" is not a class");
        Err(lookup_error(message, "CLASS", written))
    }
}

/// `info object|class definition|forward|methodtype`, of the method `name` that
/// `step` declares.
fn info_method(vm: &Vm, step: &Step, sub: &str, name: &str) -> Completion<Value> {
    let method = vm.oo.step_method(step, name);
    if method.is_none() && !vm.oo.is_terminus(step, name) {
        return lookup_error(format!("unknown method \"{name}\""), "METHOD", name);
    }
    let unavailable = |what: &str| {
        let error = info_oo_unavailable(what, name, vm.runtime_version());
        crate::command::completion_from_cmd_error(error)
    };
    match (sub, method) {
        ("methodtype", _) => ok(Value::string(method_type(vm, step, name))),
        ("definition", Some(method)) if method.forward.is_none() => ok(Value::list(vec![
            params_value(&method.params),
            method.body_src.clone(),
        ])),
        ("definition", _) => unavailable("definition"),
        (_, Some(method)) if method.forward.is_some() => {
            ok(Value::list(method.forward.clone().unwrap_or_default()))
        }
        _ => unavailable("prefix argument list"),
    }
}

/// `info object|class variables name ?-private?`: the public declarations, or
/// with the option only the private ones (TIP 500).
fn info_variables(extra: &[Value], public: &[String], private: &[String]) -> Completion<Value> {
    let names = match extra {
        [] => public,
        [option, ..] => match info_oo_private_option(option.to_str().as_bytes()) {
            Ok(()) => private,
            Err(error) => return crate::command::completion_from_cmd_error(error),
        },
    };
    ok(name_list(names))
}

/// `info class subcommand class ?arg…?`.
pub(crate) fn info_class(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"info class subcommand ?arg ...?\"");
    };
    let sub = sub.to_str();
    let subcommands = info_oo_subcommands(InfoOoEnsembleKind::Class, vm.runtime_version());
    let sub = match subcommands.resolve(sub.as_bytes()) {
        Ok(sub) => sub,
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    if let Some(usage) = subcommands.usage_against(sub, rest.len()) {
        return err_wrong_args(&usage);
    }
    let cls = match class_named(vm, &rest[0].to_str()) {
        Ok(class) => class,
        Err(error) => return error,
    };
    let extra = &rest[1..];
    match sub {
        "call" => {
            let precedence = vm.oo.class_linear_of(cls);
            ok(call_report(vm, cls, &precedence, &extra[0].to_str()))
        }
        "definition" | "forward" | "methodtype" => {
            info_method(vm, &Step::new(cls, false), sub, &extra[0].to_str())
        }
        "superclasses" => ok(Value::list(
            vm.oo
                .superclasses(cls)
                .iter()
                .map(|s| Value::string(display_oo(vm, *s)))
                .collect(),
        )),
        "filters" => ok(name_list(&vm.oo.classes[&cls].filters)),
        "mixins" => ok(Value::list(
            vm.oo.classes[&cls]
                .mixins
                .iter()
                .map(|m| Value::string(display_oo(vm, *m)))
                .collect(),
        )),
        "subclasses" => {
            let pat = extra.first().map(|v| v.to_str().to_string());
            let mut subs: Vec<String> = vm
                .oo
                .classes
                .iter()
                .filter(|(k, c)| **k != cls && c.supers.contains(&cls))
                .map(|(k, _)| display_oo(vm, *k))
                .filter(|d| {
                    pat.as_ref()
                        .is_none_or(|p| tcl_syntax::glob::string_match(p, d))
                })
                .collect();
            subs.sort();
            ok(Value::list(subs.into_iter().map(Value::string).collect()))
        }
        "instances" => {
            let pat = extra.first().map(|v| v.to_str().to_string());
            let mut inst: Vec<String> = vm
                .oo
                .objects
                .iter()
                .filter(|(k, o)| o.class == cls && !vm.oo.classes.contains_key(*k))
                .map(|(k, _)| display_oo(vm, *k))
                .filter(|d| {
                    pat.as_ref()
                        .is_none_or(|p| tcl_syntax::glob::string_match(p, d))
                })
                .collect();
            inst.sort();
            ok(Value::list(inst.into_iter().map(Value::string).collect()))
        }
        "methods" => info_methods(vm, cls, false, extra),
        "constructor" => match &vm.oo.classes[&cls].constructor {
            Some(m) => ok(Value::list(vec![
                params_value(&m.params),
                m.body_src.clone(),
            ])),
            None => ok(Value::empty()),
        },
        "destructor" => match &vm.oo.classes[&cls].destructor {
            Some(m) => ok(m.body_src.clone()),
            None => ok(Value::empty()),
        },
        "variables" => {
            let class = &vm.oo.classes[&cls];
            info_variables(extra, &class.variables, &class.private_variables)
        }
        "properties" => info_class_properties(vm, cls, extra),
        _ => err(format!("unsupported info class subcommand \"{sub}\"")),
    }
}

/// `info class properties class ?-all? ?-readable|-writable?` (TIP 558).
///
/// Reports the readable (default) or writable property names declared on the
/// class; `-all` unions in every class up the MRO (mixins + superclasses). The
/// result is sorted and duplicate-free.
fn info_class_properties(vm: &mut Vm, cls: OoId, extra: &[Value]) -> Completion<Value> {
    let (all, writable) = match info_properties_options(extra) {
        Ok(flags) => flags,
        Err(error) => return error,
    };
    let mut names: BTreeSet<String> = BTreeSet::new();
    if all {
        for step in vm.oo.class_linear_of(cls) {
            if let Some(c) = vm.oo.classes.get(&step.provider) {
                names.extend(slot_ref_class(c, writable).iter().cloned());
            }
        }
    } else if let Some(c) = vm.oo.classes.get(&cls) {
        names.extend(slot_ref_class(c, writable).iter().cloned());
    }
    ok(Value::list(names.into_iter().map(Value::string).collect()))
}

fn info_properties_options(extra: &[Value]) -> Result<(bool, bool), Completion<Value>> {
    let (mut all, mut writable) = (false, false);
    for value in extra {
        let word = value.to_str();
        match resolve_info_oo_properties_option(word.as_bytes()) {
            Ok(InfoOoPropertiesOption::All) => all = true,
            Ok(InfoOoPropertiesOption::Readable) => writable = false,
            Ok(InfoOoPropertiesOption::Writable) => writable = true,
            Err(message) => {
                return Err(err_code(
                    String::from_utf8_lossy(&message).into_owned(),
                    &["TCL", "LOOKUP", "INDEX", "option", &word],
                ));
            }
        }
    }
    Ok((all, writable))
}

fn slot_ref_class(c: &Class, writable: bool) -> &BTreeSet<String> {
    if writable {
        &c.writable_properties
    } else {
        &c.readable_properties
    }
}

fn slot_ref_obj(o: &Object, writable: bool) -> &BTreeSet<String> {
    if writable {
        &o.writable_properties
    } else {
        &o.readable_properties
    }
}

/// `info object|class methods entity ?-option value …?`.
fn info_methods(vm: &Vm, entity: OoId, is_object: bool, words: &[Value]) -> Completion<Value> {
    let words: Vec<_> = words.iter().map(|word| word.to_str().to_string()).collect();
    let (all, scope) = match info_oo_method_options(&words, vm.runtime_version()) {
        Ok(options) => options,
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    let names = if all {
        let precedence = if is_object {
            vm.oo.object_precedence(entity)
        } else {
            vm.oo.class_linear_of(entity)
        };
        vm.oo
            .visible_methods(entity, &precedence, scope == InfoOoMethodScope::Internal)
    } else {
        let own = Step::new(entity, is_object);
        let mut names = vm.oo.declared_methods(&own);
        names.retain(|name| {
            let exported = vm.oo.step_exported(&own, name) == Some(true);
            match scope {
                InfoOoMethodScope::Exported | InfoOoMethodScope::Only("public") => exported,
                InfoOoMethodScope::Only("unexported") => !exported,
                InfoOoMethodScope::Internal => true,
                InfoOoMethodScope::Local | InfoOoMethodScope::Only(_) => false,
            }
        });
        names
    };
    ok(Value::list(names.into_iter().map(Value::string).collect()))
}

/// Render a param list as an `info class constructor`-style arg spec (`args` is
/// already the last element when present).
fn params_value(params: &[Param]) -> Value {
    Value::list(
        params
            .iter()
            .map(|p| match &p.default {
                Some(d) => Value::list(vec![Value::string(p.name.clone()), d.clone()]),
                None => Value::string(p.name.clone()),
            })
            .collect(),
    )
}

/// `oo::class`'s constructor: run `body` as the definition script of `class_id`.
fn class_constructor(vm: &mut Vm, class_id: OoId, body: Option<&Value>) -> Completion<Value> {
    count_class_delegate(vm);
    if let Some(body) = body {
        let level = vm.current_level();
        vm.oo.def_stack.push(DefScope {
            target: DefTarget::Class(class_id),
            level,
            command: None,
            inline_command: None,
        });
        // C hands the body to `oo::define`, which reads the line of word 2 of
        // the command that was written: usually the class name.
        let location = vm
            .command_frame
            .as_ref()
            .and_then(|frame| frame.literal_argument_at_index(vm.lexer_config(), 2, 4));
        let res = match vm.eval_source_with_location(
            &body.to_str(),
            tcl_runtime_api::CommandEvaluation::Compiled,
            location,
        ) {
            Ok(c) if c.code == Code::Return => ok(c.result),
            Ok(c) if c.code == Code::Error => {
                append_define_frame(vm, "class", class_id, &c.result.to_str());
                c
            }
            Ok(c) => c,
            Err(e) => {
                append_define_frame(vm, "class", class_id, &e.message);
                err(e.message)
            }
        };
        vm.oo.def_stack.pop();
        if !res.code.is_ok() && res.code != Code::Return {
            return res;
        }
    }
    ok(Value::empty())
}
