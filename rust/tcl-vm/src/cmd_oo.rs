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

use std::collections::{BTreeMap, BTreeSet, HashMap};

use std::rc::Rc;
use tcl_syntax::mro::{MroError, tcloo_linearise};

use tcl_registry::commands::tcl::{
    InfoOoEnsembleKind, InfoOoPropertiesOption, TclOoPropertyKind, TclOoPropertyOption,
    info_oo_subcommands, resolve_info_oo_properties_option, resolve_tcloo_property_kind,
    resolve_tcloo_property_option,
};
use tcl_runtime_api::{Code, Completion, OoId};

use crate::command::{Command, Param, ProcDef, parse_params};
use crate::interp::{CommandSidecarKey, Vm, err, ok};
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
    /// Per-object filter method names (`oo::objdefine … filter`).
    filters: Vec<String>,
    /// Set while one of this object's filters runs, so the filter's own calls
    /// on the object are not re-filtered (C's `FILTER_HANDLING`).
    filter_handling: bool,
}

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
    /// The `wrong # args` leading words for the running step (`obj m`, `C new`).
    usage_prefix: String,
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

/// The whole object system's runtime state, held by the [`Vm`].
#[derive(Default)]
pub(crate) struct OoState {
    classes: BTreeMap<OoId, Class>,
    objects: BTreeMap<OoId, Object>,
    /// Current Tcl-facing command spelling, indexed one-way by stable token.
    names: BTreeMap<OoId, String>,
    /// Private command-table key, also one-way from the stable token. It is
    /// opaque and is never rendered or parsed as a Tcl name.
    command_keys: BTreeMap<OoId, CommandSidecarKey>,
    object_root: Option<OoId>,
    class_root: Option<OoId>,
    configurable_root: Option<OoId>,
    /// Monotonic counter for anonymous `::oo::ObjN` names and creation ids.
    counter: u64,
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
    inline_command: Option<(Rc<crate::cmd_frames::CommandFrame>, usize)>,
}

impl OoState {
    fn allocate(&mut self, name: String) -> OoId {
        let id = OoId(self.counter);
        self.counter += 1;
        self.names.insert(id, name);
        id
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
    display(vm.oo.name(id))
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
    vm.register("method", |v, a| def_body_cmd(v, "method", a));
    vm.register("constructor", |v, a| def_body_cmd(v, "constructor", a));
    vm.register("destructor", |v, a| def_body_cmd(v, "destructor", a));
    vm.register("superclass", |v, a| def_body_cmd(v, "superclass", a));
    vm.register("export", |v, a| def_body_cmd(v, "export", a));
    vm.register("unexport", |v, a| def_body_cmd(v, "unexport", a));
    vm.register("mixin", |v, a| def_body_cmd(v, "mixin", a));
    vm.register("forward", |v, a| def_body_cmd(v, "forward", a));
    vm.register("filter", |v, a| def_body_cmd(v, "filter", a));
    // The method-context commands. tclsh exposes these only inside a method
    // body; the VM registers them globally but each reports the tclsh
    // `invalid command name "…"` when invoked with no active method (the call
    // stack is empty), so top-level use matches (`oo-1.x`).
    vm.register("self", cmd_self);
    vm.register("next", cmd_next);
    vm.register("nextto", cmd_nextto);
    vm.register("my", cmd_my);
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

/// Apply a `TclOO` variable-slot operation to a declared-variable list.
///
/// `variable` (and `private variable`) is a slot, not a plain accumulator:
/// a leading `-set`, `-append`, `-remove` or `-clear` selects the operation.
/// Measured on tclsh 9.0.4 and 9.1b0, its default for bare names is
/// **`-append`**, unlike the TIP 558 property slots whose default is `-set`:
/// `oo::define C {variable a b}` then `oo::define C {variable c}` leaves
/// `a b c`, while `variable -set c` leaves `c`. Names stay in declaration
/// order and duplicates collapse (`variable a; variable a` leaves `a`).
fn apply_variable_slot(list: &mut Vec<String>, args: &[Value]) -> Result<(), String> {
    let (op, names): (String, &[Value]) = match args.split_first() {
        Some((first, rest)) if first.to_str().starts_with('-') => {
            (first.to_str().to_string(), rest)
        }
        _ => ("-append".to_owned(), args),
    };
    let mut new_names: Vec<String> = Vec::new();
    for a in names {
        let name = a.to_str().to_string();
        if name.contains("::") {
            return Err(format!(
                "invalid declared variable name \"{name}\": must not contain namespace separators"
            ));
        }
        new_names.push(name);
    }
    match op.as_str() {
        "-set" => {
            list.clear();
            for n in new_names {
                if !list.contains(&n) {
                    list.push(n);
                }
            }
        }
        "-append" => {
            for n in new_names {
                if !list.contains(&n) {
                    list.push(n);
                }
            }
        }
        "-remove" => list.retain(|n| !new_names.contains(n)),
        "-clear" => list.clear(),
        other => return Err(format!("unsupported slot operation \"{other}\"")),
    }
    Ok(())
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
    let _ = vm.set_var("::oo::version", Value::string("1.3"));
    let _ = vm.set_var("::oo::patchlevel", Value::string("1.3.1"));

    let object_root = vm.oo.allocate("oo::object".to_string());
    let class_root = vm.oo.allocate("oo::class".to_string());
    vm.oo.object_root = Some(object_root);
    vm.oo.class_root = Some(class_root);
    for (root, root_id) in [("oo::object", object_root), ("oo::class", class_root)] {
        vm.oo.classes.insert(root_id, Class::default());
        vm.oo.objects.insert(
            root_id,
            Object {
                class: class_root,
                ns: root.to_string(),
                creation_id: root_id.0,
                methods: BTreeMap::new(),
                variables: Vec::new(),
                private_variables: Vec::new(),
                mixins: Vec::new(),
                exported: BTreeSet::new(),
                unexported: BTreeSet::new(),
                readable_properties: BTreeSet::new(),
                writable_properties: BTreeSet::new(),
                destroyed: false,
                filters: Vec::new(),
                filter_handling: false,
            },
        );
        let command_key = vm.register_command(root, Command::Object(root_id));
        vm.oo
            .command_keys
            .insert(root_id, CommandSidecarKey::visible(command_key));
        // Engine-installed, not script-created: the registry dates these
        // (TCL86_PLUS) and the availability gate must honour that.
        vm.declare_registry_object_root(root);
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
    vm.oo.objects.insert(
        configurable_root,
        Object {
            class: class_root,
            ns: "oo::configurable".to_string(),
            creation_id: configurable_root.0,
            methods: BTreeMap::new(),
            variables: Vec::new(),
            private_variables: Vec::new(),
            mixins: Vec::new(),
            exported: BTreeSet::new(),
            unexported: BTreeSet::new(),
            readable_properties: BTreeSet::new(),
            writable_properties: BTreeSet::new(),
            destroyed: false,
            filters: Vec::new(),
            filter_handling: false,
        },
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
    if argv.is_empty() {
        return vm.raise_arity_error(tcl_registry::usage::ArityError::new(
            vec![invoked.to_owned()],
            "method ?arg ...?",
        ));
    }
    let method = argv[0].to_str().to_string();
    let rest = &argv[1..];
    // A class responds to the factory built-ins first (create/new); anything
    // else is a class-side method (or `destroy`).
    if vm.oo.classes.contains_key(&key)
        && (method == "create" || (method == "new" && Some(key) != vm.oo.class_root))
    {
        let anon = method == "new";
        let precedence = vm.oo.object_precedence(key);
        let Some(root) = vm
            .oo
            .class_root
            .filter(|_| !vm.oo.filter_steps(key, &precedence).is_empty())
        else {
            return factory(vm, key, invoked, anon, rest);
        };
        // Filters on the class object wrap its factory built-ins too.
        let chain = vm
            .oo
            .with_filters(key, &precedence, vec![Step::new(root, false)]);
        let mut call_identity = vec![Value::string(invoked), Value::string(method.as_str())];
        call_identity.extend_from_slice(rest);
        return run_step(
            vm,
            key,
            &chain,
            0,
            method.clone(),
            rest,
            true,
            invoked.to_string(),
            format!("{invoked} {method}"),
            call_identity,
        );
    }
    oo_invoke(vm, key, &method, rest, true, invoked)
}

// Object / class creation.

/// The `create objectName ?arg…?` / `new ?arg…?` factory built-ins of a class.
/// `class_invoked` is the class as the caller named it (for the constructor's
/// `wrong # args` usage).
fn factory(
    vm: &mut Vm,
    class_key: OoId,
    class_invoked: &str,
    anon: bool,
    args: &[Value],
) -> Completion<Value> {
    // Instantiating a metaclass (a class whose MRO includes `::oo::class`)
    // builds a *class*, and its trailing arg is a definition script, not
    // constructor arguments.
    let is_meta = vm
        .oo
        .class_linear_of(class_key)
        .iter()
        .any(|s| Some(s.provider) == vm.oo.class_root);
    if is_meta {
        let (name, body) = if anon {
            (format!("::{}", fresh_obj_name(vm)), args.first())
        } else {
            let Some((n, rest)) = args.split_first() else {
                return err(format!(
                    "wrong # args: should be \"{} create className ?definitionScript?\"",
                    display_oo(vm, class_key)
                ));
            };
            let n = n.to_str();
            if n.is_empty() {
                return err("object name must not be empty");
            }
            (n.to_string(), rest.first())
        };
        return make_class(vm, &name, body, class_key);
    }

    let (obj_key, obj_ns, ctor_args, ctor_usage, ctor_identity) = if anon {
        // An anonymous object's command *is* its instance namespace, always
        // `::oo::ObjN` whatever namespace `new` runs in.
        let n = fresh_obj_name(vm);
        let mut identity = vec![Value::string(class_invoked), Value::string("new")];
        identity.extend_from_slice(args);
        (
            format!("::{n}"),
            n,
            args,
            format!("{class_invoked} new"),
            identity,
        )
    } else {
        let Some((name, rest)) = args.split_first() else {
            return err(format!(
                "wrong # args: should be \"{} create objectName ?arg ...?\"",
                display_oo(vm, class_key)
            ));
        };
        let name = name.to_str();
        if name.is_empty() {
            return err("object name must not be empty");
        }
        // A named object's instance namespace is still a fresh `oo::ObjN`,
        // decoupled from its command name (C's `oo::Obj` counter).
        let mut identity = vec![
            Value::string(class_invoked),
            Value::string("create"),
            Value::string(name.as_ref()),
        ];
        identity.extend_from_slice(rest);
        (
            name.to_string(),
            fresh_obj_name(vm),
            rest,
            format!("{class_invoked} create {name}"),
            identity,
        )
    };
    if vm.lookup_command(&obj_key).is_some() {
        return err(format!(
            "can't create object \"{}\": command already exists with that name",
            display(&obj_key)
        ));
    }
    oo_new(
        vm,
        class_key,
        &obj_key,
        &obj_ns,
        ctor_args,
        &ctor_usage,
        ctor_identity,
    )
}

/// A fresh `oo::ObjN` instance-namespace key (unrooted, so callers needing a
/// command name must root it as `::oo::ObjN`).
fn fresh_obj_name(vm: &mut Vm) -> String {
    let n = vm.oo.counter;
    vm.oo.counter += 1;
    format!("oo::Obj{n}")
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
    ctor_usage: &str,
    ctor_identity: Vec<Value>,
) -> Completion<Value> {
    let object_display = vm.namespace_display_for_written(obj_key);
    let object_id = vm.oo.allocate(object_display);
    let ns = obj_ns.to_string();
    vm.declare_namespace(&ns);
    vm.oo.objects.insert(
        object_id,
        Object {
            class: class_key,
            ns: ns.clone(),
            creation_id: object_id.0,
            methods: BTreeMap::new(),
            variables: Vec::new(),
            private_variables: Vec::new(),
            mixins: Vec::new(),
            exported: BTreeSet::new(),
            unexported: BTreeSet::new(),
            readable_properties: BTreeSet::new(),
            writable_properties: BTreeSet::new(),
            destroyed: false,
            filters: Vec::new(),
            filter_handling: false,
        },
    );
    // A class instantiated as an object is itself a class only when it is a
    // metaclass (its MRO includes `::oo::class`); v1 handles the direct
    // `oo::class create` case in `def_body`'s class creation, not here.
    let command_key = vm.register_written_command(obj_key, Command::Object(object_id));
    vm.oo
        .command_keys
        .insert(object_id, CommandSidecarKey::visible(command_key));

    // Constructor chain: classes in the linearisation with a constructor,
    // most-derived first.
    let chain: Vec<Step> = vm
        .oo
        .class_linear_of(class_key)
        .into_iter()
        .filter(|s| {
            vm.oo
                .classes
                .get(&s.provider)
                .is_some_and(|c| c.constructor.is_some())
        })
        .collect();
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
            ctor_usage.to_string(),
            ctor_identity,
        );
        return after_method(vm, res, AfterMethod::Constructed(object_id));
    }
    ok(Value::string(display_oo(vm, object_id)))
}

/// What a method call's caller does with its completion.
enum AfterMethod {
    /// Put back whether the object runs one of its filters.
    Filtering(OoId, bool),
    /// The constructor's: the object's name, or its removal after a failure.
    Constructed(OoId),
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
            Self::Constructed(object) if failed => {
                vm.keeping_error_trace(|vm| (teardown(vm, object), true));
                c
            }
            Self::Constructed(object) if !vm.oo.objects.contains_key(&object) => err_code(
                "object deleted in constructor".to_owned(),
                &["TCL", "OO", "STILLBORN"],
            ),
            Self::Constructed(object) => ok(Value::string(display_oo(vm, object))),
            Self::Destroyed(object) => {
                teardown(vm, object);
                if failed { c } else { ok(Value::empty()) }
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
    after: Vec<AfterMethod>,
}

impl MethodExit {
    pub(crate) fn forward() -> Self {
        Self {
            forward: true,
            ..Self::default()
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
        (!after.is_empty()).then_some(Self {
            replaced: true,
            after,
            ..Self::default()
        })
    }

    pub(crate) fn settle(self, vm: &mut Vm, c: Completion<Value>) -> Completion<Value> {
        if self.forward {
            vm.pop_ns();
        }
        if !self.replaced {
            vm.oo.call_stack.pop();
        }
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
            let mut sup = c.supers.clone();
            if sup.is_empty()
                && Some(*name) != self.object_root
                && let Some(root) = self.object_root
            {
                sup.push(root);
            }
            supers.insert(*name, sup);
            mixins.insert(*name, c.mixins.clone());
        }
        (supers, mixins)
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
        (provider == self.object_root
            && matches!(
                name,
                "destroy" | "unknown" | "eval" | "variable" | "varname"
            ))
            || (provider == self.class_root && matches!(name, "create" | "new"))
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
            .filter(|s| self.step_method(s, name).is_some() || self.is_terminus(s, name))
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

    /// Whether `name` is exported for external dispatch at `step` (the
    /// per-provider `export`/`unexport` overrides beat the method's default).
    fn step_exported(&self, step: &Step, name: &str) -> bool {
        if self.is_terminus(step, name) {
            return name == "destroy";
        }
        let (exported, unexported, dflt) = if step.is_object {
            let o = self.objects.get(&step.provider);
            (
                o.is_some_and(|o| o.exported.contains(name)),
                o.is_some_and(|o| o.unexported.contains(name)),
                o.and_then(|o| o.methods.get(name)).map(|m| m.exported),
            )
        } else {
            let c = self.classes.get(&step.provider);
            (
                c.is_some_and(|c| c.exported.contains(name)),
                c.is_some_and(|c| c.unexported.contains(name)),
                c.and_then(|c| c.methods.get(name)).map(|m| m.exported),
            )
        };
        if unexported {
            return false;
        }
        exported || dflt.unwrap_or(false)
    }

    /// Names callable on `obj_key` (for the unknown-method error), honouring
    /// export state. `internal` includes unexported names.
    fn visible_methods(&self, obj_key: OoId, internal: bool) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for step in self.object_precedence(obj_key) {
            let provided: Vec<String> = if step.is_object {
                self.objects
                    .get(&step.provider)
                    .map_or_default(|o| o.methods.keys().cloned().collect())
            } else {
                self.classes
                    .get(&step.provider)
                    .map_or_default(|c| c.methods.keys().cloned().collect())
            };
            for name in provided {
                if internal || self.step_exported(&step, &name) {
                    names.insert(name);
                }
            }
        }
        // `destroy` is always a public built-in; a class also offers the
        // factory built-ins (`new` is unexported on the `::oo::class` root).
        names.insert("destroy".to_string());
        // A configurable object also exposes the public `configure` method.
        if self.object_is_configurable(obj_key) {
            names.insert("configure".to_string());
        }
        if self.classes.contains_key(&obj_key) {
            names.insert("create".to_string());
            if Some(obj_key) != self.class_root {
                names.insert("new".to_string());
            }
        }
        names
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
        return err(format!(
            "invalid command name \"{}\"",
            display_oo(vm, obj_key)
        ));
    }
    // Object built-in methods (available internally, or when exported).
    // `variable`/`varname` act on the calling frame, so they stay unfiltered;
    // `eval` runs as the terminus of a filtered chain when filters are active.
    let builtin = matches!(method, "variable" | "varname" | "eval")
        && (!external || is_exported_builtin(vm, obj_key, method));
    let precedence = vm.oo.object_precedence(obj_key);
    let chain = match vm.oo.object_root {
        Some(root) if builtin => {
            if method != "eval" || vm.oo.filter_steps(obj_key, &precedence).is_empty() {
                let head = if external { invoked } else { "my" };
                return builtin_method(vm, obj_key, method, args, &format!("{head} {method}"));
            }
            vec![Step::new(root, false)]
        }
        _ => vm.oo.impl_chain(&precedence, method),
    };
    let reachable = builtin
        || chain
            .first()
            .is_some_and(|s| !external || vm.oo.step_exported(s, method));
    // `configure` with no user override is TIP 558's property accessor.
    if chain.is_empty() && method == "configure" && vm.oo.object_is_configurable(obj_key) {
        return configure_method(vm, obj_key, args);
    }
    let mut call_identity = vec![Value::string(if external { invoked } else { "my" })];
    let (chain, method, args, usage) = if reachable {
        call_identity.push(Value::string(method));
        call_identity.extend_from_slice(args);
        (chain, method, args.to_vec(), format!("{invoked} {method}"))
    } else {
        // A miss (or an unexported method called publicly) goes to the object's
        // `unknown` method, with the method name prepended to the arguments.
        // The `unknown` chain is reached whatever its export state, and always
        // ends in `oo::object`'s built-in, which raises the unknown-method error.
        let unknown_chain = vm.oo.impl_chain(&precedence, "unknown");
        let has_handler = unknown_chain
            .iter()
            .any(|s| !vm.oo.is_terminus(s, "unknown"));
        if !has_handler && vm.oo.filter_steps(obj_key, &precedence).is_empty() {
            return unknown_method(vm, obj_key, method, external);
        }
        let mut uargs = Vec::with_capacity(args.len() + 1);
        uargs.push(Value::string(method));
        uargs.extend_from_slice(args);
        call_identity.extend_from_slice(&uargs);
        (unknown_chain, "unknown", uargs, invoked.to_string())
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
        usage,
        call_identity,
    )
}

/// Whether an object built-in (`variable`/`varname`/`eval`) is exported — they
/// are unexported by default, so only reachable externally after `self export`.
fn is_exported_builtin(vm: &Vm, obj_key: OoId, method: &str) -> bool {
    vm.oo
        .objects
        .get(&obj_key)
        .is_some_and(|o| o.exported.contains(method))
}

/// The `unknown method "X": must be …` error (or "no visible methods").
fn unknown_method(vm: &Vm, obj_key: OoId, method: &str, external: bool) -> Completion<Value> {
    let mut names = vm.oo.visible_methods(obj_key, !external);
    if !external {
        // `my` also reaches `oo::object`'s unexported built-ins.
        names.extend(["<cloned>", "eval", "unknown", "variable", "varname"].map(String::from));
    }
    if names.is_empty() {
        return err(format!(
            "object \"{}\" has no visible methods",
            display_oo(vm, obj_key)
        ));
    }
    err(format!(
        "unknown method \"{method}\": must be {}",
        oxford_or(&names)
    ))
}

/// Execute step `index` of `chain` on `obj_key`, for the invoked `method`
/// (empty = constructor, `<destructor>` = destructor). Pushes an [`OoFrame`] so
/// `self`/`next` see the chain.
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
    usage_prefix: String,
    call_identity: Vec<Value>,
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
        vm,
        obj_key,
        chain,
        index,
        method,
        args,
        external,
        invoked,
        usage_prefix,
        call_identity,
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
    usage_prefix: String,
    call_identity: Vec<Value>,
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
        return run_terminus(
            vm,
            obj_key,
            &step,
            &method,
            args,
            (external, &invoked, &call_identity),
        );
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
            usage_prefix: usage_prefix.clone(),
        };
        vm.oo.call_stack.push(frame);
        vm.push_ns(ns.unwrap_or_default());
        let source = usage_prefix.split(' ').map(str::to_owned).collect();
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
        usage_name: Some(usage_prefix.clone()),
        call_identity: Some(call_identity),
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
        usage_prefix,
    };
    vm.oo_enter_method(&proc, args, &link_vars, frame)
}

/// A built-in method of `oo::object` or `oo::class`, reached at the end of
/// its chain. `call` is whether the call was external, the object as the
/// caller named it, and the words of the call that reached it (`next …` from
/// an override or filter).
fn run_terminus(
    vm: &mut Vm,
    obj_key: OoId,
    step: &Step,
    method: &str,
    args: &[Value],
    call: (bool, &str, &[Value]),
) -> Completion<Value> {
    let (external, invoked, identity) = call;
    if !vm.oo.is_terminus(step, method) {
        return err("no such method");
    }
    match method {
        "destroy" => return oo_destroy(vm, obj_key),
        "create" | "new" => return factory(vm, obj_key, invoked, method == "new", args),
        "eval" | "variable" | "varname" => {
            let head = identity[..identity.len().saturating_sub(args.len())]
                .iter()
                .map(|w| w.to_str().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            return builtin_method(vm, obj_key, method, args, &head);
        }
        _ => {}
    }
    let Some(missing) = args.first() else {
        return err("wrong # args: should be \"my unknown method ?arg ...?\"");
    };
    unknown_method(vm, obj_key, &missing.to_str(), external)
}

/// The object built-in methods `variable name…`, `varname name`, `eval script`.
/// `usage` is the words before the arguments in the `wrong # args` message.
fn builtin_method(
    vm: &mut Vm,
    obj_key: OoId,
    method: &str,
    args: &[Value],
    usage: &str,
) -> Completion<Value> {
    let ns = match vm.oo.objects.get(&obj_key) {
        Some(o) => o.ns.clone(),
        None => {
            return err(format!(
                "invalid command name \"{}\"",
                display_oo(vm, obj_key)
            ));
        }
    };
    match method {
        "variable" => {
            for a in args {
                let name = a.to_str();
                if name.contains("::") {
                    return err(format!(
                        "variable name \"{name}\" illegal: must not contain namespace separator"
                    ));
                }
                let storage = frame_storage_name(vm, &ns, &name);
                if let Err(error) = vm.add_link(&name, 0, &storage) {
                    return crate::command::upvar_link_error(error, &storage, &name);
                }
            }
            ok(Value::empty())
        }
        "varname" => {
            let Some(a) = args.first() else {
                return err("wrong # args: should be \"my varname varName\"");
            };
            ok(Value::string(display(&frame_storage_name(
                vm,
                &ns,
                &a.to_str(),
            ))))
        }
        "eval" => {
            // C runs the script in a namespace frame of the object, never in
            // the calling procedure's frame.
            if args.is_empty() {
                return err(format!("wrong # args: should be \"{usage} arg ?arg ...?\""));
            }
            let body = if let [single] = args {
                single.to_str().to_string()
            } else {
                let texts: Vec<_> = args.iter().map(Value::to_str).collect();
                tcl_cmd_core::list::concat_strings(texts.iter().map(|text| &**text))
            };
            let evaluation = vm.script_evaluation_for("eval", args);
            let mut call_argv = vec![Value::string("my"), Value::string("eval")];
            call_argv.extend_from_slice(args);
            let location = match args {
                [body] => vm.literal_body_location(body),
                _ => None,
            };
            crate::cmd_namespace::eval_in_ns(
                vm,
                crate::cmd_namespace::ScriptLabel::Fixed("in \"my eval\" script"),
                &display(&ns),
                &body,
                evaluation,
                call_argv,
                location,
            )
        }
        _ => unreachable!("builtin_method called with {method}"),
    }
}

// self / my / next / nextto

fn cmd_my(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = vm.oo.call_stack.last() else {
        return err("invalid command name \"my\"");
    };
    let obj = fr.object;
    call_my(vm, obj, args)
}

/// The `my` of one object, for a `tailcall` that outlives its method.
struct ObjectMy(OoId);

impl crate::command::NativeCommand for ObjectMy {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        call_my(vm, self.0, args)
    }
}

/// `command` as the object whose namespace is `namespace` sees it, when it is
/// `my`.
pub(crate) fn my_in_namespace(
    vm: &Vm,
    namespace: &str,
    command: &Command,
) -> Option<Rc<dyn crate::command::NativeCommand>> {
    if !matches!(command, Command::Builtin(builtin) if std::ptr::fn_addr_eq(*builtin, cmd_my as crate::command::BuiltinFn))
    {
        return None;
    }
    vm.oo
        .objects
        .iter()
        .find(|(_, object)| object.ns == namespace)
        .map(|(id, _)| Rc::new(ObjectMy(*id)) as Rc<dyn crate::command::NativeCommand>)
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
    vm.oo
        .call_stack
        .last()
        .map(|frame| frame_object_name(vm, frame))
}

/// Whether a method invocation is running — the context `self`/`next`/`nextto`
/// (and their opcodes) need.
pub(crate) fn in_method(vm: &Vm) -> bool {
    !vm.oo.call_stack.is_empty()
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

fn cmd_self(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = vm.oo.call_stack.last() else {
        return err("invalid command name \"self\"");
    };
    let self_name = frame_object_name(vm, fr);
    let obj = fr.object;
    let sub = args.first().map(|v| v.to_str().to_string());
    match sub.as_deref() {
        None | Some("object") => ok(self_name),
        Some("namespace") => {
            let ns = vm.oo.objects.get(&obj).map_or_default(|o| o.ns.clone());
            ok(Value::string(display(&ns)))
        }
        Some("class") => {
            // The class that declares the running method (its step provider).
            let step = &fr.chain[fr.index];
            if step.is_object {
                return err("method not defined by a class");
            }
            ok(Value::string(display_oo(vm, step.provider)))
        }
        Some("method") => ok(Value::string(fr.chain[fr.index].method_name(&fr.method))),
        Some("call") => {
            let steps: Vec<Value> = fr
                .chain
                .iter()
                .map(|s| Value::string(display_oo(vm, s.provider)))
                .collect();
            ok(Value::list(vec![
                Value::list(steps),
                Value::int(i64::try_from(fr.index).unwrap_or(0)),
            ]))
        }
        Some("target") => {
            // The first implementation past the filters, seen from a filter.
            let Some(step) = fr.chain[fr.index]
                .filter
                .is_some()
                .then(|| fr.chain.iter().find(|s| s.filter.is_none()))
                .flatten()
            else {
                return err("not inside a filtering context");
            };
            ok(Value::list(vec![
                Value::string(display_oo(vm, step.provider)),
                Value::string(fr.method.clone()),
            ]))
        }
        Some("filter") => {
            let Some(tag) = &fr.chain[fr.index].filter else {
                return err("not inside a filtering context");
            };
            ok(Value::list(vec![
                Value::string(display_oo(vm, tag.declarer)),
                Value::string(if tag.declarer_is_object {
                    "object"
                } else {
                    "class"
                }),
                Value::string(tag.name.clone()),
            ]))
        }
        Some(other) => err(format!("unsupported self subcommand \"{other}\"")),
    }
}

/// `next ?arg…?` — run the next implementation on the method chain. Also the
/// `tclooNext` opcode's core (which checks the method context itself, so it can
/// report C's `INST_TCLOO_NEXT` message instead of the command's
/// `invalid command name`).
pub(crate) fn cmd_next(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = vm.oo.call_stack.last() else {
        return err("invalid command name \"next\"");
    };
    let obj = fr.object;
    let chain = fr.chain.clone();
    let index = fr.index;
    let method = fr.method.clone();
    let external = fr.external;
    let invoked = fr.invoked.clone();
    let usage = fr.usage_prefix.clone();
    if index + 1 >= chain.len() {
        // Past the end there is no further implementation of this kind.
        let kind = if method.is_empty() {
            "constructor"
        } else if method == "<destructor>" {
            "destructor"
        } else {
            "method"
        };
        return err(format!("no next {kind} implementation"));
    }
    let mut call_identity = vec![Value::string("next")];
    call_identity.extend_from_slice(args);
    run_step(
        vm,
        obj,
        &chain,
        index + 1,
        method,
        args,
        external,
        invoked,
        usage,
        call_identity,
    )
}

/// `nextto class ?arg…?` — resume the method chain at `class`. Also the
/// `tclooNextClass` opcode's core (see [`cmd_next`]).
pub(crate) fn cmd_nextto(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(fr) = vm.oo.call_stack.last() else {
        return err("invalid command name \"nextto\"");
    };
    let Some((cls, rest)) = args.split_first() else {
        return err("wrong # args: should be \"nextto class ?arg...?\"");
    };
    let obj = fr.object;
    let chain = fr.chain.clone();
    let index = fr.index;
    let method = fr.method.clone();
    let external = fr.external;
    let invoked = fr.invoked.clone();
    let usage = fr.usage_prefix.clone();
    let target = resolve_class(vm, &cls.to_str());
    // Find the target class ahead of the current step.
    if let Some(pos) = chain
        .iter()
        .enumerate()
        .position(|(i, s)| i > index && !s.is_object && Some(s.provider) == target)
    {
        let mut call_identity = vec![Value::string("nextto")];
        call_identity.extend_from_slice(args);
        return run_step(
            vm,
            obj,
            &chain,
            pos,
            method,
            rest,
            external,
            invoked,
            usage,
            call_identity,
        );
    }
    err(format!(
        "method has no non-filter implementation by \"{}\"",
        cls.to_str()
    ))
}

// destroy / destructor

/// Run the destructor chain, then tear the object (and, if a class, its
/// descendants) down.
fn oo_destroy(vm: &mut Vm, obj_key: OoId) -> Completion<Value> {
    match vm.oo.objects.get_mut(&obj_key) {
        Some(o) if o.destroyed => return ok(Value::empty()),
        Some(o) => o.destroyed = true,
        None => return ok(Value::empty()),
    }
    // Destroying a class cascades to everything derived from it: its direct
    // instances and its direct subclasses (each recursion in turn reaches their
    // instances / subclasses), matching TclOO. The `destroyed` guard above makes
    // this safe against cycles.
    if vm.oo.classes.contains_key(&obj_key) {
        let derived: Vec<OoId> = vm
            .oo
            .objects
            .iter()
            .filter(|(k, o)| {
                **k != obj_key
                    && (o.class == obj_key
                        || vm
                            .oo
                            .classes
                            .get(*k)
                            .is_some_and(|c| c.supers.contains(&obj_key)))
            })
            .map(|(k, _)| *k)
            .collect();
        for d in derived {
            let destroyed = oo_destroy(vm, d);
            let _ = vm.settle_native_invoke(destroyed);
        }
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
            let call_identity = vec![Value::string(d.as_str()), Value::string("destroy")];
            let res = run_step(
                vm,
                obj_key,
                &chain,
                0,
                "<destructor>".to_string(),
                &[],
                false,
                d.clone(),
                d,
                call_identity,
            );
            return after_method(vm, res, AfterMethod::Destroyed(obj_key));
        }
    }
    teardown(vm, obj_key);
    ok(Value::empty())
}

/// Remove an object's command and records (no destructor run).
fn teardown(vm: &mut Vm, obj_key: OoId) {
    if let Some(command_key) = vm.oo.command_keys.remove(&obj_key) {
        vm.retire_command_lifecycle_key(&command_key);
    }
    vm.oo.objects.remove(&obj_key);
    vm.oo.classes.remove(&obj_key);
    vm.oo.names.remove(&obj_key);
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
    let destroyed = oo_destroy(vm, object);
    let completion = vm.settle_native_invoke(destroyed);
    if completion.code == Code::Error {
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
    let verb = if is_class {
        "oo::define"
    } else {
        "oo::objdefine"
    };
    if args.len() < 2 {
        return err(format!(
            "wrong # args: should be \"{verb} target ?arg ...?\""
        ));
    }
    let Some(target) = resolve_object(vm, &args[0].to_str()) else {
        return err(format!("{} does not refer to an object", args[0].to_str()));
    };
    if is_class && !vm.oo.classes.contains_key(&target) {
        return err(format!(
            "{} does not refer to a class",
            display_oo(vm, target)
        ));
    }
    let dt = if is_class {
        DefTarget::Class(target)
    } else {
        DefTarget::Object(target)
    };
    let level = vm.current_level();
    let inline_command = vm
        .command_frame
        .as_ref()
        .filter(|_| args.len() > 2)
        .map(|frame| (Rc::clone(frame), args.len() + 1));
    vm.oo.def_stack.push(DefScope {
        target: dt,
        level,
        inline_command,
    });
    let result = if args.len() == 2 {
        // Script form: evaluate the body with the def target active. An error
        // unwinding out of it gains the `(in definition script for …)` frame.
        match vm.eval_located_body(&args[1]) {
            Ok(c) if c.code == Code::Return => ok(c.result),
            Ok(c) if c.code == Code::Error => {
                append_define_frame(vm, is_class, target, &c.result.to_str());
                c
            }
            Ok(c) => c,
            Err(e) => {
                append_define_frame(vm, is_class, target, &e.message);
                err(e.message)
            }
        }
    } else {
        // Single-command form: dispatch `sub args…` as one definition directive
        // (no definition-script frame — the directive is the command itself).
        let name = args[1].to_str().to_string();
        vm.invoke_command(&name, &args[2..])
    };
    vm.oo.def_stack.pop();
    result
}

/// Append the `(in definition script for {class,object} "::NAME" line N)` frame
/// to `errorInfo` as an error unwinds out of an `oo::define`/`oo::objdefine`
/// *script* body — the context frame C's `TclOODefineObjCmd` adds. `line` is the
/// body-relative source line of the failing directive (C's `iPtr->errorLine`).
fn append_define_frame(vm: &mut Vm, is_class: bool, target: OoId, msg: &str) {
    let kind = if is_class { "class" } else { "object" };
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
    let Some(list) = list else {
        return ok(Value::empty());
    };
    match apply_variable_slot(list, args) {
        Ok(()) => ok(Value::empty()),
        Err(message) => err(message),
    }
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
    let is_private = vm.oo.call_stack.last().is_some_and(|fr| {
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
    let creation_id = vm
        .oo
        .call_stack
        .last()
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
    match verb {
        "method" => def_method(vm, is_class, target, args),
        "constructor" => def_constructor(vm, is_class, target, args),
        "destructor" => def_destructor(vm, is_class, target, args),
        "superclass" => def_superclass(vm, is_class, target, args),
        "export" => def_export(vm, is_class, target, args, true),
        "unexport" => def_export(vm, is_class, target, args, false),
        "mixin" => def_mixin(vm, is_class, target, args),
        "forward" => def_forward(vm, is_class, target, args),
        "filter" => def_filter(vm, is_class, target, args),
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
        return err("wrong # args: should be \"method name ?option? args body\"");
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

fn def_constructor(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    if !is_class {
        return err("constructors are only for classes");
    }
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

fn def_destructor(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    if !is_class {
        return err("destructors are only for classes");
    }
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

fn def_superclass(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    if !is_class {
        return err("superclass is only for classes");
    }
    let mut supers = Vec::new();
    for a in args {
        let Some(s) = resolve_class(vm, &a.to_str()) else {
            return err("only a class can be a superclass");
        };
        if s == target {
            return err("attempt to form circular dependency graph");
        }
        supers.push(s);
    }
    if let Some(c) = vm.oo.classes.get_mut(&target) {
        c.supers = supers;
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
    let mut mixins = Vec::new();
    for a in args {
        let Some(s) = resolve_class(vm, &a.to_str()) else {
            return err("may only mix in classes");
        };
        mixins.push(s);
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

/// `filter ?-op? ?methodName …?` — a slot whose default operation is
/// `-append`; unlike `variable`, it keeps duplicates (tclsh 8.6 and 9.1).
fn def_filter(vm: &mut Vm, is_class: bool, target: OoId, args: &[Value]) -> Completion<Value> {
    let (op, names) = match args.split_first() {
        Some((first, rest)) if first.to_str().starts_with('-') => (first.to_str(), rest),
        _ => ("-append".into(), args),
    };
    let names: Vec<String> = names.iter().map(|v| v.to_str().to_string()).collect();
    let list = if is_class {
        vm.oo.classes.get_mut(&target).map(|c| &mut c.filters)
    } else {
        vm.oo.objects.get_mut(&target).map(|o| &mut o.filters)
    };
    let Some(list) = list else {
        return ok(Value::empty());
    };
    match op.as_ref() {
        "-set" => *list = names,
        "-append" => list.extend(names),
        "-prepend" => {
            list.splice(0..0, names);
        }
        "-remove" => list.retain(|n| !names.contains(n)),
        "-clear" => list.clear(),
        other => return err(format!("unsupported slot operation \"{other}\"")),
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
    resolve_object(vm, &name.to_str()).ok_or_else(|| {
        err(format!(
            "{} does not refer to an object",
            vm.namespace_display_for_written(&name.to_str())
        ))
    })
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
        Err(message) => return err(String::from_utf8_lossy(&message).into_owned()),
    };
    // `isa` is the odd one out: `info object isa category object ?arg?` — the
    // object comes *after* the category.
    if sub == "isa" {
        return info_object_isa(vm, rest);
    }
    let Some(obj_arg) = rest.first() else {
        return err(format!(
            "wrong # args: should be \"info object {sub} object ?arg ...?\""
        ));
    };
    let obj = match object_key(vm, obj_arg) {
        Ok(k) => k,
        Err(c) => return c,
    };
    let extra = &rest[1..];
    match sub {
        "class" => {
            if let Some(cls) = extra.first() {
                let is_a =
                    resolve_class(vm, &cls.to_str()).is_some_and(|class| vm.oo.is_a(obj, class));
                ok(Value::bool(is_a))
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
            // TIP 500: the plain form reports only public declarations; the
            // `-private` form reports only the private ones.
            let private = extra.iter().any(|v| v.to_str().as_ref() == "-private");
            let o = &vm.oo.objects[&obj];
            let names = if private {
                &o.private_variables
            } else {
                &o.variables
            };
            ok(Value::list(
                names.iter().cloned().map(Value::string).collect(),
            ))
        }
        "vars" => {
            // The instance variables, glob-filtered. This reports the declared set
            // (`variable`-listed); ad-hoc `set` vars in the object
            // namespace are not enumerated.
            let pat = extra.first().map(|v| v.to_str().to_string());
            let mut names: Vec<String> = vm.oo.objects[&obj]
                .variables
                .iter()
                .filter(|n| {
                    pat.as_ref()
                        .is_none_or(|p| tcl_syntax::glob::string_match(p, n))
                })
                .cloned()
                .collect();
            names.sort();
            ok(Value::list(names.into_iter().map(Value::string).collect()))
        }
        "methods" => {
            let all = extra.iter().any(|v| v.to_str().as_ref() == "-all");
            let mut names: BTreeSet<String> = vm.oo.objects[&obj].methods.keys().cloned().collect();
            if all {
                names.extend(vm.oo.visible_methods(obj, false));
                names.remove("create");
                names.remove("new");
                names.remove("destroy");
            }
            ok(Value::list(names.into_iter().map(Value::string).collect()))
        }
        "properties" => info_object_properties(vm, obj, extra),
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
        Err(e) => return err(e.into_message()),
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

/// `info class subcommand class ?arg…?`.
pub(crate) fn info_class(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"info class subcommand ?arg ...?\"");
    };
    let sub = sub.to_str();
    let subcommands = info_oo_subcommands(InfoOoEnsembleKind::Class, vm.runtime_version());
    let sub = match subcommands.resolve(sub.as_bytes()) {
        Ok(sub) => sub,
        Err(message) => return err(String::from_utf8_lossy(&message).into_owned()),
    };
    let Some(cls_arg) = rest.first() else {
        return err(format!(
            "wrong # args: should be \"info class {sub} class ?arg ...?\""
        ));
    };
    let Some(cls) = resolve_object(vm, &cls_arg.to_str()) else {
        return err(format!("{} does not refer to an object", cls_arg.to_str()));
    };
    if !vm.oo.classes.contains_key(&cls) {
        return err(format!("\"{}\" is not a class", display_oo(vm, cls)));
    }
    let extra = &rest[1..];
    match sub {
        "superclasses" => ok(Value::list(
            vm.oo.classes[&cls]
                .supers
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
        "methods" => info_class_methods(vm, cls, extra),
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
            // TIP 500, as for `info object variables`.
            let private = extra.iter().any(|v| v.to_str().as_ref() == "-private");
            let c = &vm.oo.classes[&cls];
            let names = if private {
                &c.private_variables
            } else {
                &c.variables
            };
            ok(Value::list(
                names.iter().cloned().map(Value::string).collect(),
            ))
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

/// `info class methods class ?-all? ?-private?`.
fn info_class_methods(vm: &mut Vm, cls: OoId, extra: &[Value]) -> Completion<Value> {
    let all = extra.iter().any(|v| v.to_str().as_ref() == "-all");
    let private = extra.iter().any(|v| v.to_str().as_ref() == "-private");
    let mut names: Vec<String> = if all {
        let mut s = vm.oo.visible_methods(cls, private);
        s.remove("create");
        s.remove("new");
        s.remove("destroy");
        s.into_iter().collect()
    } else {
        let c = &vm.oo.classes[&cls];
        c.methods
            .iter()
            .filter(|(n, m)| private || m.exported || c.exported.contains(*n))
            .filter(|(n, _)| private || !c.unexported.contains(*n))
            .map(|(n, _)| n.clone())
            .collect()
    };
    names.sort();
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

/// Create a class named `class_key` (canonical), optionally running `body` as
/// its definition script. `metaclass` is the class being instantiated to build
/// it (`oo::class`, `oo::configurable`, or a user metaclass): it becomes the new
/// class's object-facet class, and — when it is `oo::configurable` or descends
/// from it — marks the new class `configurable` (TIP 558).
pub(crate) fn make_class(
    vm: &mut Vm,
    class_key: &str,
    body: Option<&Value>,
    metaclass: OoId,
) -> Completion<Value> {
    if vm.lookup_command(class_key).is_some() {
        return err(format!(
            "can't create object \"{}\": command already exists with that name",
            vm.namespace_display_for_written(class_key)
        ));
    }
    // A class is configurable when instantiated *from* `oo::configurable` (or a
    // metaclass descending from it) — an identity test, distinct from the MRO
    // walk used for `configure` availability (which inherits down subclasses).
    let configurable = Some(metaclass) == vm.oo.configurable_root
        || vm
            .oo
            .class_linear_of(metaclass)
            .iter()
            .any(|s| Some(s.provider) == vm.oo.configurable_root);
    let class_display = vm.namespace_display_for_written(class_key);
    let class_namespace = class_display
        .strip_prefix("::")
        .unwrap_or_default()
        .to_string();
    let class_id = vm.oo.allocate(class_display);
    vm.oo.classes.insert(
        class_id,
        Class {
            configurable,
            ..Class::default()
        },
    );
    vm.oo.objects.insert(
        class_id,
        Object {
            class: metaclass,
            ns: class_namespace,
            creation_id: class_id.0,
            methods: BTreeMap::new(),
            variables: Vec::new(),
            private_variables: Vec::new(),
            mixins: Vec::new(),
            exported: BTreeSet::new(),
            unexported: BTreeSet::new(),
            readable_properties: BTreeSet::new(),
            writable_properties: BTreeSet::new(),
            destroyed: false,
            filters: Vec::new(),
            filter_handling: false,
        },
    );
    vm.activate_namespace_written(class_key);
    let command_key = vm.register_written_command(class_key, Command::Object(class_id));
    vm.oo
        .command_keys
        .insert(class_id, CommandSidecarKey::visible(command_key));
    if let Some(body) = body {
        let level = vm.current_level();
        vm.oo.def_stack.push(DefScope {
            target: DefTarget::Class(class_id),
            level,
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
                append_define_frame(vm, true, class_id, &c.result.to_str());
                c
            }
            Ok(c) => c,
            Err(e) => {
                append_define_frame(vm, true, class_id, &e.message);
                err(e.message)
            }
        };
        vm.oo.def_stack.pop();
        if !res.code.is_ok() && res.code != Code::Return {
            teardown(vm, class_id);
            return res;
        }
    }
    ok(Value::string(display_oo(vm, class_id)))
}
