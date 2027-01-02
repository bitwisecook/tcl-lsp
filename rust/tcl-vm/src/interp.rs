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

//! The interpreter engine (`Vm`): a tree of interpreters sharing one native
//! call stack, each holding its own call-frame stack, command table,
//! compiled-proc registry, and variable/command/eval surface
//! (`InterpState`). Cross-interp evaluation — `interp eval`, alias crossings
//! in any direction, `interp invokehidden` — switches the engine's current
//! interpreter by swapping arena-held state (`Vm::in_interp`), so it composes
//! with every native re-entry (coroutine resume, `lsort -command`, trace/event
//! callbacks) exactly as C Tcl's shared-C-stack, different-`Tcl_Interp*`
//! model does.

mod held_value;
mod object_vars;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;
use tcl_dialect::{PackagePrefer, model::SurfaceQuery};

use tcl_bytecode::{FunctionAsm, ModuleAsm, ProcedureProvenance};
use tcl_cmd_core::environ::Environ;
use tcl_cmd_core::interp::{CHILD_BODY, Cancellation, UnsafeOperation, child_error_needs_frame};
use tcl_cmd_core::interp_limit::{self, InterpLimits, LimitRequest, LimitType};
use tcl_cmd_core::var::{VarShape, classify_miss};
use tcl_cmd_core::{CmdError, VarLookup, VarMiss, VarOp};
use tcl_core_types::RecursionLimit;
use tcl_platform::Host;
use tcl_registry::expr_surface::RuntimeExprSurface;
use tcl_registry::model::PinnedContext;
use tcl_runtime_api::completion_options::ControlOptionPolicy;
use tcl_runtime_api::error_stack::{ErrorStack, validate_error_stack};
use tcl_runtime_api::guard::{
    GuardDomain, GuardDomains, GuardError, GuardIdentity, GuardManager, GuardToken, NamespaceEvent,
};
use tcl_runtime_api::{
    ArrayElementRead, ArrayInvalidation, ArrayReadFailure, ArrayReadMiss, ArrayTarget,
    ArtefactIdentityManifest, Code, CommandEvaluation, CommandId, Commands, CompileService,
    CompileUnit, Completion, FatalTail, FileCompileInput, FrameId, FrameLinkOrigin, Frames,
    Introspect, Namespaces, NsId, ProcInfo, ProcParam, ProcedureCompilation,
    ProcedureCompileTarget, ProcedureDispatch, Procs, ROOT_NS, RegisteredBacking, Rung,
    RuntimeContext, ScriptCommandPlan, ScriptCompileTarget, Traces, VarId, VarStore, VarUnsetError,
};
use tcl_syntax::expr::{eval, parser::parse_expr_for_profile};
use tcl_syntax::text::TclText;

use crate::command::{
    BuiltinFn, Command, EnsembleDef, ProcDef, completion_from_cmd_error, err_with_code,
    lookup_error, register_builtins, settle_control_options,
};
use crate::compiled::{CompiledUnit, CompilerProvenance};
use crate::error::TclError;
use crate::expr::ExprEval;
use crate::frame::CallFrame;
use crate::recent::Recent;
// The default capability host, picked by target. Everywhere with an operating
// system under it — including `wasm32-wasip1`, where `std::time` and `std::env`
// both work — that is the full-capability std-backed `NativeHost`. On
// `wasm32-unknown-unknown` there is no OS at all and `std::time::SystemTime::now`
// *panics*, so the browser host reads the wall clock from JavaScript instead
// (see the WASM host below). `runtime/rust`'s `Interp::new` makes the same
// split for the same reason.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use crate::host_native::NativeHost as DefaultHost;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use crate::host_wasm::BrowserHost as DefaultHost;
use crate::value::Value;
use crate::vars::{VarArena, VarState as Local, VarState, VarTable};

type CommandSlot = tcl_runtime_api::CommandSlot<String>;
type NamespacePath = tcl_runtime_api::command_identity::StaticNamespacePath;

#[derive(Clone, Copy)]
enum WrittenCommandBinding {
    InternHolder,
    Alias,
    Rename,
}

/// The proc-call recursion bound (C Tcl's default `interp recursionlimit`).
/// A deeper nesting is a catchable error, not a native stack overflow.
pub(crate) const RECURSION_LIMIT: usize = 1000;

/// A semantic `upvar` link failure. The variable resolver decides which home
/// each side denotes; command adapters only render Tcl's operation-specific
/// message and error code.
#[derive(Clone, Copy)]
pub(crate) enum UpvarLinkError {
    /// The other-variable names an absent namespace.
    TargetNamespace,
    /// The other-variable names an element of something that isn't an array.
    TargetNotArray,
    /// A namespace cell would point into a shorter-lived procedure frame.
    Inverted,
    /// The alias name has array-element shape.
    LocalElement,
    /// The alias names an absent namespace.
    LocalNamespace,
    /// The alias and the target are the same cell.
    SelfLink,
    /// The alias already names a defined scalar or array cell.
    Exists,
    /// The alias owns traces, which cannot be discarded by link installation.
    Traced,
}

/// A typed failure while moving a command between an interpreter's visible
/// and hidden tables.  The command adapter turns these identities into Tcl's
/// structured error completions; keeping them typed here prevents an ordinary
/// user error with similar wording from being misclassified later.
#[derive(Debug)]
pub(crate) enum CommandVisibilityError {
    InvalidHiddenToken,
    HideNonGlobal,
    ExposeNonGlobal,
    MissingCommand(String),
    MissingHiddenToken(String),
    AlreadyHidden(String),
    CommandExists(String),
    InterpreterGone,
}

impl CommandVisibilityError {
    pub(crate) fn into_completion(self, release: tcl_dialect::TclVersion) -> Completion<Value> {
        match self {
            Self::InvalidHiddenToken => err_with_code(
                "cannot use namespace qualifiers in hidden command token (rename)",
                "TCL VALUE HIDDENTOKEN",
            ),
            Self::HideNonGlobal => err_with_code(
                "can only hide global namespace commands (use rename then hide)",
                "TCL HIDE NON_GLOBAL",
            ),
            Self::ExposeNonGlobal => {
                completion_from_cmd_error(tcl_cmd_core::interp::expose_to_namespace(release))
            }
            Self::MissingCommand(name) => crate::command::unknown_command(&name),
            Self::MissingHiddenToken(name) => lookup_error(
                format!("unknown hidden command \"{name}\""),
                "HIDDENTOKEN",
                &name,
            ),
            Self::AlreadyHidden(name) => err_with_code(
                format!("hidden command named \"{name}\" already exists"),
                "TCL HIDE ALREADY_HIDDEN",
            ),
            Self::CommandExists(name) => err_with_code(
                format!("exposed command \"{name}\" already exists"),
                "TCL EXPOSE COMMAND_EXISTS",
            ),
            Self::InterpreterGone => err("interpreter no longer exists"),
        }
    }
}

/// Native-stack bound on `TclOO` methods called where the activation stack
/// cannot take them: a script callback such as `lsort -command`, or a trace.
/// Every such call is a nested native run of the interpreter, and about 45 of
/// them overflow a 2 MiB thread. Other method calls push activations and are
/// bounded by `interp recursionlimit`.
const OO_DISPATCH_DEPTH_LIMIT: RecursionLimit = RecursionLimit(20);

/// The display form of a canonical (unrooted) namespace name: `""` → `::`,
/// `foo` → `::foo`. C's `Namespace.fullName`.
pub(crate) fn display_namespace(canonical: &str) -> String {
    if canonical.is_empty() {
        "::".to_string()
    } else {
        format!("::{canonical}")
    }
}

/// `interp debug`'s one option word (`debugTypes[]`, `tclInterp.c`): C resolves
/// it with `Tcl_GetIndexFromObj(…, "debug option", 0)`, so `-f`/`-fr`
/// abbreviate and a miss is `bad debug option "…": must be -frame` — a
/// one-entry table is never `ambiguous`, not even for the empty word.
const DEBUG_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("debug option", &["-frame"]);

/// The child-as-command (`$child sub …`) subcommand words, in C table order
/// (`options[]` in `NRChildCmd`, `tclInterp.c`), resolved with
/// `Tcl_GetIndexFromObj(…, "option", 0)` — so `ev` abbreviates `eval` and the
/// empty word is `ambiguous option ""`.
///
/// Child-interpreter subcommands dispatched by this runtime.
pub(crate) const CHILD_OPTIONS: &[&str] = &[
    "alias",
    "aliases",
    "bgerror",
    "debug",
    "eval",
    "expose",
    "hide",
    "hidden",
    "issafe",
    "invokehidden",
    "limit",
    "marktrusted",
    "recursionlimit",
    "set",
];

pub(crate) fn interp_options(vm: &Vm, options: &'static [&'static str]) -> &'static [&'static str] {
    crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "interp",
        options,
    )
}

/// The on-demand autoloader bootstrap (see [`Vm::init_auto_load`]). A focused
/// subset of C's `init.tcl`: `auto_load_index` seeds the embedded library
/// procs, then reads each `tclIndex` on `auto_path` (which sets
/// `auto_index(cmd)` to a `::tcl::Pkg::source <file>` loader), `auto_load`
/// evaluates that loader on first reference, and `unknown` drives it —
/// erroring `invalid command name` when no loader applies. The loaded command
/// completes as if called directly: `unknown` passes its completion on and
/// trims its own `uplevel` from the stack trace. No auto-exec of external
/// programs (the VM is not a shell).
const AUTO_LOAD_BOOTSTRAP: &str = r#"
@PKG@
proc auto_load_index {} {
    global auto_index dir
    array set auto_index @EMBEDDED@
    foreach dir $::auto_path {
        set f [file join $dir tclIndex]
        if {[file exists $f]} { source $f }
    }@LIBRARY_INDEX@
}
proc auto_load {cmd args} {
    global auto_index
    if {![info exists auto_index]} { auto_load_index }
    set bare [string trimleft $cmd :]
    foreach name [list $cmd ::$bare $bare] {
        if {[info exists auto_index($name)]} {
            uplevel #0 $auto_index($name)
            if {[llength [info commands $cmd]]} { return 1 }
            if {[llength [info commands ::$bare]]} { return 1 }
        }
    }
    return 0
}
proc unknown args {
    set cmd [lindex $args 0]
    if {[auto_load $cmd]} {
        set code [catch {uplevel 1 $args} msg@OPTIONS@]
        if {$code != 1} {
            @RETHROW@
        }
        set info $::errorInfo
        set word $args
        if {[string length $word] > 150} { set word [string range $word 0 149]... }
        foreach tail [list "\n    (\"uplevel\" body line 1)\n    invoked from within\n\"uplevel 1 \$args\"" "\"$word\"" "\n    invoked from within\n" "\n    while executing\n"] {
            set last [string last $tail $info]
            if {$last >= 0 && $last + [string length $tail] == [string length $info]} {
                set info [string range $info 0 [expr {$last - 1}]]
            }
        }
        if {$info eq $msg} { return -code error -errorcode $::errorCode $msg }
        return -code error -errorcode $::errorCode -errorinfo $info $msg
    }
    # `unknown` is bootstrap Tcl shared by every emulated release.  `throw`
    # did not exist in 8.4/8.5, so using it here recursively invokes `unknown`
    # precisely when an older profile rejects a newer command.
    return -code error @LOOKUP_ERRORCODE@ "invalid command name \"$cmd\""
}
if {![info exists ::auto_path]} { set ::auto_path {} }
if {![llength $::auto_path] && [info exists ::tcl_library] && $::tcl_library ne ""} { lappend ::auto_path $::tcl_library }
"#;

/// Build an `OK` completion (empty options dict).
pub(crate) fn ok(result: Value) -> Completion<Value> {
    Completion::new(Code::Ok, result, Value::empty())
}

/// Build an `ERROR` completion from a message (empty options dict).
pub(crate) fn err(message: impl Into<String>) -> Completion<Value> {
    let m: String = message.into();
    Completion::new(Code::Error, Value::string(m), Value::empty())
}

/// Build an `ERROR` completion carrying the canonical
/// `wrong # args: should be "usage"` arity message (the
/// [`tcl_cmd_core::CmdError::wrong_args`] catalogue text).
pub(crate) fn err_wrong_args(usage: &str) -> Completion<Value> {
    err(tcl_cmd_core::CmdError::wrong_args(usage).into_message())
}

/// `&str` view of a [`tcl_cmd_core::namespace`] byte-op result (the ops slice
/// at ASCII `:` boundaries, so a `&str` input yields valid UTF-8).
fn str_slice(b: &[u8]) -> &str {
    core::str::from_utf8(b).expect("subslice of valid UTF-8")
}

/// Join `name`'s `::`-separated segments with single separators — colon runs
/// collapse via the canonical [`tcl_syntax::naming::qualifier_segments`] split.
fn join_segments(name: &str) -> String {
    let segs = tcl_syntax::naming::qualifier_segments(name.as_bytes());
    let mut out = String::with_capacity(name.len());
    for (i, s) in segs.iter().enumerate() {
        if i > 0 {
            out.push_str("::");
        }
        out.push_str(core::str::from_utf8(s).expect("subslice of valid UTF-8"));
    }
    out
}

/// Whether `name` denotes the global command namespace: it carries no
/// qualifiers beyond an optional leading separator run. The shared namespace
/// owner makes `::::foo` global too.
fn is_global_command(name: &str) -> bool {
    tcl_cmd_core::namespace::qualifiers(name.as_bytes()).is_empty()
}

/// Stable identity of one interpreter in this VM's arena (a slot index).
/// Identities are never reused: a deleted interp's id stays dead forever, so
/// an alias or pending callback holding a stale id can never accidentally
/// address a same-named successor (C's `Tcl_Interp*` identity rule —
/// tclsh-pinned: recreating a deleted target does not resurrect its aliases).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct InterpId(usize);

/// The root interpreter's id (slot 0, never deleted).
pub(crate) const ROOT_INTERP: InterpId = InterpId(0);

/// One arena slot: an interp's parked state plus the lifecycle bookkeeping
/// that must stay addressable while the state itself is executing.
struct InterpSlot {
    /// The interp's state while it is NOT the currently-executing one.
    /// Exactly one live interp has `None` here at any time — the current one,
    /// whose state is in [`Vm::state`].
    parked: Option<Box<InterpState>>,
    /// In-flight evaluations addressing this interp (the innermost current
    /// activation plus every buried re-entry). Guards teardown: `interp
    /// delete` on an active interp defers the state drop until this reaches
    /// zero (C's `Tcl_Preserve`/`Tcl_Release` — tclsh-pinned: a child's
    /// in-flight eval runs to completion after its deletion).
    active: u32,
    /// Deleted while active: unreachable by name/path, state torn down when
    /// the last in-flight evaluation unwinds.
    dying: bool,
    /// The interp that created this one (`None` for the root).
    parent: Option<InterpId>,
}

impl InterpSlot {
    fn is_root(&self) -> bool {
        self.parent.is_none()
    }
}

/// Engine-level record of one cross-interp alias: deleting the TARGET interp
/// must remove the alias command from its SOURCE interp (C keeps a per-interp
/// target table for exactly this sweep — tclsh-pinned: after `interp delete
/// b`, an `a`-side alias into `b` is gone from `info commands`).
struct AliasBackref {
    source: InterpId,
    key: CommandSidecarKey,
    target: InterpId,
}

/// Canonicalise a command name's separators into the VM's key form: a run of
/// two or more colons is **one** separator (C's `TclGetNamespaceForQualName` —
/// `foo:::bar` names `foo::bar`), the leading root drops (keys are unrooted),
/// and a trailing run survives as a single `::` — it names the empty-tailed
/// (`{}`) command in the qualified namespace (`proc quux::: {} {}` defines
/// `::quux::`, tclsh8.6-verified). Borrows when `name` is already in key form
/// (a lone leading/interior `:` is an ordinary name character).
pub(crate) fn canonical_cmd_key(name: &str) -> std::borrow::Cow<'_, str> {
    if !name.starts_with(':') && !name.contains(":::") {
        return std::borrow::Cow::Borrowed(name);
    }
    let mut out = join_segments(name);
    if !out.is_empty() && tcl_syntax::naming::ends_with_separator(name.as_bytes()) {
        out.push_str("::");
    }
    std::borrow::Cow::Owned(out)
}

/// Canonicalise a namespace name's separators: as [`canonical_cmd_key`], but a
/// trailing separator run drops entirely — `namespace eval c::: {}` creates
/// `::c` (tclsh8.6-verified), never a namespace named `c::`.
pub(crate) fn canonical_ns_name(name: &str) -> std::borrow::Cow<'_, str> {
    if !name.starts_with(':') && !name.contains(":::") && !name.ends_with("::") {
        return std::borrow::Cow::Borrowed(name);
    }
    std::borrow::Cow::Owned(join_segments(name))
}

/// The retained `TCL_STRING_KEYS` tables an interpreter root starts with: the
/// global holder always has one, empty and at Tcl's four static buckets.
fn root_hash_order() -> HashMap<NsId, tcl_cmd_core::namespace::TclStringHashOrder> {
    HashMap::from([(
        ROOT_NS,
        tcl_cmd_core::namespace::TclStringHashOrder::default(),
    )])
}

/// [`tcl_syntax::naming::key_holder_and_tail`] for the VM's **unrooted** key
/// convention: root the key, split by the construction-inverse rule, and
/// unroot the holder.  Distinct from the written-name colon-run split — an
/// unrooted key can begin with `::` when a namespace is named `:`, and
/// the all-colon disambiguation differs between the rooted and unrooted
/// grammars.
pub(crate) fn key_holder_and_tail_unrooted(key: &str) -> (String, String) {
    let rooted = format!("::{key}");
    let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(&rooted);
    let holder = holder.strip_prefix("::").unwrap_or(holder);
    (holder.to_string(), tail.to_string())
}

/// Quote a trace-callback argument as a single Tcl word: empty or
/// whitespace-bearing values are brace-wrapped, simple words are passed bare.
fn tcl_brace(s: &str) -> String {
    if s.is_empty() || s.contains(char::is_whitespace) || s.contains(['[', ']', '$', '{', '}']) {
        format!("{{{s}}}")
    } else {
        s.to_string()
    }
}

/// Split an `arr(key)` variable reference into `(base, key)`, or `None` for a
/// plain scalar/array name — `TclObjLookupVarEx`'s rule, from the shared
/// naming owner. Both halves may be empty: `(x)` is element `x` of the array
/// named `""`.
fn elem_ref(name: &str) -> Option<(&str, &str)> {
    tcl_syntax::naming::split_element_ref(name)
}

/// The bytecode VM: the engine driving a tree of interpreters.
///
/// Every interpreter's state lives in one arena (`interps`), addressed by a
/// stable [`InterpId`]; the currently-executing interp's state is held
/// directly in `state` (hot: `Deref` target, one pointer hop). Cross-interp
/// evaluation — `interp eval`, alias crossings, `interp invokehidden` — is a
/// plain nested native call with the two states swapped (C's shared C stack
/// with a different `Tcl_Interp*`), so re-entering an interpreter that is
/// already executing deeper on the stack is legal: its persistent state stays
/// addressable in the arena throughout.
pub struct Vm {
    /// Process-unique identity for embedder artefacts. A reusable compiled
    /// handle belongs to the VM that compiled it; generations alone are not a
    /// cross-VM identity domain.
    pub(crate) owner_nonce: u64,
    /// The currently-executing interpreter's state ([`Deref`] target).
    state: Box<InterpState>,
    /// Which interp `state` belongs to.
    cur: InterpId,
    /// All interpreters ever created; slot 0 is the root. Slots are never
    /// removed — a deleted interp's slot stays, `parked: None`, `dying`.
    interps: Vec<InterpSlot>,
    /// Count of nested [`Vm::drive`](crate::exec) invocations — the host
    /// re-entry counter. A `yield` is legal only at the depth its coroutine's
    /// driver started at; a deeper depth means a `catch`/`uplevel`/`eval`/
    /// `lsort -command`/OO-method/cross-interp re-entry sits between, so the
    /// suspend is rejected (`cannot yield: C stack busy`) — including across
    /// an interp boundary, exactly as C Tcl's non-NRE cross-interp eval
    /// (tclsh-pinned).
    pub(crate) activation_depth: usize,
    next_frame_id: u64,
    /// Mutable standard-channel handles shared by every interpreter in this
    /// VM, just like the process-wide handles in C Tcl.
    pub(crate) standard_channels: RefCell<tcl_cmd_core::channel::StandardChannelConfigs>,
    /// What `stdin` reads, which every interpreter in this VM shares.
    pub(crate) standard_input: RefCell<crate::cmd_chan::StandardInput>,
    /// Monotonic counter for minting fresh channel ids, which no two
    /// interpreters of the tree share.
    chan_counter: u32,
    /// The argument-count error now unwinding, until a command logs it.
    pub(crate) arity_error: Option<Box<tcl_registry::usage::ArityError>>,
    /// Whether a member command of a shipped ensemble has been replaced,
    /// removed or added since this VM was made ([`Self::command_is_shipped`]
    /// tells which).
    members_changed: bool,
    /// Whether an embedder's whitelist has narrowed the command table: an
    /// ensemble it kept works without its member commands.
    pub(crate) members_withheld: bool,
    /// The rewrites, outermost first, that made the command to dispatch next.
    pub(crate) rewrites: Vec<crate::arity::Rewrite>,
    /// The event loop is shared by the interpreter tree. Each callback records
    /// the interpreter in which it was scheduled.
    pub(crate) events: crate::cmd_event::EventQueue,
    /// Mutable `encoding system` state shared by the interpreter tree. The
    /// host supplies its initial value; changing it affects only channels
    /// opened afterwards.
    system_encoding: tcl_cmd_core::encoding::Encoding,
    /// Cross-interp alias records for the target-death sweep. Appended when a
    /// [`Command::CrossAlias`] registers; entries are validated lazily at
    /// sweep time (a stale entry — alias since removed or source dead — is
    /// skipped).
    alias_backrefs: Vec<AliasBackref>,
    /// The precision `Tcl_PrintDouble` prints at, which `tcl_precision`
    /// sets: thread data in C, so one value for the whole interpreter tree.
    precision: u8,
}

/// The whole storage of a namespace token whose deletion is waiting for its
/// last active frame — C's `activationCount > 0` branch of
/// `Tcl_DeleteNamespace`, which marks `NS_DYING`, unlinks the parent edge and
/// leaves the contents in place.
///
/// C can leave them where they are: a `Namespace` owns its own `cmdTable`,
/// `varTable` and `childTable`. The VM's tables are flat and keyed by
/// canonical name, so a retained `N::q` and the `N::q` of a namespace
/// recreated under the same spelling would be one entry. The retained token's
/// subtree therefore moves out of the live tables into this record, which only
/// the frames holding the token can reach.
struct RetainedNamespace {
    /// The retained token's own id — the key this record is filed under.
    root: NsId,
    /// Every canonical namespace name at or below the token, with its id.
    subtree: HashMap<NamespacePath, NsId>,
    commands: HashMap<String, Command>,
    generations: HashMap<String, u64>,
    imported: HashMap<String, ImportBinding>,
    builtin_identities: HashMap<String, String>,
    command_orders: HashMap<NsId, tcl_cmd_core::namespace::TclStringHashOrder>,
    child_orders: HashMap<NsId, tcl_cmd_core::namespace::TclStringHashOrder>,
    exports: HashMap<NsId, Vec<String>>,
    paths: HashMap<NsId, Vec<NsId>>,
    unknowns: HashMap<NsId, Vec<Value>>,
}

/// Namespace-token deferral state: how many call frames are running in each
/// token (C's `Namespace.activationCount`, which `Tcl_PushCallFrame` bumps for
/// every frame — proc, `apply`, `TclOO` method, `namespace eval`/`inscope`),
/// and the storage of the tokens a non-zero count is keeping alive.
#[derive(Default)]
struct NamespaceDeferral {
    counts: HashMap<NsId, u32>,
    /// Retained storage of each deferred token, keyed by that token's id.
    retained: HashMap<NsId, RetainedNamespace>,
    /// Every token id inside a retained subtree → the id of the record holding
    /// it. A frame may hold a retained *descendant*, when the delete recursion
    /// never reached it.
    owners: HashMap<NsId, NsId>,
    /// Namespace tokens currently inside `TclTeardownNamespace`. Each exact
    /// namespace is already non-existent to Tcl callbacks, but its command
    /// table remains live until token deletion completes. Descendants are not
    /// marked dying until their own recursive teardown begins.
    dying: HashSet<NsId>,
    /// The dying namespaces whose own commands are gone and whose children are
    /// being torn down.
    deleting_children: HashSet<NsId>,
}

impl RetainedNamespace {
    fn new(root: NsId) -> Self {
        Self {
            root,
            subtree: HashMap::new(),
            commands: HashMap::new(),
            generations: HashMap::new(),
            imported: HashMap::new(),
            builtin_identities: HashMap::new(),
            command_orders: HashMap::new(),
            child_orders: HashMap::new(),
            exports: HashMap::new(),
            paths: HashMap::new(),
            unknowns: HashMap::new(),
        }
    }
}

/// A retained token's immediate children, in child-table order.
fn retained_children_of(
    record: &RetainedNamespace,
    parent: NsId,
    parents: &[Option<NsId>],
    arena: &[NamespacePath],
) -> Vec<NsId> {
    record.child_orders.get(&parent).map_or_default(|order| {
        order
            .keys()
            .into_iter()
            .filter_map(|tail| {
                let tail = core::str::from_utf8(tail).ok()?;
                record.subtree.values().find_map(|id| {
                    (parents.get(id.0 as usize).copied().flatten() == Some(parent)
                        && arena
                            .get(id.0 as usize)
                            .and_then(|path| path.last())
                            .is_some_and(|segment| segment == tail))
                    .then_some(*id)
                })
            })
            .collect()
    })
}

/// Identity domain for metadata that follows a command binding.  Tcl permits
/// a hidden token and a visible command to have the same spelling at the same
/// time; consequently a bare `String` is not a command identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CommandSidecarKey {
    Visible(String),
    Hidden(String),
}

/// One namespace-import command token. The source edge alone is not a stable
/// identity: a delete trace can re-import the same source at the same name
/// while the original token is being retired. The generation distinguishes
/// that replacement so the outer deletion leaves it intact.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CommandTokenIdentity {
    key: CommandSidecarKey,
    generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ImportBinding {
    origin: CommandTokenIdentity,
    generation: u64,
}

/// A namespace-import graph mutation rejected before the destination binding
/// changes. The command layer maps each variant to Tcl's stable error code.
#[derive(Debug)]
pub(crate) enum NamespaceImportError {
    Overwrite { command: String },
    Loop { pattern: String, command: String },
}

impl NamespaceImportError {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Overwrite { command } => {
                format!("can't import command \"{command}\": already exists")
            }
            Self::Loop { pattern, command } => format!(
                "import pattern \"{pattern}\" would create a loop containing command \"::{command}\""
            ),
        }
    }

    pub(crate) const fn error_code(&self) -> &'static str {
        match self {
            Self::Overwrite { .. } => "TCL IMPORT OVERWRITE",
            Self::Loop { .. } => "TCL IMPORT LOOP",
        }
    }
}

/// A stable snapshot of one imported command token. Its direct import refs are
/// queried only after this token's delete trace has run, in Tcl `ImportRef`
/// order (newest first), so callback-created imports join the dying token's
/// cascade while imports of a same-name replacement token survive.
#[derive(Clone, Debug)]
struct ImportRetirementNode {
    token: CommandTokenIdentity,
    binding: ImportBinding,
}

/// Relocation-aware identity held by an in-flight command operation.
///
/// Hide, expose, and rename move a command's sidecar domain while its body may
/// still be running. Every active consumer shares this cell, so a relocation
/// updates coroutine parking/retirement and execution-trace leave delivery as
/// one operation.
#[derive(Clone, Debug)]
pub(crate) struct CommandSidecarHandle(Rc<RefCell<Option<CommandSidecarKey>>>);

impl CommandSidecarHandle {
    /// The binding this operation still belongs to.  A deletion detaches an
    /// in-flight handle before Tcl can create another binding at the same
    /// spelling, so it can never be retargeted to that later lifecycle.
    pub(crate) fn key(&self) -> Option<CommandSidecarKey> {
        self.0.borrow().clone()
    }

    /// A handle that belongs to no command binding, for an invocation of a
    /// command the table no longer holds.
    pub(crate) fn detached() -> Self {
        Self(Rc::new(RefCell::new(None)))
    }

    /// Whether this in-flight operation still belongs to a command binding.
    /// Deletion clears the cell before Tcl callbacks run; trace iteration must
    /// re-check this after every re-entrant callback rather than continuing a
    /// cloned pre-mutation trace list.
    pub(crate) fn is_attached(&self) -> bool {
        self.0.borrow().is_some()
    }
}

impl CommandSidecarKey {
    pub(crate) fn visible(name: impl Into<String>) -> Self {
        Self::Visible(name.into())
    }

    pub(crate) fn hidden(name: impl Into<String>) -> Self {
        Self::Hidden(name.into())
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Visible(name) | Self::Hidden(name) => name,
        }
    }

    fn into_name(self) -> String {
        match self {
            Self::Visible(name) | Self::Hidden(name) => name,
        }
    }
}

/// Metadata and any release-hidden destination displaced while a command is
/// temporarily installed under a new name.  A rename can still be refused
/// after installation when it would make an alias loop, so this keeps the
/// command-table mutation reversible as one semantic operation.
pub(crate) struct CommandRenameTransaction {
    old_key: String,
    new_key: String,
    /// Retained namespace record that owns the source table entry, if any.
    /// The entry stays in that record through validation and is materialised
    /// only once the rename can no longer be rejected.
    source_retained_root: Option<NsId>,
    source_generation: u64,
    source_import_binding: Option<ImportBinding>,
    source_builtin_identity: Option<String>,
    /// Whether the source was an engine-installed `TclOO` root. Like
    /// `source_builtin_identity`, this is an *identity* that must travel with
    /// the command: `rename oo::configurable myconf` leaves a command that is
    /// still the registry's `oo::configurable`, so it must still vanish on a
    /// release that has no such builtin.
    source_registry_object_root: Option<String>,
    cross_alias_target: Option<InterpId>,
}

impl CommandRenameTransaction {
    pub(crate) fn old_key(&self) -> &str {
        &self.old_key
    }

    pub(crate) fn new_key(&self) -> &str {
        &self.new_key
    }
}

impl std::ops::Deref for Vm {
    type Target = InterpState;

    #[inline]
    fn deref(&self) -> &InterpState {
        &self.state
    }
}

impl std::ops::DerefMut for Vm {
    #[inline]
    fn deref_mut(&mut self) -> &mut InterpState {
        &mut self.state
    }
}

/// Trust state for bytecode that may bypass ordinary command lookup.
///
/// Registration is intentionally ignored while the interpreter installs its
/// own baseline. Once bootstrap ends, every live command-table mutation bumps
/// the binding generation checked by compiled artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandSemantics {
    Bootstrapping,
    Tracking,
}

/// Whether the invocation being dispatched is one the release compiled into
/// a procedure body ([`PendingControl::procedure_body`]).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ProcedureBodyDispatch {
    /// For the activations the command runs its body in as it runs.
    pub(crate) dispatch: bool,
    /// For the activation the command deferred to the explicit stack.
    pub(crate) deferred: bool,
}

/// Where the words of a command being dispatched come from.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DispatchedWords {
    /// An alias, an ensemble or a handler built them.
    #[default]
    Built,
    /// The source command of the invoking instruction.
    Source,
}

/// The `errorInfo` the `leave` traces of an unwinding procedure see.
#[derive(Default)]
pub(crate) enum LeavingErrorInfo {
    /// The error's own trace.
    #[default]
    Current,
    /// The trace as it was before the procedure's call was logged, or none.
    Noted(Option<String>),
}

/// Control state shared by the interpreter's evaluations.
#[derive(Default)]
pub(crate) struct PendingControl {
    cancellation: Cancellation,
    /// Active evaluations in this interpreter, including native re-entry.
    pub(crate) evaluation_depth: usize,
    /// Event completions waiting for the background-error idle handler.
    pub(crate) background_errors: tcl_cmd_core::event::BackgroundErrors<Completion<Value>>,
    /// Body deferred by `eval`/`uplevel`/`apply` to the explicit stack.
    pub(crate) eval: Option<crate::exec::EvalReq>,
    /// Catch body whose completion is absorbed by the catch epilogue.
    pub(crate) catch: Option<crate::exec::CatchReq>,
    /// Scanner-driven substitution request.
    pub(crate) subst: Option<crate::exec::SubstReq>,
    /// Runtime `foreach`/`lmap` request.
    pub(crate) each_loop: Option<crate::exec::EachLoopReq>,
    /// Next body, handler, or `finally` phase of a `try`.
    pub(crate) try_phase: Option<crate::cmd_try::TryReq>,
    /// The running unit of the invocation being dispatched, where the release
    /// compiled the invoked command into it: an activation the command runs
    /// its body in, synchronously or deferred, runs in that unit
    /// ([`crate::release_units`]).
    pub(crate) release_dispatch: Option<crate::release_units::InheritedUnit>,
    /// The same unit, for the activation the dispatched invocation deferred
    /// to the explicit stack.
    pub(crate) release_unit: Option<crate::release_units::InheritedUnit>,
    /// Whether the invocation being dispatched is one the release compiled
    /// into a procedure body, whose body it then compiled as part of it.
    pub(crate) procedure_body: ProcedureBodyDispatch,
    /// How the emulated release compiles the command the invoke dispatching
    /// now runs ([`tcl_bytecode::Instruction::release_compiled`]); a control
    /// builtin that reads its words as that compiled command does takes it
    /// at entry.
    pub(crate) release_compiled: Option<tcl_bytecode::ReleaseCompiled>,
    /// The argument-count error of a procedure call that is dispatched but not
    /// yet entered.
    pub(crate) call_error: Option<Completion<Value>>,
    /// Words an unknown-command handler's invocation adds before the words
    /// that missed, for the procedure activation it is about to start.
    pub(crate) handler_words: usize,
    /// The command being dispatched is invoked from the top-level script's
    /// own activation, with no other command active (C's `numLevels == 1`).
    pub(crate) top_level_command: bool,
    /// What the `leave` traces of the procedure now unwinding see.
    pub(crate) leaving_error_info: LeavingErrorInfo,
    /// Where the words being dispatched come from.
    pub(crate) dispatched_words: DispatchedWords,
    /// The line of the enclosing body before the one the command
    /// substitution `EVAL_STK` is about to run starts on.
    pub(crate) script_line_base: u32,
    /// The text of a script about to run as part of the current command, one
    /// with folded lines.
    pub(crate) script_text: Option<Box<str>>,
    /// Next `package unknown` or `package ifneeded` script of a require.
    pub(crate) package: Option<crate::cmd_package::PackageReq>,
    /// Body of a `dict with` or `dict update`.
    pub(crate) dict_body: Option<crate::cmd_dict::DictBodyReq>,
    /// The activation a method call, `namespace eval` or `source` prepared.
    pub(crate) activation: Option<Box<crate::exec::Frame>>,
    /// The procedure body unwinding now failed to compile
    /// ([`FatalTail::compile_info`]), so its frame reads `compiling body`.
    pub(crate) body_compile_failed: bool,
    /// The next unit run is a chunk `tclsh` records in its history
    /// ([`Vm::eval_source_commands`]).
    pub(crate) record_history: bool,
    /// The script a builtin is about to evaluate directly, as the text it
    /// compiles and the values its words are ([`Vm::script_evaluation`]).
    pub(crate) direct_script: Option<(String, Vec<Value>)>,
}

/// A script ready to run: its activation and the parse error to raise after
/// it, or the completion of one that does not run.
enum ScriptStart {
    Run(Box<crate::exec::Frame>, Option<FatalTail>),
    Done(Completion<Value>),
}

/// How a `source`d file ends: `info script` names the file before it again,
/// and an error names this one.
pub(crate) struct SourceExit {
    path: String,
    previous_filename: Option<Value>,
}

impl SourceExit {
    /// Put back what `info script` named, for a file that will not complete.
    pub(crate) fn restore(self, vm: &mut Vm) {
        vm.script_filename = self.previous_filename;
    }

    pub(crate) fn settle(self, vm: &mut Vm, mut c: Completion<Value>) -> Completion<Value> {
        vm.script_filename = self.previous_filename;
        // An error the `return` settles to names no file, as C's `else if`.
        if c.code == Code::Return {
            vm.update_return_info(&mut c);
        } else if c.code == Code::Error {
            let text =
                tcl_cmd_core::error::file_frame_text(self.path.as_bytes(), vm.runtime_version());
            let line = vm.error_line();
            let message = c.result.to_str().to_string();
            vm.seed_error_info_frame(
                &message,
                &format!("\n    ({} line {line})", String::from_utf8_lossy(&text)),
            );
            vm.clear_error_logged();
        }
        c
    }
}

/// One interpreter's complete state: command table, namespaces, call frames,
/// error state, traces, coroutines, channels, children. The engine ([`Vm`])
/// executes with exactly one of these current at a time and swaps between
/// them at interpreter boundaries.
#[derive(Default)]
struct PackageState {
    /// Provided packages → version (`package provide`/`require`).
    packages: HashMap<String, String>,
    /// Package name → version → loader (`package ifneeded`).
    package_ifneeded: HashMap<String, tcl_cmd_core::package::PackageLoaders<PackageLoader>>,
    /// Selected package loaders currently being evaluated. Tcl uses the
    /// selected loader's required name/version as a circular-dependency guard;
    /// the stack matters because loaders may require other packages. A loader
    /// suspended in a coroutine finishes out of order, so each entry carries
    /// the token its `begin_package_loading` handed out.
    package_loading: Vec<(PackageLoadToken, String, String)>,
    /// The token the next selected loader receives.
    next_loading_token: u64,
    /// Packages whose selected loaders are running, innermost last: the
    /// package a file read by `source` is recorded for. Unlike
    /// `package_loading`, `package forget` leaves an entry in place, so a
    /// loader that forgets itself still records the files it sources later.
    package_file_owners: Vec<(PackageLoadToken, String)>,
    /// Files recorded for each package while its loader ran (`package files`).
    package_files: HashMap<String, Vec<String>>,
    /// Libraries loaded into this interpreter, `(file name, prefix)` in the
    /// order they were loaded (`info loaded`). The file name is empty for one
    /// linked into the program.
    loaded_libraries: Vec<(String, String)>,
}

/// A `package ifneeded` script and the script file that registered it, which
/// `package files` reports first when the loader is selected.
struct PackageLoader {
    script: String,
    index: Option<String>,
}

/// Identifies one selected loader's circular-dependency marker, so its
/// completion retires exactly that marker.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PackageLoadToken(u64);

/// A compiled function and the manifest of the module it came from.
pub(crate) type CompiledFunction = (Rc<FunctionAsm>, Option<Arc<ArtefactIdentityManifest>>);

/// The guard machinery's record of command tokens, by token generation.
#[derive(Default)]
struct GuardedCommands {
    /// The stable semantic identities attested for each command token, by the
    /// token's generation. A generation follows its command through rename and
    /// hide, and a replacement or deletion leaves the old entry unreachable, so
    /// an attestation lasts exactly as long as the command it describes.
    /// Ordinary command registration cannot authorise a fast path.
    attested: std::cell::RefCell<HashMap<u64, BTreeSet<GuardIdentity>>>,
    /// The command tokens an embedder registered through
    /// [`Vm::register_guarded_builtin`]. Such a handler is the embedder's
    /// implementation of a command and never this VM's own, so a unit
    /// specialised for the shipped builtin of its name is not admitted over it,
    /// as it is not over a native command or a procedure. It follows its token
    /// through rename and hide, as an attestation does.
    host: HashSet<u64>,
}

/// The scripts runtime evaluation has compiled, both forms. Each map keeps only
/// the scripts of late ([`Recent`]), as a loop may build a new one on every pass.
#[derive(Default)]
struct ScriptCaches {
    folded: crate::cmd_frames::FoldedLiterals,
    /// Cache of compiled scripts for the runtime-`eval` / command-substitution
    /// path (`eval_source`), keyed by constructed namespace and source text.
    /// Compilation is a pure function of those values and the currently
    /// selected profile, so a script
    /// re-evaluated every loop iteration — a `switch`/`if`/`while` body, a
    /// `[subst]`ed command, a tcltest `-body` — compiles once instead of each
    /// time. This is the dominant cost in the tcltest workload. The key also
    /// carries [`ScriptCompileTarget::evaluation`].
    fast: Recent<(String, String, CommandEvaluation), Rc<ModuleAsm>>,
    /// Plain-dispatch counterpart of [`Self::fast`] — the SAME source
    /// text compiled with [`CompileService::compile_plain_dispatch_for_profile`]
    /// instead of
    /// [`compile`](CompileService::compile), used whenever
    /// [`Self::requires_plain_command_dispatch`] is true. A step-traced proc's
    /// `if`/`while`/`foreach`/`eval`/`uplevel`/`catch`/`try`/… bodies all funnel through
    /// `eval_source`/`compile_source_cached` (their runtime builtins evaluate
    /// bodies that way), so gating the cache choice here — rather than at
    /// each call site — makes every one of them trace-visible with one change.
    /// Kept as a wholly separate map (not a mode-keyed
    /// entry in `fast`) so the two compiled forms of the same source
    /// never collide or get served to the wrong mode. Both maps are cleared
    /// when the profile changes.
    plain: Recent<(String, String, CommandEvaluation), Rc<ModuleAsm>>,
    /// What a release that compiles a script whole made of each script it
    /// was asked about, keyed by source text and how it compiles it
    /// ([`Vm::release_compile_failure`]).
    refusals: Recent<(String, CompileUnit), Option<FatalTail>>,
    /// Where each script stops parsing ([`Vm::script_command_plan`]).
    plans: Recent<String, Rc<ScriptCommandPlan>>,
    /// Procedure bodies compiled at a first call, by the hash of what they
    /// depend on. A body is kept once it comes back, as in a loop that defines
    /// its procedure on every pass; `None` marks one seen once.
    bodies: Recent<u64, Option<Rc<FirstCallBody>>>,
    /// The literal objects of the stdin chunks `tclsh`'s history still
    /// keeps ([`Vm::record_history`]).
    history: std::collections::VecDeque<Rc<crate::compiled::LiteralValues>>,
}

impl ScriptCaches {
    /// Forget every compiled script, as a profile or compiler change must.
    fn clear(&mut self) {
        self.fast.clear();
        self.plain.clear();
        self.refusals.clear();
        self.plans.clear();
        self.bodies.clear();
    }
}

/// A compiled procedure body and what it depends on beside the profile.
struct FirstCallBody {
    namespace: String,
    parameters: Vec<String>,
    source: String,
    unit: CompiledUnit,
}

impl FirstCallBody {
    fn hash(proc: &ProcDef, source: &str) -> u64 {
        let mut hasher = std::hash::DefaultHasher::new();
        proc.namespace.hash(&mut hasher);
        for parameter in &proc.params {
            parameter.name.hash(&mut hasher);
        }
        source.hash(&mut hasher);
        hasher.finish()
    }

    fn serves(&self, proc: &ProcDef, source: &str) -> bool {
        self.source == source
            && self.namespace == proc.namespace
            && self
                .parameters
                .iter()
                .eq(proc.params.iter().map(|parameter| &parameter.name))
    }
}

/// The seams a debugger or embedder watches execution through
/// ([`InterpState::debug`]).
#[derive(Default)]
struct DebugSeams {
    /// Optional debug hook fired once per source command (the execution-control
    /// seam a step debugger drives). `None` in normal runs — the only
    /// per-instruction cost is an `Option` check.
    hook: Option<crate::debug::DebugHook>,
    /// Optional shared cell tracking the source line of the instruction being
    /// dispatched — the lightweight sibling of the debug hook, for an embedder
    /// that needs "what line is the interpreter on" (the `SpecTcl`
    /// pack-evaluation loader attributes captured registrations with it)
    /// without paying for a per-command [`crate::debug::DebugSnapshot`].
    /// `None` in normal runs — one `Option` check per instruction.
    line_watch: Option<std::rc::Rc<std::cell::Cell<u32>>>,
    /// The `(line, span-start)` key of the last command the debug hook fired
    /// for, so it fires once per source command rather than per instruction
    /// (`startCommand` is emitted only conditionally, so it cannot be the
    /// boundary marker).
    last_key: Option<u64>,
}

/// What set [`InterpState::error_line`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ErrorLineSource {
    /// A previous error.
    #[default]
    Previous,
    /// A command of the current error.
    Command,
    /// The parse fault of the body the current error leaves
    /// ([`Vm::error_is_body_fault`]).
    BodyFault,
}

/// C's `ERR_ALREADY_LOGGED` for the current error.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ErrorLogged {
    #[default]
    No,
    /// The current command level logged its frame, so the same bytecode
    /// frame is not logged again; a frame boundary clears it.
    Yes,
    /// Logged across frame boundaries until a procedure boundary: 8.4's
    /// `Tcl_ExprObj` leaves `ERR_ALREADY_LOGGED` set after an error in a
    /// command substitution
    /// ([`tcl_dialect::TclVersion::keeps_expression_substitution_errors_logged`]),
    /// and only `TclCompEvalObj`, which runs a procedure body, clears it.
    ThroughFrames,
}

impl ErrorLogged {
    /// What a frame boundary leaves.
    fn past_frame(self) -> Self {
        match self {
            Self::ThroughFrames => Self::ThroughFrames,
            Self::No | Self::Yes => Self::No,
        }
    }
}

/// The resolved builtin availability surface. Keep its profile, query and
/// registry together so an interpreter can inherit the already resolved gate.
#[derive(Clone, Copy)]
struct CommandSurface {
    profile: &'static tcl_dialect::DialectProfile,
    point: SurfaceQuery<'static>,
    registry: Option<&'static tcl_registry::CommandRegistry>,
}

/// Whether the interpreter ships the namespace at `path`: `::tcl`, `::oo` and
/// what they hold. A package's (`::thread`) is there from its own load.
fn is_core_namespace(path: &[String]) -> bool {
    matches!(path.first().map(String::as_str), Some("tcl" | "oo"))
}

impl CommandSurface {
    /// The surface `profile` offers at its own point.
    fn of_profile(profile: &'static tcl_dialect::DialectProfile) -> Self {
        Self::new(profile, crate::environment::surface_point(profile))
    }

    fn new(profile: &'static tcl_dialect::DialectProfile, point: SurfaceQuery<'static>) -> Self {
        Self {
            profile,
            point,
            registry: (!profile.is_fallback())
                .then(|| crate::environment::store_for_profile(profile)),
        }
    }
}

/// The runtime context, spec-pack facts and effective command surface captured
/// at the same time.
#[derive(Clone)]
pub(crate) struct InheritedPin {
    pin: PinnedContext,
    pack_facts: Vec<tcl_runtime_api::PackFactStamp>,
    command_surface: CommandSurface,
}

/// How an interpreter found its script library.
#[derive(Clone)]
enum LibraryStart {
    None,
    /// [`InterpState::init_auto_load`] ran.
    AutoLoad,
    /// [`InterpState::init_library`] sourced the one at this path.
    Initialised(Rc<str>),
}

pub struct InterpState {
    /// The Tcl release whose number/expr grammar this VM emulates —
    /// threaded from `DialectProfile::vm_runtime_version` (dialect-profile
    /// model §5.4). The profile pins the release-specific grammar, command,
    /// and variable-resolution semantics; the VM never infers them from a
    /// dialect name.
    runtime_version: tcl_dialect::TclVersion,
    /// An embedding host may expose a broader command surface while retaining
    /// the pinned vendor grammar and bytecode identity.
    command_surface: CommandSurface,
    /// Monotonic invalidation generation for bytecode that depends on the
    /// selected profile's grammar or command surface. It is deliberately
    /// independent of `cmd_epoch`: command resolution can be recomputed from
    /// names, whereas specialised bytecode must be recompiled from source.
    profile_generation: u64,
    /// Monotonic invalidation generation for the injected compile service.
    compiler_generation: u64,
    /// Call-frame stack; `frames[0]` is the global scope.
    frames: Vec<CallFrame>,
    /// Variable cells outlive the name table that currently binds them. This
    /// is interpreter-global so parked coroutine frames retain their `VarId`s.
    var_arena: VarArena,
    /// Variable name tables belong to namespace tokens, not their reusable
    /// spellings. A retained and recreated `::N` therefore remain disjoint.
    ns_vars: HashMap<NsId, VarTable>,
    /// Stable cells declared through TIP 677 `const`.
    const_vars: HashSet<VarId>,
    /// Command table (builtins + user procs), keyed by canonical name — a
    /// builtin's simple name, or a proc's namespace-qualified name without the
    /// leading `::` (e.g. `foo::bar`; a global proc is just `bar`).
    commands: HashMap<String, Command>,
    /// Structured slots, private storage projections, and stable command-token
    /// generations/handles under one identity owner.
    command_identity: CommandIdentityIndex,
    /// The fixed C math-function table used by pre-TIP-232 `expr` (Tcl 8.4).
    ///
    /// Normal command registration also installs these handlers under
    /// `tcl::mathfunc::*` for Tcl 8.5+, but an 8.4 expression must keep using
    /// this immutable builtin table even if a script later creates or replaces
    /// a similarly named command. The registry decides when this table applies;
    /// this map merely retains the registered implementation.
    fixed_math_builtins: HashMap<String, BuiltinFn>,
    /// Pre-compiled proc bodies from modules, keyed by exact canonical source
    /// identity. Multiple definitions of one command name may coexist: module
    /// admission must not make a later valid body depend on merge order.
    module_procs: HashMap<ProcedureCacheKey, CompiledUnit>,
    /// Current-namespace stack (canonical, no leading `::`; `""` = global). The
    /// top governs `proc`/command/variable name resolution. `namespace eval`
    /// and proc activation push/pop it.
    ns_stack: Vec<String>,
    /// Stable token identity parallel to `ns_stack`. Names cease to be interned
    /// when their namespace is deleted, but an activation in that namespace
    /// retains the old token until it returns. Keeping the id on the execution
    /// stack also distinguishes that dead token from a same-named recreation.
    ns_id_stack: Vec<NsId>,
    /// Existing namespaces (canonical names; `""` global is implicit).
    namespaces: std::collections::HashSet<NamespacePath>,
    /// The core namespaces of later releases, whose tokens hold the builtins
    /// registered whatever the pin ([`Self::publish_core_namespaces`]).
    unreleased_namespaces: HashSet<NsId>,
    /// Namespace-owned ensemble tokens in C's intrusive-list order: oldest at
    /// the front, newest at the back. `Tcl_CreateEnsemble` pushes at the head
    /// and `Tcl_DeleteNamespace` repeatedly removes that live head, so a token
    /// created re-entrantly by a delete callback becomes the very next victim.
    /// Weak entries mirror command-token ownership without extending a deleted
    /// ensemble's lifetime.
    namespace_ensembles:
        HashMap<NsId, Vec<Weak<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>>>,
    /// Export patterns per namespace (canonical name → glob patterns), set by
    /// `namespace export` and consulted by `namespace import`.
    ns_exports: HashMap<NsId, Vec<String>>,
    /// Import provenance: canonical key of a command created by `namespace
    /// import` → the canonical FQN of its origin (source) command. Lets
    /// `namespace forget` remove *only* imported commands (C
    /// `Tcl_ForgetImport`, which matches on `deleteProc == DeleteImportedCmd`),
    /// leaving a real command of the same name intact. Cleared whenever the key
    /// is re-registered (a redefine) or taken (a `rename`).
    imported_commands: HashMap<String, ImportBinding>,
    /// Stable registry identity for a builtin that has moved away from its
    /// registered spelling (via import, rename, or hide/expose).  This is
    /// deliberately distinct from the mutable `namespace origin` provenance:
    /// `rename lassign escaped` remains the `lassign` builtin for release
    /// availability purposes.
    builtin_identities: HashMap<String, String>,
    /// The `Command::Object` entries the engine installs on the registry's
    /// behalf rather than a script creating them — the `TclOO` roots
    /// (`oo::object`, `oo::class`, `oo::configurable`). They carry a registry
    /// availability gate the way a builtin does; every other object command is
    /// user-created and release-invariant. Populated at bootstrap
    /// (`cmd_oo::register`), read by
    /// [`builtin_command_visible_for_identity`](Self::builtin_command_visible_for_identity).
    ///
    /// Table key → **registry identity**, not a bare set, for the same reason
    /// [`Self::builtin_identities`] is a map: `rename oo::configurable myconf`
    /// leaves a command that is still the registry's `oo::configurable`, so
    /// the release gate must keep dating it by that name rather than by
    /// `myconf` (which the registry has never heard of, and would therefore
    /// wave through on every release).
    registry_object_roots: HashMap<String, String>,
    /// Namespace-name ⇆ opaque `NsId` arena for the Family-B `Frames`/`Namespaces`
    /// contract. The VM resolves namespaces by their canonical `String` name; this
    /// side-table mints stable `NsId` handles for them (`ns_arena[id]` is the name,
    /// `ROOT_NS` = 0 = `""`), bridging the handle-based trait to the string model.
    ns_arena: Vec<NamespacePath>,
    ns_intern: HashMap<NamespacePath, NsId>,
    /// Immutable parent edge for every namespace token ever minted.
    ns_parents: Vec<Option<NsId>>,
    /// Live parent/simple-name edge to the current child token.
    ns_children: HashMap<(NsId, String), NsId>,
    /// Built-in namespaces taken out of the tree because the pinned release
    /// lacks them. A later pin puts them back.
    withheld_namespaces: Vec<NamespacePath>,
    /// Namespace-token identities permanently invalidated by deletion. Arena
    /// ids are monotonic and never reused; the global root is never dead.
    dead_namespaces: HashSet<NsId>,
    /// Namespace-token activation counts and the storage of the tokens whose
    /// deletion they are deferring.
    ns_deferral: NamespaceDeferral,
    /// Per-namespace retained `TCL_STRING_KEYS` child-table state. The shared
    /// owner preserves resize and deletion history for `namespace children`.
    ns_child_order: HashMap<NsId, tcl_cmd_core::namespace::TclStringHashOrder>,
    /// Per-namespace retained `TCL_STRING_KEYS` command-table state, keyed by
    /// the holder namespace of each command's canonical key. `commands` is one
    /// flat map, so the bucket order `TclTeardownNamespace` snapshots lives
    /// here instead. Builtins are registered in the VM's own bootstrap order
    /// rather than `Tcl_CreateInterp`'s, so the global holder's order is ours,
    /// not C's; every per-namespace user table is exact.
    ns_command_order: HashMap<NsId, tcl_cmd_core::namespace::TclStringHashOrder>,
    /// Per-namespace command resolution path (`namespace path`): canonical
    /// namespace name (no leading `::`, `""` = global) → the ordered list of
    /// namespaces (canonical) consulted after the current namespace and before
    /// the global one during command lookup. Absent / empty = the default
    /// (current → global only).
    ns_paths: HashMap<NsId, Vec<NsId>>,
    /// Per-namespace `namespace unknown` handlers (TIP 181): canonical
    /// namespace name → the handler command prefix. Consulted on a
    /// resolution miss for the *current* namespace, then the global
    /// namespace's handler (the interp default), then the plain `unknown`
    /// proc. NOT inherited by child namespaces (tclsh 8.6.16 /
    /// 9.0.4-pinned). Absent / empty = use the default chain.
    ns_unknowns: HashMap<NsId, Vec<Value>>,
    /// Reentrancy guard: non-zero while a `namespace unknown` handler itself
    /// is being dispatched, so a handler whose own head is unresolvable falls
    /// through to a hard `invalid command name` instead of recursing.
    ns_unknown_depth: u32,
    package_state: PackageState,
    /// Command prefix invoked by `package require` when no suitable package is
    /// known yet (`package unknown`).
    package_unknown: Option<String>,
    /// Interpreter-global `package prefer` selection policy. Tcl starts in
    /// stable mode unless the process opted into latest mode, and the latter
    /// is a one-way latch for the lifetime of the interpreter.
    package_prefer: PackagePrefer,
    /// Variable traces keyed by the stable variable-cell identity. Newest
    /// trace last; fired newest-first.
    var_traces: HashMap<VarId, Vec<VarTrace>>,
    var_trace_book: VarTraceBook,
    /// `trace add command` registrations (`rename`/`delete` ops), keyed by the
    /// command's table key.  Entries follow the command through `rename` and
    /// are dropped when it is deleted or overwritten (M16.3).
    pub(crate) cmd_traces: HashMap<CommandSidecarKey, Vec<Rc<CmdTraceEntry>>>,
    /// `trace add execution` registrations (`enter`/`leave`/`enterstep`/
    /// `leavestep` ops), keyed like [`Self::cmd_traces`] and moved on rename.
    pub(crate) exec_traces: HashMap<CommandSidecarKey, Vec<Rc<CmdTraceEntry>>>,
    /// Source→destination pairs for the `rename` windows currently open,
    /// innermost last. C creates the destination hash entry, fires the
    /// `rename` traces and only then deletes the source, and *both* entries
    /// reference the one `Command` — so for the callbacks' duration the
    /// vacating name **is** the destination command: it answers `trace info`,
    /// takes `trace add`/`remove`, and a `rename` or delete through it moves
    /// or destroys the destination (tclsh-pinned, 8.6.16 and 9.0.4 identical).
    /// The VM keys its tables by table key, so each open window records that
    /// equivalence, and [`Self::relocate_rename_state`] retargets every
    /// enclosing window when a nested rename moves the destination on again.
    rename_windows: Vec<(CommandSidecarKey, CommandSidecarKey)>,
    /// Weak registry of in-flight sidecar identities. Relocation updates live
    /// handles without retaining completed invocations.
    active_sidecar_handles: Vec<Weak<RefCell<Option<CommandSidecarKey>>>>,
    /// Step-trace scopes currently active: one entry per `enterstep`/
    /// `leavestep`-bearing trace of each traced proc whose body is running.
    /// Every command dispatched while non-empty fires these (C's step
    /// semantics); the traced proc's frame pops its own pushes on completion.
    pub(crate) exec_step_scopes: Vec<crate::exec::ExecStepScope>,
    /// Shared compilation-deopt epoch. It moves on every
    /// `trace add|remove execution … enterstep|leavestep …` (and a rename
    /// that moves such a trace), and on every post-bootstrap runtime command
    /// resolution mutation (command bindings and `namespace path`). This is
    /// the analogue of C's
    /// `compileEpoch`: `ProcDef::body` records the generation a body
    /// used, and a stale body recompiles in the mode selected by
    /// [`Self::requires_plain_command_dispatch`] at its next entry.
    trace_deopt_epoch: std::cell::Cell<u64>,
    /// Whether command-binding generation tracking has passed bootstrap.
    command_semantics: std::cell::Cell<CommandSemantics>,
    /// Set for the duration of [`Vm::run_cmd_trace_callback`]'s evaluation:
    /// C's `INTERP_TRACE_IN_PROGRESS` (`tclTrace.c` 9.0.4:1765, set only by
    /// `TraceExecutionProc`) — while an **execution** trace callback is
    /// running, no further interp-wide trace firing happens for commands
    /// *inside* that callback (`TclCheckInterpTraces` returns immediately).
    /// Without this, a step-traced proc's `enterstep` callback (e.g. `puts
    /// "…"`) would itself be step-observed, and its own `puts` dispatch would
    /// recurse into firing traces again. A `rename`/`delete` callback does
    /// **not** raise it — C's `CallCommandTraces` sets no flag — so
    /// [`Vm::run_command_trace_callback`] leaves it alone. A `Cell`, not
    /// a plain `bool` field, so a read-only dispatch-site check
    /// (`self.trace_in_progress.get()`) doesn't need `&mut self` — and so it
    /// doesn't count toward `clippy::struct_excessive_bools` alongside the
    /// interp's genuine bool-valued state (`is_safe`, `debug_frame`, …).
    pub(crate) trace_in_progress: std::cell::Cell<bool>,
    /// The commands whose `rename`/`delete` traces are currently firing. C
    /// guards those per `Command` (`CMD_TRACE_ACTIVE`, and `CMD_DYING` for a
    /// deletion), not interpreter-wide: a callback that deletes a *different*
    /// command still fires that command's own traces, nested.
    firing_cmd_traces: Vec<CommandSidecarKey>,
    /// A traced dispatch that deferred its body to a pushed frame parks its
    /// leave context here for `drive_loop` to move onto that frame — set and
    /// drained within one trampoline step.
    pub(crate) pending_exec_leave: Vec<crate::exec::ExecLeaveCtx>,
    /// M16.4 — the command-resolution memo: `(epoch, cxt‹U+1›name → key)`.
    /// C caches a resolution on the name object and invalidates by interp
    /// epoch (`cmdRefEpoch`); the VM has no per-object intreps, so the memo
    /// lives here, valid only while its stored epoch equals
    /// [`Self::cmd_epoch`].  Interior-mutable because resolution is `&self`.
    cmd_resolve_cache: std::cell::RefCell<(u64, HashMap<String, Option<String>>)>,
    /// Bumped by every mutation that can change what a name resolves to:
    /// command registration/removal (any path), `namespace path` writes,
    /// namespace deletion sweeps, and runtime-version flips (the 8.4 path-
    /// tier gate).  See `bump_cmd_epoch`.
    cmd_epoch: std::cell::Cell<u64>,
    /// Runtime-issued speculative guard tokens and mutation-domain snapshots.
    guards: std::cell::RefCell<GuardManager>,
    /// What is known of command tokens by generation: their guard
    /// attestations and which of them an embedder registered.
    guarded_commands: GuardedCommands,
    /// Resolved variable cells whose traces are currently firing. Tcl's guard
    /// lives on each `Var`, so distinct elements of one array remain distinct.
    active_traces: Vec<VarTraceCell>,
    /// The `errorCode` the last failing variable trace callback left, which the
    /// global keeps where a command swallows the failure.
    trace_callback_code: Value,
    /// Frame depths at which the currently-executing `namespace eval`/`inscope`
    /// bodies started (innermost last). A namespace body runs in the frame that
    /// invoked it, so when the current frame depth matches the innermost entry
    /// we are directly in a namespace script (unqualified names alias namespace
    /// variables); inside a proc called from one, the depths differ and
    /// unqualified names are proc locals.
    ns_script_frames: Vec<usize>,
    /// The call words of the frames [`Self::enter_level`] set aside, by frame
    /// id, innermost last.
    set_aside_calls: Vec<(u64, Vec<Value>)>,
    // Shared with child interpreters (`interp create`): a child writes `puts`
    // output to the same sink and compiles dynamic scripts with the same
    // (stateless) compile service, so these are `Rc` rather than owned.
    out: Rc<RefCell<Box<dyn Write>>>,
    compiler: Option<Rc<dyn CompileService<Module = ModuleAsm>>>,
    /// How this interpreter found its script library, for a trusted child to
    /// do the same.
    library: LibraryStart,
    /// The spec-pack facts this VM runs under ([`Vm::set_pack_facts`]): a
    /// unit whose site claims a stamp not among them is not admitted.
    /// Empty — the default — admits exactly the units that claim nothing.
    pack_facts: Vec<tcl_runtime_api::PackFactStamp>,
    /// The world this interpreter is pinned to ([`Vm::pin_context`]), the
    /// registry generation it holds, and the identity those state together
    /// with the pack facts above — what a compiled unit's manifest is
    /// compared with. Its profile is the dialect profile this VM validates its
    /// builtin command surface against: [`Self::builtin_command_visible_for_surface`]
    /// consults its availability point, so a command the emulated release does
    /// not have (`lassign` at 8.4, `lpop` before 9.0) resolves like C Tcl — to
    /// `invalid command name`. Defaults to the permissive fallback profile,
    /// which hides nothing; `set_runtime_version` pins the matching plain-Tcl
    /// profile and `set_dialect_profile` pins a vendor one.
    pin: PinnedContext,
    /// The seams a debugger or embedder watches execution through.
    debug: DebugSeams,
    /// The outermost command a directly evaluated script is running
    /// ([`tcl_bytecode::Instruction::script_command`]), which a completion
    /// settled at level 0 names.
    script_command: Option<(Rc<FunctionAsm>, usize)>,
    pub(crate) command_frame: Option<Rc<crate::cmd_frames::CommandFrame>>,
    /// Set by the `exit` command to the requested process code. The VM library
    /// never terminates the process itself — a standalone driver (the `tclvm`
    /// CLI) translates this into `std::process::exit`, while an embedder (the
    /// debugger, `tcl-irule-test`, `f5 explain-flow --simulate`) sees the
    /// unwinding completion and survives. `None` until `exit` runs.
    pending_exit: Option<i32>,
    /// Compiled runtime-`eval` scripts ([`ScriptCaches`]).
    script_caches: ScriptCaches,
    /// The accumulating `errorInfo` source trace (C's `iPtr->errorInfo`): the
    /// error message followed by `while executing` / `invoked from within`
    /// frames, built up as the error unwinds through commands. `None` until the
    /// first frame is logged (which selects `while executing`). Consumed and
    /// reset when an error is caught (`catch`) or published.
    error_info: Option<String>,
    /// C's `ERR_ALREADY_LOGGED`: set once the current command level has logged
    /// its frame (so the same bytecode frame is not re-logged), cleared at a
    /// real frame boundary (a nested `eval`/`[subst]`, a proc/control body) so
    /// the enclosing command logs its own `invoked from within` frame.
    error_logged: ErrorLogged,
    /// TIP 348's interpreter-local structured error stack. Its lazy reset
    /// keeps the last caught stack introspectable until a new error is logged.
    error_stack: ErrorStack<Value>,
    /// The 1-based source line of the innermost command logged into the current
    /// `errorInfo` trace (C's `iPtr->errorLine`) — the line the `(procedure …
    /// line N)` / `("while" body line N)` frames report.
    error_line: u32,
    /// What set [`Self::error_line`].
    error_line_source: ErrorLineSource,
    /// The word a builtin was invoked under (the source `objv[0]`, before
    /// namespace-path resolution). Lets a builtin report its invocation name in
    /// error messages — e.g. `::tcl::mathop::!` reached via `namespace path` says
    /// `wrong # args: should be "! boolean"`, not the resolved full name.
    invoked_name: Option<String>,
    /// Hidden-domain command currently entering a native handler. Consumed by
    /// lifecycle-aware handlers (currently coroutine resume) so an equal
    /// visible spelling cannot select the wrong sidecar state.
    pub(crate) invoked_sidecar: Option<CommandSidecarKey>,
    /// Open I/O channels (file handles), keyed by channel id (`file3`, …).
    /// `interp share` gives another interpreter the same handle. The
    /// predefined `stdin`/`stdout`/`stderr` are not stored here; commands
    /// special-case those names.
    channels: HashMap<String, Rc<RefCell<crate::cmd_chan::Channel>>>,
    /// The predefined channels this interpreter can name.
    pub(crate) std_channels: tcl_cmd_core::channel::StandardChannelSet,
    /// The filename object reported by `info script`.
    script_filename: Option<Value>,
    /// Active call-nesting depth — C Tcl's `interp recursionlimit`. Bounds proc
    /// recursion so an infinite loop is a *catchable* error rather than a native
    /// stack overflow (the trampoline avoids host-stack growth for a *single*
    /// activation, but `uplevel`/`catch`/`[subst]` re-enter `eval_source`, which
    /// does recurse on the host stack). Tracked on every call-frame push/pop.
    recursion_depth: usize,
    /// How many method calls are running natively
    /// ([`OO_DISPATCH_DEPTH_LIMIT`]).
    oo_dispatch_depth: usize,
    /// The host environment: the capability seam (`tcl-platform`) through which
    /// every command reaches the filesystem, clock, env, stdio, subprocess, and
    /// sockets. Defaults to the host for the target being built: the
    /// full-capability [`NativeHost`](crate::host_native::NativeHost) anywhere
    /// with an operating system under it, and `host_wasm::BrowserHost` — a
    /// JavaScript wall clock and nothing else — on `wasm32-unknown-unknown`,
    /// where the std clock is a panic rather than a syscall.
    /// [`Vm::set_host`] swaps it (e.g. for a sandboxed, WASM-posture host in
    /// capability tests). An `Rc` (not `Box`) so
    /// a command can clone a handle and pass `&dyn Host` *alongside* a `&mut Vm`
    /// borrow (the VM is itself the `ValueOps` a shared helper takes).
    host: Rc<dyn Host>,
    /// `expr rand()` / `srand()` state — the Park–Miller minimal-standard
    /// generator's 31-bit seed (`tclExecute.c`). Seeded deterministically so a
    /// fresh VM is reproducible; `srand(n)` and
    /// [`Vm::seed_rand_from_clock`] reset it.
    rand_seed: i64,
    /// What `::tcl::unsupported::clock::configure` set.
    pub(crate) clock_settings: tcl_cmd_core::clock::Settings,
    /// Child interpreters (`interp create`), keyed by name. Each id addresses
    /// a full [`InterpState`] in the engine's arena, sharing this one's output
    /// sink and compile service; command tables, namespaces, variables, and
    /// channels are isolated. A child is reachable both here and as a command
    /// (`Command::ChildInterp`) in this interp.
    children: tcl_cmd_core::interp::ChildTable<InterpId>,
    /// Whether this interp is safe (`interp create -safe` / `interp issafe`).
    is_safe: bool,
    /// Per-interp recursion bound (`interp recursionlimit`), default
    /// [`RECURSION_LIMIT`]. A child carries its own, independent of the parent's.
    recursion_limit: usize,
    /// Commands hidden by `interp create -safe` / `interp hide`, keyed by name —
    /// invocable via `interp invokehidden`, restorable with `interp expose`.
    hidden_commands: HashMap<String, Command>,
    hidden_command_generations: HashMap<String, u64>,
    /// Import provenance and stable builtin identities carried while a command
    /// lives in the hidden table.  Hiding is a temporary relocation, not a
    /// metadata-dropping deletion: expose must restore both under its new key.
    hidden_imported_commands: HashMap<String, ImportBinding>,
    hidden_builtin_identities: HashMap<String, String>,
    /// Monotonic counter minting auto-generated child names (`interp0`, …).
    interp_counter: u64,
    /// `interp debug -frame` — a one-way switch (once on, stays on).
    debug_frame: bool,
    /// `interp bgerror` — the background-error handler command prefix.
    bgerror_handler: Value,
    /// `interp limit` configuration. Both limit types are enforced: `time`
    /// by [`Vm::limit_check_tick`], `commands` by [`Vm::charge_command`].
    limits: LimitSet,
    /// Commands dispatched by this interp since the last
    /// [`Vm::reset_command_count`] — the counter the `commands` limit is
    /// charged against, and the fuel gauge an embedder reads
    /// ([`Vm::commands_run`]). Free-running: an interp with no limit set still
    /// counts, because the count costs one increment and answers "how much did
    /// that body cost" without arming anything.
    commands_run: u64,
    /// The `TclOO` object system's runtime state — the class/object registries,
    /// the active method-call stack (for `self`/`my`/`next`), and the current
    /// definition target (`oo::define`/`oo::objdefine`). See [`crate::cmd_oo`].
    pub(crate) oo: crate::cmd_oo::OoState,
    /// The coroutine subsystem: live coroutines, the active-driver stack (for
    /// `[info coroutine]` + the yield-boundary check), and the pending
    /// `yield`/`yieldto` request. See [`crate::cmd_coro`].
    pub(crate) coro: crate::cmd_coro::CoroSystem,
    /// Requests staged by control builtins and drained into stack ticks.
    pub(crate) pending: PendingControl,
    /// The objects compiled code pushes for its literal words, shared by
    /// every unit that pushes the same text (C's interp literal table).
    pub(crate) literals: crate::value::LiteralTable,
    /// The event loop's pending timer/idle events (`after`/`vwait`/`update`).
    /// The scheduler half of the coroutine subsystem. See [`crate::cmd_event`].
    /// The `thread` package's per-interpreter state — disabled until the
    /// embedder calls [`Vm::enable_threads`]. See [`crate::cmd_thread`].
    pub(crate) thread: crate::cmd_thread::ThreadSystem,
}

/// The call frames above a target level, set aside by [`Vm::enter_level`]
/// while a script runs at that level.
pub(crate) struct LevelShift {
    target: usize,
    ns_cut: usize,
    frames: Vec<CallFrame>,
    ns_stack: Vec<String>,
    ns_id_stack: Vec<NsId>,
    recursion_depth: usize,
    shifted: bool,
    /// How many of [`Vm::set_aside_calls`] outer shifts hold.
    outer_calls: usize,
}

/// A runtime script prepared according to the compiler's command-at-a-time
/// parse plan. `prefix` contains every complete command before a malformed
/// tail; `fatal_tail` is raised only if that prefix finishes normally.
pub(crate) struct PreparedScript {
    pub(crate) prefix: Option<CompiledUnit>,
    pub(crate) fatal_tail: Option<FatalTail>,
}

/// Exact identity of one compiler-emitted procedure definition.
///
/// `ProcedureProvenance` carries the compiler's rooted constructed key; this
/// VM-owned key removes that root exactly once to match the runtime command
/// table's unrooted constructed-key convention.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProcedureCacheKey {
    name: String,
    parameters: String,
    body: String,
}

impl ProcedureCacheKey {
    /// Build from the VM's already-constructed unrooted command key.
    fn from_runtime_key(name: &str, parameters: &str, body: &str) -> Self {
        Self {
            name: name.to_owned(),
            parameters: parameters.to_owned(),
            body: body.to_owned(),
        }
    }

    fn from_module_entry(qname: &str, provenance: &ProcedureProvenance) -> Option<Self> {
        // Compiler module names are already-constructed rooted keys. Remove
        // exactly their root marker; never feed a constructed key back through
        // the written-name canonicaliser, which would collapse a literal `:`
        // namespace segment.
        let entry_name = qname.strip_prefix("::")?;
        let provenance_name = provenance.name.strip_prefix("::")?;
        (entry_name == provenance_name)
            .then(|| Self::from_runtime_key(entry_name, &provenance.parameters, &provenance.body))
    }
}

/// A suspended coroutine's saved per-flow execution context: the call/namespace
/// stack tails **above** the shared global entry, plus the scalar error/script
/// state and the OO execution stacks. Exchanged with the live context by
/// [`Vm::swap_flow`]. `default()` is a fresh flow rooted at the global level (an
/// about-to-start coroutine, before it has pushed any frame).
#[derive(Default)]
pub(crate) struct ParkedFlow {
    frames: Vec<CallFrame>,
    ns_stack: Vec<String>,
    ns_id_stack: Vec<NsId>,
    ns_script_frames: Vec<usize>,
    set_aside_calls: Vec<(u64, Vec<Value>)>,
    recursion_depth: usize,
    error_info: Option<String>,
    error_logged: ErrorLogged,
    error_stack: ErrorStack<Value>,
    error_line: u32,
    invoked_name: Option<String>,
    oo: crate::cmd_oo::OoExec,
}

impl ParkedFlow {
    /// Constructed namespace of the parked flow's current Tcl frame.  The
    /// saved stack omits the shared global root, so an empty tail is global.
    pub(crate) fn current_ns(&self) -> &str {
        self.ns_stack.last().map_or("", String::as_str)
    }
}

/// The limits on one interpreter: `interp limit`'s and an embedder's own.
#[derive(Default)]
pub(crate) struct LimitSet {
    interp: InterpLimits<InterpId, Value>,
    /// Ceiling on the byte length of a single value the interp will build,
    /// `None` when unset. Not an `interp limit` type — C Tcl has no such
    /// limit — but the one bound the `commands` and `time` limits cannot
    /// express: a single opcode may allocate without dispatching a command or
    /// spending measurable time.
    value_bytes: Option<u64>,
    /// Whether a store must stay in the running procedure's own frame. Not
    /// an `interp limit` type either: an embedder's sandbox bound, so a
    /// hosted body can leave no state behind that a later call reads
    /// ([`Vm::confine_store`]).
    confined_stores: bool,
    /// The limit the running evaluation outran, kept until the limit is set
    /// again or an embedder begins the next invocation: every later dispatch
    /// fails with the same error, so a body that catches the error cannot run
    /// on past its budget, and the embedder reads which limit it was whatever
    /// the body did with the error (C's sticky `Tcl_LimitExceeded`).
    exceeded: Option<LimitKind>,
}

/// Which limit an evaluation outran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    /// The `commands` limit.
    Commands,
    /// The `time` limit.
    WallClock,
    /// The value-size limit.
    ValueSize,
}

impl From<LimitType> for LimitKind {
    fn from(limit: LimitType) -> Self {
        match limit {
            LimitType::Commands => Self::Commands,
            LimitType::Time => Self::WallClock,
        }
    }
}

impl LimitKind {
    /// The error an evaluation that outran this limit fails with.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Commands => "command count limit exceeded",
            Self::WallClock => "time limit exceeded",
            Self::ValueSize => "value size limit exceeded",
        }
    }
}

/// Bidirectional command-table placement, token, and presentation identity.
///
/// Most storage keys equal the ordinary constructed display spelling. A
/// collision receives an opaque key that never participates in Tcl name
/// parsing or rendering. External handles intern the token generation rather
/// than a mutable name.
#[derive(Default)]
struct CommandIdentityIndex {
    by_slot: HashMap<CommandSlot, String>,
    slot_by_key: HashMap<String, CommandSlot>,
    display_by_key: HashMap<String, String>,
    next_storage_key: u64,
    generations: HashMap<String, u64>,
    next_generation: u64,
    handles: RefCell<CmdArena>,
    alias_tokens: tcl_cmd_core::alias::AliasTokens<Rc<Vec<Value>>>,
    /// Under a release that keeps the commands running bytecode compiled, what
    /// each change to a key the release may compile found there, so that an
    /// invocation the release compiled into a unit entered before the change
    /// still runs the command it was compiled against.
    table_history: crate::release_units::CommandTableHistory,
}

/// External command handles intern one exact command-token generation. Names
/// are movable placements and may be reused, so an id must never intern an FQN.
#[derive(Default)]
struct CmdArena {
    ids: HashMap<u64, u32>,
    tokens: Vec<u64>,
}

/// The name table containing one variable binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarTableOwner {
    Frame(usize),
    Namespace(NsId),
}

/// A resolved name-table slot. The bound cell may still be absent.
#[derive(Clone, Debug)]
struct VarBinding {
    owner: VarTableOwner,
    name: String,
}

/// One resolved variable access, including an optional array element cell.
#[derive(Clone, Debug)]
struct ResolvedVar {
    binding: VarBinding,
    base_id: Option<VarId>,
    id: Option<VarId>,
    elem: Option<String>,
}

/// How the Tcl evaluator reached an increment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncrDispatch {
    Command,
    Bytecode,
    LocalImmediate,
}

impl IncrDispatch {
    /// How the release reaches an `incr` this runtime runs as a command.
    pub(crate) const fn of_command(evaluation: CommandEvaluation) -> Self {
        match evaluation {
            CommandEvaluation::Compiled => Self::Bytecode,
            CommandEvaluation::Direct => Self::Command,
        }
    }

    /// How the release reaches the increment opcode `op`.
    pub(crate) fn of_opcode(op: tcl_bytecode::Op, evaluation: CommandEvaluation) -> Self {
        match evaluation {
            CommandEvaluation::Compiled if op == tcl_bytecode::Op::INCR_SCALAR1_IMM => {
                Self::LocalImmediate
            }
            _ => Self::of_command(evaluation),
        }
    }
}

/// The direct name-table slot retained by an array operation reference.
#[derive(Clone, Debug)]
enum ArrayOperationBinding {
    Variable(VarBinding),
    Element,
}

/// A single registered variable trace.
#[derive(Clone)]
struct VarTrace {
    /// Identity for the firing walk. C walks the live list through
    /// `active.nextTracePtr` and `Tcl_UntraceVar2` rewrites every active walk
    /// as it unlinks a record (`tclTrace.c` 9.0.4:2824-2842), so a trace a
    /// callback removes never fires in that pass. A minted id, never reused,
    /// survives the `Vec` reshuffling a removal causes where an index would
    /// not, and identifies one *registration* where a `(ops, command)` pair
    /// would match its own duplicates.
    id: u64,
    /// Operations this trace fires on (`read`/`write`/`unset`/`array`).
    ops: Vec<String>,
    callback: VarTraceCallback,
}

impl VarTrace {
    fn is_native(&self) -> bool {
        matches!(
            self.callback,
            VarTraceCallback::HostEnv | VarTraceCallback::Precision
        )
    }

    /// One variable's traces as they fire: newest first, its native hook last.
    fn firing_order(list: &[Self]) -> impl Iterator<Item = &Self> {
        let native = list.iter().filter(|t| t.is_native());
        list.iter().rev().filter(|t| !t.is_native()).chain(native)
    }

    fn is_script(&self) -> bool {
        matches!(self.callback, VarTraceCallback::Script { .. })
    }
}

/// Bookkeeping kept beside the variable-trace table.
#[derive(Default)]
struct VarTraceBook {
    /// Source of [`VarTrace::id`]s; never reused within an interpreter.
    next_id: u64,
    /// The `::env` array cell the last bootstrap hooked to the host
    /// environment. Cell ids are never reused, so a stale id names no live
    /// cell; [`Vm::only_native_hooks`] checks the hook is still there.
    env_hook: Option<VarId>,
    /// Set once a link reaches a hooked cell, or an element of the `env`
    /// array, under a name [`names_hooked_global`] does not recognise: from
    /// then on the spelling of an access no longer rules the hooks out (see
    /// [`Vm::var_trace_may_fire`]).
    native_hook_aliased: bool,
    /// The global `tcl_precision` cell [`VarTraceCallback::Precision`] is on,
    /// on a release that has the variable.
    precision_hook: Option<VarId>,
    /// The variables running `vwait`s wait for: the cell, and the simple name
    /// an access without a renaming link must use to reach it.
    waits: Vec<(VarId, String)>,
    /// Set while a link under another name reaches one of the `waits`.
    wait_aliased: bool,
}

/// What a variable trace runs when it fires.
#[derive(Clone)]
enum VarTraceCallback {
    /// A `trace add variable` command prefix, invoked as
    /// `command name1 name2 op`. `old_style` marks a registration through the
    /// deprecated 8.x `trace variable` form (C's `TCL_TRACE_OLD_STYLE`), which
    /// calls the callback with the single `rwua` letter rather than the
    /// operation name. It is deliberately not part of the `trace remove`/
    /// `trace vdelete` match, exactly as C masks the flag out there.
    Script { command: String, old_style: bool },
    /// C's `EnvTraceProc`: the array-level trace `TclSetupEnv` puts on the
    /// global `env` array to keep it in step with the host environment.
    /// Scripts can neither see nor remove it, and as the oldest trace on the
    /// array it runs after the script traces of its group.
    HostEnv,
    /// C's `TclPrecTraceProc`: the read/write/unset trace `Tcl_CreateInterp`
    /// puts on the global `tcl_precision`, which a read refreshes from the
    /// printing precision and a write sets it from. Hidden like
    /// [`Self::HostEnv`].
    Precision,
    /// C's `VwaitVarProc`: the write/unset trace a running `vwait` has on its
    /// variable, which sets this flag. Hidden like [`Self::HostEnv`].
    Wait(Rc<Cell<bool>>),
}

/// A running `vwait`'s trace ([`Vm::watch_variable`]).
pub(crate) struct VariableWatch {
    cell: Option<VarId>,
    changed: Rc<Cell<bool>>,
}

impl VariableWatch {
    pub(crate) fn changed(&self) -> bool {
        self.changed.get()
    }
}

/// The resolved storage cell used by both trace registration and firing.
///
/// Tcl marks the reached `Var` active, not its whole variable table entry: an
/// array and each one of its elements therefore have separate identities.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct VarTraceCell {
    id: Option<VarId>,
    array: Option<VarId>,
    elem: Option<String>,
}

impl VarTraceCell {
    fn array_id(&self) -> Option<VarId> {
        self.array
    }

    /// Whether `other` reaches the variable this one did when its traces
    /// began to fire. An element keeps its `Var` in C while they run, whether
    /// it did not exist then or its callback unsets and sets it again, so its
    /// array and key decide too.
    fn is_reached_by(&self, other: &Self) -> bool {
        (self.id.is_some() && self.id == other.id)
            || (self.elem.is_some() && self.elem == other.elem && self.array == other.array)
    }
}

/// A trace list detached from a variable before unset callbacks run.
struct TakenVarTraces {
    cell: VarTraceCell,
    entries: Vec<VarTrace>,
    /// Whether an element access may also walk its containing array's live
    /// traces. Whole-array destruction disables this for its element pass.
    include_array: bool,
}

/// One group of variable traces a firing walks: the array's or the variable's
/// own list, still in the table, or a list an unset has already taken out of it.
enum TraceGroup {
    Live(VarId),
    Taken(Vec<VarTrace>),
}

/// One step of that walk: a live registration, re-found by id before it runs,
/// or an already-taken entry, which nothing can remove any more.
enum Step {
    Live(u64),
    Taken(VarTraceCallback),
}

/// One variable-trace access, kept together across cell selection and firing.
#[derive(Clone, Copy)]
struct VarTraceInvocation<'a> {
    name: &'a str,
    op: &'a str,
    reported: (&'a str, &'a str),
    element_access: bool,
}

/// Whether the variable `name` spells (`env`, `::env`, `env(X)`) is named
/// `env` or `tcl_precision`, the globals carrying a native trace, once its
/// namespace qualifiers and element are set aside.
fn names_hooked_global(name: &str) -> bool {
    matches!(variable_tail(name), "env" | "tcl_precision")
}

/// The simple name of the variable a spelling names, without any element.
fn variable_tail(name: &str) -> &str {
    let base = name.split_once('(').map_or(name, |(base, _)| base);
    base.rsplit("::").next().unwrap_or(base)
}

/// One `trace add command|execution` registration: the op set
/// (`rename`/`delete` or `enter`/`leave`/`enterstep`/`leavestep`) and the
/// callback command prefix.  `firing` disables the entry while its own
/// callback runs (C's re-entrancy rule).
pub(crate) struct CmdTraceEntry {
    pub(crate) ops: Vec<String>,
    pub(crate) callback: String,
    /// The generation of the command **token** this entry hangs off, or `None`
    /// when the binding had none.
    ///
    /// C keeps the list on the `Command` itself and frees exactly that list
    /// when the token dies. The sidecar tables are keyed by command *name*, so
    /// a delete callback that binds a replacement at the same key registers on
    /// a different token under that key; only the generation tells the two
    /// lists apart. Generations are minted in binding order, so a trace on a
    /// token installed after the dying one compares greater. A hide, expose or
    /// rename moves the entry with its token, and re-stamps it.
    token: std::cell::Cell<Option<u64>>,
    firing: std::cell::Cell<bool>,
    /// Set by [`Vm::remove_cmd_trace`] when it unlinks this registration, so a
    /// walk already under way skips it — C's `Tcl_UntraceCommand` unlinks from
    /// the list the walk is following (`tclBasic.c` 9.0.4:4020-4045).
    ///
    /// The flag, rather than the entry's presence in `cmd_traces`, is what
    /// cancels a pending callback: a **delete** walk holds the dying token's
    /// list, and a callback that re-creates the command under the same name
    /// takes the *table* entry over without touching that list, so the
    /// remaining callbacks still run. Table membership cannot tell those two
    /// apart. Measured on tclsh 8.6.16 and 9.0.4.
    untraced: std::cell::Cell<bool>,
}

impl CmdTraceEntry {
    fn new(ops: Vec<String>, callback: String, token: Option<u64>) -> Self {
        Self {
            ops,
            callback,
            token: std::cell::Cell::new(token),
            firing: std::cell::Cell::new(false),
            untraced: std::cell::Cell::new(false),
        }
    }

    /// Whether `trace remove` has unlinked this registration (see
    /// [`Self::untraced`]).
    pub(crate) fn untraced(&self) -> bool {
        self.untraced.get()
    }

    /// Whether this entry fires for `op`.
    pub(crate) fn has_op(&self, op: &str) -> bool {
        self.ops.iter().any(|o| o == op)
    }

    /// Whether this entry's callback is currently running (its firings are
    /// suppressed while it is).
    pub(crate) fn firing(&self) -> bool {
        self.firing.get()
    }
}

/// The command an ensemble invocation runs ([`Vm::resolve_ensemble`]).
pub(crate) struct EnsembleCall {
    /// The member's command and its arguments.
    pub(crate) words: Vec<Value>,
    /// The invocation's words up to the member's name, which the member's
    /// usage message starts with.
    pub(crate) rewrite: crate::arity::Rewrite,
    /// The member's name where the ensemble's namespace has no such command.
    pub(crate) missing: Option<String>,
}

impl Vm {
    /// A VM writing `puts` output to stdout.
    #[must_use]
    pub fn new() -> Self {
        Self::with_output(Box::new(io::stdout()))
    }

    /// A VM writing `puts` output to `out` (tests pass a capture buffer).
    #[must_use]
    pub fn with_output(out: Box<dyn Write>) -> Self {
        Self::with_shared_output(Rc::new(RefCell::new(out)))
    }

    /// Pin the Tcl release this VM's number/expr grammar emulates —
    /// callers thread `DialectProfile::vm_runtime_version` here, and the
    /// release-reporting globals (`tcl_version` / `tcl_patchLevel`) are
    /// re-derived immediately. The version vocabulary owns the release
    /// predicates used by the VM, so individual command implementations do
    /// not interpret a dialect or version name themselves.
    /// Install *this* interpreter's numeral grammar before it executes.
    ///
    /// The grammar is a property of the interpreter — it emulates exactly one
    /// release for its whole life, as C settles with a build-time `KILL_OCTAL`.
    /// The store backing it is thread-local, though, and one thread can hold
    /// **several** interpreters: a host that builds a 9.0 `Vm` beside a live 8.6
    /// one would otherwise retune the 8.6 one, so `expr {010}` in it started
    /// answering 10 instead of 8. Installing at construction alone is not
    /// enough — that makes the answer depend on which interpreter was built
    /// last.
    ///
    /// Claiming it at every execution entry (`run_module`, `eval_source`,
    /// `eval_expr`) makes each interpreter's own grammar hold for its own work,
    /// whatever else shares the thread, and re-entrancy is safe because the
    /// inner interpreter re-claims on the way in and the outer one re-claims on
    /// its next entry. Pinned by
    /// `a_second_interpreter_does_not_change_the_first_ones_grammar`.
    pub(crate) fn claim_number_grammar(&self) {
        let syntax = self.runtime_version.number_syntax();
        tcl_syntax::number::set_runtime_release(self.runtime_version);
        if self.pin.profile.runtime_base == Some(self.runtime_version) {
            tcl_syntax::number::set_runtime_escapes(self.pin.profile.grammar.escapes);
        }
        tcl_syntax::number::set_runtime_print(syntax.double_format(self.precision));
    }

    pub fn set_runtime_version(&mut self, version: tcl_dialect::TclVersion) {
        // A bare release pin is the matching plain-Tcl profile: the emulated
        // release is one fact carrying both the runtime semantics and the
        // command-surface availability point. The release name
        // is a dialect *name*, so it resolves through the one ingress seam
        // (`crate::environment`) rather than through `by_name`.
        self.set_dialect_profile(crate::environment::profile_for_dialect(
            version.dialect_name(),
        ));
    }

    /// Pin the dialect profile this VM emulates — the profile form of
    /// [`Self::set_runtime_version`], for hosts whose dialect is a vendor
    /// profile rather than a plain Tcl release. The runtime version follows
    /// the profile's pinned `vm_runtime_version`, and the profile's
    /// availability point becomes the builtin command-surface filter
    /// ([`Self::builtin_command_visible_for_surface`]).
    pub fn set_dialect_profile(&mut self, profile: &'static tcl_dialect::DialectProfile) {
        self.install_pin(PinnedContext::for_profile(profile));
    }

    /// Pin the world this VM runs in: the environment, the release point within
    /// it, the build, the package floors and the registry overlay generation,
    /// resolved through the same ingress the compiler uses. The profile the
    /// environment resolves to is what [`Self::set_dialect_profile`] would pin,
    /// and the generation at the context's overlay is held for as long as the
    /// pin stands.
    ///
    /// A compiled unit states the context it was compiled for, and is admitted
    /// only at the rungs whose fields agree with this one.
    ///
    /// # Errors
    ///
    /// [`PinError`](tcl_registry::model::PinError) when the ingress does not
    /// agree with the context — no such environment, a release or build that
    /// is not the environment's point, or an overlay nothing has installed,
    /// which is an error and never the un-overlaid generation under another
    /// name. The pin is unchanged.
    pub fn pin_context(
        &mut self,
        context: &RuntimeContext,
    ) -> Result<(), tcl_registry::model::PinError> {
        self.install_pin(crate::environment::pin_context(context)?);
        Ok(())
    }

    /// The world this VM is pinned to.
    #[must_use]
    pub fn runtime_context(&self) -> &RuntimeContext {
        &self.pin.context
    }

    /// The identity this VM holds — its pinned context and the pack facts it
    /// was given — in the shape a compiled artefact states its own, which a
    /// unit's manifest is compared with.
    #[must_use]
    pub fn held_identity(&self) -> &ArtefactIdentityManifest {
        self.pin.identity()
    }

    /// Capture the runtime context and effective command surface for a new interpreter.
    pub(crate) fn inherited_pin(&self) -> InheritedPin {
        InheritedPin {
            pin: self.pin.clone(),
            pack_facts: self.pack_facts.clone(),
            command_surface: self.command_surface,
        }
    }

    fn install_pin(&mut self, pin: PinnedContext) {
        let profile = pin.profile;
        let point = tcl_registry::model::runtime_context::execution_surface_point(
            profile,
            profile.vm_runtime_version,
        );
        let pack_facts = self.pack_facts.clone();
        self.inherit_pin(InheritedPin {
            pin,
            pack_facts,
            command_surface: CommandSurface::new(profile, point),
        });
    }

    /// Install a resolved pin, including the already validated command surface.
    pub(crate) fn inherit_pin(&mut self, inherited: InheritedPin) {
        let InheritedPin {
            mut pin,
            pack_facts,
            command_surface,
        } = inherited;
        let profile = pin.profile;
        let profile_changed = !std::ptr::eq(self.pin.profile, profile);
        pin.restate(&pack_facts);
        if pin.context != self.pin.context || pack_facts != self.pack_facts {
            // A unit admitted under the old context is checked again at its
            // next entry.
            self.bump_trace_deopt_epoch();
        }
        self.pack_facts = pack_facts;
        self.pin = pin;
        // The 8.4 `namespace path` tier gate (M10.1) and the availability
        // gate change resolution outcomes, so the command-resolution memo
        // (M16.4) must not survive a version flip.
        self.bump_cmd_epoch();
        if profile_changed {
            self.profile_generation = self.profile_generation.wrapping_add(1);
            // Dynamic modules and their precompiled-proc sidecars may contain
            // profile-sensitive lowerings. ProcDef retains source and is
            // rebuilt lazily; these cache-only forms do not, so discard them.
            // Active frames carry this generation and fail closed at the
            // trampoline seam if a native callback changes profile mid-run.
            self.script_caches.clear();
            self.module_procs.clear();
        }
        self.command_surface = command_surface;
        self.publish_core_namespaces();
        let version = profile.vm_runtime_version;
        if self.runtime_version != version {
            self.package_state.package_ifneeded.retain(|_, loaders| {
                loaders.repin(version);
                !loaders.is_empty()
            });
        }
        if self.cur == ROOT_INTERP && self.runtime_version != version {
            let initial =
                |version| tcl_cmd_core::encoding::initial_system_encoding(version, &*self.host);
            if self.system_encoding == initial(self.runtime_version) {
                self.system_encoding = initial(version);
            }
        }
        self.runtime_version = version;
        self.select_release_namespaces();
        crate::cmd_oo::select_release(self);
        crate::cmd_registry::select(self);
        // Standard channels are VM-wide handles shared by the interpreter
        // tree. Only a real profile change on the root establishes new
        // release defaults: pinning a child must not replace the parent's
        // live `fconfigure` state, and re-pinning the root to the same profile
        // is not a channel lifecycle event.
        if self.cur == ROOT_INTERP && profile_changed {
            self.reset_standard_channel_configs();
            self.precision = profile
                .vm_runtime_version
                .number_syntax()
                .default_precision();
        }
        // Install the release's numeric grammar for this runtime: `0755` is 493
        // under 8.6 and 755 under 9.0, `0b`/`0o` exist from 8.5 and `0d` / `_`
        // separators from 9.0. C settles this at build time (`KILL_OCTAL`), so
        // it is a property of the runtime rather than of each conversion — see
        // `tcl_syntax::number::set_runtime_syntax`. Embedders call this while
        // building the interpreter; the VM does not support switching release
        // mid-execution.
        self.claim_number_grammar();
        self.write_release_globals();
        // `package provide Tcl` is a release fact, not an engine constant, and
        // the pre-provided entries were written against the *previous* pin, so
        // this re-derives them. Guarded because the very first
        // profile pin happens inside `register_builtins`, before the `package`
        // command itself is registered; that call site provides them directly.
        if self.commands.contains_key("package") {
            crate::cmd_package::provide_core_packages(self);
        }
    }

    /// Hold exactly the core namespaces the pinned release starts with. The
    /// builtins of every release are registered whatever the pin, so a
    /// namespace of a later one is taken out of the namespace tables (its
    /// commands are filtered as they are resolved), and a script that creates
    /// it gets it back.
    pub(crate) fn publish_core_namespaces(&mut self) {
        let Some(registry) = self.command_surface.registry else {
            return;
        };
        let semantics = registry.effective_semantics();
        let held = semantics.interpreter_namespaces();
        for namespace in held {
            // An ancestor sorts ahead of what it holds. The pin settles the
            // lookup guards itself, so this is no creation to them.
            self.enter_namespace_tables(tcl_syntax::naming::qualifier_segments_owned(namespace));
        }
        let later: Vec<NamespacePath> = self
            .namespaces
            .iter()
            .filter(|path| {
                is_core_namespace(path) && !held.contains(&format!("::{}", path.join("::")))
            })
            .filter(|path| path.as_slice() != ["tcl"])
            .cloned()
            .collect();
        for mut path in later {
            self.namespaces.remove(&path);
            if let Some(&id) = self.ns_intern.get(&path) {
                self.unreleased_namespaces.insert(id);
            }
            let tail = path.pop().expect("a core namespace is not the root");
            let parent = self.ns_intern.get(&path).copied().unwrap_or(ROOT_NS);
            self.ns_children.remove(&(parent, tail.clone()));
            if let Some(order) = self.ns_child_order.get_mut(&parent) {
                order.remove(tail.as_bytes());
            }
        }
    }

    /// Override only the builtin command-availability surface.
    ///
    /// Compilation, bytecode profile validation, lexer/expr semantics, and
    /// [`Self::dialect_profile`] remain unchanged. This is for embedding hosts
    /// that execute a sandboxed dialect inside a broader host interpreter.
    /// A named override is rejected when its Tcl runtime base is older than
    /// the compilation dialect's base, or when it hides a bytecode-compiled
    /// command available to that dialect. The permissive fallback is the
    /// deliberate universal-surface exception: it never hides a builtin, even
    /// though its inert runtime base remains Tcl 9.0. Otherwise a specialised
    /// opcode could execute a command that ordinary lookup hides. Returns
    /// whether the requested surface was installed.
    #[must_use]
    pub fn set_command_surface_profile(
        &mut self,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> bool {
        // `plain_tcl` deliberately gates no commands, so it is compatible
        // with every dialect independently of its fallback runtime base.
        // Keep the runtime and visibility checks coupled for named profiles:
        // a named surface must still be new enough *and* expose each compiled
        // command from the execution dialect.
        if !profile.is_fallback()
            && (profile.vm_runtime_version < self.pin.profile.vm_runtime_version
                || !Self::command_surface_covers_compiled_commands(self.pin.profile, profile))
        {
            return false;
        }
        self.bump_cmd_epoch();
        self.profile_generation = self.profile_generation.wrapping_add(1);
        self.script_caches.clear();
        self.module_procs.clear();
        self.command_surface = CommandSurface::of_profile(profile);
        true
    }

    /// Whether `surface` exposes every registry command whose source-profile
    /// bytecode may bypass normal command lookup.  Runtime-version ordering is
    /// necessary but not sufficient: profiles on the same Tcl release can
    /// carry disjoint availability masks (for example BPF versus BIG-IP).
    ///
    /// `Traits::BYTE_COMPILED` is the registry-owned declaration that a
    /// literal command head may be lowered to bytecode.  Checking its actual
    /// source and target profile visibility preserves compatible cross-profile
    /// hosts such as iRules over a plain Tcl 8.4 host without allowing a
    /// narrowed same-release surface to hide an intrinsic.
    fn command_surface_covers_compiled_commands(
        dialect: &'static tcl_dialect::DialectProfile,
        surface: &'static tcl_dialect::DialectProfile,
    ) -> bool {
        if surface.is_fallback() {
            return true;
        }
        // Both halves are per-environment generations: the
        // store is the generation's, and the mask each side is checked under
        // is its environment's document authoring mask, which the ingress seam
        // pins equal to the profile point this read used.
        let compiled_registry = crate::environment::store_for_profile(dialect);
        let surface_registry = crate::environment::store_for_profile(surface);
        let compiled_mask = Some(crate::environment::surface_point(dialect));
        let surface_point = Some(crate::environment::surface_point(surface));
        compiled_registry.command_names().all(|name| {
            let Some(spec) = compiled_registry.get_for_surface(name, compiled_mask) else {
                return true;
            };
            !spec.traits.contains(tcl_registry::Traits::BYTE_COMPILED)
                || surface_registry
                    .get_for_surface(name, surface_point)
                    .is_some()
        })
    }

    /// The profile currently governing builtin command availability.
    #[must_use]
    pub fn command_surface_profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.command_surface.profile
    }

    /// The Tcl release this VM emulates (see
    /// [`Self::set_runtime_version`]).
    #[must_use]
    pub fn runtime_version(&self) -> tcl_dialect::TclVersion {
        self.runtime_version
    }

    /// The dialect profile this VM validates its command surface against
    /// (see [`Self::set_dialect_profile`]).
    #[must_use]
    pub fn dialect_profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.pin.profile
    }

    /// The release's `${…}` close rule — `Tcl_ParseVarName`'s brace-form
    /// delimiting, which the 8.x family and 9.x disagree about.
    ///
    /// Read from the same `DialectProfile::grammar` the compile path's
    /// `LexerConfig` comes from, so the interpreted `subst` engine and the
    /// compiled word path cannot answer `${a{b}c}` differently.
    #[must_use]
    pub(crate) fn braced_var_style(&self) -> tcl_dialect::BracedVarStyle {
        self.pin.profile.grammar.braced_var
    }

    /// The whole lexer grammar this VM emulates, as one `LexerConfig`.
    ///
    /// The pinned profile's `LexerGrammar` is the *same* value the compile
    /// path lexes the document under, so every re-read of script text on the
    /// interpreted side (`subst`, a compiled word, a `[…]` body) reads it
    /// under that one grammar rather than assembling a few axes over the
    /// default (`docs/design/registry/dialect-profile-model.md` §2.5). Picking axes
    /// one at a time is how a Jim VM kept C's `$(…)` reading and an iRules
    /// VM kept C's `}{`.
    #[must_use]
    pub fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::from_grammar(self.pin.profile.grammar)
    }

    /// Generation of the dialect profile used to compile dynamic bytecode.
    #[must_use]
    pub(crate) fn profile_generation(&self) -> u64 {
        self.profile_generation
    }

    #[must_use]
    pub(crate) fn compiler_generation(&self) -> u64 {
        self.compiler_generation
    }

    pub(crate) fn compiled_unit(
        &self,
        asm: Rc<FunctionAsm>,
        source_namespace: impl Into<String>,
    ) -> CompiledUnit {
        CompiledUnit::new(
            asm,
            source_namespace.into(),
            self.profile_generation,
            self.trace_deopt_epoch(),
            CompilerProvenance::CurrentService(self.compiler_generation),
        )
    }

    /// Admit embedder-owned assembly for this execution without claiming that
    /// the current compile service produced it. Source-bearing children retain
    /// this marker and are recompiled through the service before reuse.
    pub(crate) fn admitted_foreign_unit(
        &self,
        asm: Rc<FunctionAsm>,
        source_namespace: impl Into<String>,
    ) -> CompiledUnit {
        CompiledUnit::new(
            asm,
            source_namespace.into(),
            self.profile_generation,
            self.trace_deopt_epoch(),
            CompilerProvenance::AdmittedForeign(self.compiler_generation),
        )
    }

    /// The backslash-escape grammar this VM decodes under — the pinned
    /// profile's, so a VM emulating 8.5 reads `\x4142` as `B` and one
    /// emulating 9.0 reads it as `A42`.
    #[must_use]
    pub fn escape_syntax(&self) -> tcl_dialect::EscapeSyntax {
        self.pin.profile.grammar.escapes
    }

    /// A VM writing to an already-shared output sink.
    fn with_shared_output(out: Rc<RefCell<Box<dyn Write>>>) -> Self {
        static NEXT_VM_OWNER: AtomicU64 = AtomicU64::new(1);
        let state = Box::new(InterpState::fresh(out));
        let system_encoding =
            tcl_cmd_core::encoding::initial_system_encoding(state.runtime_version, &*state.host);
        let standard_channels = RefCell::new(tcl_cmd_core::channel::StandardChannelConfigs::new(
            state.runtime_version,
            system_encoding,
        ));
        let mut vm = Self {
            owner_nonce: NEXT_VM_OWNER.fetch_add(1, Ordering::Relaxed),
            state,
            cur: ROOT_INTERP,
            interps: vec![InterpSlot {
                parked: None,
                active: 0,
                dying: false,
                parent: None,
            }],
            activation_depth: 0,
            next_frame_id: 1,
            standard_channels,
            standard_input: RefCell::default(),
            chan_counter: 2,
            arity_error: None,
            members_changed: false,
            members_withheld: false,
            rewrites: Vec::new(),
            events: crate::cmd_event::EventQueue::new(0),
            system_encoding,
            alias_backrefs: Vec::new(),
            precision: 0,
        };
        register_builtins(&mut vm);
        vm.bootstrap_globals();
        vm.enable_command_semantics_tracking();
        vm
    }
}

impl InterpState {
    fn current_ns_id(&self) -> NsId {
        self.ns_id_stack.last().copied().unwrap_or(ROOT_NS)
    }

    fn current_ns(&self) -> &str {
        self.ns_stack.last().map_or("", String::as_str)
    }

    /// Release/dialect visibility belongs to the interpreter state because
    /// command candidate traversal happens here, including for parked child
    /// interpreters.  Filtering after resolution is too late: an unavailable
    /// namespace-local builtin must not shadow a later path/global candidate.
    /// The registry owns the versioned filters; procedures and aliases are
    /// invariant, while registered builtin/native handlers retain a stable
    /// identity through import, rename, hide, and expose.
    fn builtin_command_visible_for_surface(&self, name: &str, command: &Command) -> bool {
        self.builtin_command_visible_for_identity(name, command, None)
    }

    fn builtin_command_visible_for_identity(
        &self,
        name: &str,
        command: &Command,
        identity: Option<&str>,
    ) -> bool {
        // `Command::Object` joins the gated kinds for the TclOO **roots** only.
        // `oo::object`/`oo::class`/`oo::configurable` are command-table entries
        // the engine installs on behalf of the registry (which dates them
        // TCL86_PLUS / TCL90_PLUS), so an 8.4 or 8.5 surface must not carry
        // them and an 8.6 surface must not carry `oo::configurable`. Every
        // *other* object command is script-created — `oo::class create lpop`
        // is a user command that happens to share a registry name — so it is
        // invariant, exactly like a proc.
        //
        // A root's registry identity is recorded with it, so a renamed root
        // keeps being dated by the name the registry knows rather than by the
        // name it now answers to.
        let root_identity = match command {
            Command::Builtin(_) | Command::Native(_) => None,
            Command::Ensemble(token) => match token.shipped_name() {
                Some(identity) => Some(identity.to_owned()),
                None => return true,
            },
            Command::Object(_) => match self.registry_object_roots.get(name) {
                Some(identity) => Some(identity.clone()),
                None => return true,
            },
            _ => return true,
        };
        let origin = root_identity
            .or_else(|| identity.map(str::to_owned))
            .or_else(|| self.builtin_identities.get(name).cloned())
            .unwrap_or_else(|| {
                let mut current = CommandSidecarKey::visible(name);
                for _ in 0..=self.imported_commands.len() + self.hidden_imported_commands.len() {
                    let next = match &current {
                        CommandSidecarKey::Visible(visible) => self.imported_commands.get(visible),
                        CommandSidecarKey::Hidden(hidden) => {
                            self.hidden_imported_commands.get(hidden)
                        }
                    };
                    let Some(next) = next else {
                        break;
                    };
                    current = next.origin.key.clone();
                }
                current.name().to_owned()
            });
        if !tcl_registry::shipped_ensembles::member_command_exists(&origin, self.runtime_version)
            || !tcl_cmd_core::tcloo_define::command_exists(&origin, self.runtime_version)
        {
            return false;
        }
        if !tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(self.runtime_version)
            .permits_builtin_math_function_command(&origin)
        {
            return false;
        }
        matches!(command, Command::Native(_))
            || (self.release_holds_namespace_of(&origin)
                && self.profile_admits_registry_builtin(&origin))
    }

    /// Whether the pinned release has the core namespace the builtin `name`
    /// lives in: 8.4 has no `::tcl::string`, so no `::tcl::string::length`.
    fn release_holds_namespace_of(&self, name: &str) -> bool {
        let (holder, _) = key_holder_and_tail_unrooted(name);
        if holder.is_empty() || holder == "tcl" {
            return true;
        }
        let Some(registry) = self.command_surface.registry else {
            return true;
        };
        !is_core_namespace(&tcl_syntax::naming::key_segments(&holder))
            || registry
                .effective_semantics()
                .interpreter_namespaces()
                .contains(&format!("::{holder}"))
    }

    fn profile_admits_registry_builtin(&self, name: &str) -> bool {
        let surface = &self.command_surface;
        let Some(registry) = surface.registry else {
            return true;
        };
        registry.builtin_visible_for_surface(name, Some(surface.point))
    }

    /// The guard set a fresh interpreter starts from.
    ///
    /// Interpreter-policy and `TclOO` dispatch mutations do not yet have one
    /// central invalidation owner in this runtime. Fail closed until every
    /// mutation site routes through such an owner; an epoch that is never
    /// advanced must not authorise a speculative path.
    fn fail_closed_guards() -> GuardManager {
        let mut guards = GuardManager::default();
        guards.poison(GuardDomain::Interpreter);
        guards.poison(GuardDomain::ObjectDispatch);
        guards
    }

    /// A fresh interpreter state writing `puts` output to `out` — no commands
    /// registered yet. [`Vm::with_shared_output`] and [`Vm::create_child`]
    /// register the builtins after placing this state in the interpreter arena.
    #[expect(clippy::too_many_lines, reason = "one line for each field")]
    fn fresh(out: Rc<RefCell<Box<dyn Write>>>) -> Self {
        let unpinned = crate::environment::profile_for_dialect("");
        Self {
            runtime_version: unpinned.vm_runtime_version,
            command_surface: CommandSurface::of_profile(unpinned),
            profile_generation: 0,
            compiler_generation: 0,
            frames: vec![CallFrame::new(0, 0, ROOT_NS, None, Vec::new())],
            var_arena: VarArena::default(),
            ns_vars: HashMap::new(),
            const_vars: HashSet::new(),
            commands: HashMap::new(),
            command_identity: CommandIdentityIndex::default(),
            fixed_math_builtins: HashMap::new(),
            module_procs: HashMap::new(),
            ns_stack: vec![String::new()],
            ns_id_stack: vec![ROOT_NS],
            namespaces: std::collections::HashSet::new(),
            unreleased_namespaces: HashSet::new(),
            namespace_ensembles: HashMap::new(),
            ns_exports: HashMap::new(),
            imported_commands: HashMap::new(),
            builtin_identities: HashMap::new(),
            registry_object_roots: HashMap::new(),
            ns_arena: vec![Vec::new()],
            ns_intern: HashMap::from([(Vec::new(), ROOT_NS)]),
            ns_parents: vec![None],
            ns_children: HashMap::new(),
            withheld_namespaces: Vec::new(),
            dead_namespaces: HashSet::new(),
            ns_deferral: NamespaceDeferral::default(),
            ns_child_order: root_hash_order(),
            ns_command_order: root_hash_order(),
            ns_paths: HashMap::new(),
            ns_unknowns: HashMap::new(),
            ns_unknown_depth: 0,
            package_state: PackageState::default(),
            package_unknown: None,
            package_prefer: PackagePrefer::default(),
            var_traces: HashMap::new(),
            var_trace_book: VarTraceBook::default(),
            cmd_traces: HashMap::new(),
            exec_traces: HashMap::new(),
            rename_windows: Vec::new(),
            active_sidecar_handles: Vec::new(),
            exec_step_scopes: Vec::new(),
            trace_deopt_epoch: std::cell::Cell::new(0),
            command_semantics: std::cell::Cell::new(CommandSemantics::Bootstrapping),
            trace_in_progress: std::cell::Cell::new(false),
            firing_cmd_traces: Vec::new(),
            pending_exec_leave: Vec::new(),
            cmd_resolve_cache: std::cell::RefCell::new((0, HashMap::new())),
            cmd_epoch: std::cell::Cell::new(0),
            guards: std::cell::RefCell::new(Self::fail_closed_guards()),
            guarded_commands: GuardedCommands::default(),
            active_traces: Vec::new(),
            trace_callback_code: Value::empty(),
            ns_script_frames: Vec::new(),
            set_aside_calls: Vec::new(),
            out,
            compiler: None,
            library: LibraryStart::None,
            pack_facts: Vec::new(),
            pin: PinnedContext::for_profile(unpinned),
            debug: DebugSeams::default(),
            script_command: None,
            command_frame: None,
            pending_exit: None,
            script_caches: ScriptCaches::default(),
            error_info: None,
            error_logged: ErrorLogged::No,
            error_stack: ErrorStack::default(),
            error_line: 1,
            error_line_source: ErrorLineSource::default(),
            invoked_name: None,
            invoked_sidecar: None,
            channels: HashMap::new(),
            std_channels: tcl_cmd_core::channel::StandardChannelSet::ALL,
            script_filename: None,
            recursion_depth: 0,
            oo_dispatch_depth: 0,
            host: Rc::new(DefaultHost::new()),
            children: tcl_cmd_core::interp::ChildTable::default(),
            is_safe: false,
            recursion_limit: RECURSION_LIMIT,
            hidden_commands: HashMap::new(),
            hidden_command_generations: HashMap::new(),
            hidden_imported_commands: HashMap::new(),
            hidden_builtin_identities: HashMap::new(),
            interp_counter: 0,
            debug_frame: false,
            bgerror_handler: Value::string(tcl_cmd_core::event::DEFAULT_BGERROR_PREFIX),
            limits: LimitSet::default(),
            commands_run: 0,
            rand_seed: 1,
            clock_settings: tcl_cmd_core::clock::Settings::default(),
            oo: crate::cmd_oo::OoState::default(),
            coro: crate::cmd_coro::CoroSystem::default(),
            pending: PendingControl::default(),
            literals: crate::value::LiteralTable::default(),
            thread: crate::cmd_thread::ThreadSystem::default(),
        }
    }
}

impl Vm {
    /// The currently-executing interpreter's id.
    pub(crate) fn cur_interp(&self) -> InterpId {
        self.cur
    }

    /// Read another interpreter's state (or the current one's, uniformly).
    /// `None` for a dead id.
    pub(crate) fn st_of(&self, id: InterpId) -> Option<&InterpState> {
        if id == self.cur {
            Some(&self.state)
        } else {
            self.interps.get(id.0)?.parked.as_deref()
        }
    }

    /// Whether `id` is still addressable (created and not deleted).
    pub(crate) fn interp_alive(&self, id: InterpId) -> bool {
        self.interps
            .get(id.0)
            .is_some_and(|s| !s.dying && (id == self.cur || s.parked.is_some()))
    }

    /// Run `f` with `id` as the current interpreter — the cross-interp calling
    /// convention (C's `Tcl_EvalObjv(targetInterp, …)` on the shared C stack):
    /// the current state parks in its arena slot, the target state becomes
    /// current, and the previous interpreter is restored on the way out.  The
    /// nested evaluation is a plain native re-entry, so re-entering an
    /// interpreter that is already executing deeper on the stack is legal —
    /// its persistent state lives in the arena throughout.  Deferred teardown:
    /// if the target was deleted while (re-)entered, the last exit drops its
    /// state (C's `Tcl_Preserve`/`Tcl_Release`; tclsh-pinned).
    pub(crate) fn in_interp<R>(&mut self, id: InterpId, f: impl FnOnce(&mut Vm) -> R) -> R {
        let prev = self.cur;
        self.interps[id.0].active += 1;
        self.switch_to(id);
        let r = f(self);
        self.switch_to(prev);
        let slot = &mut self.interps[id.0];
        slot.active -= 1;
        if slot.dying && slot.active == 0 {
            self.finalize_slot(id);
        }
        r
    }

    /// Make `id` current by swapping its parked state with the current one.
    fn switch_to(&mut self, id: InterpId) {
        if id == self.cur {
            return;
        }
        let incoming = self.interps[id.0]
            .parked
            .take()
            .expect("switch target's state is parked in its slot");
        let outgoing = std::mem::replace(&mut self.state, incoming);
        self.interps[self.cur.0].parked = Some(outgoing);
        self.cur = id;
    }

    /// Mint a fresh arena slot for a new interpreter owned by `parent`.
    fn new_interp_slot(&mut self, state: Box<InterpState>, parent: InterpId) -> InterpId {
        let id = InterpId(self.interps.len());
        self.interps.push(InterpSlot {
            parked: Some(state),
            active: 0,
            dying: false,
            parent: Some(parent),
        });
        id
    }

    /// Delete interpreter `id`: its subtree dies first (C deletes children
    /// with their parent), cross-interp aliases TARGETING it are swept out of
    /// their source interps (C's target table — tclsh-pinned: the alias
    /// command disappears from `info commands`), and the state itself is
    /// dropped now — or, when the interp is still executing (a re-entered
    /// child, a target mid-callback), when its last in-flight evaluation
    /// unwinds (tclsh-pinned: the in-flight eval completes normally).
    fn retire_interp(&mut self, id: InterpId) {
        if self.interps.get(id.0).is_none_or(|s| s.dying) {
            return;
        }
        self.events.retain_interpreters(|owner| *owner != id);
        let child_ids: Vec<InterpId> = self
            .st_of(id)
            .map_or_default(|st| st.children.values().copied().collect());
        for c in child_ids {
            self.retire_interp(c);
        }
        let targeting: Vec<(InterpId, CommandSidecarKey)> = self
            .alias_backrefs
            .iter()
            .filter(|b| b.target == id && b.source != id)
            .map(|b| (b.source, b.key.clone()))
            .collect();
        for (src, key) in targeting {
            self.in_interp(src, |vm| {
                if matches!(vm.command_at_sidecar_key(&key), Some(Command::CrossAlias { target, .. }) if *target == id)
                {
                    vm.retire_command_lifecycle_key(&key);
                }
            });
        }
        // Hidden aliases are not dispatchable, so a stale/missing backref must
        // not keep one alive after its target dies.  Sweep the hidden tables as
        // a defensive counterpart to C's target-side alias list.
        let hidden_targeting: Vec<(InterpId, String)> = self
            .interps
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| slot.parked.as_ref().map(|st| (InterpId(index), st)))
            .flat_map(|(source, st)| {
                st.hidden_commands
                    .iter()
                    .filter(move |(_, command)| {
                        matches!(command, Command::CrossAlias { target, .. } if *target == id)
                    })
                    .map(move |(key, _)| (source, key.clone()))
            })
            .collect();
        for (source, key) in hidden_targeting {
            self.in_interp(source, |vm| {
                let sidecar = CommandSidecarKey::hidden(&key);
                vm.retire_command_lifecycle_key(&sidecar);
            });
        }
        self.alias_backrefs.retain(|b| b.target != id);
        let slot = &mut self.interps[id.0];
        slot.dying = true;
        if slot.active == 0 {
            self.finalize_slot(id);
        }
    }

    /// Drop a dying interpreter's state (frames, commands, channels,
    /// coroutines) once nothing is executing in it any more.
    fn finalize_slot(&mut self, id: InterpId) {
        let slot = &mut self.interps[id.0];
        debug_assert!(slot.dying && slot.active == 0);
        slot.parked = None;
        self.alias_backrefs.retain(|b| b.source != id);
        self.events.retain_interpreters(|owner| *owner != id);
    }

    /// Resolve an `interp` path from the current interpreter: `""`/`{}` names
    /// the current interp, and each list element steps into the named child
    /// (C's multi-level paths — `interp eval {a b} …` addresses grandchild
    /// `b`).  A plain name is the common single-element case.
    pub(crate) fn resolve_interp_path(&self, path: &str) -> Result<InterpId, Completion<Value>> {
        if path.is_empty() {
            return Ok(self.cur);
        }
        let needs_split = path
            .bytes()
            .any(|b| b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b'"' | b'\\'));
        let elems: Vec<String> = if needs_split {
            match tcl_syntax::list::split_list(path) {
                Ok(e) => e.into_iter().map(std::borrow::Cow::into_owned).collect(),
                Err(error) => {
                    return Err(completion_from_cmd_error(CmdError::list(error, path)));
                }
            }
        } else {
            vec![path.to_string()]
        };
        let mut cur = self.cur;
        for name in &elems {
            let next = self
                .st_of(cur)
                .and_then(|st| st.children.get(name.as_bytes()).copied());
            match next {
                Some(c) if self.interp_alive(c) => cur = c,
                _ => return Err(crate::command::interp_not_found(path)),
            }
        }
        Ok(cur)
    }

    pub(crate) fn cancel_interpreter(
        &mut self,
        id: InterpId,
        unwind: bool,
        message: Vec<u8>,
    ) -> Completion<Value> {
        self.in_interp(id, |target| {
            target.pending.cancellation.request(unwind, message);
            target.update_descendant_cancellations(|state| state.pending.cancellation.mark(unwind));
        });
        if id == self.cur
            && let Some(completion) = self.poll_cancellation()
        {
            self.finish_cancellation();
            return completion;
        }
        ok(Value::empty())
    }

    fn update_descendant_cancellations(&mut self, update: impl Fn(&mut InterpState)) {
        let mut pending: Vec<_> = self.children.values().copied().collect();
        while let Some(id) = pending.pop() {
            if let Some(state) = self.interps[id.0].parked.as_deref_mut() {
                update(state);
                pending.extend(state.children.values().copied());
            }
        }
    }

    /// `ChildEval` resets the flags of idle descendants before running the target.
    pub(crate) fn reset_idle_descendant_cancellations(&mut self) {
        self.update_descendant_cancellations(|state| {
            if state.pending.evaluation_depth == 0 {
                state.pending.cancellation.reset();
            }
        });
    }

    pub(crate) fn skip_canceled_exception_handler(&mut self) -> bool {
        self.pending.cancellation.skip_exception_handler()
    }

    /// Run `teardown` as C unwinds a deleted coroutine (its
    /// `execEnvPtr->rewind`).
    pub(crate) fn while_rewinding(&mut self, teardown: impl FnOnce(&mut Self)) {
        self.with_cancellation(Cancellation::rewinding(), teardown);
    }

    /// Run `work` under a cancellation state of its own.
    fn with_cancellation<T>(
        &mut self,
        state: Cancellation,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = std::mem::replace(&mut self.pending.cancellation, state);
        let result = work(self);
        self.pending.cancellation = outer;
        result
    }

    /// The failure of the command `name` in a deleted coroutine that unwinds,
    /// unless C compiles the call to instructions.
    pub(crate) fn rewinding_stops(
        &mut self,
        name: &str,
        args: &[Value],
    ) -> Option<Completion<Value>> {
        if !self.pending.cancellation.is_rewinding() {
            return None;
        }
        let words: Vec<_> = args.iter().map(Value::to_str).collect();
        let words: Vec<&str> = words.iter().map(|word| &**word).collect();
        let builtin = matches!(
            self.lookup_command(name),
            Some(Command::Builtin(_) | Command::Ensemble(_))
        );
        if builtin
            && tcl_registry::release_compilation::compiles_to_instructions(
                self.runtime_version,
                name,
                &words,
            )
        {
            return None;
        }
        self.pending.cancellation.stop_rewinding();
        self.poll_cancellation()
    }

    pub(crate) fn cancellation_is_unwinding(&self) -> bool {
        self.pending.cancellation.is_unwinding()
    }

    pub(crate) fn finish_cancellation(&mut self) {
        let returned_to_idle = self.pending.evaluation_depth == 0;
        self.pending
            .cancellation
            .finish_evaluation(returned_to_idle);
    }

    pub(crate) fn poll_cancellation(&mut self) -> Option<Completion<Value>> {
        let (message, code) = self.pending.cancellation.error()?;
        Some(crate::command::err_with_code(
            String::from_utf8_lossy(message),
            &String::from_utf8_lossy(&code),
        ))
    }

    /// Record a just-registered cross-interp alias for the target-death sweep.
    pub(crate) fn note_alias_backref(&mut self, key: &str, target: InterpId) {
        self.note_alias_backref_key(CommandSidecarKey::visible(key), target);
    }

    fn note_alias_backref_key(&mut self, key: CommandSidecarKey, target: InterpId) {
        let source = self.cur;
        self.alias_backrefs
            .retain(|b| !(b.source == source && b.key.eq(&key)));
        self.alias_backrefs.push(AliasBackref {
            source,
            key,
            target,
        });
    }

    /// Move a cross-interp alias's target-death backref from `old_key` to
    /// `new_key` (an alias renamed in the current interp).
    pub(crate) fn retarget_alias_backref(
        &mut self,
        old_key: &str,
        new_key: &str,
        target: InterpId,
    ) {
        self.retarget_alias_backref_key(
            &CommandSidecarKey::visible(old_key),
            CommandSidecarKey::visible(new_key),
            target,
        );
    }

    fn retarget_alias_backref_key(
        &mut self,
        old_key: &CommandSidecarKey,
        new_key: CommandSidecarKey,
        target: InterpId,
    ) {
        let source = self.cur;
        self.alias_backrefs
            .retain(|b| !(b.source == source && (b.key.eq(old_key) || b.key == new_key)));
        self.alias_backrefs.push(AliasBackref {
            source,
            key: new_key,
            target,
        });
    }

    /// Drop any cross-interp alias backref for `key` in the current interp (the
    /// alias was deleted or overwritten with a non-alias).
    pub(crate) fn drop_alias_backref(&mut self, key: &str) {
        self.drop_alias_backref_key(&CommandSidecarKey::visible(key));
    }

    fn drop_alias_backref_key(&mut self, key: &CommandSidecarKey) {
        let source = self.cur;
        self.alias_backrefs
            .retain(|b| !(b.source == source && b.key.eq(key)));
    }

    /// Reseed the `rand()` generator (`srand(n)`): mask to 31 bits, and nudge a
    /// 0 / `2^31-1` seed off the generator's two fixed points (Tcl's
    /// `srand`).
    pub(crate) fn rand_seed_set(&mut self, value: i64) {
        self.rand_seed = tcl_syntax::expr::rand::seed_from_wide(value);
    }

    /// Start `rand()` at a number of its own, as tclsh does. The `tclvm` shell
    /// calls this; an embedder that wants the same draws each time does not.
    pub fn seed_rand_from_clock(&mut self) {
        static SEEDED: AtomicI64 = AtomicI64::new(0);
        let process = self.host.env().process_id().unwrap_or_default();
        // C adds the thread's address; this counter keeps two interpreters
        // seeded in the same microsecond apart.
        let apart = i64::from(process) + SEEDED.fetch_add(1, Ordering::Relaxed);
        let micros = i64::try_from(self.host.clock().now_micros()).unwrap_or_default();
        self.rand_seed_set(micros.wrapping_add(apart << 12));
    }

    /// Advance the Park–Miller minimal-standard generator one step and return a
    /// double in `(0, 1)` (`expr rand()`).
    ///
    /// The step and the scaling are the shared owner's
    /// (`tcl_syntax::expr::rand`), not a second transcription: dividing by
    /// `IM` where C multiplies by `1.0/IM` would diverge, because
    /// `1.0/2147483647` is not exactly representable, so the two would
    /// disagree by one ulp for a dense family of seeds — visible in the
    /// result string (`srand(251)` printing `0.0019644186841158285` instead
    /// of C's `0.001964418684115828`, and the 145th draw of `srand(1)`'s
    /// stream already differing).
    pub(crate) fn rand_next(&mut self) -> f64 {
        tcl_syntax::expr::rand::next_draw(&mut self.rand_seed)
    }

    /// Write the release-reporting globals derived from the threaded
    /// runtime version.
    ///
    /// The patch digit comes from [`tcl_dialect::TclVersion::patchlevel`] —
    /// the one table both this VM and `runtime/rust` read, so the two engines
    /// cannot report different patch levels for the same emulated release.
    fn write_release_globals(&mut self) {
        self.write_scalar_raw(
            "tcl_version",
            Value::string(self.runtime_version.as_package_version()),
        );
        self.write_scalar_raw(
            "tcl_patchLevel",
            Value::string(self.runtime_version.patchlevel()),
        );
        self.install_precision_hook();
        crate::cmd_oo::write_versions(self);
        self.write_release_user();
    }

    fn write_release_user(&mut self) {
        if self.runtime_version == tcl_dialect::TclVersion::V8_4
            && !self.is_safe
            && !self.limits.confined_stores
        {
            let user = tcl_platform::bootstrap::environment_user(&*self.host_rc());
            let _ = self.write_array_raw("::tcl_platform", "user", Value::string(user));
        }
    }

    /// Populate the predefined global variables a fresh interpreter exposes:
    /// the `tcl_platform`/`env` arrays and the `argv`/`argv0`/`argc` scalars,
    /// so library scripts (tcltest) that read them at load time work.
    fn bootstrap_globals(&mut self) {
        self.rebootstrap_host_globals(true);
        self.write_scalar_raw("argv", Value::list(Vec::new()));
        self.write_scalar_raw("argv0", Value::string("tcltest"));
        self.write_scalar_raw("argc", Value::int(0));
        self.write_release_globals();
        self.write_scalar_raw("tcl_interactive", Value::int(0));
    }

    fn unset_global_raw(&mut self, name: &str) {
        let key = name.strip_prefix("::").unwrap_or(name);
        let id = self
            .frames
            .first_mut()
            .and_then(|global| global.locals.remove(key));
        if let Some(id) = id {
            self.purge_variable_cell(id);
            self.var_arena.unbind(id);
        }
    }

    fn rebootstrap_host_globals(&mut self, fresh: bool) {
        // The embedder's own bookkeeping, not a store a body made: a host
        // swapped in after the stores were confined still gets its globals.
        let confined = std::mem::replace(&mut self.limits.confined_stores, false);
        let snapshot = tcl_platform::bootstrap::snapshot(
            &*self.host_rc(),
            "bytecode",
            env!("CARGO_PKG_VERSION"),
        );
        if fresh && snapshot.prefers_latest_package() {
            self.package_prefer = PackagePrefer::Latest;
        }
        for name in tcl_platform::bootstrap::HOST_ARRAYS {
            self.unset_global_raw(name);
        }
        for name in tcl_platform::bootstrap::HOST_PATH_GLOBALS {
            self.unset_global_raw(name);
        }
        self.ensure_array("::tcl_platform")
            .expect("fresh tcl_platform array");
        self.ensure_array("::env").expect("fresh env array");
        self.write_scalar_raw("::tcl_library", Value::string(snapshot.tcl_library()));
        self.write_scalar_raw("::auto_path", Value::list(Vec::new()));
        for (name, value) in snapshot.platform() {
            let _ = self.write_array_raw("::tcl_platform", name, Value::string(value.as_str()));
        }
        for (name, value) in snapshot.environment() {
            let _ = self.write_array_raw("::env", name, Value::string(value.as_str()));
        }
        self.install_env_hook();
        self.write_release_user();
        self.limits.confined_stores = confined;
    }

    /// Install the on-demand autoloader: `unknown` / `auto_load` /
    /// `auto_load_index` procs plus `auto_path`, so an unresolved command is
    /// looked up in the library's `tclIndex` and its defining file sourced
    /// (`word.tcl`, etc.) — the mechanism C bootstraps in `init.tcl`. The VM has
    /// no full `init.tcl` path, so this is a focused subset: it does auto-load
    /// (no auto-exec of external programs) and otherwise errors `invalid command
    /// name`, matching C's miss. Requires a compiler (uses `eval_source`); call
    /// after [`Self::set_compiler`]. Returns the bootstrap's completion.
    pub fn init_auto_load(&mut self) -> Completion<Value> {
        if matches!(self.library, LibraryStart::None) {
            self.library = LibraryStart::AutoLoad;
        }
        match self.eval_source(&Self::autoload_source(self.runtime_version)) {
            Ok(completion) => {
                if completion.is_ok() && self.runtime_version == tcl_dialect::TclVersion::V8_4 {
                    // Tcl 8.4's init.tcl creates these empty startup globals.
                    let empty = Value::empty();
                    self.write_scalar_raw("::errorCode", empty.clone());
                    self.write_scalar_raw("::errorInfo", empty);
                }
                completion
            }
            Err(error) => err(error.message),
        }
    }

    /// Return the embedded autoloader source for a Tcl release.
    #[must_use]
    pub fn autoload_source(version: tcl_dialect::TclVersion) -> String {
        let errorcode = if version.has_lookup_error_code("COMMAND") {
            "-errorcode [list TCL LOOKUP COMMAND $cmd]"
        } else {
            ""
        };
        // The one entry of 8.6's own `tclIndex` that needs no library file.
        let index = if version == tcl_dialect::TclVersion::V8_6 {
            "\n    set auto_index(timerate) {namespace import ::tcl::unsupported::timerate}"
        } else {
            ""
        };
        // The options dictionary carries a completion's level from 8.5 on.
        let (options, rethrow) = if version >= tcl_dialect::TclVersion::V8_5 {
            (" opts", "dict incr opts -level; return -options $opts $msg")
        } else {
            ("", "return -code $code $msg")
        };
        let embedded: Vec<Value> = tcl_cmd_core::script_library::procs(version)
            .flat_map(|(name, source)| [Value::string(name), Value::string(source)])
            .collect();
        // The command a 9.x `tclIndex` loads its files with.
        let pkg = if version >= tcl_dialect::TclVersion::V9_0 {
            "namespace eval ::tcl::Pkg {}\n\
             proc ::tcl::Pkg::source {file} { uplevel #0 [list source $file] }"
        } else {
            ""
        };
        AUTO_LOAD_BOOTSTRAP
            .replace("@PKG@", pkg)
            .replace("@LOOKUP_ERRORCODE@", errorcode)
            .replace("@LIBRARY_INDEX@", index)
            .replace("@OPTIONS@", options)
            .replace("@RETHROW@", rethrow)
            .replace(
                "@EMBEDDED@",
                &tcl_syntax::list::list_element(&Value::list(embedded).to_str()),
            )
    }

    /// Initialise the selected Tcl script library through the same compiler and
    /// evaluator used by `eval`, command substitutions, and ordinary `source`.
    ///
    /// The caller selects the exact library through `::tcl_library` (normally
    /// published from `TCL_LIBRARY` by [`Self::bootstrap_globals`]). This method
    /// deliberately sources the library's real `init.tcl` rather than
    /// reproducing any of its startup procedures in Rust. Trusted children
    /// initialise the same selected library in their own state. A compiler
    /// must have been installed with [`Self::set_compiler`].
    pub fn init_library(&mut self) -> Completion<Value> {
        let Some(library) = self.get_var("::tcl_library") else {
            return err("can't find Tcl library: tcl_library is not set");
        };
        let library = library.to_str();
        if library.is_empty() {
            return err("can't find Tcl library: TCL_LIBRARY is empty");
        }
        let init_path = std::path::Path::new(&*library).join("init.tcl");
        let init_path = init_path.to_string_lossy();
        let script = format!("source {}", tcl_syntax::list::list_element(&init_path));
        let completion = self
            .eval_source(&script)
            .unwrap_or_else(|error| err(error.message));
        if completion.is_ok() {
            self.library = LibraryStart::Initialised(library);
        }
        completion
    }

    /// Install a debug hook fired once per source command (the execution-control
    /// seam a step debugger drives). Pass `None` to detach.
    pub fn set_debug_hook(&mut self, hook: Option<crate::debug::DebugHook>) {
        self.debug.hook = hook;
        self.debug.last_key = None;
    }

    /// Install a shared cell the VM keeps set to the source line of the
    /// instruction being dispatched — the cheap sibling of
    /// [`Self::set_debug_hook`] for an embedder that only needs line
    /// attribution (a registered command reads the cell to learn which line
    /// invoked it). Pass `None` to detach.
    pub fn set_line_watch(&mut self, watch: Option<std::rc::Rc<std::cell::Cell<u32>>>) {
        self.debug.line_watch = watch;
    }

    /// Publish `line` to the line watch, when one is installed.
    #[inline]
    pub(crate) fn note_line(&self, line: u32) {
        if let Some(watch) = &self.debug.line_watch {
            watch.set(line);
        }
    }

    /// Record a pending `exit` with the given process code. The VM library does
    /// not terminate the process; the driver decides (see [`Self::take_exit`]).
    pub(crate) fn set_exit(&mut self, code: i32) {
        self.pending_exit = Some(code);
    }

    /// Whether an `exit` is pending (the unwinding completion should propagate
    /// uncatchably, like C Tcl's `Tcl_Exit`).
    #[must_use]
    pub fn exit_pending(&self) -> bool {
        self.pending_exit.is_some()
    }

    /// Take the pending `exit` code, if any. A standalone driver (the `tclvm`
    /// CLI) calls this after running and translates `Some(code)` into
    /// `std::process::exit`; an embedder may ignore it and keep running.
    pub fn take_exit(&mut self) -> Option<i32> {
        self.pending_exit.take()
    }

    /// Fire the debug hook for the command an instruction belongs to, if a hook
    /// is installed and this instruction begins a *new* source command (so the
    /// hook fires once per command, not per instruction). Returns `true` when
    /// the hook asked to stop. `span_start` is the instruction's source-span
    /// start (`None` for synthetic instructions, which never fire).
    pub(crate) fn debug_step(
        &mut self,
        line: u32,
        span_start: Option<u32>,
        cmd_text: &str,
    ) -> bool {
        if self.debug.hook.is_none() {
            return false;
        }
        let Some(start) = span_start else {
            return false;
        };
        let key = (u64::from(line) << 32) | u64::from(start);
        if self.debug.last_key == Some(key) {
            return false;
        }
        self.debug.last_key = Some(key);
        self.fire_debug_hook(line, cmd_text)
    }

    /// Build a [`crate::debug::DebugSnapshot`] of the current interpreter state
    /// for a command at `line` with text `cmd_text`. Reads the call stack (top
    /// first) and the current frame's variables.
    pub(crate) fn debug_snapshot(&self, line: u32, cmd_text: &str) -> crate::debug::DebugSnapshot {
        use crate::debug::{DebugFrame, DebugSnapshot, DebugVar};
        let stack: Vec<DebugFrame> = self
            .frames
            .iter()
            .rev()
            .map(|fr| DebugFrame {
                level: u32::try_from(fr.level).unwrap_or(0),
                name: fr.proc_name.clone().unwrap_or_else(|| "global".to_owned()),
                namespace: fr.ns_eval.clone().unwrap_or_else(|| self.ns_name(fr.ns)),
            })
            .collect();
        let mut variables: Vec<DebugVar> = self
            .frame_var_names(false)
            .into_iter()
            .map(|name| {
                let value = self
                    .get_var(&name)
                    .map_or_default(|v| v.to_str().to_string());
                DebugVar { name, value }
            })
            .collect();
        variables.sort_by(|a, b| a.name.cmp(&b.name));
        DebugSnapshot {
            line,
            command_text: cmd_text.to_owned(),
            level: u32::try_from(self.current_level()).unwrap_or(0),
            stack,
            variables,
        }
    }

    /// Fire the debug hook (if installed) for the command at `line` / `cmd_text`.
    /// Returns `true` when the hook asked to stop the run.
    pub(crate) fn fire_debug_hook(&mut self, line: u32, cmd_text: &str) -> bool {
        if self.debug.hook.is_none() {
            return false;
        }
        let snapshot = self.debug_snapshot(line, cmd_text);
        // Take the hook out so the closure can borrow `self`-derived data
        // (already captured in `snapshot`) without aliasing the field.
        let mut hook = self.debug.hook.take();
        let action = hook
            .as_mut()
            .map_or(crate::debug::DebugAction::Continue, |h| h(&snapshot));
        self.debug.hook = hook;
        action == crate::debug::DebugAction::Stop
    }

    /// Inject the compiler used for runtime compilation, invalidating every
    /// compiler-derived cache and lazily reusable source-bearing body.
    pub fn set_compiler(&mut self, compiler: Box<dyn CompileService<Module = ModuleAsm>>) {
        self.compiler = Some(Rc::from(compiler));
        self.compiler_generation = self.compiler_generation.wrapping_add(1);
        self.script_caches.clear();
        self.module_procs.clear();
    }

    /// The host environment (capability seam) backing the platform commands.
    pub(crate) fn host(&self) -> &dyn Host {
        &*self.host
    }

    /// A cloned handle to the host, so a command can hold `&dyn Host` while also
    /// taking `&mut self` as the `ValueOps` a shared `tcl-cmd-core` helper needs.
    pub(crate) fn host_rc(&self) -> Rc<dyn Host> {
        Rc::clone(&self.host)
    }

    /// Swap the host environment — e.g. a
    /// [`NativeHost::sandboxed`](crate::host_native::NativeHost::sandboxed) to exercise
    /// the WASM-posture "unsupported" paths natively.
    pub fn set_host(&mut self, host: Rc<dyn Host>) {
        let system_encoding =
            tcl_cmd_core::encoding::initial_system_encoding(self.runtime_version, &*host);
        self.host = host;
        // A child has its own host capability object but shares the VM's
        // standard channel handles. Replacing a child's host therefore must
        // not reset configuration established by the root or another child.
        if self.cur == ROOT_INTERP {
            self.system_encoding = system_encoding;
            self.reset_standard_channel_configs();
        }
        crate::cmd_registry::select(self);
        self.rebootstrap_host_globals(false);
        if self.is_safe {
            self.scrub_host_globals_for_safe();
        }
        if self.limits.confined_stores {
            self.scrub_host_globals_for_confinement();
        }
    }

    /// Register a builtin, returning the storage key it is bound at.
    pub(crate) fn register(&mut self, name: &str, f: BuiltinFn) -> String {
        // Builtin registrations pass plain literals, bare (`set`) or rooted
        // (`::tcl::array::exists`) — never colon-tree keys — so a single root
        // strip converts to the canonical unrooted key form exactly.
        let canonical = name.strip_prefix("::").unwrap_or(name);
        if tcl_registry::mathfunc::is_in_mathfunc_namespace(canonical) {
            self.fixed_math_builtins.insert(canonical.to_owned(), f);
        }
        let (holder, _) = key_holder_and_tail_unrooted(canonical);
        if !holder.is_empty() {
            // Internal qualified commands live in real Tcl namespaces too.
            // Publish their parent/child arena edges at this ingress seam so
            // exact structured resolution never needs to reconstruct a path
            // from the command's rendered spelling.
            self.declare_namespace_key(&holder);
        }
        self.register_command(canonical, Command::Builtin(f))
    }

    /// Register a builtin together with a stable semantic identity that
    /// offline-generated code may request in a runtime guard.
    ///
    /// Ordinary builtins deliberately have no such identity. Adding one is an
    /// explicit runtime implementation decision, not an inference from the
    /// command's spelling or handler address.
    ///
    /// The handler is the embedder's, whatever its name: compiled code
    /// specialised for the shipped builtin at the same registry name is not
    /// admitted over it ([`Self::command_binding_matches`]), so the handler
    /// answers.
    pub fn register_guarded_builtin(&mut self, name: &str, f: BuiltinFn, identity: GuardIdentity) {
        let canonical = name.strip_prefix("::").unwrap_or(name);
        self.register_attested(canonical, canonical, f, BTreeSet::from([identity]));
        if let Some(generation) = self.visible_command_generation(canonical).copied() {
            self.guarded_commands.host.insert(generation);
        }
    }

    /// Register a builtin under its registry's own spelling — rooted, as
    /// `::tcl::dict::get` — and keep that spelling as its registry identity, so
    /// the release surface gates it by the name the registry knows it under
    /// wherever a rename, import, hide or expose later takes it. The registry
    /// has no spec for the unrooted spelling these commands are stored under,
    /// which is why the spelling has to be kept.
    pub(crate) fn register_spelled(&mut self, name: &str, f: BuiltinFn) {
        let key = self.register(name, f);
        self.builtin_identities.insert(key, name.to_owned());
    }

    /// Register a builtin and attest `identities` for the token it is bound
    /// under. The token it displaces takes its attestation with it.
    fn register_attested(
        &mut self,
        name: &str,
        displaced_key: &str,
        f: BuiltinFn,
        identities: BTreeSet<GuardIdentity>,
    ) {
        let displaced = self.visible_command_generation(displaced_key).copied();
        let key = self.register(name, f);
        if let Some(generation) = self.visible_command_generation(&key).copied() {
            self.attest(generation, displaced, identities);
        } else if let Some(displaced) = displaced {
            self.guarded_commands
                .attested
                .borrow_mut()
                .remove(&displaced);
        }
    }

    /// The one writer of the attestation table: attest `identities` for the
    /// command token `generation` and drop the entry of the token it displaced.
    /// What is already attested for `generation` stays.
    fn attest(&self, generation: u64, displaced: Option<u64>, identities: BTreeSet<GuardIdentity>) {
        let mut attested = self.guarded_commands.attested.borrow_mut();
        if let Some(displaced) = displaced {
            attested.remove(&displaced);
        }
        if !identities.is_empty() {
            attested.entry(generation).or_default().extend(identities);
        }
    }

    /// Attach the registry's intrinsic identities to the builtins this VM
    /// registered, from the generation it is pinned to.
    ///
    /// The sweep reads that generation's shipped store and nothing an overlay
    /// installed: a pack's command is not a runtime implementation, and only
    /// the runtime may attest. A name is attested only while the command bound
    /// at it is still the builtin registered there, so a name a script has
    /// since redefined, or renamed another builtin over, gains no attestation
    /// for that command, and a builtin moved to another name keeps the one it
    /// already has (the table is keyed by the command token's generation, which
    /// a rename carries). It runs once, at the end of registration: the table
    /// survives the profile pin, and a later sweep would attest whatever an
    /// embedder registered at a registry name as the registry's command.
    pub(crate) fn attach_identities(&mut self) {
        let registry = crate::environment::store_for_profile(self.pin.profile);
        self.attach_identities_from(registry);
    }

    /// The sweep over one generation's store. Only [`Self::attach_identities`]
    /// chooses the store in production: the generation the VM is pinned to.
    fn attach_identities_from(&mut self, registry: &tcl_registry::CommandRegistry) {
        for name in registry.command_names() {
            let Some(spec) = registry.get_exact(name) else {
                continue;
            };
            let identities: BTreeSet<GuardIdentity> = spec
                .intrinsic_ids()
                .into_iter()
                .flat_map(|id| {
                    id.guard_semantics_variants().iter().map(move |semantics| {
                        GuardIdentity::registry_intrinsic_with_semantics(id.stable_id(), *semantics)
                    })
                })
                .collect();
            if identities.is_empty() {
                continue;
            }
            let key = spec.name.strip_prefix("::").unwrap_or(spec.name);
            let shipped = match self.commands.get(key) {
                Some(Command::Builtin(_)) => self
                    .builtin_identity_for_key(key)
                    .is_some_and(|identity| identity.trim_start_matches("::") == key),
                Some(Command::Ensemble(token)) => {
                    self.shipped_ensemble_identity(token, None) == Some(key)
                }
                _ => false,
            };
            if !shipped {
                continue;
            }
            let Some(generation) = self.visible_command_generation(key).copied() else {
                continue;
            };
            self.attest(generation, None, identities);
        }
    }

    /// What this VM's command table backs, by command name: the runtime's own
    /// answer to "what did you register", which a spec's `runtime_backing`
    /// declaration is held to.
    ///
    /// Every visible command is classified by what it is: a native handler
    /// (the engine's own or an embedder's) or an engine-installed `TclOO`
    /// root, and the commands `TclOO` gives each object count once, under their
    /// simple names. A command a script defines is no backing. This VM embeds no Tcl
    /// library, so nothing is reported as defined by one. Names are without a
    /// leading `::`, and a name this VM does not mention is absent.
    #[must_use]
    pub fn backing_report(&self) -> Vec<(String, RegisteredBacking)> {
        let mut report: Vec<(String, RegisteredBacking)> = self
            .commands
            .iter()
            .filter_map(|(key, command)| {
                let backing = match command {
                    Command::Native(_) if crate::cmd_oo::is_private_command(self, key) => {
                        return None;
                    }
                    Command::Builtin(_) | Command::Native(_) => RegisteredBacking::Builtin,
                    Command::Ensemble(token) if token.shipped_name().is_some() => {
                        RegisteredBacking::Builtin
                    }
                    Command::Object(_) if self.registry_object_roots.contains_key(key) => {
                        RegisteredBacking::Object
                    }
                    _ => return None,
                };
                Some((key.clone(), backing))
            })
            .collect();
        if !self.registry_object_roots.is_empty() {
            let private = crate::cmd_oo::PRIVATE_COMMANDS;
            report.extend(private.map(|name| (name.to_owned(), RegisteredBacking::Object)));
        }
        report.sort();
        report
    }

    /// The identities attested for the command `name` resolves to from the
    /// current namespace. The name is resolved afresh, so a command that was
    /// replaced, renamed away, hidden, or is no longer admitted by the command
    /// surface answers `None`, and one restored by `rename` or `expose` answers
    /// what it did before.
    fn attested_identities(&self, name: &str) -> Option<BTreeSet<GuardIdentity>> {
        let key = self.resolve_command_fqn(self.current_ns(), name)?;
        if let Some(Command::Ensemble(token)) = self.commands.get(&key) {
            self.shipped_ensemble_identity(token, None)?;
        }
        if let Some(identity) = self.builtin_identity_for_key(&key)
            && self.member_needs_dispatch(&identity, None)
        {
            return None;
        }
        let generation = *self.visible_command_generation(&key)?;
        self.guarded_commands
            .attested
            .borrow()
            .get(&generation)
            .cloned()
    }

    /// Verify the live command identity and snapshot the requested mutation
    /// domains. Any active trace in a requested trace domain conservatively
    /// refuses issuance; an epoch snapshot is not an absence proof.
    ///
    /// A request for a registry intrinsic must cover the domains its family
    /// requires ([`tcl_registry::IntrinsicId::family`]) whatever the caller
    /// asked for: a Family-B member reaches the variable store, so its guard is
    /// refused while a variable trace exists and stales when one is added.
    pub fn prepare_command_guard(
        &self,
        name: &str,
        expected: GuardIdentity,
        domains: GuardDomains,
    ) -> Result<GuardToken, GuardError> {
        self.synchronise_unknown_binding_guards();
        if !domains.covers(tcl_registry::IntrinsicId::required_guard_domains(expected)) {
            return Err(GuardError::DomainsInsufficient);
        }
        if (domains.contains(GuardDomain::CommandTrace)
            && !(self.cmd_traces.is_empty() && self.exec_traces.is_empty()))
            // The host-environment hook every interpreter carries is not a
            // script trace; counting it would refuse every guard.
            || (domains.contains(GuardDomain::VariableTrace)
                && !(self.var_traces.is_empty() || self.only_native_hooks()))
        {
            return Err(GuardError::PrerequisiteUnsatisfied);
        }
        let observed = self.attested_identities(name).and_then(|identities| {
            Some(if identities.contains(&expected) {
                expected
            } else {
                *identities.first()?
            })
        });
        self.guards
            .borrow_mut()
            .prepare(expected, observed, domains)
    }

    /// Show the guard manager the `::unknown` command's generation, so that
    /// defining, renaming or deleting it moves `UnknownHandling`
    /// ([`GuardManager::observe_unknown_binding`]).
    fn synchronise_unknown_binding_guards(&self) {
        let unknown = self
            .resolve_command_fqn(self.current_ns(), "::unknown")
            .and_then(|key| self.visible_command_generation(&key).copied());
        self.guards.borrow_mut().observe_unknown_binding(unknown);
    }

    /// Re-check a command guard against current live identity and epochs.
    #[must_use]
    pub fn check_command_guard(&self, token: GuardToken, name: &str) -> bool {
        self.synchronise_unknown_binding_guards();
        let Some(identities) = self.attested_identities(name) else {
            return false;
        };
        identities
            .iter()
            .any(|identity| self.guards.borrow().check(token, Some(*identity)))
    }

    /// Execute one target-neutral intrinsic over arguments after command and
    /// subcommand dispatch. `None` means this runtime does not implement the ID
    /// or invocation shape and the caller must use its slow path.
    pub fn execute_intrinsic(
        &mut self,
        intrinsic: tcl_registry::IntrinsicId,
        args: &[Value],
    ) -> Option<Completion<Value>> {
        match (intrinsic, args) {
            (tcl_registry::IntrinsicId::StringLength, [value]) => {
                Some(ok(tcl_cmd_core::string::length(self, value)))
            }
            _ => None,
        }
    }

    /// Release one command guard token.
    #[must_use]
    pub fn release_command_guard(&self, token: GuardToken) -> bool {
        self.guards.borrow_mut().release(token)
    }

    /// Invoke the pre-TIP-232 fixed `expr` math-function entry selected by the
    /// registry. This intentionally bypasses normal command lookup: Tcl 8.4's
    /// `expr` has a C function table, not an overridable Tcl command namespace.
    pub(crate) fn invoke_fixed_math_builtin(
        &mut self,
        spec: &'static tcl_registry::CommandSpec,
        args: &[Value],
    ) -> Completion<Value> {
        let key = spec.name.trim_start_matches("::");
        let Some(handler) = self.fixed_math_builtins.get(key).copied() else {
            return err(format!("unknown math function \"{}\"", spec.name));
        };
        self.set_invoked_name(key);
        handler(self, args)
    }

    /// Tcl 8.x resolves an unqualified variable at **namespace scope** to the
    /// global variable when the namespace has none but the global namespace
    /// does — reads *and* writes reach the global; 9.0 removed the fallback
    /// (TIP 278, `TCL_NAMESPACE_ONLY` — 8.6 `tclVar.c:757` vs 9.0 `:935`).
    /// tclsh 8.6/9.0-pinned in `cross_version_vars_e2e.rs`.
    fn ns_var_global_fallback(&self) -> bool {
        self.runtime_version.namespace_var_global_fallback()
    }

    fn mint_command_generation(&mut self) -> u64 {
        self.command_identity.next_generation =
            self.command_identity.next_generation.wrapping_add(1);
        if self.command_identity.next_generation == 0 {
            self.command_identity.next_generation = 1;
        }
        self.command_identity.next_generation
    }

    /// Derive the structured slot for a command being published at `display`.
    /// Procedures already carry their defining namespace token. Other command
    /// creators normally publish into the current namespace; fall back to the
    /// live namespace index for explicitly-qualified destinations.
    fn command_slot_for_registration(&mut self, display: &str, command: &Command) -> CommandSlot {
        if let Command::Proc(proc) = command {
            return CommandSlot {
                namespace: proc.command_ns_id,
                simple: proc.simple_name.clone(),
            };
        }

        let current = self.ns_id_stack.last().copied().unwrap_or(ROOT_NS);
        let current_name = self.ns_name(current);
        let current_tail = if current_name.is_empty() {
            (!display.contains("::")).then_some(display)
        } else {
            display
                .strip_prefix(&format!("{current_name}::"))
                .filter(|tail| !tcl_syntax::naming::is_qualified(tail.as_bytes()))
        };
        if let Some(simple) = current_tail {
            return CommandSlot {
                namespace: current,
                simple: simple.to_owned(),
            };
        }

        let (holder, simple) = key_holder_and_tail_unrooted(display);
        CommandSlot {
            namespace: self.definition_namespace_token(&holder),
            simple,
        }
    }

    /// Publish one structured slot into the private String-keyed storage used
    /// by the mature command lifecycle code. The opaque collision key is never
    /// parsed or rendered; all ingress/egress goes through the slot/display
    /// indexes beside it.
    fn storage_key_for_command_slot(&mut self, slot: CommandSlot, display: &str) -> String {
        if let Some(key) = self.command_identity.by_slot.get(&slot) {
            return key.clone();
        }
        let key = if self.command_identity.slot_by_key.contains_key(display) {
            loop {
                self.command_identity.next_storage_key =
                    self.command_identity.next_storage_key.wrapping_add(1);
                let candidate = format!("\0tcl-command:{}", self.command_identity.next_storage_key);
                if !self.command_identity.slot_by_key.contains_key(&candidate) {
                    break candidate;
                }
            }
        } else {
            display.to_owned()
        };
        self.command_identity
            .by_slot
            .insert(slot.clone(), key.clone());
        self.command_identity.slot_by_key.insert(key.clone(), slot);
        self.command_identity
            .display_by_key
            .insert(key.clone(), display.to_owned());
        key
    }

    /// Forget a command slot after the exact token occupying it is retired.
    fn forget_command_storage_key(&mut self, key: &str) {
        if let Some(slot) = self.command_identity.slot_by_key.remove(key) {
            self.command_identity.by_slot.remove(&slot);
        }
        self.command_identity.display_by_key.remove(key);
    }

    fn command_slot(&self, key: &str) -> Option<&CommandSlot> {
        self.command_identity.slot_by_key.get(key)
    }

    /// Resolve the namespace portion of a Tcl-written command name without
    /// discarding the absolute marker when its qualifier text is empty (for
    /// example `::co`).
    fn command_namespace_path_from_written(&self, written: &str) -> NamespacePath {
        let prefix = tcl_cmd_core::namespace::qualifiers(written.as_bytes());
        let prefix = core::str::from_utf8(prefix).unwrap_or_default();
        if written.starts_with("::") {
            tcl_syntax::naming::qualifier_segments_owned(prefix)
        } else {
            let current = self.ns_id_stack.last().copied().unwrap_or(ROOT_NS);
            self.namespace_path_from_written(current, prefix)
        }
    }

    /// Render one already-resolved command slot for Tcl-facing output. This is
    /// the only native projection from namespace-token identity back to a
    /// command name; publication must never reuse the written ingress spelling.
    fn command_slot_display(&self, slot: &CommandSlot) -> String {
        let namespace = self.ns_name(slot.namespace);
        if namespace.is_empty() {
            slot.simple.clone()
        } else {
            format!("{namespace}::{simple}", simple = slot.simple)
        }
    }

    /// Resolve a Tcl-written command name to the exact namespace-table slot
    /// where a new binding belongs. Display names are projected from the slot
    /// only after resolution, so `b::y` inside `::a` publishes `::a::b::y`.
    fn command_slot_for_written_name(
        &mut self,
        written: &str,
        binding: WrittenCommandBinding,
    ) -> CommandSlot {
        let qualified = tcl_syntax::naming::is_qualified(written.as_bytes());
        let simple =
            String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(written.as_bytes()))
                .into_owned();
        let namespace = if qualified {
            let path = self.command_namespace_path_from_written(written);
            let absolute = written.starts_with("::");
            // Alias creation and rename may create a holder. Make it reachable
            // through its parent before installing the command (#2188).
            if matches!(
                binding,
                WrittenCommandBinding::Alias | WrittenCommandBinding::Rename
            ) && !path.is_empty()
                && !self.namespaces.contains(&path)
            {
                self.declare_namespace_path_with_origin(&path, absolute);
            }
            self.definition_namespace_token_at_path(&path, absolute)
        } else if matches!(binding, WrittenCommandBinding::Alias) {
            ROOT_NS
        } else {
            self.current_ns_id()
        };
        CommandSlot { namespace, simple }
    }

    /// Reserve the destination hash-table slot used by `rename`. This occurs
    /// before alias-loop validation just like C's `Tcl_CreateHashEntry`, but
    /// returns the private injective key rather than the ambiguous display.
    pub(crate) fn note_rename_destination(&mut self, written: &str) -> String {
        let slot = self.command_slot_for_written_name(written, WrittenCommandBinding::Rename);
        let display = self.command_slot_display(&slot);
        let key = self.storage_key_for_command_slot(slot, &display);
        self.note_command_bound(&key, false);
        key
    }

    pub(crate) fn command_slot_parts(&self, key: &str) -> Option<(NsId, String)> {
        self.command_slot(key)
            .map(|slot| (slot.namespace, slot.simple.clone()))
    }

    /// Whether the exact table slot named as a `rename` destination is
    /// occupied. Tcl does not apply the command-resolution fallback here: a
    /// global `p` does not prevent `namespace eval n {rename q p}`.
    pub(crate) fn rename_destination_exists(&self, written: &str) -> bool {
        let qualified = tcl_syntax::naming::is_qualified(written.as_bytes());
        let simple =
            String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(written.as_bytes()))
                .into_owned();
        let namespace = if qualified {
            let path = self.command_namespace_path_from_written(written);
            let Some(namespace) = self.namespace_token_at_path(&path, written.starts_with("::"))
            else {
                return false;
            };
            namespace
        } else {
            self.ns_id_stack.last().copied().unwrap_or(ROOT_NS)
        };
        let slot = CommandSlot { namespace, simple };
        self.command_identity.by_slot.get(&slot).is_some_and(|key| {
            self.commands
                .get(key)
                .or_else(|| {
                    self.retained_record_of(namespace)
                        .and_then(|record| record.commands.get(key))
                })
                .is_some_and(|command| {
                    self.builtin_command_visible_for_surface(self.command_display_key(key), command)
                })
        })
    }

    pub(crate) fn command_token_identity(
        &self,
        key: &CommandSidecarKey,
    ) -> Option<CommandTokenIdentity> {
        let generation = match key {
            CommandSidecarKey::Visible(name) => self.visible_command_generation(name),
            CommandSidecarKey::Hidden(name) => self.hidden_command_generations.get(name),
        }?;
        Some(CommandTokenIdentity {
            key: key.clone(),
            generation: *generation,
        })
    }

    /// The identity, stable across renames, of the command stored under `key`.
    pub(crate) fn command_generation(&self, key: &str) -> Option<u64> {
        self.visible_command_generation(key).copied()
    }

    /// Delete the command with this identity, wherever it is now.
    pub(crate) fn delete_command_of_generation(&mut self, generation: u64) {
        if let Some(token) = self.command_token_at_generation(generation) {
            self.retire_command_lifecycle_key(&token.key);
        }
    }

    /// The qualified name the command `token` names has now, if it still exists.
    pub(crate) fn command_token_name(&self, token: &CommandTokenIdentity) -> Option<String> {
        Some(match self.live_command_token(token)?.key {
            CommandSidecarKey::Visible(key) => {
                let slot = self.command_identity.slot_by_key.get(&key);
                let name = slot.map(|slot| self.command_slot_display(slot));
                display_namespace(&name.unwrap_or(key))
            }
            CommandSidecarKey::Hidden(name) => name,
        })
    }

    /// Where the command `token` names is now, if it still exists: looked for
    /// under its own name first, since few commands move.
    fn live_command_token(&self, token: &CommandTokenIdentity) -> Option<CommandTokenIdentity> {
        let key = self.renamed_command_key(token.key.clone());
        self.command_token_identity(&key)
            .filter(|live| live.generation == token.generation)
            .or_else(|| self.command_token_at_generation(token.generation))
    }

    /// Find the current visible, hidden, or retained location of one exact
    /// command token after a re-entrant delete callback may have moved it.
    /// Generations are interpreter-unique and travel with rename/hide/expose.
    fn command_token_at_generation(&self, generation: u64) -> Option<CommandTokenIdentity> {
        let raw_key = self
            .command_identity
            .generations
            .iter()
            .find_map(|(name, candidate)| {
                (*candidate == generation).then(|| CommandSidecarKey::visible(name))
            })
            .or_else(|| {
                self.hidden_command_generations
                    .iter()
                    .find_map(|(name, candidate)| {
                        (*candidate == generation).then(|| CommandSidecarKey::hidden(name))
                    })
            })
            .or_else(|| {
                self.ns_deferral.retained.values().find_map(|record| {
                    record.generations.iter().find_map(|(name, candidate)| {
                        (*candidate == generation).then(|| CommandSidecarKey::visible(name))
                    })
                })
            })?;
        // During a rename callback both Tcl hash entries refer to one command.
        // The source is only a temporary alias; resolve it to the destination
        // and reject it if a nested delete already removed that destination.
        let key = self.renamed_command_key(raw_key);
        (self.command_token_identity(&key)?.generation == generation)
            .then_some(CommandTokenIdentity { key, generation })
    }

    /// The unrooted name of the command that now holds a procedure definition,
    /// or `None` once it is deleted.
    pub(crate) fn procedure_command_name(&self, identity: &Rc<()>) -> Option<String> {
        let holds = |command: &Command| matches!(command, Command::Proc(def) if Rc::ptr_eq(&def.identity, identity));
        let retained = self
            .ns_deferral
            .retained
            .values()
            .flat_map(|record| &record.commands);
        self.commands
            .iter()
            .chain(retained)
            .filter(|(_, command)| holds(command))
            .map(|(name, _)| CommandSidecarKey::visible(name))
            .chain(
                self.hidden_commands
                    .iter()
                    .filter(|(_, command)| holds(command))
                    .map(|(name, _)| CommandSidecarKey::hidden(name)),
            )
            .find_map(|key| {
                let key = self.renamed_command_key(key);
                // An import holds a copy of its source's definition.
                if self.import_binding_at_sidecar_key(&key).is_some() {
                    return None;
                }
                self.command_at_sidecar_key(&key)
                    .is_some_and(holds)
                    .then(|| self.command_sidecar_display(&key).to_owned())
            })
    }

    fn command_at_sidecar_key(&self, key: &CommandSidecarKey) -> Option<&Command> {
        match key {
            CommandSidecarKey::Visible(name) => self.visible_command_at_key(name),
            CommandSidecarKey::Hidden(name) => self.hidden_commands.get(name),
        }
    }

    fn import_binding_at_sidecar_key(&self, key: &CommandSidecarKey) -> Option<&ImportBinding> {
        match key {
            CommandSidecarKey::Visible(name) => self.visible_import_binding(name),
            CommandSidecarKey::Hidden(name) => self.hidden_imported_commands.get(name),
        }
    }

    /// Retained record selected by an exact visible command slot. The private
    /// key is only an index into [`CommandIdentityState`]; namespace ownership
    /// always comes from its structured slot.
    fn retained_root_for_visible_key(&self, key: &str) -> Option<NsId> {
        let namespace = self.command_slot(key)?.namespace;
        self.ns_deferral.owners.get(&namespace).copied()
    }

    fn visible_command_at_key(&self, key: &str) -> Option<&Command> {
        self.retained_root_for_visible_key(key)
            .and_then(|root| self.ns_deferral.retained.get(&root))
            .and_then(|record| record.commands.get(key))
            .or_else(|| self.commands.get(key))
    }

    fn visible_command_generation(&self, key: &str) -> Option<&u64> {
        self.retained_root_for_visible_key(key)
            .and_then(|root| self.ns_deferral.retained.get(&root))
            .and_then(|record| record.generations.get(key))
            .or_else(|| self.command_identity.generations.get(key))
    }

    fn visible_import_binding(&self, key: &str) -> Option<&ImportBinding> {
        self.retained_root_for_visible_key(key)
            .and_then(|root| self.ns_deferral.retained.get(&root))
            .and_then(|record| record.imported.get(key))
            .or_else(|| self.imported_commands.get(key))
    }

    fn set_visible_command_generation(&mut self, key: &str, generation: u64) {
        if let Some(root) = self.retained_root_for_visible_key(key)
            && let Some(record) = self.ns_deferral.retained.get_mut(&root)
            && record.commands.contains_key(key)
        {
            record.generations.insert(key.to_owned(), generation);
        } else {
            self.command_identity
                .generations
                .insert(key.to_owned(), generation);
        }
    }

    fn set_visible_import_binding(&mut self, key: &str, binding: ImportBinding) {
        if let Some(root) = self.retained_root_for_visible_key(key)
            && let Some(record) = self.ns_deferral.retained.get_mut(&root)
            && record.commands.contains_key(key)
        {
            record.imported.insert(key.to_owned(), binding);
        } else {
            self.imported_commands.insert(key.to_owned(), binding);
        }
    }

    fn set_visible_builtin_identity(&mut self, key: &str, identity: String) {
        if let Some(root) = self.retained_root_for_visible_key(key)
            && let Some(record) = self.ns_deferral.retained.get_mut(&root)
            && record.commands.contains_key(key)
        {
            record.builtin_identities.insert(key.to_owned(), identity);
        } else {
            self.builtin_identities.insert(key.to_owned(), identity);
        }
    }

    /// Move one retained command binding into the ordinary mutation table for
    /// the duration of a validated lifecycle operation. The same private key
    /// cannot identify a live recreation: its structured slot contains the
    /// retained namespace token, not the recreation's token.
    fn materialise_retained_binding(&mut self, key: &str) -> Option<NsId> {
        let root = self.retained_root_for_visible_key(key)?;
        let record = self.ns_deferral.retained.get_mut(&root)?;
        let command = record.commands.remove(key)?;
        let generation = record.generations.remove(key);
        let imported = record.imported.remove(key);
        let identity = record.builtin_identities.remove(key);
        self.commands.insert(key.to_owned(), command);
        if let Some(generation) = generation {
            self.command_identity
                .generations
                .insert(key.to_owned(), generation);
        }
        if let Some(binding) = imported {
            self.imported_commands.insert(key.to_owned(), binding);
        }
        if let Some(identity) = identity {
            self.builtin_identities.insert(key.to_owned(), identity);
        }
        Some(root)
    }

    pub(crate) fn register_command(&mut self, name: &str, cmd: Command) -> String {
        // The table is keyed by canonical *unrooted* keys — callers pass
        // `qualify_name` output (or an unrooted literal) verbatim.  No root
        // stripping happens here: an unrooted key can itself begin with `::`
        // when a namespace is legitimately named `:`, so a strip at
        // this boundary would corrupt it, and a rooted-form caller cannot be
        // told apart from that key textually.
        //
        // Overwriting an existing command deletes it (C `Tcl_CreateObjCommand`
        // does the same), so its `delete` command traces fire and every trace
        // on it is dropped — tclsh-pinned: redefining a traced proc fires the
        // delete trace.  This also detaches any in-flight sidecar handle, so
        // overwriting a binding cannot let it follow the replacement.
        let slot = self.command_slot_for_registration(name, &cmd);
        self.register_command_in_slot(slot, cmd)
    }

    /// Register a command whose name came from Tcl/embedder ingress. Keeping
    /// this seam distinct from already-constructed engine keys prevents a
    /// rendered colon-edge FQN from being inverted into the wrong table.
    pub(crate) fn register_written_command(&mut self, written: &str, cmd: Command) -> String {
        let slot = self.command_slot_for_written_name(written, WrittenCommandBinding::InternHolder);
        self.register_command_in_slot(slot, cmd)
    }

    fn register_command_in_slot(&mut self, slot: CommandSlot, cmd: Command) -> String {
        let display = self.command_slot_display(&slot);
        let original_key = self.storage_key_for_command_slot(slot.clone(), &display);
        let name = original_key.as_str();
        let replacing_retained = self.materialise_retained_binding(name).is_some();
        let replacing_command = self.commands.contains_key(name);
        // Invalidate before delete callbacks can re-enter an already-running
        // frame while the old binding is still installed. A second publication
        // after insertion below prevents that frame from acknowledging this
        // intermediate state and then retaining the replaced implementation.
        if replacing_command {
            self.invalidate_compiled_command_semantics_for_key(name);
        } else {
            self.record_table_change(name);
        }
        let replaced_token = replacing_command
            .then(|| self.command_token_identity(&CommandSidecarKey::visible(name)))
            .flatten();
        let replacing_real_command =
            replacing_command && !self.imported_commands.contains_key(name);
        let replaced_command = replacing_command
            .then(|| self.commands.get(name).cloned())
            .flatten();
        if replacing_command {
            self.detach_active_sidecars(&CommandSidecarKey::visible(name));
            self.on_command_removed(name);
            if let (Some(token), Some(command)) = (&replaced_token, &replaced_command) {
                // Delete callbacks are arbitrary Tcl. If one moves the old
                // generation, replacing the original slot still has to retire
                // that exact command before the new generation is published.
                // An unchanged non-retained command uses Tcl's atomic
                // replacement lifecycle so its imports retarget below.
                if let Some(live_token) = self.live_command_token(token) {
                    if replacing_retained && replacing_real_command {
                        self.retire_registered_real_command(&live_token, command);
                    } else if replacing_retained {
                        self.retire_downstream_imports(&live_token);
                    } else if replacing_real_command && live_token.key == token.key {
                        self.retire_replaced_real_command(&live_token, command);
                    } else if replacing_real_command {
                        self.retire_registered_real_command(&live_token, command);
                    }
                }
            }
        }
        // A callback above may have renamed the dying command, which moves the
        // structured slot reservation with it. Re-reserve the requested
        // destination only after the old generation's callback-bearing
        // lifecycle is complete; the fresh command must never inherit the
        // relocated token's private storage key.
        let storage_key = self.storage_key_for_command_slot(slot, &display);
        let name = storage_key.as_str();
        let publishing_replacement = self.commands.contains_key(name);
        // Overwriting a cross-interp alias drops its target-death backref (the
        // alias-create path re-adds one for the new alias afterwards). Gated
        // on the backref table so the builtin sweep and ordinary command
        // registration pay nothing.
        if !self.alias_backrefs.is_empty() {
            self.drop_alias_backref(name);
        }
        self.imported_commands.remove(name);
        self.builtin_identities.remove(name);
        // The TclOO root marking is an identity, not a reservation on the
        // *name*: it says "the engine installed this entry on the registry's
        // behalf, so date it by the registry". Overwriting the entry replaces
        // that identity with a script-created one, which is release-invariant
        // like any proc — so the marking must not outlive the entry it
        // described. Leaving it behind makes `oo::class create ::oo::
        // configurable {…}` at 8.6 (where no such builtin exists, so the name
        // is the user's to take) create an object the availability gate then
        // hides forever. The engine's own installs re-declare the root
        // immediately after registering, so clearing here cannot unmark them.
        self.registry_object_roots.remove(name);
        self.commands.insert(name.to_owned(), cmd);
        self.note_command_bound(name, publishing_replacement);
        let installed_generation = self.mint_command_generation();
        self.command_identity
            .generations
            .insert(name.to_owned(), installed_generation);
        let installed_token = CommandTokenIdentity {
            key: CommandSidecarKey::visible(name),
            generation: installed_generation,
        };
        if let Some(replaced_token) = replaced_token
            && !replacing_retained
        {
            let installed = self
                .commands
                .get(name)
                .expect("the command was just installed")
                .clone();
            self.replace_import_implementations(&replaced_token, &installed_token, &installed);
        }
        self.absorb_retained_binding(name);
        if replacing_retained {
            self.materialise_retained_binding(name);
            if self
                .command_token_identity(&CommandSidecarKey::visible(name))
                .as_ref()
                == Some(&installed_token)
            {
                self.retire_command_lifecycle_key(&CommandSidecarKey::visible(name));
            }
        }
        // Publish the fully-installed table state. Delete callbacks and import
        // retargeting are re-entrant and may have populated resolution caches or
        // acknowledged the pre-install deopt epoch. A retained binding has been
        // moved into its token's table by this point, so the same publication
        // covers both stores.
        self.bump_cmd_epoch();
        self.invalidate_compiled_command_semantics_for_key(name);
        storage_key
    }

    /// A command bound at a name the current frame reaches only through its
    /// retained namespace token belongs to that token's own table. Registration
    /// runs the ordinary lifecycle over the flat map — the whole
    /// replacement/import/ensemble machinery is keyed there — and the fresh
    /// binding then moves across, so nothing of it stays publicly addressable.
    fn absorb_retained_binding(&mut self, key: &str) {
        let Some(namespace) = self.command_slot(key).map(|slot| slot.namespace) else {
            return;
        };
        let Some(root) = self.ns_deferral.owners.get(&namespace).copied() else {
            return;
        };
        let command = self.commands.remove(key);
        let generation = self.command_identity.generations.remove(key);
        let imported = self.imported_commands.remove(key);
        let identity = self.builtin_identities.remove(key);
        let Some(record) = self.ns_deferral.retained.get_mut(&root) else {
            return;
        };
        if let Some(command) = command {
            record.commands.insert(key.to_owned(), command);
        }
        if let Some(generation) = generation {
            record.generations.insert(key.to_owned(), generation);
        }
        if let Some(binding) = imported {
            record.imported.insert(key.to_owned(), binding);
        }
        if let Some(identity) = identity {
            record.builtin_identities.insert(key.to_owned(), identity);
        }
    }

    /// Install a newly-created real ensemble and link its stable token at the
    /// head of its implementation namespace's ensemble list. Imports and
    /// rename/hide/expose relocations use [`Self::register_command`] directly:
    /// they share or move an existing token and must not create a second list
    /// entry.
    pub(crate) fn register_namespace_ensemble(
        &mut self,
        name: &str,
        token: &Rc<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>,
    ) {
        self.register_command(name, Command::Ensemble(Rc::clone(token)));
        let namespace = token.config().namespace;
        self.namespace_ensembles
            .entry(namespace)
            .or_default()
            .push(Rc::downgrade(token));
    }

    /// Let the reconfigured shipped ensemble `token` take the place of the
    /// builtin that implemented it, which stays the same command to Tcl.
    pub(crate) fn adopt_shipped_ensemble(
        &mut self,
        written: &str,
        token: &Rc<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>,
    ) {
        let Some(key) = self.resolve_command_fqn(self.current_ns(), written) else {
            return;
        };
        if !matches!(self.commands.get(&key), Some(Command::Builtin(_))) {
            return;
        }
        self.invalidate_compiled_command_semantics_for_key(&key);
        self.commands
            .insert(key, Command::Ensemble(Rc::clone(token)));
        self.bump_cmd_epoch();
        self.namespace_ensembles
            .entry(token.config().namespace)
            .or_default()
            .push(Rc::downgrade(token));
    }

    /// Where `namespace` is that of a shipped ensemble which a builtin stands
    /// in for, make the builtin the ensemble that goes with it.
    fn adopt_ensemble_of(&mut self, namespace: NsId) {
        let path = self.ns_path(namespace);
        let [tcl, name] = path.as_slice() else {
            return;
        };
        if tcl != "tcl" || tcl_registry::shipped_ensembles::shipped_ensemble_name(name).is_none() {
            return;
        }
        let key = self.commands.iter().find_map(|(key, command)| {
            (matches!(command, Command::Builtin(_))
                && self.builtin_identity_for_key(key).as_ref() == Some(name))
            .then(|| format!("::{key}"))
        });
        if let Some(written) = key
            && let Some(token) = crate::cmd_ensemble::find(self, &written)
        {
            self.adopt_shipped_ensemble(&written, &token);
        }
    }

    pub(crate) fn registered_command_entries(&self) -> Vec<(String, String)> {
        self.commands
            .keys()
            .map(|key| (key.clone(), self.command_display_key(key).to_owned()))
            .collect()
    }

    /// Remove `name` from the command table by exact key — no namespace-path
    /// resolution, which is what a whitelist sweep over
    /// [`Self::registered_command_names`] needs.
    pub(crate) fn remove_registered_command(&mut self, name: &str) {
        let imported = self.imported_commands.contains_key(name);
        let token = self.command_token_identity(&CommandSidecarKey::visible(name));
        if self.commands.contains_key(name) {
            self.invalidate_compiled_command_semantics_for_key(name);
        }
        if let Some(command) = self.commands.remove(name) {
            self.note_command_unbound(name);
            self.command_identity.generations.remove(name);
            if !imported && let Some(token) = token {
                let _ = self.retire_real_command(&token, &command);
            }
            self.detach_active_sidecars(&CommandSidecarKey::visible(name));
            self.bump_cmd_epoch();
            self.imported_commands.remove(name);
            self.builtin_identities.remove(name);
            self.registry_object_roots.remove(name);
            self.forget_command_storage_key(name);
        }
    }

    /// Resolve and remove the command `name`, returning it (for `rename`).
    /// Resolution is the full shared rule — current namespace, `namespace
    /// path`, then global — matching C's `TclRenameCommand`, which finds the
    /// source with `Tcl_FindCommand` (tclsh-pinned: `rename viap viap2`
    /// inside a namespace whose path reaches `::pr::viap` moves that
    /// command).
    pub(crate) fn take_command(&mut self, name: &str) -> Option<Command> {
        let key = self.resolve_command_fqn(self.current_ns(), name)?;
        // A command that is present in the engine table may still be absent
        // from the emulated release's surface.  Treat it exactly like a
        // missing command here: otherwise `rename` (and `interp hide`, which
        // uses the same removal seam) can move a hidden builtin to a registry-
        // unknown name and make it callable again.
        if self
            .commands
            .get(&key)
            .is_some_and(|command| !self.builtin_command_visible_for_surface(&key, command))
        {
            return None;
        }
        self.take_command_unchecked_key(&key)
    }

    /// Prepare a rename without touching the command table.  Alias-loop
    /// validation runs against the returned logical command, so a rejected
    /// rename cannot fire callbacks or disturb traces, guards, or caches.
    pub(crate) fn prepare_command_rename(
        &self,
        name: &str,
    ) -> Option<(Command, CommandRenameTransaction)> {
        // Inside an open rename window the source name still resolves, but it
        // names the *destination* command — so `rename <old> <third>` and
        // `rename <old> {}` from a callback move or destroy that one command
        // rather than a second copy standing at the vacating key.
        let old_key = self
            .renamed_command_key(CommandSidecarKey::visible(
                self.resolve_command_fqn(self.current_ns(), name)?,
            ))
            .into_name();
        let command = self.visible_command_at_key(&old_key)?;
        if !self.builtin_command_visible_for_surface(&old_key, command) {
            return None;
        }
        let source_retained_root = self.retained_root_for_visible_key(&old_key).filter(|root| {
            self.ns_deferral
                .retained
                .get(root)
                .is_some_and(|record| record.commands.contains_key(&old_key))
        });
        let source_import_binding = self.visible_import_binding(&old_key).cloned();
        let source_generation = *self
            .visible_command_generation(&old_key)
            .expect("every registered command has a token generation");
        let source_builtin_identity = self.builtin_identity_for_key(&old_key);
        let source_registry_object_root = self.registry_object_roots.get(&old_key).cloned();
        let cross_alias_target = match command {
            Command::CrossAlias { target, .. } => Some(*target),
            _ => None,
        };
        Some((
            (*command).clone(),
            CommandRenameTransaction {
                old_key,
                new_key: String::new(),
                source_retained_root,
                source_generation,
                source_import_binding,
                source_builtin_identity,
                source_registry_object_root,
                cross_alias_target,
            },
        ))
    }

    /// Install the new half of a rename and record every changed semantic map.
    pub(crate) fn install_renamed_command(
        &mut self,
        transaction: &mut CommandRenameTransaction,
        new_key: &str,
        command: Command,
    ) {
        if transaction.source_retained_root.is_some() {
            self.materialise_retained_binding(&transaction.old_key);
        }
        let slot = self
            .command_slot(new_key)
            .cloned()
            .expect("rename destination has a reserved command slot");
        let display = self.command_display_key(new_key).to_owned();
        // The destination hash entry was created by
        // [`Self::note_rename_destination`] before the alias-loop check, and
        // `register_command` re-inserts the same key, which the order owner
        // leaves where that call put it.
        //
        // The source entry stays put: C only deletes it once the `rename`
        // traces have run (`tclBasic.c` 9.0.4 `TclRenameCommand` — create
        // `hPtr`, fire the traces, then `Tcl_DeleteHashEntry(oldHPtr)`), so a
        // callback still resolves the old name.  `cmd_rename` closes the
        // window with [`Self::retire_renamed_command_source`].  The caller has
        // already completed every rejection path, so this is now allowed to
        // fire destination delete traces and invalidate command/trace guard
        // state.
        let new_key = self.register_command_in_slot(slot, command.clone());
        new_key.clone_into(&mut transaction.new_key);
        if let Command::Object(object) = &command {
            crate::cmd_oo::oo_command_renamed(self, *object, new_key.clone(), display.clone());
        }
        // What that surviving entry points *at* does move, though: C re-homes
        // the one `Command` (`cmdPtr->nsPtr = newNsPtr`) before it fires, and
        // both hash entries reference it, so a proc invoked through the
        // vacating name reports the *destination's* `namespace current` — and
        // resolves `variable` there — for the callbacks' duration.
        self.rebind_rename_source(&transaction.old_key.clone(), command.clone());
        self.set_visible_command_generation(&new_key, transaction.source_generation);
        if transaction.source_import_binding.is_none()
            && let Command::Ensemble(token) = command
        {
            token.rename(display_namespace(&display));
        }
        if let Some(binding) = &transaction.source_import_binding {
            self.restore_import_binding(&new_key, binding.clone());
        }
        if let Some(identity) = &transaction.source_builtin_identity {
            self.restore_builtin_identity(&new_key, identity.clone());
        }
        // The `TclOO` root marking is the same kind of fact as the builtin
        // identity above, so it travels the same way. Without this, `rename
        // oo::configurable myconf` produced a command the availability gate
        // read as script-created, so it survived a later switch to an 8.6
        // surface that has no `oo::configurable` at all.
        if let Some(identity) = &transaction.source_registry_object_root {
            self.declare_registry_object_root_as(&new_key, &identity.clone());
        }
        self.retarget_imports_key(
            &CommandSidecarKey::visible(&transaction.old_key),
            &CommandSidecarKey::visible(&new_key),
        );
    }

    /// Point the still-standing source entry of an open rename at the re-homed
    /// command, without disturbing the entry itself.  Deliberately *not*
    /// [`Self::register_command`]: this is not a replacement, so no `delete`
    /// trace may fire, no generation may be minted and no sidecar may detach —
    /// it is the one command under both of its names, which is what C gets for
    /// free from the two hash entries sharing a `Command *`.  A callback that
    /// deleted the source itself leaves nothing to rebind, and that is not an
    /// error.
    fn rebind_rename_source(&mut self, key: &str, cmd: Command) {
        if self.commands.contains_key(key) {
            self.commands.insert(key.to_owned(), cmd);
        }
    }

    /// Drop the source half of a rename once its `rename` traces have run —
    /// C's `Tcl_DeleteHashEntry(oldHPtr)` at the tail of `TclRenameCommand`.
    /// This is a plain table removal, not a command deletion: no `delete`
    /// trace fires, and the command lives on under its new key.  A callback
    /// may have deleted the source itself (C guards the same case with a
    /// refcount), so a vacated entry is not an error.
    pub(crate) fn retire_renamed_command_source(&mut self, transaction: &CommandRenameTransaction) {
        self.take_command_unchecked_key(&transaction.old_key);
    }

    /// Remove the source for an already validated `rename old {}`. Deletion
    /// retires downstream imports; unlike a rename, it never retargets them.
    pub(crate) fn delete_prepared_renamed_command(
        &mut self,
        transaction: &CommandRenameTransaction,
    ) -> bool {
        if transaction.source_retained_root.is_some() {
            self.materialise_retained_binding(&transaction.old_key);
        }
        let key = CommandSidecarKey::visible(&transaction.old_key);
        if transaction.source_import_binding.is_some() {
            // The import deleteProc owns both its own trace-before-unlink
            // ordering and its downstream import references. Returning true
            // tells `rename` not to fire the old location's trace a second
            // time after a re-entrant callback may have installed a new token.
            self.retire_import_binding(&key);
            return true;
        }
        let command = self
            .commands
            .get(&transaction.old_key)
            .cloned()
            .expect("the prepared delete source remains registered");
        let source_token = self
            .command_token_identity(&key)
            .expect("the prepared delete source has a token identity");
        // C calls the source command's delete trace before walking its
        // ImportRef list. Both the source and every import therefore remain
        // table-visible during this callback.
        self.on_command_removed_for(&key);
        // C removes the table entry through the dying `cmdPtr->hPtr`
        // (`Tcl_DeleteCommandFromToken`, `tclBasic.c` 9.0.4:3865-3873). A
        // callback may move that exact token before returning, so follow its
        // generation instead of assuming its original table location remains.
        let Some(live_token) = self.live_command_token(&source_token) else {
            // The callback deleted this token. A same-name replacement has a
            // newer generation and must stand.
            return true;
        };
        let live_command = self
            .command_at_sidecar_key(&live_token.key)
            .cloned()
            .unwrap_or(command);
        self.retire_registered_real_command(&live_token, &live_command);
        true
    }

    /// Commit a rename after all semantic validation has succeeded.
    pub(crate) fn commit_renamed_command(&mut self, transaction: &CommandRenameTransaction) {
        if let Some(target) = transaction.cross_alias_target {
            self.retarget_alias_backref(&transaction.old_key, &transaction.new_key, target);
        }
    }

    /// Resolve and remove a command without consulting the emulated command
    /// surface.  This is for VM-owned teardown only (temporary `apply`
    /// procedures, coroutine state, and `TclOO` objects); those paths are
    /// deleting an implementation that is already unreachable, not exposing
    /// a command to Tcl code.  User-facing removal must use [`Self::take_command`].
    pub(crate) fn take_command_unchecked(&mut self, name: &str) -> Option<Command> {
        let key = self.resolve_command_fqn_raw(self.current_ns(), name)?;
        let imported = self.imported_commands.contains_key(&key);
        let token = self.command_token_identity(&CommandSidecarKey::visible(&key));
        let command = self.take_command_unchecked_key(&key)?;
        if !imported && let Some(token) = token {
            let _ = self.retire_real_command(&token, &command);
        }
        self.detach_active_sidecars(&CommandSidecarKey::visible(&key));
        Some(command)
    }

    /// Retire a VM-owned command whether its lifecycle key is currently
    /// visible or hidden. Completion is a real command deletion, so delete
    /// traces fire exactly once before all trace/deopt sidecars are dropped.
    pub(crate) fn retire_command_lifecycle_key(
        &mut self,
        key: &CommandSidecarKey,
    ) -> Option<Command> {
        if let CommandSidecarKey::Visible(name) = key {
            self.materialise_retained_binding(name);
        }
        let imported = self.import_binding_at_sidecar_key(key).is_some();
        let command = self.command_at_sidecar_key(key)?.clone();
        if imported {
            self.retire_import_binding(key);
            return Some(command);
        }

        let source_token = self.command_token_identity(key)?;
        self.on_command_removed_for(key);
        let Some(live_token) = self.live_command_token(&source_token) else {
            // A delete callback deleted this exact command. Whatever now holds
            // its spelling is a different generation and remains registered.
            return Some(command);
        };
        let live_command = self
            .command_at_sidecar_key(&live_token.key)
            .cloned()
            .unwrap_or_else(|| command.clone());
        self.retire_registered_real_command(&live_token, &live_command);
        Some(command)
    }

    /// Remove a command by its already-resolved table key.
    fn take_command_unchecked_key(&mut self, key: &str) -> Option<Command> {
        if self.commands.contains_key(key) {
            self.invalidate_compiled_command_semantics_for_key(key);
        }
        self.bump_cmd_epoch();
        self.imported_commands.remove(key);
        self.command_identity.generations.remove(key);
        self.builtin_identities.remove(key);
        // Clear the `TclOO` root marking with the entry it describes, exactly
        // as the builtin identity above is cleared. A rename re-declares it at
        // the destination; leaving it stranded under the vacated name would
        // gate an unrelated command that later takes that name.
        self.registry_object_roots.remove(key);
        let command = self.commands.remove(key);
        if command.is_some() {
            self.note_command_unbound(key);
            self.forget_command_storage_key(key);
        }
        command
    }

    /// Unlink one already-resolved command sidecar without running its
    /// implementation lifecycle or command traces. The caller owns both and
    /// uses this only after following the token's generation through any
    /// re-entrant relocation.
    fn take_command_sidecar_unchecked(&mut self, key: &CommandSidecarKey) -> Option<Command> {
        match key {
            CommandSidecarKey::Visible(name) => {
                self.materialise_retained_binding(name);
                self.take_command_unchecked_key(name)
            }
            CommandSidecarKey::Hidden(name) => {
                self.bump_cmd_epoch();
                self.hidden_imported_commands.remove(name);
                self.hidden_command_generations.remove(name);
                self.hidden_builtin_identities.remove(name);
                self.hidden_commands.remove(name)
            }
        }
    }

    /// Remove a command by its exact table key (no name resolution) — the
    /// rollback path for a refused alias creation.
    pub(crate) fn remove_command_exact(&mut self, key: &str) -> Option<Command> {
        let imported = self.imported_commands.contains_key(key);
        let token = self.command_token_identity(&CommandSidecarKey::visible(key));
        let command = self.take_command_unchecked_key(key)?;
        if !imported && let Some(token) = token {
            let _ = self.retire_real_command(&token, &command);
        }
        self.detach_active_sidecars(&CommandSidecarKey::visible(key));
        Some(command)
    }

    /// Describe a registration in its source interpreter.
    pub(crate) fn interp_alias_describe(&self, src_path: &str, token: &str) -> Completion<Value> {
        match self.resolve_interp_path(src_path) {
            Ok(src) => self.alias_description(src, token),
            Err(completion) => completion,
        }
    }

    fn alias_description(&self, src: InterpId, token: &str) -> Completion<Value> {
        ok(self
            .st_of(src)
            .and_then(|state| state.command_identity.alias_tokens.get(token.as_bytes()))
            .map_or_else(Value::empty, |(_, words)| Value::list((**words).clone())))
    }

    pub(crate) fn interp_aliases(&self, src_path: &str) -> Completion<Value> {
        match self.resolve_interp_path(src_path) {
            Ok(src) => self.alias_list(src),
            Err(completion) => completion,
        }
    }

    fn alias_list(&self, src: InterpId) -> Completion<Value> {
        let tokens = self.st_of(src).map_or_else(Vec::new, |state| {
            state.command_identity.alias_tokens.tokens()
        });
        ok(Value::list(
            tokens
                .into_iter()
                .map(|token| Value::string(String::from_utf8_lossy(token).into_owned()))
                .collect(),
        ))
    }

    pub(crate) fn interp_alias_delete(&mut self, src_path: &str, token: &str) -> Completion<Value> {
        match self.resolve_interp_path(src_path) {
            Ok(src) => self.alias_delete(src, token),
            Err(completion) => completion,
        }
    }

    fn alias_delete(&mut self, src: InterpId, token: &str) -> Completion<Value> {
        self.in_interp(src, |vm| {
            if let Some((generation, _)) = vm.command_identity.alias_tokens.get(token.as_bytes())
                && let Some(live) = vm.command_token_at_generation(generation)
            {
                vm.retire_command_lifecycle_key(&live.key);
                return ok(Value::empty());
            }
            lookup_error(format!("alias \"{token}\" not found"), "ALIAS", token)
        })
    }

    /// `interp alias srcPath srcCmd targetPath target…` — route the alias by
    /// its two `interp` paths (`{}` = this interp, else a path reachable from
    /// it), install it in the SOURCE interp's table, and refuse a loop the way
    /// C's `TclPreventAliasLoop` does: create first, walk the chain, roll back
    /// on a hit (tclsh-pinned: a failed self-alias also destroys the proc it
    /// clobbered — C does not restore it).  Source and target may be any two
    /// interpreters in the tree (child→parent, parent→child, and sibling↔
    /// sibling all route through the shared engine — C supports every pairing).
    pub(crate) fn interp_alias_create(
        &mut self,
        src_path: &str,
        src_cmd: &str,
        target_path: &str,
        target_words: Vec<Value>,
    ) -> Completion<Value> {
        let src = match self.resolve_interp_path(src_path) {
            Ok(s) => s,
            Err(c) => return c,
        };
        let target = match self.resolve_interp_path(target_path) {
            Ok(t) => t,
            Err(c) => return c,
        };
        self.install_interp_alias(src, src_cmd, target, target_words)
    }

    fn install_interp_alias(
        &mut self,
        src: InterpId,
        src_cmd: &str,
        target: InterpId,
        target_words: Vec<Value>,
    ) -> Completion<Value> {
        let words = Rc::new(target_words);
        let cmd = if src == target {
            Command::Alias(Rc::clone(&words))
        } else {
            Command::CrossAlias {
                target,
                words: Rc::clone(&words),
            }
        };
        // Tcl_CreateObjCommand binds bare alias names globally and resolves
        // qualified names from the source interpreter's active namespace.
        self.in_interp(src, |vm| {
            let slot = vm.command_slot_for_written_name(src_cmd, WrittenCommandBinding::Alias);
            let src_key = vm.register_command_in_slot(slot, cmd);
            if src != target {
                vm.note_alias_backref(&src_key, target);
            }
            if vm.alias_chain_loops(src, &src_key) {
                let tail = vm
                    .command_identity
                    .slot_by_key
                    .get(&src_key)
                    .map_or_else(String::new, |slot| slot.simple.clone());
                vm.remove_command_exact(&src_key);
                vm.drop_alias_backref(&src_key);
                return err(format!(
                    "cannot define or rename alias \"{tail}\": would create a loop"
                ));
            }
            let key = CommandSidecarKey::visible(&src_key);
            let Some(token) = vm.command_token_identity(&key) else {
                return ok(Value::string(src_cmd));
            };
            let written = src_cmd.as_bytes();
            if vm.runtime_version() == tcl_dialect::TclVersion::V8_4 {
                while let Some((old, _)) = vm.command_identity.alias_tokens.get(written) {
                    if let Some(old) = vm.command_token_at_generation(old) {
                        vm.retire_command_lifecycle_key(&old.key);
                    } else {
                        vm.command_identity.alias_tokens.retire(old);
                    }
                }
            }

            // Registration and retiring an older alias can run delete
            // callbacks. Describe only this exact, still-live implementation.
            if let Some(live) = vm.live_command_token(&token)
                && let Some(Command::Alias(bound) | Command::CrossAlias { words: bound, .. }) =
                    vm.command_at_sidecar_key(&live.key)
                && Rc::ptr_eq(bound, &words)
            {
                let token =
                    vm.command_identity
                        .alias_tokens
                        .record(written, token.generation, words);
                return ok(Value::string(String::from_utf8_lossy(&token).into_owned()));
            }
            ok(Value::string(src_cmd))
        })
    }

    /// C's `TclPreventAliasLoop` (8.6 `tclInterp.c`), on the just-installed
    /// alias at (`defining_interp`, `defining_key`): follow the chain — each
    /// hop resolves the alias's target name from the TARGET interp's
    /// **global** namespace at define time; an unresolved target ends the
    /// chain (legal — aliases late-bind), a non-alias ends it, and a hop
    /// landing back on the defining command is a loop.  Cross-interp hops
    /// address the target by its stable [`InterpId`], so the walk follows the
    /// alias graph across the whole tree.  Terminates because every *existing*
    /// alias already passed this check (no pre-existing loops to spin in).
    fn alias_chain_loops_from(
        &self,
        defining_interp: InterpId,
        defining_key: &str,
        first: &Command,
    ) -> bool {
        let mut command = first;
        let mut interp = defining_interp;
        loop {
            let (target_interp, target_words) = match command {
                Command::Alias(words) => (interp, Rc::clone(words)),
                Command::CrossAlias { target, words } => (*target, Rc::clone(words)),
                _ => return false,
            };
            let Some(target_name) = target_words.first().map(|v| v.to_str().to_string()) else {
                return false;
            };
            let Some(target_st) = self.st_of(target_interp) else {
                return false;
            };
            // The just-renamed alias is not installed yet.  Let its candidate
            // key shadow an existing hidden builtin (or an absent name) for
            // this logical validation only; mutating the command table first
            // would fire irreversible delete traces on that builtin.
            let next = if target_interp == defining_interp
                && canonical_cmd_key(&target_name) == defining_key
            {
                defining_key.to_owned()
            } else if let Some(next) = target_st.resolve_command_fqn("", &target_name) {
                next
            } else {
                return false;
            };
            if target_interp == defining_interp && next == defining_key {
                return true;
            }
            let Some(next_st) = self.st_of(target_interp) else {
                return false;
            };
            let Some(next_command) = next_st.commands.get(&next) else {
                return false;
            };
            interp = target_interp;
            command = next_command;
        }
    }

    fn alias_chain_loops(&self, defining_interp: InterpId, defining_key: &str) -> bool {
        let Some(st) = self.st_of(defining_interp) else {
            return false;
        };
        let Some(first) = st.commands.get(defining_key) else {
            return false;
        };
        self.alias_chain_loops_from(defining_interp, defining_key, first)
    }

    /// Check whether a not-yet-installed same-interpreter alias would loop if
    /// it were renamed to `key`.
    pub(crate) fn alias_chain_loops_for_rename(&self, key: &str, alias: &Command) -> bool {
        self.alias_chain_loops_from(self.cur, key, alias)
    }

    /// The names `info functions` exposes on the selected Tcl release.
    ///
    /// Tcl 8.4 introspects its closed fixed table, while Tcl 8.5 and later
    /// enumerate the open command table (which also admits user functions).
    /// Both branches are selected through the registry surface.
    pub(crate) fn math_function_names(&self) -> Vec<String> {
        let surface =
            tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(self.runtime_version);
        if !surface.has_math_function_command_table() {
            return surface
                .builtin_math_function_names()
                .into_iter()
                .map(str::to_owned)
                .collect();
        }
        let mut names: Vec<String> = self
            .commands
            .iter()
            .filter(|(name, command)| {
                self.builtin_command_visible_for_surface(self.command_display_key(name), command)
            })
            .filter_map(|(name, _)| {
                tcl_registry::mathfunc::global_command_bare_name(self.command_display_key(name))
                    .map(str::to_owned)
            })
            .collect();
        names.sort_unstable();
        names
    }

    /// The `info cmdtype` kind of `name` (`native`/`proc`/`alias`), or `None`
    /// when there is no such command.
    pub(crate) fn command_kind(&self, name: &str) -> Option<&'static str> {
        self.lookup_command(name).map(|c| match c {
            Command::Builtin(_) if crate::cmd_ensemble::find(self, name).is_some() => "ensemble",
            Command::Builtin(_) | Command::Native(_) => "native",
            Command::Proc(_) => "proc",
            // Cross-interp aliases are aliases (C's `info cmdtype` says
            // `alias` for every `interp alias` product).
            Command::Alias(_) | Command::CrossAlias { .. } => "alias",
            Command::ChildInterp(_) => "interp",
            Command::Ensemble(_) => "ensemble",
            Command::Object(_) => "object",
        })
    }

    /// `interp create ?-safe? ?name?` — make a child interpreter in the arena,
    /// registering it as a command in the current interp. Returns the (possibly
    /// auto-generated) name.
    ///
    /// A safe parent's children are safe whether or not `-safe` was asked for
    /// (C's `Tcl_CreateChild`), so safety is settled here before the child's
    /// command table is populated and scrubbed.
    pub(crate) fn create_child(
        &mut self,
        name: Option<String>,
        safe: bool,
    ) -> Result<String, Completion<Value>> {
        let safe = safe || self.state.is_safe;
        let name = name.unwrap_or_else(|| {
            let n = format!("interp{}", self.interp_counter);
            self.interp_counter += 1;
            n
        });
        let parent = self.cur;
        let pin = self.inherited_pin();
        let mut child = InterpState::fresh(Rc::clone(&self.out));
        child.std_channels = self.std_channels;
        child.recursion_limit = self.recursion_limit;
        child.compiler.clone_from(&self.compiler);
        child.host = Rc::clone(&self.host);
        let id = self.new_interp_slot(Box::new(child), parent);
        // Populate the child by making it current and running the ordinary
        // interpreter bootstrap (register builtins, seed globals, optionally
        // make it safe) — the same paths the root interp uses.
        self.in_interp(id, |vm| {
            vm.inherit_pin(pin);
            register_builtins(vm);
            vm.publish_core_namespaces();
            vm.bootstrap_globals();
            vm.enable_command_semantics_tracking();
            if safe {
                vm.make_safe();
            }
        });
        // The interp *path* name keys `children` as written (interp names are
        // their own universe, never namespace-parsed); the command it creates
        // in this interp is an ordinary command name, so its key qualifies.
        let cmd_key = self.qualify_name(&name);
        self.children.insert(name.as_bytes(), id);
        let registered_key = self.register_command(&cmd_key, Command::ChildInterp(id));
        // Replacing a command can run Tcl callbacks that remove the child.
        if !self.interp_alive(id) {
            let key = CommandSidecarKey::visible(&registered_key);
            if matches!(self.command_at_sidecar_key(&key), Some(Command::ChildInterp(owner)) if *owner == id)
                && self.import_binding_at_sidecar_key(&key).is_none()
            {
                self.retire_command_lifecycle_key(&key);
            }
            if self.children.get(name.as_bytes()) == Some(&id) {
                self.children.remove(name.as_bytes());
            }
            return Err(err("interpreter no longer exists"));
        }
        let library = if safe {
            LibraryStart::None
        } else {
            self.library.clone()
        };
        if let LibraryStart::Initialised(library) = library {
            let completion = self.in_interp(id, |vm| {
                // The child looks at `TCL_LIBRARY` itself, as `Tcl_Init` does.
                let own = vm.get_var("::tcl_library").filter(|own| {
                    let init = std::path::Path::new(&*own.to_str()).join("init.tcl");
                    let host = vm.host();
                    !own.to_str().is_empty()
                        && host
                            .filesystem()
                            .is_some_and(|files| files.exists(&init.to_string_lossy()))
                });
                let library = own.unwrap_or_else(|| Value::string(library));
                vm.write_scalar_raw("::tcl_library", library);
                let mut completion = vm.init_library();
                if completion.code == Code::Error {
                    completion.options = vm.completion_options_snapshot(&completion);
                }
                completion
            });
            if !completion.is_ok() {
                self.delete_interp(id);
                if completion.code == Code::Error {
                    self.restore_completion_error_state(&completion);
                }
                return Err(completion);
            }
        } else if matches!(library, LibraryStart::AutoLoad) {
            let completion = self.in_interp(id, Self::init_auto_load);
            debug_assert!(completion.is_ok());
        }
        let limits = self.limits.interp.inherited();
        self.in_interp(id, |vm| vm.limits.interp = limits);
        Ok(name)
    }

    /// The [`InterpId`] of a direct child by name, or `None`.
    pub(crate) fn child_id(&self, name: &str) -> Option<InterpId> {
        self.children.get(name.as_bytes()).copied()
    }

    /// Locate the exact command token that currently names `child`. Child
    /// interpreter paths and Tcl command locations are separate identity
    /// domains: rename/hide can move the command without changing the child
    /// arena token, and deferred namespace deletion can retain it.
    fn child_command_sidecar_key(&self, child: InterpId) -> Option<CommandSidecarKey> {
        self.commands
            .iter()
            .find_map(|(key, command)| {
                matches!(command, Command::ChildInterp(id) if *id == child)
                    .then(|| CommandSidecarKey::visible(key))
            })
            .or_else(|| {
                self.hidden_commands.iter().find_map(|(key, command)| {
                    matches!(command, Command::ChildInterp(id) if *id == child)
                        .then(|| CommandSidecarKey::hidden(key))
                })
            })
            .or_else(|| {
                self.ns_deferral.retained.values().find_map(|record| {
                    record.commands.iter().find_map(|(key, command)| {
                        matches!(command, Command::ChildInterp(id) if *id == child)
                            .then(|| CommandSidecarKey::visible(key))
                    })
                })
            })
    }

    /// Select the dialect profile of a direct child interpreter. This is the
    /// host-side counterpart to configuring a standalone [`Vm`]: child state
    /// is parked in the interpreter arena, so route through `in_interp` rather
    /// than mutating a copied state and thereby skipping its bytecode-cache
    /// invalidation owner.
    pub fn set_child_dialect_profile(
        &mut self,
        name: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> bool {
        let Some(id) = self.child_id(name) else {
            return false;
        };
        self.in_interp(id, |child| child.set_dialect_profile(profile));
        true
    }

    /// Whether a child interpreter `name` exists (and is not being torn down).
    pub(crate) fn child_exists(&self, name: &str) -> bool {
        self.children
            .get(name.as_bytes())
            .is_some_and(|&id| self.interp_alive(id))
    }

    /// `interp debug ?-frame ?bool??` on this interp. `-frame` is a one-way
    /// switch (once on, stays on); returns the settings list / the frame bool.
    ///
    /// C checks the argument count before the option word, so
    /// `interp debug i -x 1 2` is `wrong # args`, not `bad debug option`;
    /// `usage` is the caller's own `should be` text, which differs between the
    /// `interp debug path …` and `$child debug …` spellings.
    pub(crate) fn debug_apply(&mut self, args: &[Value], usage: &str) -> Completion<Value> {
        let (opt, rest) = match args {
            [] => {
                return ok(Value::list(vec![
                    Value::string("-frame"),
                    Value::int(i64::from(self.debug_frame)),
                ]));
            }
            [opt, rest @ ..] if rest.len() <= 1 => (opt, rest),
            _ => return err_wrong_args(usage),
        };
        if let Err(error) = DEBUG_OPTIONS.index_of_str(&opt.to_str()) {
            return self.cmd_error(error);
        }
        if let [val] = rest {
            match val.as_bool() {
                Ok(on) => self.debug_frame |= on,
                Err(error) => return crate::command::completion_from_tcl_error(error),
            }
        }
        ok(Value::int(i64::from(self.debug_frame)))
    }

    /// `interp bgerror ?cmdPrefix?` on this interp — get/set the background-error
    /// handler.
    pub(crate) fn bgerror_apply(&mut self, args: &[Value]) -> Completion<Value> {
        if let [prefix] = args {
            if prefix.as_list().map_or(true, |words| words.is_empty()) {
                return completion_from_cmd_error(tcl_cmd_core::event::invalid_bgerror_prefix(
                    self.runtime_version(),
                ));
            }
            self.bgerror_handler = prefix.clone();
        }
        ok(self.bgerror_handler.clone())
    }

    pub(crate) fn bgerror_handler(&self) -> &Value {
        &self.bgerror_handler
    }

    /// Count one bytecode step or loop iteration towards the `time` limit's
    /// next comparison with the clock, and answer the breach once it is past.
    pub(crate) fn limit_check_tick(&mut self) -> Option<Completion<Value>> {
        self.limits.interp.time_check_due().then_some(())?;
        self.check_time_limit()
    }

    fn time_limit_passed(&self, now: i128) -> bool {
        let deadline = self.limits.interp.deadline_millis();
        deadline.is_some_and(|deadline| now >= deadline)
    }

    /// Compare the clock with the `time` limit now.
    pub(crate) fn check_time_limit(&mut self) -> Option<Completion<Value>> {
        self.limits.interp.deadline_millis()?;
        let now = self.host_rc().clock().now_millis();
        if !self.time_limit_passed(now) {
            return None;
        }
        self.run_limit_handlers(LimitType::Time);
        self.time_limit_passed(now)
            .then(|| self.exceed_script_limit(LimitType::Time))
    }

    /// The time left before the `time` limit, if one is set.
    pub(crate) fn time_until_limit(&self) -> Option<Duration> {
        let left = self.limits.interp.deadline_millis()? - self.host_rc().clock().now_millis();
        Some(Duration::from_millis(
            u64::try_from(left.max(0)).unwrap_or(u64::MAX),
        ))
    }

    /// Set (or clear) the absolute wall-clock deadline the `time` limit polls
    /// against, in host-clock milliseconds. The embedder-facing wrapper is
    /// [`Vm::set_wall_clock_budget`].
    pub(crate) fn set_time_limit_deadline(&mut self, deadline_millis: Option<i128>) {
        self.forget_exceeded(LimitKind::WallClock);
        self.limits.interp.set_deadline_millis(deadline_millis);
    }

    /// Charge one command against this interp's `commands` limit, returning
    /// the `command count limit exceeded` completion when the budget is spent.
    ///
    /// Called from both command funnels — the trampoline's
    /// [`dispatch_words`](crate::exec) and the native
    /// [`invoke_command`](Vm::invoke_command) re-entry — so a body that loops
    /// in bytecode and one that loops through native re-entry are charged
    /// alike. Unlike C Tcl this checks every command rather than every
    /// `-granularity`th: the check is an increment and a compare, and an
    /// exactly-enforced budget is what the `SpecTcl` containment guarantee needs
    /// from a hook body.
    pub(crate) fn charge_command(&mut self) -> Option<Completion<Value>> {
        self.commands_run = self.commands_run.saturating_add(1);
        if let Some(kind) = self.limits.exceeded {
            return Some(err(kind.message()));
        }
        if !self.limits.interp.commands_exceeded(self.commands_run) {
            return None;
        }
        self.run_limit_handlers(LimitType::Commands);
        self.limits
            .interp
            .commands_exceeded(self.commands_run)
            .then(|| self.exceed_script_limit(LimitType::Commands))
    }

    /// Run the callbacks other interpreters set on `limit`, each in its own
    /// interpreter, where a failure becomes a background error.
    #[cold]
    fn run_limit_handlers(&mut self, limit: LimitType) {
        let mut after = None;
        while let Some((id, owner, script)) = self.limits.interp.start_handler(limit, after) {
            after = Some(id);
            if self.interp_alive(owner) {
                self.in_interp(owner, |vm| {
                    let level = vm.enter_level(0);
                    let completion = vm.eval_event_script(&script.to_str());
                    if !completion.code.is_ok() {
                        crate::cmd_event::queue_bg_error(vm, completion, None);
                    }
                    vm.leave_level(level);
                });
            }
            self.limits.interp.finish_handler(id);
        }
    }

    /// Fail the running evaluation past a `commands` or `time` limit. Nothing
    /// it runs can catch the error.
    #[cold]
    fn exceed_script_limit(&mut self, limit: LimitType) -> Completion<Value> {
        let kind = LimitKind::from(limit);
        // Only an embedder's breach outlives the evaluation it ended; a
        // script's limit is compared again.
        if self.limits.interp.is_embedded(limit) {
            return self.exceed_limit_inner(kind);
        }
        let code = limit.error_code(self.runtime_version());
        self.pending.cancellation.exceed_limit(kind.message(), code);
        crate::command::err_with_code(kind.message(), code)
    }

    /// Record that the running evaluation outran `kind`, and answer its error.
    pub(crate) fn exceed_limit_inner(&mut self, kind: LimitKind) -> Completion<Value> {
        self.limits.exceeded = Some(kind);
        err(kind.message())
    }

    /// The limit the running (or last) evaluation outran, if it outran one.
    pub(crate) fn limit_exceeded_value(&self) -> Option<LimitKind> {
        self.limits.exceeded
    }

    /// Forget a recorded breach of `kind`: the limit was set again, so the
    /// evaluation stands against the new value (`Tcl_LimitSetCommands`).
    fn forget_exceeded(&mut self, kind: LimitKind) {
        self.pending.cancellation.lift_limit();
        if self.limits.exceeded == Some(kind) {
            self.limits.exceeded = None;
        }
    }

    /// Refuse a single allocation of `bytes` when it would exceed the armed
    /// value-size limit, returning the `value size limit exceeded` completion.
    ///
    /// The `commands` and `time` limits cannot bound this. `string repeat`
    /// builds its result in one opcode: it dispatches one command and returns
    /// in microseconds, so both budgets are still nearly full while the
    /// process has already asked the allocator for gigabytes. Left unbounded
    /// that is an OOM abort — the one failure the sandbox cannot contain and
    /// report, because it takes the whole server with it rather than the hook.
    ///
    /// Checked *before* allocating, so the refusal costs nothing and the
    /// memory is never requested.
    pub(crate) fn charge_allocation(&mut self, bytes: u64) -> Option<Completion<Value>> {
        let limit = self.limits.value_bytes?;
        (bytes > limit).then(|| self.exceed_limit_inner(LimitKind::ValueSize))
    }

    /// The value-size limit, if one is armed.
    pub(crate) fn value_size_limit_value(&self) -> Option<u64> {
        self.limits.value_bytes
    }

    /// Arm (or disarm) the value-size limit.
    pub(crate) fn set_value_size_limit_value(&mut self, limit: Option<u64>) {
        self.forget_exceeded(LimitKind::ValueSize);
        self.limits.value_bytes = limit;
    }

    /// Whether stores are confined to the running procedure's own frame.
    pub(crate) fn stores_confined_value(&self) -> bool {
        self.limits.confined_stores
    }

    /// Confine (or release) stores to the running procedure's own frame.
    pub(crate) fn set_stores_confined_value(&mut self, confined: bool) {
        self.limits.confined_stores = confined;
        if confined {
            self.scrub_host_globals_for_confinement();
        }
    }

    /// Remove every global the host's bootstrap wrote — `::env`,
    /// `::tcl_platform` and the library paths — so a body whose stores are
    /// confined reads no host environment either, and its answer depends on
    /// its arguments and the pinned release alone. Reading one raises, as
    /// reading any unset variable does.
    fn scrub_host_globals_for_confinement(&mut self) {
        for name in tcl_platform::bootstrap::HOST_ARRAYS
            .iter()
            .chain(tcl_platform::bootstrap::HOST_PATH_GLOBALS)
        {
            self.unset_global_raw(name);
        }
    }

    /// Whether a store to `name`, resolved from level `start`, would land
    /// outside the running procedure's own frame while stores are confined:
    /// a `::`-qualified or namespace-resolved name, a global at level 0, a
    /// local linked to another frame's variable, or any level but the
    /// running one. Reads are never checked.
    pub(crate) fn store_confined(&self, name: &str, start: usize) -> bool {
        if !self.limits.confined_stores {
            return false;
        }
        let base = elem_ref(name).map_or(name, |(base, _)| base);
        let own_frame = start != 0 && start == self.current_level();
        let inside = own_frame
            && self.var_binding_from(base, start).is_some_and(|binding| {
                binding.owner == VarTableOwner::Frame(start)
                    && self
                        .var_table(binding.owner)
                        .and_then(|table| table.get(&binding.name))
                        .is_none_or(|id| {
                            !matches!(
                                self.var_arena.get(*id).map(crate::vars::VarCell::state),
                                Some(VarState::Link(_))
                            )
                        })
            });
        !inside
    }

    /// Refuse a store to `name`, resolved from level `start`, that
    /// [`Self::store_confined`] says lands outside the activation — an
    /// array's creation included. The refusal is an ordinary Tcl error
    /// raised before anything is written.
    pub(crate) fn confine_store(&self, name: &str, start: usize) -> Result<(), Completion<Value>> {
        if !self.store_confined(name, start) {
            return Ok(());
        }
        Err(crate::command::err_with_code(
            format!("can't set \"{name}\": stores are confined to the activation"),
            "TCL WRITE VARNAME",
        ))
    }

    /// Refuse an unset of `name` — a whole variable, or an element spelt
    /// `a(k)` — resolved from level `start`, that would remove a variable
    /// outside the activation while stores are confined. The refusal is an
    /// ordinary Tcl error raised before anything is removed.
    pub(crate) fn confine_unset(&self, name: &str, start: usize) -> Result<(), Completion<Value>> {
        if !self.store_confined(name, start) {
            return Ok(());
        }
        Err(crate::command::err_with_code(
            format!("can't unset \"{name}\": stores are confined to the activation"),
            "TCL UNSET VARNAME",
        ))
    }

    /// Refuse `rand()` and `srand()` while stores are confined. The
    /// generator's seed is interpreter state every invocation shares:
    /// `srand` writes it and `rand` reads and advances what an earlier
    /// invocation left, so either would make one evaluation's answer
    /// depend on another's. Under 8.4 the functions are `expr` builtins no
    /// command restriction removes, so the refusal is here, where the draw
    /// is made. The refusal is an ordinary Tcl error.
    pub(crate) fn confine_generator(&self, function: &str) -> Result<(), Completion<Value>> {
        if !self.limits.confined_stores {
            return Ok(());
        }
        Err(err(format!(
            "can't call \"{function}\": stores are confined to the activation and the \
             generator's seed is not"
        )))
    }

    /// The `commands` limit value, if one is armed.
    pub(crate) fn command_limit_value(&self) -> Option<i64> {
        self.limits.interp.commands()
    }

    /// Whether a script armed the `commands` limit.
    pub(crate) fn script_limits_commands(&self) -> bool {
        self.command_limit_value().is_some() && !self.limits.interp.is_embedded(LimitType::Commands)
    }

    /// Arm (or disarm) the `commands` limit.
    pub(crate) fn set_command_limit_value(&mut self, limit: Option<i64>) {
        self.forget_exceeded(LimitKind::Commands);
        self.limits.interp.set_commands(limit);
    }

    /// Commands dispatched since the counter was last reset.
    pub(crate) fn command_count(&self) -> u64 {
        self.commands_run
    }

    /// Zero the command counter and forget a breach — an embedder's
    /// per-invocation fuel refill.
    pub(crate) fn reset_command_count_inner(&mut self) {
        self.commands_run = 0;
        self.pending.cancellation.lift_limit();
        self.limits.exceeded = None;
    }

    /// Query or change `limit` of the interpreter `id` from the one now
    /// running. `words` is the invocation up to the limit type.
    pub(crate) fn limit_by_caller(
        &mut self,
        id: InterpId,
        limit: LimitType,
        words: Vec<String>,
        options: &[Value],
    ) -> Completion<Value> {
        let caller = self.cur_interp();
        if id == caller {
            return completion_from_cmd_error(tcl_cmd_core::interp::limits_inaccessible());
        }
        let view = self.in_interp(id, |vm| vm.limits.interp.view(&caller, limit, Value::clone));
        let release = self.runtime_version();
        let change = match interp_limit::read_request(self, release, limit, &view, options) {
            Ok(LimitRequest::Answer(value)) => return ok(value),
            Ok(LimitRequest::MissingValue) => {
                return self.raise_arity_error(tcl_registry::usage::ArityError::new(
                    words,
                    tcl_cmd_core::interp::limit_option_operands(release),
                ));
            }
            Ok(LimitRequest::Change(change)) => change,
            Err(error) => return self.cmd_error(error),
        };
        self.in_interp(id, |vm| {
            vm.forget_exceeded(limit.into());
            vm.limits
                .interp
                .apply(&caller, limit, change, |script| script);
        });
        ok(Value::empty())
    }

    /// `interp children ?path?` — the sorted direct child names of the
    /// interpreter `id`, in C's order.
    pub(crate) fn child_names(&self, id: InterpId) -> Vec<Value> {
        self.st_of(id).map_or_default(|st| {
            st.children
                .names()
                .iter()
                .map(|name| Value::string(String::from_utf8_lossy(name)))
                .collect()
        })
    }

    /// The name `parent` gives its child `id`.
    fn child_name(&self, parent: InterpId, id: InterpId) -> Option<Vec<u8>> {
        self.st_of(parent)?
            .children
            .iter()
            .find_map(|(name, &child)| (child == id).then(|| name.to_vec()))
    }

    /// `interp target`: the path from this interpreter to the one where the
    /// alias `token` of `src` runs. `Err(true)` when `src` has no such alias,
    /// `Err(false)` when its target is not a descendant.
    pub(crate) fn alias_target_path(&mut self, src: InterpId, token: &str) -> Result<Value, bool> {
        let target = self
            .in_interp(src, |vm| {
                let (generation, _) = vm.command_identity.alias_tokens.get(token.as_bytes())?;
                let live = vm.command_token_at_generation(generation)?;
                match vm.command_at_sidecar_key(&live.key)? {
                    Command::Alias(_) => Some(src),
                    Command::CrossAlias { target, .. } => Some(*target),
                    _ => None,
                }
            })
            .ok_or(true)?;
        let mut path = Vec::new();
        let mut at = target;
        while at != self.cur {
            let parent = self.interps[at.0].parent.ok_or(false)?;
            let name = self.child_name(parent, at).ok_or(false)?;
            path.push(Value::string(String::from_utf8_lossy(&name)));
            at = parent;
        }
        path.reverse();
        Ok(Value::list(path))
    }

    /// `interp issafe ?path?` for the current interp.
    pub(crate) fn is_safe(&self) -> bool {
        self.state.is_safe
    }

    /// Whether this safe interpreter hides `member` of `ensemble`, and the
    /// builtin was not called through that hidden name (`tcl:info:cmdtype`).
    pub(crate) fn refuses_member(&self, ensemble: &str, member: &str) -> bool {
        self.is_safe
            && !self
                .invoked_name()
                .is_some_and(|name| name.starts_with("tcl:") && !name.starts_with("tcl::"))
            && tcl_registry::shipped_ensembles::unsafe_ensemble_members(self.runtime_version)
                .any(|row| row == (ensemble, member))
    }

    /// Whether the interpreter `id` is safe (`interp issafe path`).
    pub(crate) fn interp_is_safe(&self, id: InterpId) -> bool {
        self.st_of(id).is_some_and(|st| st.is_safe)
    }

    /// Sorted hidden-command names of the interpreter `id`
    /// (`interp hidden path`).
    pub(crate) fn interp_hidden_names(&self, id: InterpId) -> Value {
        let mut names: Vec<String> = self
            .st_of(id)
            .map_or_default(|st| st.hidden_commands.keys().cloned().collect());
        names.sort();
        Value::list(names.into_iter().map(Value::string).collect())
    }

    /// Invoke a hidden command in the interpreter at `path`, optionally with a
    /// non-procedure frame for the selected namespace. `None` means the path
    /// names no interpreter.
    pub(crate) fn invoke_hidden_in_child(
        &mut self,
        path: &str,
        cmd: &str,
        args: &[Value],
        namespace: Option<&str>,
    ) -> Option<Completion<Value>> {
        if path.is_empty() {
            return Some(self.invoke_own_hidden_in_namespace(cmd, args, namespace));
        }
        let id = self.resolve_interp_path(path).ok()?;
        self.invoke_hidden_by_id(id, cmd, args, namespace)
    }

    fn invoke_own_hidden_in_namespace(
        &mut self,
        cmd: &str,
        args: &[Value],
        namespace: Option<&str>,
    ) -> Completion<Value> {
        let Some(written) = namespace else {
            return self.invoke_own_hidden(cmd, args);
        };
        // TclObjInvokeNamespace enters a non-procedure frame in the namespace
        // resolved from the global root, creating it if necessary.
        let path = self.namespace_path_from_written(ROOT_NS, written);
        let name = path.join("::");
        let id = self.activate_namespace_path(path);
        self.push_ns_eval_frame(&name, Vec::new());
        self.push_ns_token(name, id);
        let completion = self.invoke_own_hidden(cmd, args);
        self.pop_ns();
        self.pop_call_frame();
        completion
    }

    /// Invoke one of this interpreter's hidden commands without making its
    /// temporary visibility observable after dispatch.  The command's stable
    /// identity and import provenance must accompany the transient visible
    /// entry: command-surface checks and `namespace origin` consult those
    /// tables while a command is running.
    fn invoke_own_hidden(&mut self, cmd: &str, args: &[Value]) -> Completion<Value> {
        let Some(hidden) = self.hidden_commands.get(cmd).cloned() else {
            return lookup_error(
                format!("invalid hidden command name \"{cmd}\""),
                "HIDDENTOKEN",
                cmd,
            );
        };
        let identity = self.hidden_builtin_identities.get(cmd).map(String::as_str);
        if !self.builtin_command_visible_for_identity(cmd, &hidden, identity) {
            return err(format!("invalid command name \"{cmd}\""));
        }
        if let Some(completion) = self.poll_cancellation() {
            return completion;
        }
        let completion =
            self.invoke_resolved_command(cmd, CommandSidecarKey::hidden(cmd), hidden, args);
        if completion.code == Code::Error {
            self.log_hidden_command(cmd, args, &completion);
        }
        completion
    }

    /// Log the hidden command `cmd`, which failed with `completion`, and leave
    /// the command that invoked it to be logged next (C's `TclObjInvoke`).
    fn log_hidden_command(&mut self, cmd: &str, args: &[Value], completion: &Completion<Value>) {
        if !self.error_logged() {
            let mut words = vec![Value::string(cmd)];
            words.extend_from_slice(args);
            let message = completion.result.to_str();
            if self.runtime_version() == tcl_dialect::TclVersion::V8_4 {
                let frame = tcl_cmd_core::interp::hidden_command_frame_8_4(
                    &crate::arity::texts(&words),
                    self.error_info.is_some(),
                );
                self.arity_error = None;
                self.error_info
                    .get_or_insert_with(|| message.to_string())
                    .push_str(&String::from_utf8_lossy(&frame));
            } else {
                let command = Value::list(words);
                self.log_command_info_with_context(&command.to_str(), command.clone(), &message, 1);
            }
        }
        self.clear_error_logged();
    }

    pub(crate) fn take_invoked_sidecar(&mut self) -> Option<CommandSidecarKey> {
        self.invoked_sidecar.take()
    }

    /// `interp marktrusted path` — clear the safe flag of the interpreter
    /// `id`; hidden commands stay hidden, as in C Tcl.
    pub(crate) fn mark_interp_trusted(&mut self, id: InterpId) {
        self.in_interp(id, |vm| {
            vm.bump_cmd_epoch();
            vm.on_namespace_event(NamespaceEvent::InterpreterPolicyChanged);
            vm.is_safe = false;
        });
    }

    /// Stable registry identity for a visible builtin or embedder-native
    /// command, if any. A direct command derives it from its key; a moved
    /// command carries it in [`Self::builtin_identities`]. Compiler binding
    /// validation separately accepts only [`Command::Builtin`], so a native
    /// replacement at a registry name never inherits compiler trust.
    pub(crate) fn builtin_identity_for_key(&self, key: &str) -> Option<String> {
        matches!(
            self.commands.get(key),
            Some(Command::Builtin(_) | Command::Native(_))
        )
        .then(|| {
            self.builtin_identities
                .get(key)
                .cloned()
                .unwrap_or_else(|| self.command_origin_key(key))
        })
    }

    /// Whether this VM's own ensemble stands in for the member command at
    /// `key`, which the embedder's whitelist took.
    fn ensemble_stands_in(&self, key: &str) -> bool {
        self.members_withheld && !self.commands.contains_key(key)
    }

    /// Whether the command at `key` is still the one this VM registered.
    pub(crate) fn command_is_shipped(&self, key: &str) -> bool {
        self.builtin_identity_for_key(key)
            .is_some_and(|identity| identity.trim_start_matches("::") == key)
    }

    /// The ensemble that C has where this has the builtin `name`, when the
    /// member command that `args` call is another one now or has an execution
    /// trace to see the call.
    pub(crate) fn dispatched_ensemble(
        &self,
        name: &str,
        args: &[Value],
    ) -> Option<Rc<crate::cmd_ensemble::Token>> {
        let stepping = self.step_scopes_can_fire();
        if !stepping && self.exec_traces.is_empty() && !self.members_changed {
            return None;
        }
        let ensemble = crate::cmd_ensemble::find(self, name)?;
        let config = ensemble.config_for(self.runtime_version());
        let members: Vec<&str> = config.map.iter().map(|(name, _)| name.as_str()).collect();
        let word = args.first()?.to_str();
        let index =
            tcl_cmd_core::ensemble::resolve_subcommand(&members, word.as_bytes(), config.prefixes)?;
        let target = config.map[index].1.first()?.to_str();
        let key = target.trim_start_matches("::");
        // `info object` and `info class` have no member command here.
        if !key.starts_with("tcl::") {
            return None;
        }
        let dispatched = !self.ensemble_stands_in(key)
            && (stepping
                || !self.command_is_shipped(key)
                || self.command_has_execution_trace(&CommandSidecarKey::visible(key)));
        dispatched.then_some(ensemble)
    }

    /// Whether a member command of the builtin `ensemble` is another one now
    /// or has an execution trace: the one the word `member` can name, or any.
    fn member_needs_dispatch(&self, ensemble: &str, member: Option<&str>) -> bool {
        use tcl_registry::shipped_ensembles::{member_command_exists, shipped_ensemble_members};
        if self.exec_traces.is_empty() && !self.members_changed {
            return false;
        }
        shipped_ensemble_members(ensemble)
            .filter(|(name, target)| {
                member.is_none_or(|word| name.starts_with(word))
                    && member_command_exists(target, self.runtime_version)
            })
            .map(|(_, target)| target.trim_start_matches("::"))
            .any(|key| {
                key.starts_with("tcl::")
                    && !self.ensemble_stands_in(key)
                    && (!self.command_is_shipped(key)
                        || self.command_has_execution_trace(&CommandSidecarKey::visible(key)))
            })
    }

    /// Whether the builtin bound at `key` is an embedder's handler
    /// ([`Self::register_guarded_builtin`]) and not one this VM registered.
    fn is_host_builtin(&self, key: &str) -> bool {
        self.visible_command_generation(key)
            .is_some_and(|generation| self.guarded_commands.host.contains(generation))
    }

    /// An ensemble can stand in for its registry command while the live map
    /// and each target still use their shipped implementations. An operation
    /// compiled for one literal `member` word relies on that member alone.
    fn shipped_ensemble_identity(
        &self,
        token: &tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>,
        member: Option<&str>,
    ) -> Option<&'static str> {
        let identity = token.shipped_name()?;
        let release = self.runtime_version();
        if token.is_deleted()
            || !token.has_shipped_config(release, |config, default| {
                config.namespace == default.namespace
                    && config.parameters == default.parameters
                    && config.unknown.is_none()
                    && default.unknown.is_none()
                    && member.map_or_else(
                        || {
                            config.subcommands == default.subcommands
                                && config.prefixes == default.prefixes
                                && config.map.len() == default.map.len()
                                && config.map.iter().zip(&default.map).all(|(live, shipped)| {
                                    crate::command::ensemble_entries_agree(live, shipped)
                                })
                        },
                        |word| {
                            config
                                .member_entry(word)
                                .zip(default.member_entry(word))
                                .is_some_and(|(live, shipped)| {
                                    crate::command::ensemble_entries_agree(live, shipped)
                                })
                        },
                    )
            })
        {
            return None;
        }
        let config = token.config_for(release);
        let intact = |(_, prefix): &(String, Vec<Value>)| {
            let [target] = prefix.as_slice() else {
                return false;
            };
            let name = target.to_str();
            let key = name.trim_start_matches("::");
            matches!(self.commands.get(key), Some(Command::Builtin(_)))
                && !self.is_host_builtin(key)
                && self
                    .builtin_identity_for_key(key)
                    .is_some_and(|name| name.trim_start_matches("::") == key)
                && !self.command_has_execution_trace(&CommandSidecarKey::visible(key))
        };
        match member {
            Some(word) => config.member_entry(word).is_some_and(intact),
            None => config.map.iter().all(intact),
        }
        .then_some(identity)
    }

    /// Whether every executable namespace recorded by a bare function agrees
    /// with the namespace in which an embedder wants to admit it.
    ///
    /// [`FunctionAsm`] has no top-level namespace field or source from which
    /// the VM could rebuild it.  Its binding requirements and replayable source
    /// boundaries are therefore the only safe provenance available at this
    /// low-level entry point. Mixed-namespace inlined assembly is deliberately
    /// rejected here; callers retaining the surrounding [`ModuleAsm`] or a
    /// [`crate::embed::FunctionHandle`] have the typed provenance needed to run
    /// it without this conservative restriction.
    pub(crate) fn function_resolution_namespace_matches(asm: &FunctionAsm, expected: &str) -> bool {
        asm.command_bindings
            .iter()
            .all(|binding| binding.resolution_namespace == expected)
            && asm.instructions.iter().all(|instruction| {
                let executable_boundary = instruction.source_command_boundary.is_start()
                    || instruction.source_command_boundary.is_inline_replay();
                !executable_boundary || instruction.source_command_namespace == expected
            })
    }

    /// Whether `name`, resolved from its compiler-recorded source namespace,
    /// still reaches the registry implementation named by `identity`.
    /// Same-interpreter aliases are followed only when they prepend no
    /// arguments: that is the binding shape the compiler may treat as the
    /// target command itself.
    pub(crate) fn command_binding_matches(
        &self,
        binding: &tcl_runtime_api::CommandBindingIdentity,
    ) -> bool {
        let Some(mut key) = self.resolve_command_fqn(&binding.resolution_namespace, &binding.name)
        else {
            return false;
        };
        let mut seen = std::collections::HashSet::new();
        loop {
            if !seen.insert(key.clone()) {
                return false;
            }
            // C Tcl refuses command-specific compilation when the exact token
            // has an execution trace. Apply that rule at every registry/alias
            // hop so all compiled consumers share one specialisation gate.
            if self.command_has_execution_trace(&CommandSidecarKey::visible(key.clone())) {
                return false;
            }
            match self.commands.get(&key) {
                Some(Command::Builtin(_)) => {
                    return !self.is_host_builtin(&key)
                        && self
                            .builtin_identity_for_key(&key)
                            .is_some_and(|found| found == binding.identity)
                        && !self
                            .member_needs_dispatch(&binding.identity, binding.member.as_deref());
                }
                Some(Command::Ensemble(token)) => {
                    return self.shipped_ensemble_identity(token, binding.member.as_deref())
                        == Some(binding.identity.as_str());
                }
                Some(Command::Object(_)) => {
                    return self
                        .registry_object_roots
                        .get(&key)
                        .is_some_and(|found| found == &binding.identity);
                }
                Some(Command::Alias(words)) if words.len() == 1 => {
                    let target = words[0].to_str();
                    let Some(next) = self.resolve_command_fqn("", &target) else {
                        return false;
                    };
                    key = next;
                }
                _ => return false,
            }
        }
    }

    pub(crate) fn function_command_bindings_match(
        &self,
        asm: &FunctionAsm,
        manifest: Option<&ArtefactIdentityManifest>,
    ) -> bool {
        let commands = asm
            .command_bindings
            .iter()
            .all(|binding| self.command_binding_matches(binding));
        commands && self.function_inlined_facts_hold(asm, manifest)
    }

    /// [`Self::function_command_bindings_match`] but for the command bindings:
    /// the procedures `asm` inlined, the spec-pack claims its sites make, and
    /// its manifest's admission.
    pub(crate) fn function_inlined_facts_hold(
        &self,
        asm: &FunctionAsm,
        manifest: Option<&ArtefactIdentityManifest>,
    ) -> bool {
        asm.procedure_bindings
            .iter()
            .all(|binding| self.procedure_binding_matches(binding))
            && self.site_claims_hold(asm)
            && self.manifest_admits(asm, manifest)
    }

    /// The manifest check, per rung: the fields in which the module's
    /// manifest disagrees with this VM's identity refuse the rungs that rest
    /// on them, and `asm` is admitted unless it has a site at one of those. A
    /// function with only generic-dispatch sites is admitted under a changed
    /// pack set; one with a pack-fact site is not. Assembly with no manifest is
    /// admitted by its bindings and claims alone.
    fn manifest_admits(
        &self,
        asm: &FunctionAsm,
        manifest: Option<&ArtefactIdentityManifest>,
    ) -> bool {
        manifest.is_none_or(|manifest| {
            !manifest
                .refused_rungs(self.pin.identity())
                .intersects(asm.rungs())
        })
    }

    /// The claims check: every spec-pack claim `asm`'s sites make stamps
    /// facts this VM holds — the same pack, content hash, vocabulary
    /// version, overlay generation and evaluator revision — and says what its
    /// kind of claim must. A unit that claims nothing, as every unit compiled
    /// without a pack does, holds trivially.
    fn site_claims_hold(&self, asm: &FunctionAsm) -> bool {
        asm.site_claims.iter().all(|claim| {
            self.pack_facts.contains(claim.facts()) && Self::claim_is_coherent(claim, asm)
        })
    }

    /// What a claim states beyond the pack facts it stamps. A reference-body
    /// claim must name a procedure binding the function carries — the binding is
    /// what holds the live command to the body, so a claim of a body nothing
    /// checks is the artefact contradicting itself — and its backing must be a
    /// Tcl body. An exact match of a procedure's text is a true statement about
    /// the procedure and says nothing about whether the command *is* that
    /// procedure: a command the host registered natively, or one nothing
    /// executes, is not made one by a procedure of the same text.
    fn claim_is_coherent(claim: &tcl_runtime_api::SiteClaim, asm: &FunctionAsm) -> bool {
        match claim {
            tcl_runtime_api::SiteClaim::ReferenceBody {
                procedure, backing, ..
            } => {
                *backing == tcl_runtime_api::BackingKind::TclBody
                    && asm.procedure_bindings.contains(procedure)
            }
            tcl_runtime_api::SiteClaim::PackFacts(_)
            | tcl_runtime_api::SiteClaim::BuiltinAlias { .. } => true,
        }
    }

    /// Run under the facts of the spec-pack set code is compiled against —
    /// one [`tcl_runtime_api::PackFactStamp`] per pack file the set installs
    /// (`tcl_spectcl::PackSet::fact_stamps`). A compiled unit is admitted
    /// only when every site claim it carries stamps one of them; anything
    /// else is plain dispatch when the unit has source and a compile service
    /// is installed, and an admission error otherwise. Replacing the facts
    /// advances the compilation-deopt epoch, so a unit admitted under the
    /// old facts is checked again at its next entry.
    pub fn set_pack_facts(&mut self, stamps: Vec<tcl_runtime_api::PackFactStamp>) {
        let state = &mut *self.state;
        state.pack_facts = stamps;
        state.pin.restate(&state.pack_facts);
        self.bump_trace_deopt_epoch();
    }

    /// Whether a compiler-inlined user-procedure body still belongs to the
    /// exact source binding and live command token whose definition the
    /// compiler copied.
    ///
    /// Resolving the source invocation again is essential: a newly-created
    /// command in its namespace may shadow the previously-selected global or
    /// namespace-path target without changing that old target's definition.
    /// The compiler also supplies the selected target as an already-constructed
    /// rooted key, so remove its root marker exactly once instead of resolving
    /// it as a written name. The procedure's creation name rejects an unrelated
    /// same-source proc renamed onto the binding; matching source permits a
    /// behaviour-equivalent same-source redefinition. An execution trace always
    /// declines the optimisation because inlining erased the traced call
    /// boundary.
    fn procedure_binding_matches(
        &self,
        binding: &tcl_runtime_api::ProcedureBindingIdentity,
    ) -> bool {
        let Some(target_key) = binding.name.strip_prefix("::") else {
            return false;
        };
        let Some(resolved_key) =
            self.resolve_command_fqn(&binding.resolution_namespace, &binding.invocation_name)
        else {
            return false;
        };
        if resolved_key != target_key {
            return false;
        }
        if self.command_has_execution_trace(&CommandSidecarKey::visible(resolved_key.clone())) {
            return false;
        }
        let Some(Command::Proc(proc)) =
            self.command_at_resolved_key(&binding.invocation_name, &resolved_key)
        else {
            return false;
        };
        if proc.name != resolved_key || proc.body_src.to_str().as_ref() != binding.body {
            return false;
        }
        let Ok((expected, expected_has_args)) = crate::command::parse_params(&binding.parameters)
        else {
            return false;
        };
        expected_has_args == proc.has_args
            && expected.len() == proc.params.len()
            && expected.iter().zip(&proc.params).all(|(want, got)| {
                want.name == got.name
                    && want.default.as_ref().map(Value::to_str)
                        == got.default.as_ref().map(Value::to_str)
            })
    }

    /// `interp hide {} cmd` — move one visible command plus all of its
    /// metadata into the hidden table.  This is the only public hide seam;
    /// every caller therefore observes the same release-visibility check.
    pub(crate) fn hide_command(
        &mut self,
        cmd: &str,
        token: &str,
    ) -> Result<(), CommandVisibilityError> {
        Self::validate_command_visibility_args(true, cmd, token)?;
        if self.hidden_commands.contains_key(token) {
            return Err(CommandVisibilityError::AlreadyHidden(token.to_owned()));
        }
        let Some(source) = self.resolve_command_fqn(self.current_ns(), cmd) else {
            return Err(CommandVisibilityError::MissingCommand(cmd.to_owned()));
        };
        let source_generation = self.command_identity.generations.get(&source).copied();
        let import_origin = self.imported_commands.get(&source).cloned();
        let builtin_identity = self.builtin_identity_for_key(&source);
        let Some(command) = self.take_command(cmd) else {
            return Err(CommandVisibilityError::MissingCommand(cmd.to_owned()));
        };
        let cross_target = match &command {
            Command::CrossAlias { target, .. } => Some(*target),
            _ => None,
        };
        let object = match &command {
            Command::Object(object) => Some(*object),
            _ => None,
        };
        if import_origin.is_none()
            && let Command::Ensemble(ensemble) = &command
        {
            ensemble.rename(display_namespace(token));
        }
        self.hidden_commands.insert(token.to_owned(), command);
        if let Some(object) = object {
            crate::cmd_oo::oo_command_hidden(self, object, token.to_owned());
        }
        if let Some(generation) = source_generation {
            self.hidden_command_generations
                .insert(token.to_owned(), generation);
        }
        crate::cmd_coro::on_command_hidden(self, &source, token);
        self.move_command_traces(
            &CommandSidecarKey::visible(&source),
            CommandSidecarKey::hidden(token),
        );
        if let Some(origin) = import_origin {
            self.hidden_imported_commands
                .insert(token.to_owned(), origin);
        }
        if let Some(identity) = builtin_identity {
            self.hidden_builtin_identities
                .insert(token.to_owned(), identity);
        }
        // Hiding does not change the Tcl-visible origin. Retarget the internal
        // reference into the hidden domain so the lineage remains traversable
        // without colliding with an equal visible token.
        self.retarget_imports_key(
            &CommandSidecarKey::visible(&source),
            &CommandSidecarKey::hidden(token),
        );
        if let Some(target) = cross_target {
            self.retarget_alias_backref_key(
                &CommandSidecarKey::visible(&source),
                CommandSidecarKey::hidden(token),
                target,
            );
        }
        Ok(())
    }

    /// `interp expose {} hidden ?token?` — restore one of *this* interp's
    /// hidden commands, optionally under a new name (`token`).
    pub(crate) fn expose_own_command(
        &mut self,
        cmd: &str,
        token: &str,
    ) -> Result<(), CommandVisibilityError> {
        Self::validate_command_visibility_args(false, cmd, token)?;
        // `interp expose` always installs the destination in the global
        // namespace.  A contextual lookup here would incorrectly see (and
        // reject because of) a same-spelled local command in the caller's
        // namespace, instead of checking the exact global table owner.
        let destination_display = canonical_cmd_key(token).into_owned();
        let destination_slot = CommandSlot {
            namespace: ROOT_NS,
            simple: destination_display.clone(),
        };
        if self
            .command_identity
            .by_slot
            .get(&destination_slot)
            .is_some_and(|key| self.visible_command_exists_exact(key))
        {
            return Err(CommandVisibilityError::CommandExists(token.to_owned()));
        }
        let Some(c) = self.hidden_commands.remove(cmd) else {
            return Err(CommandVisibilityError::MissingHiddenToken(cmd.to_owned()));
        };
        let source_generation = self.hidden_command_generations.remove(cmd);
        let imported = self.hidden_imported_commands.contains_key(cmd);
        let cross_target = match &c {
            Command::CrossAlias { target, .. } => Some(*target),
            _ => None,
        };
        let object = match &c {
            Command::Object(object) => Some(*object),
            _ => None,
        };
        let destination = self.register_command_in_slot(destination_slot, c);
        if let Some(object) = object {
            crate::cmd_oo::oo_command_exposed(self, object, destination.clone());
        }
        if let Some(generation) = source_generation {
            self.command_identity
                .generations
                .insert(destination.clone(), generation);
        }
        if !imported && let Some(Command::Ensemble(token)) = self.commands.get(&destination) {
            token.rename(display_namespace(&destination_display));
        }
        crate::cmd_coro::on_command_exposed(self, cmd, &destination);
        self.move_command_traces(
            &CommandSidecarKey::hidden(cmd),
            CommandSidecarKey::visible(&destination),
        );
        if let Some(origin) = self.hidden_imported_commands.remove(cmd) {
            self.imported_commands.insert(destination.clone(), origin);
        }
        if let Some(identity) = self.hidden_builtin_identities.remove(cmd) {
            self.builtin_identities
                .insert(destination.clone(), identity);
        }
        // Reconnect internal references to the visible domain; their
        // Tcl-visible ultimate source lineage remains unchanged.
        self.retarget_imports_key(
            &CommandSidecarKey::hidden(cmd),
            &CommandSidecarKey::visible(&destination),
        );
        if let Some(target) = cross_target {
            self.retarget_alias_backref_key(
                &CommandSidecarKey::hidden(cmd),
                CommandSidecarKey::visible(&destination),
                target,
            );
        }
        Ok(())
    }

    /// Validate the public `interp hide`/`interp expose` name roles before
    /// consulting either command table. All three entry forms route through
    /// this owner, including the `$child hide|expose name` shorthand.
    fn validate_command_visibility_args(
        hide: bool,
        cmd: &str,
        token: &str,
    ) -> Result<(), CommandVisibilityError> {
        if hide {
            // The hide destination is the hidden token. Check it first: in
            // the one-argument child shorthand the source and token spellings
            // are equal, and Tcl identifies the qualified token role.
            if token.contains("::") {
                return Err(CommandVisibilityError::InvalidHiddenToken);
            }
            if !is_global_command(cmd) {
                return Err(CommandVisibilityError::HideNonGlobal);
            }
        } else {
            // Expose checks its visible destination first. Thus a qualified
            // one-argument shorthand is NON_GLOBAL even though that same word
            // also names the hidden source token.
            if !is_global_command(token) {
                return Err(CommandVisibilityError::ExposeNonGlobal);
            }
            if cmd.contains("::") {
                return Err(CommandVisibilityError::InvalidHiddenToken);
            }
        }
        Ok(())
    }

    /// Make this interp safe (`interp create -safe`): hide the commands that
    /// reach the host (filesystem, processes, sockets, the interpreter loader).
    /// Hidden commands move to `hidden_commands`, invocable via
    /// `interp invokehidden` and restorable with `interp expose`.
    fn make_safe(&mut self) {
        self.bump_cmd_epoch();
        self.on_namespace_event(NamespaceEvent::InterpreterPolicyChanged);
        // The hide list is the registry's `Traits::SAFE_INTERP_HIDDEN` query,
        // not a name list this engine keeps: C's own set is
        // the `CmdInfo` rows lacking `CMD_IS_SAFE` plus the whole-command rows
        // of `unsafeEnsembleCommands`, and that is what the trait records.
        //
        // Narrowed per release by what this interpreter actually carries: a
        // command that is not in the table, or that the pinned surface hides,
        // is not there to be hidden — which is how `unload` (8.5+) and `zipfs`
        // (9.0+) stay out of an older pin's hidden set without a second
        // availability rule. Gating on visibility matters as well as on
        // presence: parking an unavailable builtin in `hidden_commands` would
        // let `interp invokehidden` reach it past the surface check.
        //
        // `after` / `vwait` are correctly absent from the trait — confirmed
        // present and callable inside a real safe child on tclsh 8.6.14
        // (`s eval {info commands after}` returns `after`); an earlier
        // hand-typed list here once hid them, breaking legitimate safe-interp
        // code using `after idle` / `after cancel`.
        for &c in tcl_registry::safe_interp_hidden_commands() {
            if !self
                .commands
                .get(c)
                .is_some_and(|command| self.builtin_command_visible_for_surface(c, command))
            {
                continue;
            }
            let import_origin = self.imported_commands.get(c).cloned();
            let command_generation = self.command_identity.generations.get(c).copied();
            let builtin_identity = self.builtin_identity_for_key(c);
            if let Some(cmd) = self.commands.remove(c) {
                self.note_command_unbound(c);
                self.command_identity.generations.remove(c);
                self.imported_commands.remove(c);
                self.builtin_identities.remove(c);
                self.hidden_commands.insert(c.to_string(), cmd);
                if let Some(generation) = command_generation {
                    self.hidden_command_generations
                        .insert(c.to_string(), generation);
                }
                if let Some(origin) = import_origin {
                    self.hidden_imported_commands.insert(c.to_string(), origin);
                }
                if let Some(identity) = builtin_identity {
                    self.hidden_builtin_identities
                        .insert(c.to_string(), identity);
                }
            }
        }
        for (ensemble, member) in
            tcl_registry::shipped_ensembles::unsafe_ensemble_members(self.runtime_version)
        {
            let key = format!("tcl::{ensemble}::{member}");
            let Some(command) = self.commands.get(&key).cloned() else {
                continue;
            };
            let hidden = format!("tcl:{ensemble}:{member}");
            self.hidden_builtin_identities
                .insert(hidden.clone(), key.clone());
            self.hidden_commands.insert(hidden, command);
            self.register_native_command(
                &key,
                Rc::new(crate::cmd_ensemble::UnsafeMember(ensemble, member)),
            );
        }
        self.scrub_host_globals_for_safe();
        self.std_channels = tcl_cmd_core::channel::StandardChannelSet::NONE;
        self.is_safe = true;
        crate::cmd_registry::select(self);
    }

    fn scrub_host_globals_for_safe(&mut self) {
        for key in tcl_platform::bootstrap::safe_scrub_keys() {
            let _ = self.unset_one(&format!("::tcl_platform({key})"), false);
        }
        let _ = self.unset_one("::env", false);
        for name in tcl_platform::bootstrap::HOST_PATH_GLOBALS {
            let _ = self.unset_one(&format!("::{name}"), false);
        }
    }

    /// Evaluate `script` in the interpreter `id` (`interp eval path …` /
    /// `$child eval …`): switch the engine to that interp on the shared native
    /// stack (C's `Tcl_EvalObjv(targetInterp, …)`), evaluate, and switch back —
    /// so a child→parent alias, a parent→child alias, or a re-entry into an
    /// interp already executing deeper on the stack is a plain nested call, its
    /// state addressable in the arena throughout.
    /// Errors and completion codes propagate through the ordinary return path
    /// (the target's `-errorcode`/`-errorinfo` reach the caller — tclsh-pinned).
    /// The script's own commands are evaluated as `evaluation` says, and
    /// `location` is where the caller finds the script.
    pub(crate) fn eval_in_interp(
        &mut self,
        id: InterpId,
        script: &str,
        evaluation: CommandEvaluation,
        location: crate::cmd_frames::ScriptFrame,
    ) -> Completion<Value> {
        if !self.interp_alive(id) {
            return err("could not find interpreter");
        }
        let completion = self.in_interp(id, |vm| {
            vm.reset_idle_descendant_cancellations();
            let outermost = !vm.interps[vm.cur.0].is_root() && vm.interps[vm.cur.0].active == 1;
            let mut completion = match vm.eval_source_at(script, evaluation, location) {
                Ok(c) => c,
                Err(e) => err(e.message),
            };
            // With nothing else running in the interpreter, C settles the
            // completion as it leaves (`numLevels == 0`), though it lets an
            // exceptional one through (`Tcl_AllowExceptions`).
            if outermost && completion.code == Code::Return {
                vm.update_return_info(&mut completion);
            }
            if completion.code == Code::Error {
                completion.options = vm.publish_leaving_error(&completion);
            }
            completion
        });
        self.adopt_error(&completion);
        completion
    }

    /// Set `errorInfo` and `errorCode` in this interpreter for the error
    /// `completion` that leaves it for another one, as C does while it logs the
    /// error, and return the completion's options.
    fn publish_leaving_error(&mut self, completion: &Completion<Value>) -> Value {
        let options = self.completion_options_snapshot(completion);
        let option = |key| crate::command::opt_get(&options, key);
        let info = option("-errorinfo").unwrap_or_else(|| completion.result.clone());
        let code = option("-errorcode").unwrap_or_else(|| Value::string("NONE"));
        let _ = self.take_error_info();
        self.publish_error(&info.to_str(), &code);
        options
    }

    /// Raise the error another interpreter handed back (C's
    /// `Tcl_TransferResult`): the trace goes on from its trace, so the command
    /// running here is logged next.
    fn adopt_error(&mut self, completion: &Completion<Value>) {
        if completion.code == Code::Error {
            self.restore_completion_error_state(completion);
            let info = self.error_info.as_deref().unwrap_or_default();
            if child_error_needs_frame(self.runtime_version, self.error_line, info.as_bytes()) {
                self.append_body_frame(CHILD_BODY);
            }
            self.clear_error_logged();
        }
    }

    /// Run the target of a same-interpreter alias invoked as `name` with
    /// `argv`, on the native stack. The target's command is looked up in the
    /// global namespace and runs in the caller's namespace and frame
    /// (`dispatch_alias` is the yieldable form).
    pub(crate) fn invoke_alias(
        &mut self,
        name: &str,
        target: &[Value],
        argv: &[Value],
        mut rewrites: Vec<crate::arity::Rewrite>,
    ) -> Completion<Value> {
        let mut words = target.to_vec();
        words.extend_from_slice(argv);
        if self.runtime_version().alias_usage_names_alias() {
            rewrites.push(crate::arity::Rewrite::of_alias(name, target.len()));
        }
        self.rewrites = rewrites;
        let found = self.qualify_alias_target(&mut words[0]);
        let head = words[0].to_str();
        let arguments = &words[1..];
        let completion = if found {
            self.invoke_command(&head, arguments)
        } else {
            self.push_ns(String::new());
            let completion = self.invoke_command(&head, arguments);
            self.pop_ns();
            completion
        };
        settle_control_options(completion, ControlOptionPolicy::FRESH_FORWARDED)
    }

    /// Evaluate assembled alias-target words (`target prefix… args…`) as one
    /// command in the interpreter `target_interp`, at its **global** frame and
    /// namespace (C's `TCL_EVAL_INVOKE`), by switching the engine into it.
    /// The alias wrapper begins a fresh option scope and forwards only options
    /// produced by the target completion.
    pub(crate) fn invoke_cross_alias_words(
        &mut self,
        target_interp: InterpId,
        alias: &str,
        inserted: usize,
        argv: &[Value],
    ) -> Completion<Value> {
        if !self.interp_alive(target_interp) {
            return err("could not find interpreter");
        }
        let safe_caller = self.is_safe;
        let script = crate::exec::alias_invoke_script(argv);
        let completion = self.in_interp(target_interp, |vm| {
            let redact_trace = safe_caller && !vm.is_safe;
            vm.reset_error_state_for_eval();
            vm.push_ns(String::new());
            let mut completion = if let Some((head, tail)) = argv.split_first()
                && vm.lookup_command(&head.to_str()).is_none()
            {
                vm.invoke_command(&head.to_str(), tail)
            } else {
                vm.eval_source_in_role(
                    &script,
                    CommandEvaluation::Compiled,
                    crate::exec::ActivationRole::AliasTarget,
                    None,
                    crate::cmd_frames::ScriptFrame::Transparent,
                )
                .unwrap_or_else(|e| err(e.message))
            };
            vm.pop_ns();
            if vm.runtime_version().alias_usage_names_alias() {
                let rewrite = crate::arity::Rewrite::of_alias(alias, inserted);
                completion = vm.rewritten_answer(vec![rewrite], completion);
            }
            if completion.code == Code::Error {
                let options = vm.publish_leaving_error(&completion);
                if !redact_trace {
                    completion.options = options;
                }
            }
            if redact_trace {
                let options = completion.options.as_list().unwrap_or_default();
                completion.options = Value::list(
                    options
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .filter(|pair| {
                            !matches!(
                                pair[0].to_str().as_ref(),
                                "-errorinfo" | "-errorstack" | "-errorline"
                            )
                        })
                        .flatten()
                        .cloned()
                        .collect(),
                );
            }
            completion
        });
        if crate::command::opt_get(&completion.options, "-errorinfo").is_some() {
            self.adopt_error(&completion);
        }
        settle_control_options(completion, ControlOptionPolicy::FRESH_FORWARDED)
    }

    /// `interp delete path …` — destroy interpreter `id`: unhook it from its
    /// parent (the `children` map entry and the command that names it) and tear
    /// it down.  The state drops now, or (if it is still executing — a
    /// re-entered child, a target mid-callback) when its last in-flight
    /// evaluation unwinds; its children and the aliases targeting it are swept
    /// regardless (see [`Self::retire_interp`]).  The root interp cannot be
    /// deleted.  Returns whether the interp existed.
    pub(crate) fn delete_interp(&mut self, id: InterpId) -> bool {
        if !self
            .interps
            .get(id.0)
            .is_some_and(|s| !s.dying && !s.is_root())
        {
            return false;
        }
        // Unhook the child mapping + command in the owning parent (the interp
        // that created it — where the `children` entry and the naming command
        // live), which may or may not be the current interp.
        if let Some(parent) = self.interps[id.0].parent {
            let name = self.child_name(parent, id);
            if let Some(name) = name {
                self.in_interp(parent, |vm| {
                    let command_key = vm.child_command_sidecar_key(id);
                    if let Some(key) = command_key {
                        vm.retire_command_lifecycle_key(&key);
                    }
                    vm.children.remove(&name);
                    vm.bump_cmd_epoch();
                    vm.on_namespace_event(NamespaceEvent::InterpreterTopologyChanged);
                });
            }
        }
        self.retire_interp(id);
        true
    }

    /// Dispatch a child-as-command call (`$child sub ?arg …?`) — the `interp`
    /// ensemble restricted to that child.
    /// The exported command tails of namespace `ns` (the default ensemble
    /// subcommand set): commands directly in `ns` whose tail matches an export
    /// pattern.
    fn exported_command_tails(&self, namespace: NsId) -> Vec<String> {
        let patterns = self.ns_exports.get(&namespace).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for key in self.commands.keys() {
            let Some(slot) = self.command_slot(key) else {
                continue;
            };
            if slot.namespace != namespace || slot.simple.is_empty() {
                continue;
            }
            if patterns
                .iter()
                .any(|p| tcl_syntax::glob::string_match(p, &slot.simple))
            {
                out.push(slot.simple.clone());
            }
        }
        out
    }

    fn ensemble_members(&self, def: &EnsembleDef) -> Vec<String> {
        let mut subs = match (&def.subcommands, def.map.is_empty()) {
            (Some(list), _) => list.clone(),
            (None, false) => def.map.iter().map(|(key, _)| key.clone()).collect(),
            (None, true) => self.exported_command_tails(def.namespace),
        };
        subs.sort();
        subs.dedup();
        subs
    }

    /// Dispatch a `namespace ensemble` call (`ens ?param …? sub ?arg …?`):
    /// resolve `sub` against the ensemble's subcommands through the shared
    /// `tcl_cmd_core::ensemble` scan and invoke the mapped target (`-map`, else
    /// `namespace::sub`), threading any `-parameters` values in after the
    /// target prefix (`NsEnsembleImplementationCmd`, `tclEnsemble.c`).
    fn ensemble_wrong_args(&mut self, ens_name: &str, parameters: &[String]) -> Completion<Value> {
        let mut operands: Vec<String> = parameters
            .iter()
            .map(|word| tcl_syntax::list::list_element(word))
            .collect();
        operands.push(tcl_registry::usage::subcommand_operands(self.runtime_version()).to_owned());
        self.raise_arity_error(tcl_registry::usage::ArityError::new(
            vec![ens_name.to_owned()],
            &operands.join(" "),
        ))
    }

    pub(crate) fn dispatch_ensemble(
        &mut self,
        ens_name: &str,
        token: &tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>,
        argv: &[Value],
        rewrites: Vec<crate::arity::Rewrite>,
    ) -> Completion<Value> {
        match self.resolve_ensemble(ens_name, token, argv) {
            Ok(call) => self.run_ensemble_call(call, rewrites),
            Err(completion) => self.rewritten_answer(rewrites, completion),
        }
    }

    /// Run an ensemble's member to its completion.
    pub(crate) fn run_ensemble_call(
        &mut self,
        call: EnsembleCall,
        mut rewrites: Vec<crate::arity::Rewrite>,
    ) -> Completion<Value> {
        let EnsembleCall {
            words,
            rewrite,
            missing,
        } = call;
        crate::arity::spell_member(&mut rewrites, &rewrite);
        rewrites.push(rewrite);
        self.rewrites = rewrites;
        let mut completion = self.invoke_command(&words[0].to_str(), &words[1..]);
        if let Some(member) = missing
            && completion.code == Code::Error
        {
            // The default target's fully-qualified spelling is an
            // ensemble implementation detail. C rewrites only the
            // result seen by the caller; the `unknown` command owns
            // the completion options (including a custom errorCode).
            // Do not classify the error by matching user-controlled
            // message text.
            completion.result = Value::string(format!("invalid command name \"{member}\""));
        }
        completion
    }

    /// The command an invocation of the ensemble `token` with `argv` runs, or
    /// the completion of one that names no member.
    pub(crate) fn resolve_ensemble(
        &mut self,
        ens_name: &str,
        token: &tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>,
        argv: &[Value],
    ) -> Result<EnsembleCall, Completion<Value>> {
        let mut current = token.config_for(self.runtime_version());
        let mut reparsed = false;
        loop {
            // `-parameters` formals sit between the ensemble command and the
            // subcommand word, so the subcommand is at `nparams`. Recompute
            // this after an empty `-unknown` result: the callback may have
            // reconfigured any part of the ensemble, not just its map.
            let e = &current;
            let Some(layout) =
                tcl_cmd_core::ensemble::invocation_layout(argv.len(), 0, e.parameters.len())
            else {
                return Err(self.ensemble_wrong_args(ens_name, &e.parameters));
            };
            let params = &argv[layout.parameters];
            let sub = argv[layout.subcommand].to_str().to_string();
            let rest = &argv[layout.arguments..];
            let subs = self.ensemble_members(e);
            if let Some(index) =
                tcl_cmd_core::ensemble::resolve_subcommand(&subs, sub.as_bytes(), e.prefixes)
            {
                let resolved = &subs[index];
                let mapped = e.map.iter().find(|(key, _)| key == resolved);
                let mut full: Vec<Value> = mapped.map_or_else(
                    || {
                        let namespace = Namespaces::name(self, e.namespace);
                        vec![Value::string(if namespace == "::" {
                            format!("::{resolved}")
                        } else {
                            format!("{namespace}::{resolved}")
                        })]
                    },
                    |(_, words)| words.clone(),
                );
                full.extend_from_slice(params);
                full.extend_from_slice(rest);
                let target = full[0].to_str();
                if mapped.is_some() && !target.starts_with("::") {
                    full[0] = Value::string(format!("::{target}"));
                }
                let missing = (mapped.is_none()
                    && self
                        .resolve_command_fqn(self.current_ns(), &full[0].to_str())
                        .is_none())
                .then(|| resolved.clone());
                let mut source = vec![ens_name.to_owned()];
                source.extend(crate::arity::texts(params));
                source.push(resolved.clone());
                let inserted = full.len() - rest.len();
                return Ok(EnsembleCall {
                    words: full,
                    rewrite: crate::arity::Rewrite { source, inserted },
                    missing,
                });
            }
            if let Some(handler) = &e.unknown
                && !reparsed
            {
                reparsed = true;
                let mut replacement = match self.ensemble_unknown(token, handler, argv) {
                    Ok(Some(prefix)) => prefix,
                    Ok(None) => {
                        current = token.config_for(self.runtime_version());
                        continue;
                    }
                    Err(completion) => return Err(completion),
                };
                // Tcl splices the replacement prefix with the parameter and
                // argument ranges from the live post-callback configuration.
                // The callback may have changed `-parameters` even when it
                // returns a non-empty prefix, so the pre-callback slices above
                // are no longer authoritative.
                current = token.config_for(self.runtime_version());
                let Some(live_layout) = tcl_cmd_core::ensemble::invocation_layout(
                    argv.len(),
                    0,
                    current.parameters.len(),
                ) else {
                    return Err(self.ensemble_wrong_args(ens_name, &current.parameters));
                };
                replacement.extend_from_slice(&argv[live_layout.parameters]);
                replacement.extend_from_slice(&argv[live_layout.arguments..]);
                let mut source = vec![ens_name.to_owned()];
                source.extend(crate::arity::texts(&argv[..live_layout.arguments]));
                let inserted = replacement.len() - (argv.len() - live_layout.arguments);
                return Ok(EnsembleCall {
                    words: replacement,
                    rewrite: crate::arity::Rewrite { source, inserted },
                    missing: None,
                });
            }
            let message =
                String::from_utf8_lossy(&tcl_cmd_core::ensemble::unknown_subcommand_message(
                    &subs,
                    sub.as_bytes(),
                    e.prefixes,
                    Namespaces::name(self, e.namespace).as_bytes(),
                ))
                .into_owned();
            return Err(lookup_error(message, "SUBCOMMAND", &sub));
        }
    }

    /// Invoke an ensemble's `-unknown` prefix. A successful empty list asks the
    /// caller to reparse once; a non-empty list is its replacement command
    /// prefix. The handler sees the ensemble's fully-qualified command name.
    fn ensemble_unknown(
        &mut self,
        token: &tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>,
        handler: &[Value],
        argv: &[Value],
    ) -> Result<Option<Vec<Value>>, Completion<Value>> {
        let mut full = handler.to_vec();
        full.push(Value::string(token.name()));
        full.extend_from_slice(argv);
        let handler_call = Value::list(full.clone()).to_str().to_string();
        let target = full[0].to_str().to_string();
        let completion = self.invoke_command(&target, &full[1..]);
        match completion.code {
            Code::Ok => {}
            Code::Error => {
                let message = completion.result.to_str();
                self.log_command_info(&handler_call, &message, 0);
                self.seed_error_info_frame(&message, "\n    (ensemble unknown subcommand handler)");
                return Err(completion);
            }
            bad_code => {
                let name = match bad_code {
                    Code::Return => "return".to_owned(),
                    Code::Break => "break".to_owned(),
                    Code::Continue => "continue".to_owned(),
                    Code::Other(code) => code.to_string(),
                    Code::Ok | Code::Error => unreachable!("handled above"),
                };
                let message = format!("unknown subcommand handler returned bad code: {name}");
                self.seed_error_info_frame(
                    &message,
                    &format!("\n    result of ensemble unknown subcommand handler: {handler_call}"),
                );
                return Err(err_with_code(message, "TCL ENSEMBLE UNKNOWN_RESULT"));
            }
        }
        if token.is_deleted() {
            let message = tcl_cmd_core::ensemble::UNKNOWN_DELETED_MESSAGE;
            self.seed_error_info_frame(message, "\n    (ensemble unknown subcommand handler)");
            return Err(err_with_code(
                message,
                tcl_cmd_core::ensemble::UNKNOWN_DELETED_ERROR_CODE,
            ));
        }
        let prefix = match completion.result.as_list() {
            Ok(prefix) => prefix.to_vec(),
            Err(problem) => {
                self.seed_error_info_frame(
                    &problem.message,
                    "\n    while parsing result of ensemble unknown subcommand handler",
                );
                return Err(err(problem.message));
            }
        };
        Ok((!prefix.is_empty()).then_some(prefix))
    }

    /// Dispatch a child-as-command call (`$child sub ?arg …?`): the `interp`
    /// ensemble restricted to interpreter `id`. `name` is the command word
    /// (the child's own command name) used in error messages.
    pub(crate) fn dispatch_child(
        &mut self,
        name: &str,
        id: InterpId,
        argv: &[Value],
    ) -> Completion<Value> {
        let Some((sub, rest)) = argv.split_first() else {
            return err(format!("wrong # args: should be \"{name} cmd ?arg ...?\""));
        };
        let options = interp_options(self, CHILD_OPTIONS);
        let sub = match crate::command::resolve_interp_option(options, options, &sub.to_str()) {
            Ok(canonical) => canonical,
            Err(error) => return self.cmd_error(error),
        };
        match sub {
            "alias" => self.dispatch_child_alias(name, id, rest),
            "aliases" if rest.is_empty() => self.alias_list(id),
            "aliases" => err_wrong_args(&format!("{name} aliases")),
            "bgerror" if rest.len() <= 1 => self.in_interp(id, |child| child.bgerror_apply(rest)),
            "bgerror" => err_wrong_args(&format!("{name} bgerror ?cmdPrefix?")),
            "eval" if rest.is_empty() => err_wrong_args(&format!("{name} eval arg ?arg ...?")),
            "eval" => {
                let script = crate::command::eval_script_text(rest);
                let evaluation = self.script_evaluation(rest);
                let location = self.interp_eval_frame(rest, evaluation);
                self.eval_in_interp(id, &script, evaluation, location)
            }
            "set" if matches!(rest, [_] | [_, _]) => {
                if !self.interp_alive(id) {
                    return crate::command::interp_not_found(name);
                }
                self.in_interp(id, |target| crate::command::cmd_set(target, rest))
            }
            "set" => err_wrong_args(&format!("{name} set varName ?value?")),
            "issafe" if rest.is_empty() => ok(Value::bool(self.interp_is_safe(id))),
            "issafe" => err_wrong_args(&format!("{name} issafe")),
            "hidden" if rest.is_empty() => ok(self.interp_hidden_names(id)),
            "hidden" => err_wrong_args(&format!("{name} hidden")),
            "hide" | "expose" => match rest {
                // `$child hide   cmdName    ?hiddenCmdName?`
                // `$child expose hiddenName ?cmdName?`
                [cmd] => self.hide_or_expose(id, cmd, cmd, sub == "hide"),
                [cmd, token] => self.hide_or_expose(id, cmd, token, sub == "hide"),
                _ if sub == "hide" => {
                    err_wrong_args(&format!("{name} hide cmdName ?hiddenCmdName?"))
                }
                _ => err_wrong_args(&format!("{name} expose hiddenCmdName ?cmdName?")),
            },
            "marktrusted" if rest.is_empty() => self.mark_trusted_by_caller(id),
            "marktrusted" => err_wrong_args(&format!("{name} marktrusted")),
            "invokehidden" => {
                let usage = format!(
                    "{name} invokehidden {}",
                    tcl_cmd_core::interp::invokehidden_operands(self.runtime_version())
                );
                self.invoke_hidden_by_caller(rest, &usage, |vm| {
                    if vm.interp_alive(id) {
                        Ok(id)
                    } else {
                        Err(crate::command::interp_not_found(name))
                    }
                })
            }
            "recursionlimit" if rest.len() <= 1 => self.recursion_limit_by_caller(id, rest.first()),
            "recursionlimit" => err_wrong_args(&format!("{name} recursionlimit ?newlimit?")),
            // `$child debug ?-frame ?bool??` — the same switch `interp debug
            // path …` reaches, with the child spelling in the arity message.
            "debug" => {
                let dargs = rest.to_vec();
                let usage = format!("{name} debug ?-frame ?bool??");
                self.in_interp(id, |vm| vm.debug_apply(&dargs, &usage))
            }
            "limit" => self.dispatch_child_limit(name, id, rest),
            // Unreachable: every name in `CHILD_OPTIONS` has an arm above.
            other => err(format!(
                "bad option \"{other}\": must be {}",
                tcl_cmd_core::prefix::choice_list(options)
            )),
        }
    }

    fn dispatch_child_alias(
        &mut self,
        name: &str,
        id: InterpId,
        args: &[Value],
    ) -> Completion<Value> {
        match args {
            [token] => self.alias_description(id, &token.to_str()),
            [token, target] if target.to_str().is_empty() => self.alias_delete(id, &token.to_str()),
            [token, target, ..] if !target.to_str().is_empty() => {
                self.install_interp_alias(id, &token.to_str(), self.cur, args[1..].to_vec())
            }
            _ => err_wrong_args(&format!(
                "{name}{}",
                tcl_cmd_core::alias::child_alias_usage(self.runtime_version())
            )),
        }
    }

    /// Hide or expose from the interpreter now running, which must be trusted.
    pub(crate) fn hide_or_expose(
        &mut self,
        id: InterpId,
        cmd: &Value,
        token: &Value,
        hide: bool,
    ) -> Completion<Value> {
        if self.is_safe() {
            let operation = if hide {
                UnsafeOperation::Hide
            } else {
                UnsafeOperation::Expose
            };
            return completion_from_cmd_error(operation.refusal());
        }
        match self.set_command_visibility(id, &cmd.to_str(), &token.to_str(), hide) {
            Ok(()) => ok(Value::empty()),
            Err(problem) => problem.into_completion(self.runtime_version()),
        }
    }

    /// Mark `id` trusted from the interpreter now running.
    pub(crate) fn mark_trusted_by_caller(&mut self, id: InterpId) -> Completion<Value> {
        if self.is_safe() {
            return completion_from_cmd_error(UnsafeOperation::MarkTrusted.refusal());
        }
        self.mark_interp_trusted(id);
        ok(Value::empty())
    }

    /// Get or set the recursion limit of `id` from the interpreter now
    /// running. C answers a new limit with the word it was given.
    pub(crate) fn recursion_limit_by_caller(
        &mut self,
        id: InterpId,
        limit: Option<&Value>,
    ) -> Completion<Value> {
        if limit.is_some() && self.is_safe() {
            return completion_from_cmd_error(UnsafeOperation::RecursionLimit.refusal());
        }
        match self.in_interp(id, |vm| vm.recursion_limit_apply(limit)) {
            Ok(n) => ok(limit.cloned().unwrap_or_else(|| Value::int(n))),
            Err(e) => crate::command::completion_from_tcl_error(e),
        }
    }

    /// Run a hidden command of `id` from the interpreter now running: `words`
    /// are the options, the command and its arguments, and `usage` the
    /// caller's own form.
    pub(crate) fn invoke_hidden_by_caller(
        &mut self,
        words: &[Value],
        usage: &str,
        id: impl FnOnce(&Self) -> Result<InterpId, Completion<Value>>,
    ) -> Completion<Value> {
        let invocation = match crate::command::parse_hidden_options(words, self.runtime_version()) {
            Ok(invocation) => invocation,
            Err(error) => return self.cmd_error(error),
        };
        let [cmd, args @ ..] = invocation.command_words else {
            return err_wrong_args(usage);
        };
        let id = match id(self) {
            Ok(id) => id,
            Err(completion) => return completion,
        };
        if self.is_safe() {
            return completion_from_cmd_error(UnsafeOperation::InvokeHidden.refusal());
        }
        let namespace = invocation.namespace.as_deref();
        let own = id == self.cur;
        let completion = self.in_interp(id, |vm| {
            vm.reset_error_state_for_eval();
            let mut completion = vm.invoke_own_hidden_in_namespace(&cmd.to_str(), args, namespace);
            if completion.code == Code::Error && !own {
                completion.options = vm.publish_leaving_error(&completion);
            }
            completion
        });
        if !own {
            self.adopt_error(&completion);
        }
        completion
    }

    /// [`Self::dispatch_child`]'s `limit` arm.
    fn dispatch_child_limit(
        &mut self,
        name: &str,
        id: InterpId,
        rest: &[Value],
    ) -> Completion<Value> {
        let (ltype, opts) = match rest {
            [ltype, opts @ ..] => (ltype.to_str(), opts),
            _ => {
                return err_wrong_args(&format!(
                    "{name} limit {}",
                    tcl_cmd_core::interp::limit_operands(self.runtime_version())
                ));
            }
        };
        if !self.interp_alive(id) {
            return crate::command::interp_not_found(name);
        }
        let limit = match LimitType::from_word(ltype.as_bytes()) {
            Ok(limit) => limit,
            Err(error) => return self.cmd_error(error),
        };
        let words = [name, "limit", &ltype].map(str::to_owned);
        self.limit_by_caller(id, limit, words.to_vec(), opts)
    }

    /// `interp hide|expose path cmd ?token?` on the interpreter `id`. When
    /// hiding, the command `cmd` is filed under `token`; when exposing, the
    /// hidden `cmd` is restored as the command `token`.
    fn set_command_visibility(
        &mut self,
        id: InterpId,
        cmd: &str,
        token: &str,
        hide: bool,
    ) -> Result<(), CommandVisibilityError> {
        if !self.interp_alive(id) {
            return Err(CommandVisibilityError::InterpreterGone);
        }
        // Enter the child so public hide uses the same visibility-aware
        // removal seam as `rename` and same-interpreter `interp hide`.
        self.in_interp(id, |vm| {
            if hide {
                vm.hide_command(cmd, token)
            } else {
                vm.expose_own_command(cmd, token)
            }
        })
    }

    /// [`Self::invoke_hidden_in_child`] addressing the child by id.
    fn invoke_hidden_by_id(
        &mut self,
        id: InterpId,
        cmd: &str,
        args: &[Value],
        namespace: Option<&str>,
    ) -> Option<Completion<Value>> {
        if !self.interp_alive(id) {
            return None;
        }
        Some(self.in_interp(id, |vm| {
            vm.invoke_own_hidden_in_namespace(cmd, args, namespace)
        }))
    }

    pub(crate) fn lookup_command(&self, name: &str) -> Option<Command> {
        self.lookup_command_in_namespace(self.current_ns(), name)
            .map(|(_, command)| command)
    }

    /// Resolve and retrieve a command in an explicit constructed namespace.
    /// Returning the winning key alongside the callable keeps entered-command
    /// sidecars attached to the same namespace lookup result.
    pub(crate) fn lookup_command_in_namespace(
        &self,
        namespace: &str,
        name: &str,
    ) -> Option<(String, Command)> {
        let key = self.resolve_command_fqn(namespace, name)?;
        // A relative lookup from a retained namespace activation resolves in
        // that token's own command table; an absolute spelling still reaches
        // a same-named live recreation in the ordinary table.
        let command = self.command_at_resolved_key(name, &key)?;
        if !self.builtin_command_visible_for_surface(self.command_display_key(&key), &command) {
            return None;
        }
        Some((key, command))
    }

    /// Whether the exact visible command-table owner exists on the active
    /// release surface.  Unlike [`Self::lookup_command`], this never applies
    /// current-namespace or namespace-path resolution.
    fn visible_command_exists_exact(&self, key: &str) -> bool {
        self.commands
            .get(key)
            .is_some_and(|command| self.builtin_command_visible_for_surface(key, command))
    }

    /// Get the current namespace's command resolution path (`namespace path`)
    /// as a list of canonical names (no leading `::`); empty by default.
    pub(crate) fn ns_path_get(&self) -> Vec<String> {
        Namespaces::path_of(self, self.current_ns_id())
            .into_iter()
            .map(|id| self.ns_name(id))
            .collect()
    }

    /// Set the current namespace's command resolution path to `path` (canonical
    /// names, no leading `::`).
    pub(crate) fn ns_path_set(&mut self, path: Vec<NsId>) {
        self.bump_cmd_epoch();
        self.on_namespace_event(NamespaceEvent::PathChanged);
        self.invalidate_compiled_command_semantics();
        let cur = self.current_ns_id();
        match self.ns_deferral.owners.get(&cur).copied() {
            Some(root) => {
                if let Some(record) = self.ns_deferral.retained.get_mut(&root) {
                    record.paths.insert(cur, path);
                }
            }
            None => {
                self.ns_paths.insert(cur, path);
            }
        }
    }

    /// Let the new object's namespace `written` find the commands of
    /// `::oo::Helpers`, and a class's those of `::oo` as well. Nothing has
    /// looked a command up in it yet.
    pub(crate) fn set_object_namespace_path(&mut self, written: &str, is_class: bool) {
        let Some(namespace) = self.namespace_token_for_written(written) else {
            return;
        };
        let path = ["::oo::Helpers", "::oo"];
        let path = &path[..=usize::from(is_class)];
        let path = path
            .iter()
            .filter_map(|name| self.namespace_token_for_written(name));
        let path = path.collect();
        self.ns_paths.insert(namespace, path);
    }

    /// Unlink a namespace token as both a path owner and a retained target in
    /// one path table. Values are exact `NsId`s, so a same-spelled recreation
    /// is never affected.
    fn unlink_namespace_path_table(paths: &mut HashMap<NsId, Vec<NsId>>, namespace: NsId) -> bool {
        let mut mutated = paths.remove(&namespace).is_some();
        for targets in paths.values_mut() {
            let old_len = targets.len();
            targets.retain(|target| *target != namespace);
            mutated |= targets.len() != old_len;
        }
        mutated
    }

    /// Remove one finalised namespace token from every live and retained
    /// namespace-path graph in this interpreter.
    fn unlink_namespace_path_token(&mut self, namespace: NsId) -> bool {
        let mut mutated = Self::unlink_namespace_path_table(&mut self.ns_paths, namespace);
        for record in self.ns_deferral.retained.values_mut() {
            mutated |= Self::unlink_namespace_path_table(&mut record.paths, namespace);
        }
        mutated
    }

    /// The current namespace's `namespace unknown` handler prefix, or empty
    /// when unset (the caller reports the `::unknown` default).
    pub(crate) fn ns_unknown_get(&self) -> Vec<Value> {
        let current = self.current_ns_id();
        self.retained_current_record()
            .and_then(|record| record.unknowns.get(&current))
            .or_else(|| self.ns_unknowns.get(&current))
            .cloned()
            .unwrap_or_default()
    }

    /// Set (non-empty) or reset (empty) the current namespace's
    /// `namespace unknown` handler prefix.
    pub(crate) fn ns_unknown_set(&mut self, handler: Vec<Value>) {
        self.on_namespace_event(NamespaceEvent::UnknownHandlerChanged);
        let cur = self.current_ns_id();
        let retained = self
            .ns_deferral
            .owners
            .get(&cur)
            .copied()
            .and_then(|root| self.ns_deferral.retained.get_mut(&root));
        let table = match retained {
            Some(record) => &mut record.unknowns,
            None => &mut self.ns_unknowns,
        };
        if handler.is_empty() {
            table.remove(&cur);
        } else {
            table.insert(cur, handler);
        }
    }

    /// The `namespace unknown` handler a resolution miss in the current
    /// namespace falls back to: the current namespace's own handler, else
    /// the global namespace's (the interp default — TIP 181; handlers are
    /// NOT inherited from parent namespaces, tclsh-pinned). `None` when
    /// neither is set (callers then try the plain `unknown` proc) or while
    /// a handler is already being dispatched (reentrancy guard).
    pub(crate) fn ns_unknown_handler(&self) -> Option<Vec<Value>> {
        if self.ns_unknown_depth > 0 {
            return None;
        }
        let current = self.current_ns_id();
        self.retained_current_record()
            .and_then(|record| record.unknowns.get(&current))
            .or_else(|| self.ns_unknowns.get(&current))
            .or_else(|| self.ns_unknowns.get(&ROOT_NS))
            .cloned()
    }

    /// Run `f` with the `namespace unknown` reentrancy guard held.
    pub(crate) fn with_ns_unknown_guard<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.ns_unknown_depth += 1;
        let out = f(self);
        self.ns_unknown_depth -= 1;
        out
    }

    /// The current namespace (canonical, no leading `::`; `""` = global).
    pub(crate) fn current_ns(&self) -> &str {
        self.ns_stack.last().map_or("", String::as_str)
    }

    /// Intern a canonical namespace path to its stable `NsId`, minting one on
    /// first sight (`ROOT_NS` = 0 = the empty path).
    fn intern_ns_path(&mut self, path: NamespacePath) -> NsId {
        if let Some(&id) = self.ns_intern.get(&path) {
            return id;
        }
        let parent = if path.is_empty() {
            None
        } else {
            let mut parent_path = path.clone();
            parent_path.pop();
            Some(self.intern_ns_path(parent_path))
        };
        let id = NsId(u32::try_from(self.ns_arena.len()).expect("namespace count fits u32"));
        self.ns_arena.push(path.clone());
        self.ns_parents.push(parent);
        self.ns_intern.insert(path, id);
        self.ns_vars.entry(id).or_default();
        id
    }

    /// Intern a Tcl-written absolute namespace name. Internal callers with an
    /// already-structured path use [`Self::intern_ns_path`] so rendered names
    /// are never parsed back into identity.
    pub fn intern_ns(&mut self, name: &str) -> NsId {
        self.intern_ns_path(tcl_syntax::naming::qualifier_segments_owned(name))
    }

    fn ns_path(&self, id: NsId) -> tcl_runtime_api::command_identity::StaticNamespacePath {
        self.ns_arena
            .get(id.0 as usize)
            .cloned()
            .unwrap_or_default()
    }

    fn namespace_path_from_written(&self, context: NsId, written: &str) -> Vec<String> {
        let mut path = if written.starts_with("::") {
            Vec::new()
        } else {
            self.ns_path(context)
        };
        path.extend(tcl_syntax::naming::qualifier_segments_owned(written));
        path
    }

    fn namespace_id_from_written(&self, context: NsId, written: &str) -> Option<NsId> {
        self.ns_intern
            .get(&self.namespace_path_from_written(context, written))
            .copied()
    }

    pub(crate) fn namespace_token_for_written(&self, written: &str) -> Option<NsId> {
        if self.is_misplaced_empty_name(written) {
            return None;
        }
        let path = self.namespace_path_from_written(self.current_ns_id(), written);
        self.namespace_token_at_path(&path, written.starts_with("::"))
    }

    /// Only the global namespace has the empty name, and only from there.
    pub(crate) fn is_misplaced_empty_name(&self, written: &str) -> bool {
        written.is_empty() && self.current_ns_id() != ROOT_NS
    }

    /// The namespace a command finds by the name `written`.
    pub(crate) fn live_namespace_for_written(&self, written: &str) -> Option<NsId> {
        Namespaces::find_namespace(self, self.current_ns_id(), written)
            .filter(|id| Namespaces::namespace_is_live(self, *id))
    }

    /// [`Self::live_namespace_for_written`] for `namespace delete`, which cannot
    /// find the children of a namespace that has left its parent's table. The
    /// other commands remember a name they have looked up before.
    pub(crate) fn linked_namespace_for_written(&self, written: &str) -> Option<NsId> {
        let ns = self.live_namespace_for_written(written)?;
        let context = (!written.starts_with("::")).then(|| self.current_ns_id());
        let beyond_unlinked = !self.ns_deferral.deleting_children.is_empty()
            && std::iter::successors(Namespaces::parent(self, ns), |id| {
                Namespaces::parent(self, *id)
            })
            .take_while(|id| Some(*id) != context)
            .any(|id| self.ns_deferral.deleting_children.contains(&id));
        (!beyond_unlinked).then_some(ns)
    }

    pub(crate) fn namespace_display_for_written(&self, written: &str) -> String {
        self.namespace_path_from_written(self.current_ns_id(), written)
            .join("::")
    }

    pub(crate) fn retained_namespace_token_for_written(&self, written: &str) -> Option<NsId> {
        if written.starts_with("::") {
            return None;
        }
        let path = self.namespace_path_from_written(self.current_ns_id(), written);
        self.retained_token_at_path(&path)
    }

    pub(crate) fn namespace_is_dying_written(&self, written: &str) -> bool {
        let path = self.namespace_path_from_written(self.current_ns_id(), written);
        self.ns_intern
            .get(&path)
            .is_some_and(|id| self.ns_deferral.dying.contains(id))
    }

    pub(crate) fn activate_namespace_written(&mut self, written: &str) -> NsId {
        let path = self.namespace_path_from_written(self.current_ns_id(), written);
        self.declare_namespace_path_with_origin(&path, written.starts_with("::"));
        self.ns_intern
            .get(&path)
            .copied()
            .unwrap_or_else(|| self.intern_ns_path(path))
    }

    /// The canonical namespace name for an interned `NsId` (`""` for `ROOT_NS`
    /// or any unknown id — a `Frames::push` into the global namespace).
    fn ns_name(&self, id: NsId) -> String {
        self.ns_path(id).join("::")
    }

    pub(crate) fn current_ns_id(&self) -> NsId {
        self.ns_id_stack.last().copied().unwrap_or(ROOT_NS)
    }

    fn retained_token_at_path(&self, path: &[String]) -> Option<NsId> {
        self.retained_current_record()?.subtree.get(path).copied()
    }

    /// Resolve a structured namespace path without allowing an old retained
    /// token to alias a same-spelled live recreation.
    fn namespace_token_at_path(&self, path: &[String], absolute: bool) -> Option<NsId> {
        if !absolute && let Some(id) = self.retained_token_at_path(path) {
            return Some(id);
        }
        let withheld = !self.withheld_namespaces.is_empty()
            && !self.namespaces.contains(path)
            && self.withheld_namespaces.iter().any(|name| name == path);
        if withheld {
            return None;
        }
        self.ns_intern.get(path).copied()
    }

    fn definition_namespace_token_at_path(&mut self, path: &[String], absolute: bool) -> NsId {
        if !absolute && let Some(id) = self.retained_token_at_path(path) {
            return id;
        }
        self.ns_intern
            .get(path)
            .copied()
            .unwrap_or_else(|| self.intern_ns_path(path.to_vec()))
    }

    /// Whether a command with an `enterstep`/`leavestep` trace is running. As
    /// C creates its interpreter trace on entry to that command
    /// (`iPtr->tracesForbiddingInline`), every script compiled while true is
    /// trace-visible (deoptimised) instead of fast/inlined; see
    /// [`Vm::ensure_proc_compiled_for_tracing`].
    pub(crate) fn step_trace_active(&self) -> bool {
        !self.exec_step_scopes.is_empty()
    }

    /// End the engine-owned command-registration phase. Every subsequent
    /// command-table mutation participates in compiled-command invalidation.
    fn enable_command_semantics_tracking(&self) {
        debug_assert_eq!(
            self.command_semantics.get(),
            CommandSemantics::Bootstrapping
        );
        self.command_semantics.set(CommandSemantics::Tracking);
    }

    /// Whether new dynamic units must retain ordinary command dispatch.
    fn requires_plain_command_dispatch(&self) -> bool {
        self.step_trace_active()
    }

    /// Advance the command-binding generation after a live table mutation.
    /// Artifacts carry the exact bindings they assume, so a later entry can
    /// remain optimised when those identities still match (including after a
    /// rename is reversed) and deoptimise only when they do not.
    fn invalidate_compiled_command_semantics_for_key(&mut self, key: &str) {
        self.members_changed |= self.command_semantics.get() == CommandSemantics::Tracking
            && tcl_registry::shipped_ensembles::split_member_command(key).is_some();
        self.record_table_change(key);
        self.invalidate_compiled_command_semantics();
    }

    /// Record what `key` holds before a change to it, where a release that
    /// keeps the commands running bytecode compiled may compile its command.
    fn record_table_change(&mut self, key: &str) {
        let tail = key.rsplit("::").next().unwrap_or(key);
        if self.command_semantics.get() != CommandSemantics::Tracking
            || !tcl_registry::release_compilation::may_compile(self.runtime_version, tail)
        {
            return;
        }
        let held = self.held_at_key(key);
        let epoch = self.trace_deopt_epoch();
        self.command_identity.table_history.record(epoch, key, held);
    }

    /// What the command table holds at `key` now.
    fn held_at_key(&self, key: &str) -> crate::release_units::Held {
        match self.commands.get(key) {
            None => crate::release_units::Held::Absent,
            Some(&Command::Builtin(builtin)) => crate::release_units::Held::Builtin(builtin),
            Some(_) => crate::release_units::Held::Other,
        }
    }

    /// The builtin an invocation of `name` the release compiled into a unit
    /// entered at `entered` runs: the one `name` resolved to then, as 8.4
    /// resolves a command (the current namespace, then the global one), where
    /// a change since has made the table answer otherwise.
    pub(crate) fn builtin_at_unit_entry(&self, name: &str, entered: u64) -> Option<BuiltinFn> {
        let candidates = match name.strip_prefix("::") {
            Some(absolute) => vec![absolute.to_owned()],
            None if self.current_ns().is_empty() => vec![name.to_owned()],
            None => vec![format!("{}::{name}", self.current_ns()), name.to_owned()],
        };
        let history = &self.command_identity.table_history;
        if candidates
            .iter()
            .all(|key| history.held_at(key, entered).is_none())
        {
            return None;
        }
        candidates
            .iter()
            .map(|key| {
                history
                    .held_at(key, entered)
                    .unwrap_or_else(|| self.held_at_key(key))
            })
            .find(|held| !matches!(held, crate::release_units::Held::Absent))
            .and_then(|held| match held {
                crate::release_units::Held::Builtin(builtin) => Some(builtin),
                _ => None,
            })
    }

    /// Advance the compilation generation after a non-table mutation changes
    /// command resolution (for example, `namespace path`).
    fn invalidate_compiled_command_semantics(&self) {
        if self.command_semantics.get() != CommandSemantics::Tracking {
            return;
        }
        self.bump_trace_deopt_epoch();
    }

    /// Bump the shared compilation-deopt epoch.
    pub(crate) fn bump_trace_deopt_epoch(&self) {
        self.trace_deopt_epoch
            .set(self.trace_deopt_epoch.get().wrapping_add(1));
    }

    /// Invalidate every offline guard that depends on `domain`.
    ///
    /// Keep this at the mutation owner: guard epochs are useful only when no
    /// registration path can bypass the bump.
    fn invalidate_guard_domain(&self, domain: GuardDomain) {
        self.guards.borrow_mut().invalidate(domain);
    }

    /// The current shared compilation-deopt epoch.
    pub(crate) fn trace_deopt_epoch(&self) -> u64 {
        self.trace_deopt_epoch.get()
    }
}

/// Whether a `trace add execution` op set includes `enterstep`/`leavestep` —
/// the C-Tcl-significant "forbids inline compilation" test
/// (`TCL_TRACE_ENTER_DURING_EXEC | TCL_TRACE_LEAVE_DURING_EXEC`). A plain
/// `enter`/`leave` (without step) does not: the traced command's own
/// dispatch already fires it (procs are never opcode-inlined), so it needs
/// no deoptimisation.
fn is_step_capable(ops: &[String]) -> bool {
    ops.iter().any(|o| o == "enterstep" || o == "leavestep")
}

/// Command-resolution methods live on [`InterpState`] (not [`Vm`]) so the
/// engine can resolve a command in *any* interpreter, current or parked — the
/// cross-interp alias-loop walk queries a foreign interp's table. Deref
/// coercion keeps every `impl Vm` caller (`self.resolve_command_fqn(…)`)
/// working against the current interp unchanged.
impl InterpState {
    /// The Tcl display key for a private command storage key.
    pub(crate) fn command_display_key<'a>(&'a self, key: &'a str) -> &'a str {
        self.command_identity
            .display_by_key
            .get(key)
            .map_or(key, String::as_str)
    }

    pub(crate) fn command_sidecar_display<'a>(&'a self, key: &'a CommandSidecarKey) -> &'a str {
        match key {
            CommandSidecarKey::Visible(name) => self.command_display_key(name),
            CommandSidecarKey::Hidden(name) => name,
        }
    }

    /// Invalidate the command-resolution memo (M16.4): every command-table /
    /// `namespace path` / runtime-version mutation routes through here so a
    /// cached `(namespace, name) → key` can never outlive the state it was
    /// computed from.
    pub(crate) fn bump_cmd_epoch(&self) {
        // Clearing on every mutation makes the resolution memo safe even if its
        // diagnostic epoch saturates. Guard epochs use their own checked,
        // poison-on-exhaustion counters.
        self.cmd_resolve_cache.borrow_mut().1.clear();
        self.cmd_epoch.set(self.cmd_epoch.get().saturating_add(1));
    }

    fn on_namespace_event(&self, event: NamespaceEvent) {
        self.guards.borrow_mut().on_namespace_event(event);
    }

    /// Resolve `name` from namespace `cxt` to its command's canonical key
    /// (the `commands` map key — a qualified name without the leading `::`),
    /// via the shared C-Tcl resolution rule
    /// ([`tcl_syntax::naming::resolve_command_with`]): an absolute `::name`
    /// directly, else `cxt`'s candidate, then each of `cxt`'s
    /// `namespace path` entries in order, then global — dispatching the
    /// first that **exists**.  `None` if unresolved.
    pub(crate) fn resolve_command_fqn(&self, cxt: &str, name: &str) -> Option<String> {
        let cxt_id = if cxt == self.current_ns() {
            self.current_ns_id()
        } else {
            let path = tcl_syntax::naming::key_segments(cxt);
            self.ns_intern.get(&path).copied().unwrap_or(ROOT_NS)
        };
        self.resolve_command_from_token(cxt_id, name, true)
    }

    fn resolve_command_from_token(
        &self,
        cxt: NsId,
        name: &str,
        filter_public_surface: bool,
    ) -> Option<String> {
        // M16.4 memo — C caches the resolution on the name object and
        // invalidates by interp epoch; here the memo is a per-Vm map keyed
        // `cxt␁name`, cleared whenever its stored epoch is stale.
        // A retained token and a recreation share every spelling, so their
        // resolutions share a memo key. Answer such a frame from the rule.
        if self.retained_record_of(cxt).is_some() {
            return self.resolve_command_fqn_uncached(cxt, name, filter_public_surface);
        }
        let epoch = self.cmd_epoch.get();
        let memo_key = format!("{}\u{0001}{name}", cxt.0);
        {
            let cache = self.cmd_resolve_cache.borrow();
            if cache.0 == epoch
                && let Some(hit) = cache.1.get(&memo_key)
            {
                return hit.clone();
            }
        }
        let res = self.resolve_command_fqn_uncached(cxt, name, filter_public_surface);
        let mut cache = self.cmd_resolve_cache.borrow_mut();
        if cache.0 != epoch {
            cache.0 = epoch;
            cache.1.clear();
        }
        // A dynamic-name flood must not grow the memo without bound (C's is
        // naturally bounded by object lifetimes).
        if cache.1.len() >= 4096 {
            cache.1.clear();
        }
        cache.1.insert(memo_key, res.clone());
        res
    }

    /// Resolve a registered command for VM/embedder teardown without applying
    /// the emulated release's public command-surface filter.
    ///
    /// This deliberately bypasses only availability filtering. Namespace,
    /// namespace-path, and global candidate ordering remain the active Tcl
    /// release's resolution rules. Never use this for Tcl-visible dispatch.
    fn resolve_command_fqn_raw(&self, cxt: &str, name: &str) -> Option<String> {
        let cxt_id = if cxt == self.current_ns() {
            self.current_ns_id()
        } else {
            let path = tcl_syntax::naming::key_segments(cxt);
            self.ns_intern.get(&path).copied().unwrap_or(ROOT_NS)
        };
        // Public dispatch and embedder teardown deliberately see different
        // release-filtered surfaces. The public memo is keyed only by context
        // and spelling, so a raw lookup must not reuse or populate it.
        self.resolve_command_fqn_uncached(cxt_id, name, false)
    }

    /// The record retaining `id`, if any — `id` may be the retained token
    /// itself or any namespace below it.
    fn retained_record_of(&self, id: NsId) -> Option<&RetainedNamespace> {
        let root = *self.ns_deferral.owners.get(&id)?;
        self.ns_deferral.retained.get(&root)
    }

    /// The record retaining the token the current frame holds. Resolution from
    /// a retained namespace is by token, never by spelling: the same name may
    /// simultaneously belong to a live recreation.
    fn retained_current_record(&self) -> Option<&RetainedNamespace> {
        self.retained_record_of(*self.ns_id_stack.last()?)
    }

    /// Walk exact namespace arena edges below `base`. Namespace-path entries
    /// retain their target token, so resolution must not render and re-look up
    /// that token after its public spelling has been unpublished.
    fn namespace_descendant_token(&self, base: NsId, qualifiers: &[String]) -> Option<NsId> {
        let mut current = base;
        for tail in qualifiers {
            current = if let Some(record) = self.retained_record_of(current) {
                record.subtree.values().find_map(|candidate| {
                    (self.ns_parents.get(candidate.0 as usize).copied().flatten() == Some(current)
                        && self
                            .ns_arena
                            .get(candidate.0 as usize)
                            .and_then(|path| path.last())
                            == Some(tail))
                    .then_some(*candidate)
                })?
            } else {
                self.ns_children
                    .get(&(current, tail.clone()))
                    .copied()
                    .or_else(|| {
                        // Synchronous teardown unpublishes the namespace's
                        // live child-table edge before command delete traces,
                        // but those callbacks can still reach commands in the
                        // exact dying token. Select it by immutable arena
                        // parent/tail edges, never by reconstructed display.
                        self.ns_deferral.dying.iter().find_map(|candidate| {
                            (self.ns_parents.get(candidate.0 as usize).copied().flatten()
                                == Some(current)
                                && self
                                    .ns_arena
                                    .get(candidate.0 as usize)
                                    .and_then(|path| path.last())
                                    == Some(tail))
                            .then_some(*candidate)
                        })
                    })?
            };
        }
        Some(current)
    }

    /// The record owning namespace `name`, when the current frame holds a token
    /// whose retained subtree contains it. Definitions and command-table
    /// bookkeeping for such a name belong to that record: the public spelling
    /// may already have been taken by a recreation.
    fn retained_owner_of_namespace(&self, path: &[String]) -> Option<NsId> {
        let record = self.retained_current_record()?;
        record.subtree.contains_key(path).then_some(record.root)
    }

    /// The uncached resolution rule — see [`Self::resolve_command_fqn`].
    fn resolve_command_fqn_uncached(
        &self,
        cxt: NsId,
        name: &str,
        filter_public_surface: bool,
    ) -> Option<String> {
        let simple =
            String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(name.as_bytes()))
                .into_owned();
        let mut qualifiers = tcl_syntax::naming::qualifier_segments_owned(name);
        if !simple.is_empty() {
            qualifiers.pop();
        }
        let mut bases = if name.starts_with("::") {
            vec![ROOT_NS]
        } else {
            vec![cxt]
        };
        if !name.starts_with("::") && self.runtime_version.has_namespace_path() {
            let paths = self
                .retained_record_of(cxt)
                .and_then(|record| record.paths.get(&cxt))
                .or_else(|| self.ns_paths.get(&cxt));
            if let Some(paths) = paths {
                bases.extend(paths.iter().copied());
            }
        }
        if !name.starts_with("::") && !bases.contains(&ROOT_NS) {
            bases.push(ROOT_NS);
        }
        for base in bases {
            let Some(namespace) = self.namespace_descendant_token(base, &qualifiers) else {
                continue;
            };
            let slot = CommandSlot {
                namespace,
                simple: simple.clone(),
            };
            let Some(key) = self.command_identity.by_slot.get(&slot) else {
                continue;
            };
            let command = self
                .retained_record_of(namespace)
                .and_then(|record| record.commands.get(key))
                .or_else(|| self.commands.get(key));
            if command.is_some_and(|command| {
                !filter_public_surface
                    || self
                        .builtin_command_visible_for_surface(self.command_display_key(key), command)
            }) {
                return Some(key.clone());
            }
        }
        None
    }
}

impl Vm {
    /// Intern one stable command-token generation as a dense raw `CommandId`.
    fn intern_cmd(&self, token: u64) -> u32 {
        let mut a = self.command_identity.handles.borrow_mut();
        if let Some(&id) = a.ids.get(&token) {
            return id;
        }
        let id = u32::try_from(a.tokens.len()).expect("command count fits u32");
        a.tokens.push(token);
        a.ids.insert(token, id);
        id
    }

    /// The current private placement of an interned command token. A rename can
    /// move it and a deletion makes the old id stale; name reuse cannot retarget
    /// it because each publication mints a fresh generation.
    fn command_fqn(&self, id: u32) -> Option<String> {
        let token = *self
            .command_identity
            .handles
            .borrow()
            .tokens
            .get(id as usize)?;
        self.command_identity
            .generations
            .iter()
            .find_map(|(key, generation)| (*generation == token).then(|| key.clone()))
            .or_else(|| {
                self.ns_deferral.retained.values().find_map(|record| {
                    record
                        .generations
                        .iter()
                        .find_map(|(key, generation)| (*generation == token).then(|| key.clone()))
                })
            })
    }

    fn command_sidecar_key(&self, id: u32) -> Option<CommandSidecarKey> {
        let token = *self
            .command_identity
            .handles
            .borrow()
            .tokens
            .get(id as usize)?;
        self.command_fqn(id)
            .map(CommandSidecarKey::visible)
            .or_else(|| {
                self.hidden_command_generations
                    .iter()
                    .find_map(|(key, generation)| {
                        (*generation == token).then(|| CommandSidecarKey::hidden(key))
                    })
            })
    }

    /// Ensure an already-constructed namespace key has a live VM namespace
    /// entry and return its stable token.
    fn activate_namespace_key(&mut self, ns: &str) -> NsId {
        let path = tcl_syntax::naming::key_segments(ns);
        self.activate_namespace_path(path)
    }

    fn activate_namespace_path(&mut self, path: NamespacePath) -> NsId {
        if path.is_empty() {
            return ROOT_NS;
        }
        self.activate_namespace_path(path[..path.len() - 1].to_vec());
        if self.namespace_path_is_closed(&path) {
            return self
                .ns_intern
                .get(&path)
                .copied()
                .unwrap_or_else(|| self.intern_ns_path(path));
        }
        self.publish_namespace(&path);
        self.intern_ns_path(path)
    }

    /// Push a canonical, unrooted **constructed namespace key** onto the
    /// resolution stack (created if new).
    ///
    /// Written-name canonicalisation belongs at the boundary that resolved the
    /// name. Repeating it here would reinterpret a valid key such as
    /// `outer:::` (namespace `:` below `outer`) as the written spelling
    /// `outer:::` and collapse it back to `outer`.
    pub(crate) fn push_ns(&mut self, ns: String) {
        let path = tcl_syntax::naming::key_segments(&ns);
        // A body whose namespace is only reachable through the retained token
        // the caller holds enters *that* token, never a fresh one minted from
        // its spelling: C pushes `procPtr->cmdPtr->nsPtr`, a pointer.
        if !self.namespaces.contains(&path)
            && let Some(id) = self.retained_token_at_path(&path)
        {
            self.push_ns_token(ns, id);
            return;
        }
        let id = self.activate_namespace_key(&ns);
        self.push_ns_token(ns, id);
    }

    /// The namespace token a command bound in `holder` belongs to — C's
    /// `cmdPtr->nsPtr`. A definition the current frame can only make through a
    /// retained token belongs to that token, whose spelling may meanwhile have
    /// been taken by a wholly separate namespace.
    pub(crate) fn definition_namespace_token(&mut self, holder: &str) -> NsId {
        let path = tcl_syntax::naming::key_segments(holder);
        self.definition_namespace_token_at_path(&path, false)
    }

    /// Select the namespace token for a procedure definition after its holder
    /// has been resolved. Absolute names are rooted in the live tree; relative
    /// definitions may belong to the retained token held by the current frame.
    pub(crate) fn procedure_definition_namespace_token(
        &mut self,
        holder: &str,
        absolute: bool,
    ) -> NsId {
        let path = tcl_syntax::naming::key_segments(holder);
        self.definition_namespace_token_at_path(&path, absolute)
    }

    /// Enter the namespace token a procedure's body runs in.
    /// `TclProcInterpProc` hands `Tcl_PushCallFrame` a `Namespace *`, so a
    /// procedure retained past its namespace's deletion runs in the retained
    /// token — not in whatever now answers to that spelling. Only a retained
    /// token is entered by id; every live one still goes through the ordinary
    /// name path, which creates the namespace if a rename left the procedure
    /// homed in a deleted one.
    pub(crate) fn push_proc_ns(&mut self, name: &str, id: NsId) {
        if self.ns_deferral.owners.contains_key(&id) {
            self.push_ns_token(name.to_owned(), id);
            return;
        }
        self.push_ns(name.to_owned());
    }

    /// Push one namespace token onto the resolution stack, counting the
    /// activation `Tcl_PushCallFrame` records against it.
    pub(crate) fn push_ns_token(&mut self, name: String, id: NsId) {
        *self.ns_deferral.counts.entry(id).or_insert(0) += 1;
        self.ns_stack.push(name);
        self.ns_id_stack.push(id);
    }

    /// Enter a transparent stale-command replay's resolution namespace without
    /// changing call-frame depth. The global stack entry is immutable: replacing
    /// it would make `uplevel #0` cease to mean global and would leak the replay
    /// namespace across [`Self::swap_flow`], which deliberately shares slot zero
    /// between coroutine flows. A cross-namespace replay at global level
    /// therefore fails closed until it can be represented without inventing a
    /// Tcl frame (which would change variable and `info level` semantics).
    pub(crate) fn enter_replay_namespace(
        &mut self,
        ns: String,
    ) -> Result<Option<(String, NsId)>, &'static str> {
        if self.current_ns() == ns {
            return Ok(None);
        }
        if self.current_level() == 0 {
            return Err("cannot replay bytecode from another namespace at global level");
        }
        let id = self.activate_namespace_key(&ns);
        let previous_ns = std::mem::replace(
            self.ns_stack
                .last_mut()
                .expect("global namespace frame exists"),
            ns,
        );
        let previous_id = std::mem::replace(
            self.ns_id_stack
                .last_mut()
                .expect("global namespace token exists"),
            id,
        );
        Ok(Some((previous_ns, previous_id)))
    }

    /// Restore the namespace saved by [`Self::enter_replay_namespace`].
    pub(crate) fn leave_replay_namespace(&mut self, previous: (String, NsId)) {
        *self
            .ns_stack
            .last_mut()
            .expect("global namespace frame exists") = previous.0;
        *self
            .ns_id_stack
            .last_mut()
            .expect("global namespace token exists") = previous.1;
    }

    /// Pop the current namespace (the global base is never popped). The
    /// activation goes back to its token, and a deletion that was waiting for
    /// it runs here — C's `Tcl_PopCallFrame` calls `Tcl_DeleteNamespace` again
    /// with the frame already gone.
    pub(crate) fn pop_ns(&mut self) {
        let Some(id) = self.pop_ns_token() else {
            return;
        };
        let count = self.ns_deferral.counts.entry(id).or_insert(0);
        *count = count.saturating_sub(1);
        if *count == 0 && self.ns_deferral.retained.contains_key(&id) {
            self.delete_retained_namespace(id);
        }
    }

    /// Pop the namespace stack without settling anything: the caller is
    /// discarding frames C frees outright, without `Tcl_PopCallFrame` — a
    /// deleted coroutine's parked stack, whose namespace C therefore never
    /// tears down at all.
    pub(crate) fn pop_ns_token(&mut self) -> Option<NsId> {
        if self.ns_stack.len() > 1 {
            self.ns_stack.pop();
            return self.ns_id_stack.pop();
        }
        None
    }

    /// Canonicalise a name (no leading `::`) relative to the current namespace:
    /// an absolute `::a::b` drops the leading `::`; anything else is qualified
    /// with the current namespace. Separator runs collapse to the key form
    /// ([`canonical_cmd_key`]), so `foo:::bar` names `foo::bar`.
    pub(crate) fn qualify_name(&self, name: &str) -> String {
        if name.starts_with("::") {
            return canonical_cmd_key(name).into_owned();
        }
        // Canonicalise the *written* relative name first, then join the
        // current namespace key with one exact separator — canonicalising the
        // concatenation would collapse a lone-colon name into the `{}` key
        // `proc :` inside namespace `a` is `a` + `::` + `:`, distinct
        // from `a::`, the empty-named proc.
        let canonical = canonical_cmd_key(name);
        let cur = self.current_ns();
        if cur.is_empty() {
            canonical.into_owned()
        } else {
            format!("{cur}::{canonical}")
        }
    }

    /// Whether namespace `ns` (canonical, unrooted; `""` is the always-present
    /// global namespace) currently exists.
    pub(crate) fn namespace_exists(&self, ns: &str) -> bool {
        let path = tcl_syntax::naming::key_segments(ns);
        self.namespace_exists_path(&path)
    }

    fn namespace_exists_path(&self, path: &[String]) -> bool {
        let id = self.ns_intern.get(path).copied();
        id.is_some_and(|id| !self.ns_deferral.dying.contains(&id))
            && (path.is_empty() || self.namespaces.contains(path))
    }

    /// Whether the exact namespace token is currently being torn down.
    pub(crate) fn namespace_is_dying(&self, ns: &str) -> bool {
        let path = tcl_syntax::naming::key_segments(ns);
        self.ns_intern
            .get(&path)
            .is_some_and(|id| self.ns_deferral.dying.contains(id))
    }

    /// Whether no namespace can be created at `ns` because of a teardown in
    /// progress. The name of a token being torn down is taken. Below it, a
    /// callback can still create a namespace until the token's commands are
    /// gone, and the child teardown then takes that one too.
    fn namespace_path_is_closed(&self, ns: &[String]) -> bool {
        if self.ns_deferral.dying.is_empty() && self.ns_deferral.deleting_children.is_empty() {
            return false;
        }
        let id_of = |path: &[String]| self.ns_intern.get(path);
        id_of(ns).is_some_and(|id| self.ns_deferral.dying.contains(id))
            || (0..ns.len()).any(|end| {
                id_of(&ns[..end]).is_some_and(|id| self.ns_deferral.deleting_children.contains(id))
            })
    }

    /// Whether a qualified command definition may name `namespace` (C's
    /// `TclGetNamespaceForQualName` finding a non-`NULL` `nsPtr`). A namespace
    /// in its synchronous delete window still qualifies: the new command
    /// remains callable for the callback and is swept when teardown resumes.
    pub(crate) fn namespace_accepts_command_definition(&self, namespace: &str) -> bool {
        // `TclTeardownNamespace` unlinks the token from its parent's
        // `childTable` only *after* the command loop, so through the whole
        // synchronous delete-callback window `TclGetNamespaceForQualName`
        // still reaches it: a callback may define a brand-new command there,
        // which the next teardown snapshot then tears down.
        self.namespace_exists(namespace) || self.namespace_is_dying(namespace)
    }

    /// Register an existing namespace (and its ancestors). The name is
    /// normalised to canonical form first, and the ancestor walk uses the
    /// shared separator-run-aware split ([`tcl_cmd_core::namespace`]), so a
    /// colon-run name (`a:::b`) registers `a::b` under parent `a` — never a
    /// bogus `a:`, which a plain `rsplit_once("::")` would produce.
    /// [`Self::declare_namespace`] for an already-canonical **key** (a
    /// construction-inverse holder): no written-name canonicalisation, which
    /// would collapse a lone-colon segment, and the parent chain walks
    /// the construction-inverse split for the same reason.
    pub(crate) fn declare_namespace_key(&mut self, ns_key: &str) {
        let path = tcl_syntax::naming::key_segments(ns_key);
        self.declare_namespace_path_with_origin(&path, false);
    }

    fn declare_namespace_path_with_origin(&mut self, path: &[String], from_root: bool) {
        if path.is_empty() || self.namespace_path_is_closed(path) {
            return;
        }
        // A name the current frame reaches only through its retained token is
        // that token's, and neither it nor its ancestors may republish the
        // spelling. An absolute lookup is rooted outside that activation and
        // may recreate it.
        let held = if from_root {
            0
        } else {
            (1..=path.len())
                .rev()
                .find(|&end| self.retained_owner_of_namespace(&path[..end]).is_some())
                .unwrap_or(0)
        };
        for end in held + 1..=path.len() {
            if !self.namespace_path_is_closed(&path[..end]) {
                self.publish_namespace(&path[..end]);
            }
        }
    }

    /// Enter the namespace at `path`, whose parent is there, in the namespace
    /// tables, its tail in the parent's retained Tcl string-hash order;
    /// whether it was new. The caller moves the lookup guards.
    fn enter_namespace_tables(&mut self, path: NamespacePath) -> bool {
        let Some((tail, parent)) = path.split_last() else {
            return false;
        };
        let parent_id = self.ns_intern.get(parent).copied().unwrap_or(ROOT_NS);
        let tail = tail.clone();
        let created = self.namespaces.insert(path.clone());
        let id = self.intern_ns_path(path);
        if created {
            self.unreleased_namespaces.remove(&id);
            self.ns_child_order
                .entry(parent_id)
                .or_default()
                .insert(tail.as_bytes());
            self.ns_children.insert((parent_id, tail), id);
        }
        created
    }

    /// Publish one namespace whose ancestors are settled.
    fn publish_namespace(&mut self, path: &[String]) {
        if self.namespaces.contains(path) && self.ns_intern.contains_key(path) {
            return;
        }
        if self.enter_namespace_tables(path.to_vec()) {
            self.on_namespace_event(NamespaceEvent::Created);
        }
    }

    /// Leave only those built-in namespaces in the tree that the pinned release
    /// has. Their commands stay registered, and the release hides those too.
    pub(crate) fn select_release_namespaces(&mut self) {
        let release = self.runtime_version;
        let absent = |path: &[String]| {
            (1..=path.len()).any(|end| {
                !tcl_registry::shipped_ensembles::builtin_namespace_exists(
                    &path[..end].join("::"),
                    release,
                )
            })
        };
        let (mut withheld, returning): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.withheld_namespaces)
                .into_iter()
                .partition(|path| absent(path));
        for path in returning {
            self.declare_namespace_path_with_origin(&path, true);
        }
        for name in tcl_registry::shipped_ensembles::builtin_tcl_namespaces(release) {
            self.declare_namespace(&format!("::{name}"));
        }
        withheld.extend(self.namespaces.iter().filter(|path| absent(path)).cloned());
        withheld.sort();
        withheld.dedup();
        let mut parents = std::collections::BTreeSet::new();
        for path in &withheld {
            let Some((tail, parent)) = path.split_last() else {
                continue;
            };
            let parent = self.ns_intern.get(parent).copied().unwrap_or(ROOT_NS);
            self.namespaces.remove(path);
            self.ns_children.remove(&(parent, tail.clone()));
            parents.insert(parent.0);
        }
        for parent in parents.into_iter().map(NsId) {
            let mut order = tcl_cmd_core::namespace::TclStringHashOrder::default();
            for child in self.child_namespace_ids(parent) {
                if let Some(tail) = self.ns_path(child).last() {
                    order.insert(tail.as_bytes());
                }
            }
            self.ns_child_order.insert(parent, order);
        }
        self.withheld_namespaces = withheld;
    }

    pub(crate) fn declare_namespace(&mut self, ns: &str) {
        let path = tcl_syntax::naming::qualifier_segments_owned(ns);
        self.declare_namespace_path_with_origin(&path, ns.starts_with("::"));
    }

    /// Delete a rename destination's hash entry again after the alias-loop
    /// check refused the move — C's `Tcl_DeleteHashEntry(cmdPtr->hPtr)` on the
    /// rollback path. The table keeps the capacity the transient entry gave it.
    pub(crate) fn forget_rename_destination(&mut self, key: &str) {
        self.note_command_unbound(key);
        if !self.commands.contains_key(key) {
            self.forget_command_storage_key(key);
        }
    }

    /// Insert a command's tail into its holder namespace's retained Tcl
    /// string-hash table. `replacing` marks C's redefinition
    /// (`TclCreateObjCommandInNs` deletes the existing hash entry and creates
    /// a new one, so the name moves to its bucket head); a fresh name is a
    /// plain insert.
    fn note_command_bound(&mut self, key: &str, replacing: bool) {
        let Some(slot) = self.command_slot(key).cloned() else {
            return;
        };
        let tail = slot.simple;
        let order = match self.ns_deferral.owners.get(&slot.namespace).copied() {
            Some(root) => self
                .ns_deferral
                .retained
                .get_mut(&root)
                .expect("the record the current token is retained in")
                .command_orders
                .entry(slot.namespace)
                .or_default(),
            None => self.ns_command_order.entry(slot.namespace).or_default(),
        };
        if replacing {
            order.reinsert(tail.as_bytes());
        } else {
            order.insert(tail.as_bytes());
        }
    }

    /// Delete a command's hash entry from its holder's retained table. The
    /// bucket array keeps its capacity (`Tcl_DeleteHashEntry` never shrinks).
    fn note_command_unbound(&mut self, key: &str) {
        let Some(slot) = self.command_slot(key).cloned() else {
            return;
        };
        let tail = slot.simple;
        let order = match self.ns_deferral.owners.get(&slot.namespace).copied() {
            Some(root) => self
                .ns_deferral
                .retained
                .get_mut(&root)
                .and_then(|record| record.command_orders.get_mut(&slot.namespace)),
            None => self.ns_command_order.get_mut(&slot.namespace),
        };
        if let Some(order) = order {
            order.remove(tail.as_bytes());
        }
    }

    /// One namespace's live command keys with their token generations, in
    /// `Tcl_FirstHashEntry` order — the snapshot `TclTeardownNamespace` takes
    /// of `cmdTable` before deleting each token.
    fn command_table_hash_order(&self, namespace: NsId) -> Vec<(String, u64)> {
        self.ns_command_order
            .get(&namespace)
            .map_or_default(|order| {
                order
                    .keys()
                    .into_iter()
                    .filter_map(|tail| {
                        let tail = core::str::from_utf8(tail).ok()?;
                        let slot = CommandSlot {
                            namespace,
                            simple: tail.to_owned(),
                        };
                        let key = self.command_identity.by_slot.get(&slot)?.clone();
                        let generation = *self.command_identity.generations.get(&key)?;
                        Some((key, generation))
                    })
                    .collect()
            })
    }

    /// One retained namespace token's command entries in its Tcl hash-table
    /// order. A rendered FQN cannot identify the entry, so the table's
    /// simple-name bytes are paired with the exact namespace token before the
    /// private storage key is selected.
    fn retained_command_hash_order(
        &self,
        record: &RetainedNamespace,
        namespace: NsId,
    ) -> Vec<(String, u64)> {
        record
            .command_orders
            .get(&namespace)
            .map_or_default(|order| {
                order
                    .keys()
                    .into_iter()
                    .filter_map(|tail| {
                        let slot = CommandSlot {
                            namespace,
                            simple: core::str::from_utf8(tail).ok()?.to_owned(),
                        };
                        let key = self.command_identity.by_slot.get(&slot)?.clone();
                        let generation = *record.generations.get(&key)?;
                        Some((key, generation))
                    })
                    .collect()
            })
    }

    /// Record `namespace export` patterns for the current namespace. C's
    /// `Tcl_Export` skips a pattern already in the array, so the list is a
    /// set in insertion order — `namespace export a; namespace export a`
    /// still reports `a`.
    pub(crate) fn add_exports(&mut self, patterns: &[String]) {
        self.on_namespace_event(NamespaceEvent::ExportsChanged);
        let ns = self.current_ns_id();
        let retained = self
            .ns_deferral
            .owners
            .get(&ns)
            .copied()
            .and_then(|root| self.ns_deferral.retained.get_mut(&root));
        let entry = match retained {
            Some(record) => record.exports.entry(ns).or_default(),
            None => self.ns_exports.entry(ns).or_default(),
        };
        for pattern in patterns {
            if !entry.iter().any(|existing| existing == pattern) {
                entry.push(pattern.clone());
            }
        }
    }

    /// The current namespace's `namespace export` pattern list (C's
    /// `Tcl_AppendExportList`, the `namespace export` query form).
    pub(crate) fn exports_get(&self) -> Vec<String> {
        let current = self.current_ns_id();
        self.retained_current_record()
            .and_then(|record| record.exports.get(&current))
            .or_else(|| self.ns_exports.get(&current))
            .cloned()
            .unwrap_or_default()
    }

    /// Drop the current namespace's export patterns — the state change
    /// `namespace export -clear` makes (`Tcl_Export`'s `resetListFirst`).
    pub(crate) fn clear_exports(&mut self) {
        self.on_namespace_event(NamespaceEvent::ExportsChanged);
        let ns = self.current_ns_id();
        match self.ns_deferral.owners.get(&ns).copied() {
            Some(root) => {
                if let Some(record) = self.ns_deferral.retained.get_mut(&root) {
                    record.exports.remove(&ns);
                }
            }
            None => {
                self.ns_exports.remove(&ns);
            }
        }
    }

    /// The unqualified names of the current namespace's commands that
    /// `namespace import` created — C's `NamespaceImportCmd` introspection
    /// form (`objc == 1`), a `cmdTable` walk for `deleteProc ==
    /// DeleteImportedCmd`. Sorted, since the VM's table has no hash order to
    /// reproduce.
    pub(crate) fn imported_command_tails(&self) -> Vec<String> {
        let ns = self.ns_id_stack.last().copied().unwrap_or(ROOT_NS);
        let mut names: Vec<String> = Vec::new();
        for key in self.imported_commands.keys().chain(
            self.retained_record_of(ns)
                .into_iter()
                .flat_map(|record| record.imported.keys()),
        ) {
            if let Some(slot) = self.command_slot(key)
                && slot.namespace == ns
            {
                names.push(slot.simple.clone());
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Declare a built-in namespace (`ns`, unrooted) and record its
    /// `namespace export` patterns directly. Used for namespaces whose commands
    /// are created in Rust rather than by a script `namespace export` — e.g.
    /// `::tcl::mathop`, which C exports so `namespace import ::tcl::mathop::*`
    /// works.
    pub(crate) fn declare_namespace_exports(&mut self, ns: &str, patterns: &[&str]) {
        self.declare_namespace(ns);
        let id = self
            .namespace_id_from_written(ROOT_NS, ns)
            .unwrap_or(ROOT_NS);
        let entry = self.ns_exports.entry(id).or_default();
        for p in patterns {
            if !entry.iter().any(|e| e == p) {
                entry.push((*p).to_string());
            }
        }
    }

    /// Mint a new namespace-import command-token identity. Moving or renaming
    /// an existing imported binding carries its generation instead.
    fn fresh_import_binding(
        &self,
        alias: &CommandSidecarKey,
        origin: CommandTokenIdentity,
    ) -> ImportBinding {
        ImportBinding {
            origin,
            generation: self
                .command_token_identity(alias)
                .expect("an imported command was just registered")
                .generation,
        }
    }

    /// Snapshot exported source commands with the exact token identity their
    /// eventual import edges must reference. A retained namespace contributes
    /// its private table directly; no rendered name is inverted to find it.
    fn import_candidates(
        &self,
        source: NsId,
        glob: &str,
        exports: &[String],
    ) -> Vec<(String, Command, Option<String>, CommandTokenIdentity)> {
        let candidates = self
            .commands
            .iter()
            .filter(|(key, _)| {
                self.command_slot(key)
                    .is_some_and(|slot| slot.namespace == source)
            })
            .map(|(key, command)| (key.clone(), command.clone()))
            .chain(
                self.retained_record_of(source)
                    .into_iter()
                    .flat_map(|record| record.commands.iter())
                    .map(|(key, command)| (key.clone(), command.clone())),
            );
        let mut selected = Vec::new();
        for (command_key, command) in candidates {
            let Some(slot) = self.command_slot(&command_key) else {
                continue;
            };
            if slot.namespace != source
                || slot.simple.is_empty()
                || !tcl_syntax::glob::string_match(glob, &slot.simple)
                || !exports
                    .iter()
                    .any(|pattern| tcl_syntax::glob::string_match(pattern, &slot.simple))
                || !self.builtin_command_visible_for_surface(
                    self.command_display_key(&command_key),
                    &command,
                )
            {
                continue;
            }
            let builtin_identity = matches!(command, Command::Builtin(_) | Command::Native(_))
                .then(|| {
                    self.retained_record_of(source)
                        .and_then(|record| record.builtin_identities.get(&command_key))
                        .or_else(|| self.builtin_identities.get(&command_key))
                        .cloned()
                        .unwrap_or_else(|| command_key.clone())
                });
            let source_token = self
                .command_token_identity(&CommandSidecarKey::visible(&command_key))
                .expect("every registered command has a token generation");
            selected.push((slot.simple.clone(), command, builtin_identity, source_token));
        }
        selected
    }

    /// `namespace import` for `pattern` (e.g. `::tcltest::*`): alias every
    /// exported command of the source namespace matching the glob into the
    /// current namespace under its tail name. Returns the imported tail names.
    pub(crate) fn import_commands(
        &mut self,
        pattern: &str,
        allow_overwrite: bool,
    ) -> Result<Vec<String>, NamespaceImportError> {
        // Split the glob tail off at the last separator *run* and canonicalise
        // the qualifier — `namespace import ::src:::im*` imports from `src`
        // (tclsh8.6-verified; a plain `rsplit_once("::")` would leave `src:` behind).
        let pb = pattern.as_bytes();
        let glob = str_slice(tcl_cmd_core::namespace::tail(pb)).to_string();
        let source = str_slice(tcl_cmd_core::namespace::qualifiers(pb));
        let source_rooted = pattern.starts_with("::");
        let source_path = if source_rooted {
            tcl_syntax::naming::qualifier_segments_owned(source)
        } else {
            self.namespace_path_from_written(self.current_ns_id(), source)
        };
        let src_ns_id = self
            .namespace_token_at_path(&source_path, source_rooted)
            .unwrap_or(ROOT_NS);
        let exports = self
            .retained_record_of(src_ns_id)
            .and_then(|record| record.exports.get(&src_ns_id))
            .or_else(|| self.ns_exports.get(&src_ns_id))
            .cloned()
            .unwrap_or_default();
        // Candidate commands: those in the source namespace whose tail matches
        // the import glob and an export pattern.
        let to_import = self.import_candidates(src_ns_id, &glob, &exports);
        let mut imported = Vec::new();
        for (tail, cmd, builtin_identity, source_token) in to_import {
            let alias_display = self.qualify_name(&tail);
            let destination = CommandSlot {
                namespace: self.ns_id_stack.last().copied().unwrap_or(ROOT_NS),
                simple: tail.clone(),
            };
            // A built-in command the release does not have is no command.
            let existing_key = self
                .command_identity
                .by_slot
                .get(&destination)
                .filter(|key| {
                    self.commands.get(key.as_str()).is_none_or(|command| {
                        self.builtin_command_visible_for_surface(key, command)
                    })
                })
                .cloned();
            let overwritten = existing_key.as_ref().and_then(|key| {
                self.command_token_identity(&CommandSidecarKey::visible(key.as_str()))
            });
            if let Some(overwritten) = overwritten.as_ref()
                && !allow_overwrite
            {
                let same_source = existing_key.as_ref().is_some_and(|key| {
                    self.visible_import_binding(key).is_some_and(|binding| {
                        binding.generation == overwritten.generation
                            && binding.origin == source_token
                    })
                });
                if same_source {
                    continue;
                }
                return Err(NamespaceImportError::Overwrite { command: tail });
            }
            // C follows an imported source token's real-command chain before
            // replacing an existing destination binding. If that chain
            // reaches the token about to be overwritten, the new edge would
            // form an ImportRef cycle (Tcl_Import, tclNamesp.c). Reject it at
            // the graph-owner seam so origin lookup, replacement propagation,
            // and depth-first retirement all retain their acyclic invariant.
            if let Some(overwritten) = overwritten
                && self.import_source_chain_contains(&source_token, &overwritten)
            {
                return Err(NamespaceImportError::Loop {
                    pattern: pattern.to_string(),
                    command: alias_display,
                });
            }
            let destination_is_retained = self.dead_namespaces.contains(&destination.namespace);
            let alias = self.register_command_in_slot(destination, cmd);
            if destination_is_retained {
                // Tcl accepts `namespace import` while the current namespace
                // token is retained, but the dying namespace cannot acquire a
                // new ImportRef. Drop the unstamped dispatcher clone without
                // retiring the source implementation it shares.
                self.materialise_retained_binding(&alias);
                self.take_command_unchecked_key(&alias);
                imported.push(tail);
                continue;
            }
            self.on_namespace_event(NamespaceEvent::Imported);
            // `register_command` cleared any stale provenance; now stamp this key
            // as an import so `namespace forget` can target it.
            let binding = self
                .fresh_import_binding(&CommandSidecarKey::visible(alias.as_str()), source_token);
            self.set_visible_import_binding(&alias, binding);
            if let Some(identity) = builtin_identity {
                self.set_visible_builtin_identity(&alias, identity);
            }
            imported.push(tail);
        }
        Ok(imported)
    }

    /// Whether following imported-command origins from `source` reaches
    /// `needle`. A visited-token set keeps this invariant check finite even if
    /// handed malformed legacy provenance; normal construction rejects such a
    /// cycle before installing it.
    fn import_source_chain_contains(
        &self,
        source: &CommandTokenIdentity,
        needle: &CommandTokenIdentity,
    ) -> bool {
        let mut current = source.clone();
        let mut visited = HashSet::new();
        while visited.insert(current.clone()) {
            let next = match &current.key {
                CommandSidecarKey::Visible(name) => self.visible_import_binding(name),
                CommandSidecarKey::Hidden(name) => self.hidden_imported_commands.get(name),
            };
            let Some(binding) = next.filter(|binding| binding.generation == current.generation)
            else {
                return false;
            };
            current = binding.origin.clone();
            if current == *needle {
                return true;
            }
        }
        false
    }

    /// The display name of the command `key` ultimately came from, following
    /// the `namespace import` chain to its source — C's
    /// `TclGetOriginalCommand`, which backs `namespace origin`. The import
    /// graph itself keeps the exact private placement key; rendering happens
    /// only at this presentation boundary.
    pub(crate) fn command_origin_key(&self, key: &str) -> String {
        match self.ultimate_import_origin(&CommandSidecarKey::visible(key)) {
            CommandSidecarKey::Visible(origin) => self.command_display_key(&origin).to_owned(),
            CommandSidecarKey::Hidden(origin) => origin,
        }
    }

    /// Follow a namespace-import chain without collapsing the visible/hidden
    /// identity domain. A visible replacement may legitimately have the same
    /// spelling as a hidden source token, so lifecycle maintenance must compare
    /// the complete key rather than only [`CommandSidecarKey::name`].
    fn ultimate_import_origin(&self, start: &CommandSidecarKey) -> CommandSidecarKey {
        let Some(mut current) = self.command_token_identity(start) else {
            return start.clone();
        };
        // A valid chain cannot contain more edges than there are imported
        // bindings. Keep malformed/cyclic provenance finite as a defensive
        // invariant at this internal boundary.
        let retained_imports = self
            .ns_deferral
            .retained
            .values()
            .map(|record| record.imported.len())
            .sum::<usize>();
        for _ in
            0..self.imported_commands.len() + self.hidden_imported_commands.len() + retained_imports
        {
            let next = match &current.key {
                CommandSidecarKey::Visible(visible) => self.visible_import_binding(visible),
                CommandSidecarKey::Hidden(hidden) => self.hidden_imported_commands.get(hidden),
            };
            let Some(next) = next.filter(|binding| binding.generation == current.generation) else {
                break;
            };
            current = next.origin.clone();
        }
        current.key
    }

    /// Snapshot the direct `ImportRef` list of one exact source token in C's
    /// newest-first order. Callers query this *after* the source token's delete
    /// trace, so an import created by that callback against the still-live
    /// dying token joins the cascade. A same-name replacement has a different
    /// source generation and its imports do not.
    fn direct_import_retirement_nodes(
        &self,
        source: &CommandTokenIdentity,
    ) -> Vec<ImportRetirementNode> {
        let mut direct: Vec<ImportRetirementNode> = self
            .imported_commands
            .iter()
            .filter(|(_, binding)| binding.origin == *source)
            .filter_map(|(name, binding)| {
                let key = CommandSidecarKey::visible(name);
                self.command_token_identity(&key)
                    .map(|token| ImportRetirementNode {
                        token,
                        binding: binding.clone(),
                    })
            })
            .chain(
                self.hidden_imported_commands
                    .iter()
                    .filter(|(_, binding)| binding.origin == *source)
                    .filter_map(|(name, binding)| {
                        let key = CommandSidecarKey::hidden(name);
                        self.command_token_identity(&key)
                            .map(|token| ImportRetirementNode {
                                token,
                                binding: binding.clone(),
                            })
                    }),
            )
            .collect();
        for record in self.ns_deferral.retained.values() {
            direct.extend(
                record
                    .imported
                    .iter()
                    .filter(|(_, binding)| binding.origin == *source)
                    .filter_map(|(name, binding)| {
                        let key = CommandSidecarKey::visible(name);
                        self.command_token_identity(&key)
                            .map(|token| ImportRetirementNode {
                                token,
                                binding: binding.clone(),
                            })
                    }),
            );
        }
        direct.sort_by_key(|node| std::cmp::Reverse(node.binding.generation));
        direct
    }

    /// Find an imported command token after a re-entrant callback may have
    /// renamed, hidden, or exposed it. Command generations are interpreter-
    /// unique and travel with those relocations.
    fn import_retirement_node_by_generation(
        &self,
        generation: u64,
    ) -> Option<ImportRetirementNode> {
        self.imported_commands
            .iter()
            .find(|(_, binding)| binding.generation == generation)
            .and_then(|(name, binding)| {
                let key = CommandSidecarKey::visible(name);
                self.command_token_identity(&key)
                    .filter(|token| token.generation == generation)
                    .map(|token| ImportRetirementNode {
                        token,
                        binding: binding.clone(),
                    })
            })
            .or_else(|| {
                self.hidden_imported_commands
                    .iter()
                    .find(|(_, binding)| binding.generation == generation)
                    .and_then(|(name, binding)| {
                        let key = CommandSidecarKey::hidden(name);
                        self.command_token_identity(&key)
                            .filter(|token| token.generation == generation)
                            .map(|token| ImportRetirementNode {
                                token,
                                binding: binding.clone(),
                            })
                    })
            })
            .or_else(|| {
                self.ns_deferral.retained.values().find_map(|record| {
                    record
                        .imported
                        .iter()
                        .find(|(_, binding)| binding.generation == generation)
                        .and_then(|(name, binding)| {
                            let key = CommandSidecarKey::visible(name);
                            self.command_token_identity(&key)
                                .filter(|token| token.generation == generation)
                                .map(|token| ImportRetirementNode {
                                    token,
                                    binding: binding.clone(),
                                })
                        })
                })
            })
    }

    fn downstream_import_bindings(&self, source: &CommandTokenIdentity) -> Vec<CommandSidecarKey> {
        fn append(vm: &Vm, source: &CommandTokenIdentity, keys: &mut Vec<CommandSidecarKey>) {
            for node in vm.direct_import_retirement_nodes(source) {
                keys.push(node.token.key.clone());
                append(vm, &node.token, keys);
            }
        }
        let mut keys = Vec::new();
        append(self, source, &mut keys);
        keys
    }

    /// Rebind all imports of a real command after an atomic implementation
    /// replacement at the same source key.
    ///
    /// Tcl keeps the source command token and makes existing imports observe
    /// the replacement implementation. The VM stores dispatcher clones, so it
    /// mirrors that update explicitly while leaving provenance, traces, and
    /// visible/hidden placement untouched.
    fn replace_import_implementations(
        &mut self,
        replaced: &CommandTokenIdentity,
        installed: &CommandTokenIdentity,
        command: &Command,
    ) {
        let bindings = self.downstream_import_bindings(replaced);
        let builtin_identity = matches!(command, Command::Builtin(_) | Command::Native(_))
            .then(|| installed.key.name().to_owned());
        for binding in self.imported_commands.values_mut() {
            if binding.origin == *replaced {
                binding.origin.clone_from(installed);
            }
        }
        for binding in self.hidden_imported_commands.values_mut() {
            if binding.origin == *replaced {
                binding.origin.clone_from(installed);
            }
        }
        for record in self.ns_deferral.retained.values_mut() {
            for binding in record.imported.values_mut() {
                if binding.origin == *replaced {
                    binding.origin.clone_from(installed);
                }
            }
        }
        for key in bindings {
            match key {
                CommandSidecarKey::Visible(name) => {
                    let retained_root = self.retained_root_for_visible_key(&name).filter(|root| {
                        self.ns_deferral
                            .retained
                            .get(root)
                            .is_some_and(|record| record.commands.contains_key(&name))
                    });
                    if let Some(root) = retained_root {
                        let record = self
                            .ns_deferral
                            .retained
                            .get_mut(&root)
                            .expect("retained command owner exists");
                        record.commands.insert(name.clone(), command.clone());
                        if let Some(identity) = &builtin_identity {
                            record.builtin_identities.insert(name, identity.clone());
                        } else {
                            record.builtin_identities.remove(&name);
                        }
                    } else {
                        self.commands.insert(name.clone(), command.clone());
                        if let Some(identity) = &builtin_identity {
                            self.builtin_identities.insert(name, identity.clone());
                        } else {
                            self.builtin_identities.remove(&name);
                        }
                    }
                }
                CommandSidecarKey::Hidden(name) => {
                    self.hidden_commands.insert(name.clone(), command.clone());
                    if let Some(identity) = &builtin_identity {
                        self.hidden_builtin_identities
                            .insert(name, identity.clone());
                    } else {
                        self.hidden_builtin_identities.remove(&name);
                    }
                }
            }
        }
    }

    /// Remove one imported binding and every location-keyed sidecar without
    /// touching the shared implementation token. The source command owns that
    /// token; deleting an alias alone must not mark the ensemble dead.
    fn retire_import_binding(&mut self, key: &CommandSidecarKey) {
        let Some(binding) = (match key {
            CommandSidecarKey::Visible(name) => self.visible_import_binding(name),
            CommandSidecarKey::Hidden(name) => self.hidden_imported_commands.get(name),
        })
        .cloned() else {
            return;
        };

        let Some(token) = self.command_token_identity(key) else {
            return;
        };
        let node = ImportRetirementNode { token, binding };
        if let CommandSidecarKey::Visible(name) = key {
            self.materialise_retained_binding(name);
        }
        self.retire_import_tree_snapshot(&node);
    }

    /// Retire one previously-snapshotted import if that exact command token is
    /// still installed. Delete traces run before unlinking, matching C's
    /// imported-command deleteProc ordering and keeping the alias observable to
    /// the callback.
    fn retire_import_tree_snapshot(&mut self, node: &ImportRetirementNode) {
        let key = &node.token.key;
        if let CommandSidecarKey::Visible(name) = key {
            self.materialise_retained_binding(name);
        }
        let still_expected = self.command_token_identity(key).as_ref() == Some(&node.token)
            && self.import_binding_at_sidecar_key(key) == Some(&node.binding);
        if still_expected {
            self.on_command_removed_for(key);
        }

        let Some(live) = self.import_retirement_node_by_generation(node.binding.generation) else {
            return;
        };
        let live_key = &live.token.key;
        if let CommandSidecarKey::Visible(name) = live_key {
            self.materialise_retained_binding(name);
        }

        // C recursively retires one child's complete subtree before advancing
        // to the next ImportRef. The parent is still table-visible throughout
        // its descendants' callbacks; an earlier sibling is gone by the time
        // a later sibling fires.
        for child in self.direct_import_retirement_nodes(&live.token) {
            self.retire_import_tree_snapshot(&child);
        }

        // A child's delete trace can rename/hide/expose this parent token.
        // The generation, not the location captured before recursion, is the
        // stable identity across that callback-bearing phase.
        let Some(live) = self.import_retirement_node_by_generation(node.binding.generation) else {
            return;
        };
        let live_key = &live.token.key;
        if let CommandSidecarKey::Visible(name) = live_key {
            self.materialise_retained_binding(name);
        }
        let still_same_import = self.command_token_identity(live_key).as_ref() == Some(&live.token)
            && self.import_binding_at_sidecar_key(live_key) == Some(&live.binding);
        if !still_same_import {
            return;
        }

        self.invalidate_compiled_command_semantics_for_key(live_key.name());

        if live_key != key {
            // Rename/hide/expose moved any remaining trace sidecars with the
            // token. The original delete trace already fired, so remove only
            // that generation's relocated state without invoking it again.
            self.drop_relocated_command_sidecars(live_key, live.token.generation);
        }

        self.take_command_sidecar_unchecked(live_key);
        self.drop_alias_backref_key(live_key);
    }

    /// Complete the true deletion of a real command identity. Imported aliases
    /// disappear with the source, whereas an atomic same-name replacement uses
    /// [`Self::replace_import_implementations`] and keeps them alive.
    fn retire_real_command(
        &mut self,
        source: &CommandTokenIdentity,
        command: &Command,
    ) -> Option<CommandTokenIdentity> {
        self.retire_command_implementation(source, command, false);
        // Coroutine local-unset traces and TclOO destructors are arbitrary Tcl
        // callbacks. They can rename this exact token before import teardown,
        // or replace/delete it. Follow the generation after that phase so the
        // import graph is selected by identity rather than a stale location.
        let live_source = self.live_command_token(source);
        self.retire_downstream_imports(live_source.as_ref().unwrap_or(source));
        // Imported-command delete traces are callbacks too and can relocate or
        // replace their source. The caller must unlink only this final
        // generation, wherever it now lives.
        self.live_command_token(source)
    }

    /// Complete and unlink one real command generation that is still present
    /// in a command table. Every callback-bearing lifecycle phase re-resolves
    /// the generation; a newer replacement at any visited spelling survives.
    fn retire_registered_real_command(&mut self, source: &CommandTokenIdentity, command: &Command) {
        self.drop_relocated_command_sidecars(&source.key, source.generation);
        let Some(final_token) = self.retire_real_command(source, command) else {
            return;
        };
        self.drop_relocated_command_sidecars(&final_token.key, final_token.generation);
        self.take_command_sidecar_unchecked(&final_token.key);
        self.drop_alias_backref_key(&final_token.key);
    }

    /// Release implementation-owned state for an atomic same-name
    /// replacement while keeping the command token available for the new
    /// implementation and retargeting its imports below.
    fn retire_replaced_real_command(&mut self, source: &CommandTokenIdentity, command: &Command) {
        self.retire_command_implementation(source, command, true);
    }

    /// Single owner for implementation state attached to a real command
    /// token. Every true deletion and atomic replacement reaches this seam, so
    /// coroutine continuations and `TclOO` records cannot survive a less common
    /// namespace/embedder/hidden-table path.
    fn retire_command_implementation(
        &mut self,
        source: &CommandTokenIdentity,
        command: &Command,
        replacing: bool,
    ) {
        if matches!(command, Command::Alias(_) | Command::CrossAlias { .. }) {
            self.command_identity.alias_tokens.retire(source.generation);
        }
        crate::cmd_coro::on_command_deleted(self, &source.key);
        // TclOO state belongs to the command token, so every true command
        // retirement — explicit deletion, namespace teardown, interpreter
        // cleanup, or embedder removal — reaches the same destructor owner.
        // `oo_destroy` is idempotent and its raw table unlink re-enters here
        // only after marking the object destroyed.
        if let Command::Object(object) = command {
            if replacing {
                crate::cmd_oo::oo_command_replaced(self, *object);
            } else {
                crate::cmd_oo::oo_command_deleted(self, *object);
            }
        }
        if let Command::Native(native) = command {
            native.deleted(self);
        }
        if let Command::Ensemble(token) = command {
            self.untrack_namespace_ensemble(token);
            token.mark_deleted();
        }
        if let Command::ChildInterp(child) = command {
            // The naming command owns the child interpreter. Replacement and
            // rename-to-empty retire it at this shared lifecycle seam, after
            // command delete traces have observed the child as still alive.
            if let Some(name) = self.child_name(self.cur, *child) {
                self.children.remove(&name);
            }
            self.retire_interp(*child);
        }
    }

    /// Delete every import token that directly or transitively references
    /// `source`, without retiring the implementation token at `source`.
    fn retire_downstream_imports(&mut self, source: &CommandTokenIdentity) {
        for node in self.direct_import_retirement_nodes(source) {
            self.retire_import_tree_snapshot(&node);
        }
    }

    /// Retarget imports when their source command is renamed.  The command
    /// table stores an import as a cloned dispatcher, whereas C stores the
    /// source command token; rewrite the provenance explicitly so dispatch,
    /// visibility, and `namespace origin` continue to identify the final
    /// builtin under its new name. True deletion does not retarget: it follows
    /// the separate downstream-import retirement path above.
    fn retarget_imports_key(&mut self, old_key: &CommandSidecarKey, new_key: &CommandSidecarKey) {
        for binding in self.imported_commands.values_mut() {
            if binding.origin.key == *old_key {
                binding.origin.key.clone_from(new_key);
            }
        }
        for binding in self.hidden_imported_commands.values_mut() {
            if binding.origin.key == *old_key {
                binding.origin.key.clone_from(new_key);
            }
        }
        for record in self.ns_deferral.retained.values_mut() {
            for binding in record.imported.values_mut() {
                if binding.origin.key == *old_key {
                    binding.origin.key.clone_from(new_key);
                }
            }
        }
    }

    /// Restore a renamed imported command's binding identity and origin edge.
    fn restore_import_binding(&mut self, key: &str, binding: ImportBinding) {
        self.set_visible_import_binding(key, binding);
    }

    /// Restore a renamed builtin's stable registry identity.
    pub(crate) fn restore_builtin_identity(&mut self, key: &str, identity: String) {
        self.set_visible_builtin_identity(key, identity);
    }

    /// Whether the interpreter's release has the object command `key`: a
    /// script's own always exists, an engine-installed one is dated.
    pub(crate) fn release_has_object(&self, key: &str) -> bool {
        let Some(identity) = self.registry_object_roots.get(key) else {
            return true;
        };
        tcl_cmd_core::tcloo_define::command_exists(identity, self.runtime_version)
            && self.profile_admits_registry_builtin(identity)
    }

    /// Record `key` as an engine-installed `TclOO` root object command, so the
    /// release-availability gate treats it like a builtin (see
    /// [`InterpState::registry_object_roots`]).
    pub(crate) fn declare_registry_object_root(&mut self, key: &str) {
        self.declare_registry_object_root_as(key, key);
    }

    /// [`Self::declare_registry_object_root`] with an explicit registry
    /// identity, for a root that has been renamed away from the name the
    /// registry dates it by.
    pub(crate) fn declare_registry_object_root_as(&mut self, key: &str, identity: &str) {
        self.registry_object_roots
            .insert(key.to_owned(), identity.to_owned());
    }

    /// `namespace forget pattern` — remove previously imported commands matching
    /// `pattern` from the current namespace (C `Tcl_ForgetImport`). Only commands
    /// created by `namespace import` are removed; a real command of the same name
    /// is left intact. A simple (unqualified) pattern matches imported commands
    /// in the current namespace by name; a qualified `ns::pat` pattern matches
    /// those whose original command, or else the first link of the import chain,
    /// lives in `ns` under a name that matches `pat`.
    /// Returns `Err` for an unknown namespace in a qualified pattern.
    pub(crate) fn forget_imports(&mut self, pattern: &str) -> Result<(), String> {
        let cur = self.current_ns_id();
        let mut current_imports: Vec<String> = self
            .imported_commands
            .keys()
            .chain(
                self.retained_record_of(cur)
                    .into_iter()
                    .flat_map(|record| record.imported.keys()),
            )
            .filter(|key| {
                self.command_slot(key)
                    .is_some_and(|slot| slot.namespace == cur)
            })
            .cloned()
            .collect();
        current_imports.sort();
        current_imports.dedup();
        let victims: Vec<String> = if tcl_syntax::naming::is_qualified(pattern.as_bytes()) {
            // Qualified pattern: source namespace + simple pattern on the
            // origin. Splitting at the last separator *run* keeps colon-run
            // patterns working (`namespace forget ::src:::im*` forgets from
            // `src`, tclsh8.6-verified; a plain `rsplit_once("::")` would produce
            // `src:` — and panic outright on `:::pat`).
            let pb = pattern.as_bytes();
            let simple = str_slice(tcl_cmd_core::namespace::tail(pb));
            let source = str_slice(tcl_cmd_core::namespace::qualifiers(pb));
            let source_path = if pattern.starts_with("::") {
                tcl_syntax::naming::qualifier_segments_owned(source)
            } else {
                self.namespace_path_from_written(cur, source)
            };
            let Some(src_ns) =
                self.namespace_token_at_path(&source_path, pattern.starts_with("::"))
            else {
                return Err(format!(
                    "unknown namespace in namespace forget pattern \"{pattern}\""
                ));
            };
            current_imports
                .iter()
                .filter(|key| {
                    // C tries the original command first, then the first link
                    // of the chain when the original lives elsewhere.
                    let original =
                        self.ultimate_import_origin(&CommandSidecarKey::visible(key.as_str()));
                    let first_link = self
                        .visible_import_binding(key)
                        .map(|binding| binding.origin.key.clone());
                    [Some(original), first_link]
                        .into_iter()
                        .flatten()
                        .filter_map(|link| match link {
                            CommandSidecarKey::Visible(link) => self.command_slot(&link),
                            CommandSidecarKey::Hidden(_) => None,
                        })
                        .find(|slot| slot.namespace == src_ns)
                        .is_some_and(|slot| tcl_syntax::glob::string_match(simple, &slot.simple))
                })
                .cloned()
                .collect()
        } else {
            // Simple pattern: imported commands in the current namespace whose
            // own name matches.
            current_imports
                .iter()
                .filter(|key| {
                    self.command_slot(key)
                        .is_some_and(|slot| tcl_syntax::glob::string_match(pattern, &slot.simple))
                })
                .cloned()
                .collect()
        };
        if !victims.is_empty() {
            self.on_namespace_event(NamespaceEvent::Forgotten);
        }
        for key in victims {
            self.retire_import_binding(&CommandSidecarKey::visible(key));
        }
        Ok(())
    }

    /// Unlink one ensemble token from its implementation namespace's ordered
    /// ownership list. This is the native counterpart of
    /// `DeleteEnsembleConfig` splicing `EnsembleConfig` from `nsPtr->ensembles`.
    fn untrack_namespace_ensemble(
        &mut self,
        token: &Rc<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>,
    ) {
        self.namespace_ensembles.retain(|_, tokens| {
            tokens.retain(|candidate| {
                candidate
                    .upgrade()
                    .is_some_and(|live| !Rc::ptr_eq(&live, token))
            });
            !tokens.is_empty()
        });
    }

    /// Find the real command-table location currently carrying an ensemble
    /// token. Imported bindings share the same `Rc` and are deliberately
    /// excluded: the namespace list owns the source token, never its imports.
    fn ensemble_lifecycle_key(
        &self,
        token: &Rc<tcl_cmd_core::ensemble::EnsembleToken<EnsembleDef, String>>,
    ) -> Option<CommandSidecarKey> {
        self.commands
            .iter()
            .find_map(|(key, command)| {
                (!self.imported_commands.contains_key(key)
                    && matches!(command, Command::Ensemble(live) if Rc::ptr_eq(live, token)))
                .then(|| CommandSidecarKey::visible(key))
            })
            .or_else(|| {
                self.hidden_commands.iter().find_map(|(key, command)| {
                    (!self.hidden_imported_commands.contains_key(key)
                        && matches!(command, Command::Ensemble(live) if Rc::ptr_eq(live, token)))
                    .then(|| CommandSidecarKey::hidden(key))
                })
            })
    }

    /// Retire one namespace's snapshotted command tokens in the order
    /// `TclTeardownNamespace` took them. Namespace-owned ensembles live in
    /// their own ordered list and are drained separately.
    ///
    /// Each entry is addressed by `(key, generation)`: a callback fired by an
    /// earlier entry may have deleted this one (C's snapshot then holds a
    /// `CMD_DYING` token and `Tcl_DeleteCommandFromToken` returns early) or
    /// replaced it with a distinct token the current snapshot does not name.
    /// Both skip; the next snapshot picks a replacement up.
    ///
    /// Returns how many snapshotted tokens were still current when the loop
    /// reached them, so the caller can stop rather than spin if a pass turns
    /// out to reach nothing at all.
    fn retire_namespace_command_bindings(&mut self, snapshot: &[(String, u64)]) -> usize {
        let mut retired = 0;
        for (key, generation) in snapshot {
            if self.command_identity.generations.get(key) != Some(generation) {
                continue;
            }
            retired += 1;
            // An import merely living inside the deleted namespace is removed
            // at its own hash position and never marks its shared source token
            // dead; a real command traverses the complete source lifecycle, so
            // its delete traces, backrefs and sidecars retire exactly once and
            // cannot attach to a later command at the same name.
            let key = CommandSidecarKey::visible(key);
            if self.imported_commands.contains_key(key.name()) {
                self.retire_import_binding(&key);
            } else {
                self.retire_command_lifecycle_key(&key);
            }
        }
        retired
    }

    /// Drain one namespace's ensemble-token list before that namespace is
    /// marked dying. The vector's back is C's list head. Pop it before firing
    /// the delete callback: a callback-created token is pushed there and is
    /// therefore the next head, ahead of every older token.
    fn retire_namespace_owned_ensembles(&mut self, namespace: NsId) {
        self.adopt_ensemble_of(namespace);
        loop {
            let mut remove_entry = false;
            let token = self
                .namespace_ensembles
                .get_mut(&namespace)
                .and_then(|tokens| {
                    loop {
                        let Some(candidate) = tokens.pop() else {
                            remove_entry = true;
                            break None;
                        };
                        if let Some(token) = candidate.upgrade()
                            && !token.is_deleted()
                        {
                            break Some(token);
                        }
                    }
                });
            if remove_entry {
                self.namespace_ensembles.remove(&namespace);
            }
            let Some(token) = token else {
                break;
            };
            if let Some(key) = self.ensemble_lifecycle_key(&token) {
                self.retire_command_lifecycle_key(&key);
            } else {
                // Defensive parity with a source token that was already
                // unlinked from the command table: it cannot stay live merely
                // because an imported spelling still holds the shared `Rc`.
                token.mark_deleted();
            }
        }
    }

    /// The variables of the namespace `written` that have a value and that
    /// `variable`, or `declared`, declares.
    pub(crate) fn set_variables(
        &self,
        written: &str,
        declared: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        self.namespace_token_for_written(written)
            .and_then(|id| self.var_table(VarTableOwner::Namespace(id)))
            .into_iter()
            .flatten()
            .filter(|(name, id)| {
                self.var_arena
                    .get(**id)
                    .is_some_and(|cell| cell.is_set() && (cell.is_declared() || declared(name)))
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(crate) fn delete_namespace_written(&mut self, written: &str) -> bool {
        if self.is_misplaced_empty_name(written) {
            return false;
        }
        let path = self.namespace_path_from_written(self.current_ns_id(), written);
        self.delete_namespace_path(&path)
    }

    fn delete_namespace_path(&mut self, path: &[String]) -> bool {
        let deleting_root = path.is_empty();
        if !deleting_root && !self.namespaces.contains(path) {
            return false;
        }
        let id = self.ns_intern.get(path).copied().unwrap_or(ROOT_NS);
        self.delete_namespace_token(id, deleting_root);
        true
    }

    /// Destroy one namespace's variable cells in Tcl's trace-visible order.
    ///
    /// `TclDeleteNamespaceVars` removes one old cell, fires its unset traces,
    /// then forcibly purges any same-name value or traces recreated by those
    /// callbacks before selecting the next cell. A callback-created *different*
    /// variable remains in the table and receives its own teardown pass.
    fn teardown_namespace_variables(&mut self, canonical: &str, id: NsId) {
        loop {
            let mut names: Vec<String> = self
                .var_table(VarTableOwner::Namespace(id))
                .into_iter()
                .flat_map(|table| table.keys().cloned())
                .collect();
            names.sort();
            let Some(simple) = names.into_iter().next() else {
                break;
            };
            let binding = VarBinding {
                owner: VarTableOwner::Namespace(id),
                name: simple.clone(),
            };
            let raw = self
                .var_table(binding.owner)
                .and_then(|table| table.get(&simple))
                .copied();
            let written = if canonical.is_empty() {
                format!("::{simple}")
            } else {
                format!("::{canonical}::{simple}")
            };
            if let Some(raw) = raw
                && !matches!(
                    self.var_arena.get(raw).map(crate::vars::VarCell::state),
                    Some(Local::Link(_))
                )
            {
                let resolved = ResolvedVar {
                    binding: binding.clone(),
                    base_id: self.var_arena.resolve(raw),
                    id: self.var_arena.resolve(raw),
                    elem: None,
                };
                let _ = self.unset_resolved(&written, &resolved);
            }

            // An unset callback may have recreated this exact cell and added a
            // new trace. The dying namespace owns both, and C discards them
            // without a second callback before continuing its table walk.
            let recreated = self
                .var_table_mut(binding.owner)
                .and_then(|table| table.remove(&simple));
            if let Some(recreated) = recreated {
                self.purge_variable_cell(recreated);
                self.var_arena.unbind(recreated);
            }
        }
    }

    /// The last of a dying namespace's variables: those the callbacks of its
    /// commands and children set, then the table itself.
    fn finish_namespace_variables(&mut self, canonical: &str, id: NsId) {
        self.teardown_namespace_variables(canonical, id);
        if id != ROOT_NS {
            self.ns_vars.remove(&id);
        }
    }

    /// Tear down one exact namespace token in Tcl's recursive order. C drains
    /// `nsPtr->ensembles` while the token is live, marks this namespace dying,
    /// tears down this token's commands and state, and only then recursively
    /// invokes `Tcl_DeleteNamespace` for each child. In particular, deleting a
    /// parent must not bulk-mark descendants dead before their own ensemble
    /// callbacks run.
    fn delete_namespace_token(&mut self, id: NsId, deleting_root: bool) {
        self.on_namespace_event(NamespaceEvent::Deleted);
        let path = self.ns_path(id);
        let canonical = path.join("::");
        // C's early delete procedure: an object goes ahead of its namespace.
        crate::cmd_oo::oo_namespace_deleting(self, &canonical);
        if !deleting_root && self.ns_intern.get(&path) != Some(&id) {
            return;
        }
        // `Tcl_CreateEnsemble` pushes a new config at the live list head. Pop
        // and retire one head at a time so an ensemble created by that head's
        // delete callback is visited next, ahead of every older token.
        self.retire_namespace_owned_ensembles(id);

        // A frame is still running in this token: unpublish it now and keep
        // everything else for that frame (C's `activationCount` branch).
        if !deleting_root && self.defer_namespace_token(id) {
            return;
        }

        // `TclTeardownNamespace` makes only this exact token non-existent. Its
        // commands remain table-visible while their delete callbacks run, and
        // existing child namespace tokens remain live until recursion reaches
        // each child.
        self.ns_deferral.dying.insert(id);
        if id != ROOT_NS {
            self.dead_namespaces.insert(id);
        }
        if !deleting_root {
            self.namespaces.remove(&path);
            let mut parent_path = path.clone();
            let tail = parent_path.pop().expect("non-root namespace has a tail");
            let parent = self.ns_intern.get(&parent_path).copied().unwrap_or(ROOT_NS);
            if self.ns_children.get(&(parent, tail.clone())) == Some(&id) {
                self.ns_children.remove(&(parent, tail.clone()));
            }
            if let Some(order) = self.ns_child_order.get_mut(&parent) {
                order.remove(tail.as_bytes());
            }
        }

        // Before 9.0 a command lookup skips a dying namespace of the path.
        if self.runtime_version() < tcl_dialect::TclVersion::V9_0
            && self.unlink_namespace_path_token(id)
        {
            self.invalidate_compiled_command_semantics();
        }

        // Tcl destroys the variable table before the command table. Variable
        // unset callbacks see this namespace as dying but can still address
        // its cells; each cell is removed separately so later variables remain
        // visible until their own turn.
        self.teardown_namespace_variables(&canonical, id);

        // Delete this namespace's command table to a fixed point. A command
        // callback may replace the dying command or install another owned
        // ensemble; recomputing after every lifecycle pass matches C's live
        // table/list traversal without an unordered subtree snapshot.
        loop {
            self.retire_namespace_owned_ensembles(id);
            // `Tcl_FirstHashEntry` order, not the flat map's iteration order:
            // the delete traces of a namespace's commands fire in the retained
            // bucket order of the table they lived in.
            let frontier = self.command_table_hash_order(id);
            if frontier.is_empty() {
                break;
            }
            if self.retire_namespace_command_bindings(&frontier) == 0 {
                // A fresh snapshot always names at least one current token, so
                // this is unreachable; stop rather than spin if the generation
                // map ever disagrees with the order owner.
                break;
            }
        }

        // Drop this token's path/unknown state and remove it from every other
        // live path before child teardown, mirroring `UnlinkNsPath`.
        let path_mutated = self.unlink_namespace_path_token(id);
        self.ns_unknowns.remove(&id);
        if path_mutated {
            self.invalidate_compiled_command_semantics();
        }

        // Parent commands have finished while children were still live. Now
        // each child gets its own full ensemble-before-dying lifecycle.
        self.ns_deferral.deleting_children.insert(id);
        let children = self.child_namespace_ids_hash_order(id);
        for child in children {
            if self.namespaces.contains(&self.ns_path(child)) {
                self.delete_namespace_token(child, false);
            }
        }
        self.ns_deferral.deleting_children.remove(&id);
        self.finish_namespace_variables(&canonical, id);

        self.ns_exports.remove(&id);
        self.ns_child_order.remove(&id);
        self.ns_command_order.remove(&id);
        if deleting_root {
            self.ns_intern.insert(Vec::new(), ROOT_NS);
            self.ns_children.clear();
            self.ns_child_order = root_hash_order();
            self.ns_command_order = root_hash_order();
        } else if self.ns_intern.get(&path) == Some(&id) {
            self.ns_intern.remove(&path);
        }
        self.ns_deferral.dying.remove(&id);
    }

    // Deferred teardown: retaining a token for its live frames.

    /// Whether a call frame is running in the namespace token.
    fn namespace_token_is_active(&self, id: NsId) -> bool {
        self.ns_deferral
            .counts
            .get(&id)
            .is_some_and(|count| *count > 0)
    }

    /// C's `activationCount > (nsPtr == globalNsPtr)` branch: move the token's
    /// whole subtree out of the live tables into a record only its frames can
    /// reach, unpublish its name, and return. Reports whether the teardown was
    /// deferred.
    fn defer_namespace_token(&mut self, id: NsId) -> bool {
        if !self.namespace_token_is_active(id) {
            return false;
        }
        let canonical = self.ns_path(id);
        let names: Vec<NamespacePath> = self
            .namespaces
            .iter()
            .filter(|name| name.starts_with(&canonical))
            .cloned()
            .collect();
        let mut record = RetainedNamespace::new(id);
        for name in &names {
            let member = self
                .ns_intern
                .remove(name)
                .unwrap_or_else(|| self.intern_ns_path(name.clone()));
            record.subtree.insert(name.clone(), member);
            self.ns_deferral.owners.insert(member, id);
            self.namespaces.remove(name);
            if let (Some(parent), Some(tail)) = (
                self.ns_parents.get(member.0 as usize).copied().flatten(),
                name.last(),
            ) && self.ns_children.get(&(parent, tail.clone())) == Some(&member)
            {
                self.ns_children.remove(&(parent, tail.clone()));
            }
            if let Some(order) = self.ns_command_order.remove(&member) {
                record.command_orders.insert(member, order);
            }
            if let Some(order) = self.ns_child_order.remove(&member) {
                record.child_orders.insert(member, order);
            }
            if let Some(exports) = self.ns_exports.remove(&member) {
                record.exports.insert(member, exports);
            }
            if let Some(path) = self.ns_paths.remove(&member) {
                record.paths.insert(member, path);
            }
            // `Tcl_DeleteNamespace` frees `unknownHandlerPtr` before it looks
            // at the activation count, so a retained token has no handler of
            // its own (tclsh 9.0.4 and 8.6.16: an unresolvable command in the
            // retained frame reaches the interpreter default, not the handler
            // the namespace had). A handler installed *after* deferral belongs
            // to the retained token and is kept in the record.
            self.ns_unknowns.remove(&member);
        }
        let keys: Vec<String> = self
            .commands
            .keys()
            .filter(|key| {
                self.command_slot(key).is_some_and(|slot| {
                    record
                        .subtree
                        .values()
                        .any(|namespace| *namespace == slot.namespace)
                })
            })
            .cloned()
            .collect();
        for key in keys {
            if let Some(command) = self.commands.remove(&key) {
                record.commands.insert(key.clone(), command);
            }
            if let Some(generation) = self.command_identity.generations.remove(&key) {
                record.generations.insert(key.clone(), generation);
            }
            if let Some(binding) = self.imported_commands.remove(&key) {
                record.imported.insert(key.clone(), binding);
            }
            if let Some(identity) = self.builtin_identities.remove(&key) {
                record.builtin_identities.insert(key, identity);
            }
        }
        // The parent edge goes at once — the spelling is free for a wholly
        // separate token straight away (C nulls `parentPtr`).
        let mut parent_path = canonical;
        let tail = parent_path.pop().expect("deferred namespace has a tail");
        let parent = self.ns_intern.get(&parent_path).copied().unwrap_or(ROOT_NS);
        if let Some(order) = self.ns_child_order.get_mut(&parent) {
            order.remove(tail.as_bytes());
        }
        self.dead_namespaces.insert(id);
        self.ns_deferral.retained.insert(id, record);
        // A suspended coroutine whose command is owned by this token forms a
        // lifecycle cycle: its parked frame retains the namespace, while the
        // namespace owns the command that releases that frame. Tcl breaks the
        // cycle while deferring the namespace. Route those commands through
        // the same real-command lifecycle as every other deletion so parked
        // unset traces and nested implementation state are not skipped.
        let coroutine_keys: Vec<String> = self
            .ns_deferral
            .retained
            .get(&id)
            .into_iter()
            .flat_map(|record| record.commands.keys())
            .filter(|key| crate::cmd_coro::is_coroutine(self, key))
            .cloned()
            .collect();
        for key in coroutine_keys {
            self.materialise_retained_binding(&key);
            self.retire_command_lifecycle_key(&CommandSidecarKey::visible(key));
        }
        self.bump_cmd_epoch();
        true
    }

    /// The command bound at an already-resolved structured slot. Namespace
    /// path resolution can select a retained target even when the caller is
    /// live; the slot, not the written spelling or caller, selects its table.
    fn command_at_resolved_key(&self, _written: &str, key: &str) -> Option<Command> {
        self.visible_command_at_key(key).cloned()
    }

    /// Tear down a token whose deletion waited for its last frame. C simply
    /// calls `Tcl_DeleteNamespace` again; the VM's tables moved into the record
    /// when the token was retained, so the same teardown runs over the record —
    /// commands in `Tcl_FirstHashEntry` order to a fixed point, then variables,
    /// then each child in child-table order.
    fn delete_retained_namespace(&mut self, id: NsId) {
        let Some(mut record) = self.ns_deferral.retained.remove(&id) else {
            return;
        };
        self.bump_cmd_epoch();
        let root = record.root;
        self.delete_retained_token(&mut record, root);
        for member in record.subtree.values() {
            self.ns_deferral.owners.remove(member);
            self.dead_namespaces.insert(*member);
        }
    }

    /// One retained token's teardown, mirroring [`Self::delete_namespace_token`]
    /// over the record's tables.
    fn delete_retained_token(&mut self, record: &mut RetainedNamespace, id: NsId) {
        // Variable tables remain attached to their stable namespace tokens,
        // so this final teardown cannot touch a same-spelled live recreation.
        let canonical = self.ns_name(id);
        self.ns_deferral.dying.insert(id);
        self.teardown_namespace_variables(&canonical, id);
        loop {
            let frontier = self.retained_command_hash_order(record, id);
            if frontier.is_empty() {
                break;
            }
            let mut retired = 0;
            for (key, generation) in frontier {
                if record.generations.get(&key) != Some(&generation) {
                    continue;
                }
                retired += 1;
                self.retire_retained_command(record, &key);
            }
            if retired == 0 {
                break;
            }
        }
        let path_mutated = Self::unlink_namespace_path_table(&mut record.paths, id)
            | self.unlink_namespace_path_token(id);
        record.unknowns.remove(&id);
        if path_mutated {
            self.invalidate_compiled_command_semantics();
        }
        let children = retained_children_of(record, id, &self.ns_parents, &self.ns_arena);
        for child in children {
            self.delete_retained_token(record, child);
        }
        self.finish_namespace_variables(&canonical, id);
        record.exports.remove(&id);
        record.child_orders.remove(&id);
        record.command_orders.remove(&id);
        self.ns_deferral.dying.remove(&id);
    }

    /// Retire one retained command token. The shared lifecycle
    /// (`Tcl_DeleteCommandFromToken`: delete traces while the entry is still in
    /// the table, then its imports depth-first) addresses a command by key, so
    /// the token is spliced into the live table for the duration of its own
    /// deletion and whatever it displaced — a recreation's binding at the same
    /// spelling — is put back afterwards.
    fn retire_retained_command(&mut self, record: &mut RetainedNamespace, key: &str) {
        let Some(command) = record.commands.remove(key) else {
            return;
        };
        let generation = record.generations.remove(key);
        let imported = record.imported.remove(key);
        let identity = record.builtin_identities.remove(key);
        let Some(slot) = self.command_slot(key).cloned() else {
            return;
        };
        let tail = slot.simple;
        if let Some(order) = record.command_orders.get_mut(&slot.namespace) {
            order.remove(tail.as_bytes());
        }
        let displaced_command = self.commands.insert(key.to_owned(), command);
        let displaced_generation =
            generation.and_then(|g| self.command_identity.generations.insert(key.to_owned(), g));
        let displaced_import = imported
            .clone()
            .and_then(|b| self.imported_commands.insert(key.to_owned(), b));
        let displaced_identity =
            identity.and_then(|i| self.builtin_identities.insert(key.to_owned(), i));
        let sidecar = CommandSidecarKey::visible(key);
        if imported.is_some() {
            self.retire_import_binding(&sidecar);
        } else {
            self.retire_command_lifecycle_key(&sidecar);
        }
        self.commands.remove(key);
        self.command_identity.generations.remove(key);
        self.imported_commands.remove(key);
        self.builtin_identities.remove(key);
        if let Some(command) = displaced_command {
            self.commands.insert(key.to_owned(), command);
        }
        if let Some(generation) = displaced_generation {
            self.command_identity
                .generations
                .insert(key.to_owned(), generation);
        }
        if let Some(binding) = displaced_import {
            self.imported_commands.insert(key.to_owned(), binding);
        }
        if let Some(identity) = displaced_identity {
            self.builtin_identities.insert(key.to_owned(), identity);
        }
    }

    /// The direct command (or proc) members of a retained token, for the
    /// introspection a frame still holding it can reach. `None` when `ns` is
    /// not retained.
    fn retained_names_directly_in(&self, ns: NsId, procs_only: bool) -> Option<Vec<String>> {
        let record = self.retained_record_of(ns)?;
        Some(
            record
                .commands
                .iter()
                .filter(|(key, command)| {
                    self.builtin_command_visible_for_surface(self.command_display_key(key), command)
                })
                .filter(|(_, command)| !procs_only || matches!(command, Command::Proc(_)))
                .filter_map(|(key, _)| {
                    self.command_slot(key)
                        .filter(|slot| slot.namespace == ns)
                        .map(|slot| slot.simple.clone())
                })
                .collect(),
        )
    }

    fn child_namespace_ids(&self, parent: NsId) -> Vec<NsId> {
        let mut children: Vec<NsId> = self
            .ns_children
            .iter()
            .filter_map(|((owner, _), id)| (*owner == parent).then_some(*id))
            .collect();
        children.sort_by_key(|id| id.0);
        children
    }

    fn child_namespace_ids_hash_order(&self, parent: NsId) -> Vec<NsId> {
        self.ns_child_order.get(&parent).map_or_default(|order| {
            order
                .keys()
                .into_iter()
                .filter_map(|tail| {
                    let tail = core::str::from_utf8(tail).ok()?;
                    self.ns_children.get(&(parent, tail.to_owned())).copied()
                })
                .collect()
        })
    }

    /// Record a provided package version.
    pub(crate) fn provide_package(&mut self, name: &str, version: &str) {
        self.package_state
            .packages
            .insert(name.to_string(), version.to_string());
    }

    /// Withdraw a package's provided version (`package forget`, and the
    /// release re-pin that replaces the core's own pre-provided entries).
    pub(crate) fn forget_package(&mut self, name: &str) {
        self.package_state.packages.remove(name);
    }

    /// The provided version of a package, if any.
    pub(crate) fn package_version(&self, name: &str) -> Option<&str> {
        self.package_state.packages.get(name).map(String::as_str)
    }

    pub(crate) fn provide_core_package(&mut self, core: tcl_dialect::CorePackage) {
        self.provide_package(core.name, core.version);
        if let Some(script) = core.ifneeded_script() {
            let release = self.runtime_version();
            self.package_state
                .package_ifneeded
                .entry(core.name.to_owned())
                .or_default()
                .register_bootstrap(
                    core.version,
                    PackageLoader {
                        script: script.to_owned(),
                        index: None,
                    },
                    release,
                );
        }
    }

    /// Names of all provided packages.
    pub(crate) fn package_names(&self) -> Vec<String> {
        self.package_state
            .packages
            .keys()
            .chain(self.package_state.package_ifneeded.keys())
            .cloned()
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect()
    }

    /// Register a loader, remembering the current `info script` as the file
    /// that registered it.
    pub(crate) fn set_package_ifneeded(&mut self, name: &str, version: &str, script: &str) {
        let current_script = self.current_script();
        let path = current_script.to_str();
        let index = (!path.is_empty()).then(|| path.to_string());
        let release = self.runtime_version();
        self.package_state
            .package_ifneeded
            .entry(name.to_owned())
            .or_default()
            .register(
                version,
                PackageLoader {
                    script: script.to_owned(),
                    index,
                },
                release,
            );
    }

    pub(crate) fn package_ifneeded(&self, name: &str, version: &str) -> Option<&str> {
        self.package_ifneeded_loader(name, version)
            .map(|loader| loader.script.as_str())
    }

    /// The selected loader's script and registering file.
    pub(crate) fn package_ifneeded_with_index(
        &self,
        name: &str,
        version: &str,
    ) -> Option<(&str, Option<&str>)> {
        self.package_ifneeded_loader(name, version)
            .map(|loader| (loader.script.as_str(), loader.index.as_deref()))
    }

    fn package_ifneeded_loader(&self, name: &str, version: &str) -> Option<&PackageLoader> {
        self.package_state
            .package_ifneeded
            .get(name)
            .and_then(|versions| versions.get(version, self.runtime_version()))
    }

    /// Record a file read for the innermost running loader's package, as C's
    /// `TclPkgFileSeen` does. Outside a loader nothing is recorded.
    pub(crate) fn note_package_file(&mut self, path: &str) {
        let state = &mut self.package_state;
        if let Some((_, owner)) = state.package_file_owners.last() {
            state
                .package_files
                .entry(owner.clone())
                .or_default()
                .push(path.to_owned());
        }
    }

    /// The files recorded for a package (`package files`).
    pub(crate) fn package_files(&self, name: &str) -> &[String] {
        self.package_state
            .package_files
            .get(name)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn package_ifneeded_versions(&self, name: &str) -> Vec<&str> {
        self.package_state
            .package_ifneeded
            .get(name)
            .map_or_default(|versions| versions.iter().map(|(version, _)| version).collect())
    }

    /// The selected loader version for a package currently being evaluated.
    pub(crate) fn package_loading_version(&self, name: &str) -> Option<&str> {
        self.package_state
            .package_loading
            .iter()
            .rev()
            .find_map(|(_, loading_name, version)| {
                (loading_name == name).then_some(version.as_str())
            })
    }

    /// Mark a selected `package ifneeded` loader as active.
    pub(crate) fn begin_package_loading(&mut self, name: &str, version: &str) -> PackageLoadToken {
        let state = &mut self.package_state;
        let token = PackageLoadToken(state.next_loading_token);
        state.next_loading_token += 1;
        state
            .package_loading
            .push((token, name.to_owned(), version.to_owned()));
        state.package_file_owners.push((token, name.to_owned()));
        token
    }

    /// Unmark a selected loader after every completion path. A `package
    /// forget` inside a loader can remove this entry before the loader returns,
    /// so cleanup is deliberately tolerant of an already-removed marker.
    pub(crate) fn end_package_loading(&mut self, token: PackageLoadToken) {
        self.package_state
            .package_loading
            .retain(|(loading, _, _)| *loading != token);
        self.package_state
            .package_file_owners
            .retain(|(owner, _)| *owner != token);
    }

    /// Record that the library `prefix` is loaded into this interpreter, from
    /// `file_name`. A prefix is listed once, under the file it was first loaded
    /// from.
    pub(crate) fn note_library_loaded(&mut self, file_name: &str, prefix: &str) {
        let libraries = &mut self.package_state.loaded_libraries;
        if !libraries.iter().any(|(_, loaded)| loaded == prefix) {
            libraries.push((file_name.to_owned(), prefix.to_owned()));
        }
    }

    /// The libraries loaded into this interpreter, `(file name, prefix)`.
    pub(crate) fn loaded_libraries(&self) -> &[(String, String)] {
        &self.package_state.loaded_libraries
    }

    pub(crate) fn forget_package_completely(&mut self, name: &str) {
        self.package_state.packages.remove(name);
        self.package_state.package_ifneeded.remove(name);
        self.package_state.package_files.remove(name);
        self.package_state
            .package_loading
            .retain(|(_, loading_name, _)| loading_name != name);
    }

    pub(crate) fn set_package_unknown(&mut self, script: Option<String>) {
        self.package_unknown = script;
    }

    pub(crate) fn package_unknown(&self) -> Option<&str> {
        self.package_unknown.as_deref()
    }

    pub(crate) fn package_prefer(&self) -> PackagePrefer {
        self.package_prefer
    }

    /// Raise the package selection policy to `latest`. Tcl deliberately does
    /// not provide the inverse transition: `package prefer stable` is a no-op
    /// after this latch has been raised.
    pub(crate) fn prefer_latest_packages(&mut self) {
        self.package_prefer = PackagePrefer::Latest;
    }

    // Variable traces (`trace add|remove|info variable`)

    /// Resolve the stable variable cell reached by `name`. This is the identity owner
    /// for trace storage, firing, re-entrancy and destructive lifecycle paths.
    fn trace_cell(&self, name: &str) -> Option<VarTraceCell> {
        let lookup = self.trace_qualify(name);
        let resolved = self.resolve_var_from(&lookup, self.current_level())?;
        self.trace_cell_from_resolved(&resolved)
    }

    fn trace_cell_from_resolved(&self, resolved: &ResolvedVar) -> Option<VarTraceCell> {
        if let Some(elem) = &resolved.elem {
            resolved.base_id?;
            return Some(VarTraceCell {
                id: resolved.id,
                array: resolved.base_id,
                elem: Some(elem.clone()),
            });
        }
        let id = resolved.id?;
        let parent = self
            .var_arena
            .element_parent(id)
            .map(|(array, key)| (array, key.to_owned()));
        Some(VarTraceCell {
            id: Some(id),
            array: parent.as_ref().map(|(array, _)| *array),
            elem: parent.map(|(_, key)| key),
        })
    }

    /// Resolve a bare variable name to its namespace-qualified form when the
    /// current scope is a `namespace eval` body, matching how `set`/`variable`
    /// bind a namespace variable. Unlike [`Self::ns_var_fallback`] this does not
    /// require the variable to already exist — `trace add variable foo …` at
    /// namespace-script level targets `::ns::foo` even before it is created, so
    /// the key matches the resolved name a later read inside a proc produces.
    fn trace_qualify(&self, name: &str) -> String {
        if name.contains("::") || !self.in_ns_script() {
            return name.to_string();
        }
        let cur = self.current_ns();
        if cur.is_empty() {
            return name.to_string();
        }
        // A genuine local in the namespace-eval frame shadows the namespace var.
        if self
            .frames
            .last()
            .is_some_and(|f| f.locals.contains_key(name))
        {
            return name.to_string();
        }
        let qualified = format!("{cur}::{name}");
        // Under the 8.x fallback the bare name resolves to the GLOBAL
        // variable, so the trace must be keyed on the global — keying it on
        // `ns::name` here would make a write through the fallback silently
        // miss the global's trace.  Shares one predicate with
        // `locate`, so the two cannot drift.
        if self.ns_fallback_targets_global(&qualified, name) {
            return name.to_string();
        }
        format!("::{qualified}")
    }

    /// Does the Tcl 8.x namespace-scope fallback send bare `name` (whose
    /// namespace-qualified spelling is `qualified`) to the **global**
    /// variable?
    ///
    /// True only under an 8.x runtime, when the namespace has no such variable
    /// but the global namespace does.  The single definition of the rule —
    /// [`Self::locate`] applies it to resolve an access, `trace_qualify`
    /// applies it to key a trace, and they must agree or a trace fires on the
    /// wrong variable.
    fn ns_fallback_targets_global(&self, qualified: &str, name: &str) -> bool {
        let qualified = qualified.strip_prefix("::").unwrap_or(qualified);
        let simple = tcl_syntax::naming::key_tail(qualified).to_owned();
        let mut parent = tcl_syntax::naming::key_segments(qualified);
        if !simple.is_empty() {
            parent.pop();
        }
        let namespace_has = self
            .namespace_var_token(self.current_level(), &parent, false)
            .and_then(|id| self.var_table(VarTableOwner::Namespace(id)))
            .is_some_and(|table| table.contains_key(&simple));
        let global_has = self
            .var_table(VarTableOwner::Namespace(ROOT_NS))
            .is_some_and(|table| table.contains_key(name));
        self.ns_var_global_fallback() && !namespace_has && global_has
    }

    /// Register a `trace add variable` callback. `old_style` marks the
    /// deprecated `trace variable` spelling (see [`VarTrace::old_style`]).
    pub(crate) fn add_var_trace(
        &mut self,
        name: &str,
        ops: Vec<String>,
        command: String,
        old_style: bool,
    ) {
        if self.trace_cell(name).is_none() {
            let _ = self.ensure_trace_variable(name);
        }
        let Some(key) = self.trace_cell(name).and_then(|cell| cell.id) else {
            return;
        };
        self.push_var_trace(key, ops, VarTraceCallback::Script { command, old_style });
    }

    fn push_var_trace(&mut self, key: VarId, ops: Vec<String>, callback: VarTraceCallback) {
        self.var_trace_book.next_id += 1;
        let id = self.var_trace_book.next_id;
        if !self.var_traces.contains_key(&key) {
            self.var_arena.pin(key);
        }
        self.var_traces
            .entry(key)
            .or_default()
            .push(VarTrace { id, ops, callback });
        self.invalidate_guard_domain(GuardDomain::VariableTrace);
    }

    /// Hook the global `env` array to the host environment, as C's
    /// `TclSetupEnv` does for every interpreter it creates: one array-level
    /// read/write/unset/array trace ([`VarTraceCallback::HostEnv`]).
    fn install_env_hook(&mut self) {
        let Some(id) = self
            .resolve_var_from("::env", self.current_level())
            .and_then(|resolved| resolved.id)
        else {
            return;
        };
        self.var_trace_book.next_id += 1;
        let trace = VarTrace {
            id: self.var_trace_book.next_id,
            ops: ["read", "write", "unset", "array"]
                .map(str::to_owned)
                .to_vec(),
            callback: VarTraceCallback::HostEnv,
        };
        if !self.var_traces.contains_key(&id) {
            self.var_arena.pin(id);
        }
        self.var_traces.entry(id).or_default().insert(0, trace);
        self.var_trace_book.env_hook = Some(id);
        self.var_trace_book.native_hook_aliased = false;
        self.invalidate_guard_domain(GuardDomain::VariableTrace);
    }

    /// Trace the global variable `name` for a `vwait`, as `Tcl_VwaitObjCmd`
    /// does. The flag is set once the variable is written or unset.
    pub(crate) fn watch_variable(
        &mut self,
        name: &str,
    ) -> Result<VariableWatch, Completion<Value>> {
        let global = if name.starts_with("::") {
            name.to_owned()
        } else {
            format!("::{name}")
        };
        if self.trace_cell(&global).and_then(|cell| cell.id).is_none() {
            self.ensure_trace_variable_as(name, &global)?;
        }
        let changed = Rc::new(Cell::new(false));
        let cell = self.trace_cell(&global).and_then(|cell| cell.id);
        let Some(cell) = cell else {
            return Ok(VariableWatch { cell, changed });
        };
        let tail = variable_tail(&global);
        self.var_trace_book.wait_aliased |= self.links_rename(cell, tail);
        self.var_trace_book.waits.push((cell, tail.to_owned()));
        self.push_var_trace(
            cell,
            ["write", "unset"].map(str::to_owned).to_vec(),
            VarTraceCallback::Wait(Rc::clone(&changed)),
        );
        Ok(VariableWatch {
            cell: Some(cell),
            changed,
        })
    }

    /// Take a `vwait`'s trace off again.
    pub(crate) fn unwatch_variable(&mut self, watch: &VariableWatch) {
        let Some(cell) = watch.cell else {
            return;
        };
        self.unlink_var_trace(cell, |trace| {
            matches!(&trace.callback, VarTraceCallback::Wait(flag) if Rc::ptr_eq(flag, &watch.changed))
        });
        let book = &mut self.var_trace_book;
        if let Some(index) = book.waits.iter().rposition(|(waited, _)| *waited == cell) {
            book.waits.remove(index);
        }
        book.wait_aliased &= !book.waits.is_empty();
    }

    /// Whether a link not called `tail` may reach `cell`, its array or one of
    /// its elements. A suspended coroutine's links are out of sight, so this
    /// compares the number of links with those found under the plain name.
    fn links_rename(&self, cell: VarId, tail: &str) -> bool {
        let array = self.var_arena.element_parent(cell).map(|(array, _)| array);
        let variable = array.unwrap_or(cell);
        let plain: Vec<VarId> = self
            .frames
            .iter()
            .map(|frame| &frame.locals)
            .chain(self.ns_vars.values())
            .filter_map(|table| table.get(tail).copied())
            .filter(|id| self.var_arena.link_target(*id) == Some(variable))
            .collect();
        let elements = match self.var_arena.get(cell).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => Some(elements.values()),
            _ => None,
        };
        self.var_arena.link_refs(variable) > plain.len() as u64
            || plain
                .iter()
                .chain(array.is_some().then_some(&cell))
                .chain(elements.into_iter().flatten())
                .any(|id| self.var_arena.has_link_refs(*id))
    }

    /// Whether an access to `other` can run a trace on `cell`.
    fn shares_traces(&self, cell: VarId, other: VarId) -> bool {
        let array_of = |id| self.var_arena.element_parent(id).map(|(array, _)| array);
        cell == other || array_of(other) == Some(cell) || array_of(cell) == Some(other)
    }

    /// Whether no script has a variable trace: the only ones are the native
    /// hooks (`env`'s and `tcl_precision`'s) and those of running `vwait`s.
    fn only_native_hooks(&self) -> bool {
        self.var_traces
            .values()
            .all(|list| !list.iter().any(VarTrace::is_script))
    }

    /// Whether an access to `name` can reach a variable trace at all, the
    /// shortcut every access takes before resolving trace cells. While the
    /// host-environment hook is the only trace, an access reaches it only
    /// through a name whose tail is `env` (`env`, `::env(X)`, a `global env`
    /// link) or through a link made under another name, which
    /// [`Self::note_native_hook_link`] records; ordinary variables keep the
    /// untraced fast path.
    pub(crate) fn var_trace_may_fire(&self, name: &str) -> bool {
        if self.var_traces.is_empty() {
            return false;
        }
        let book = &self.var_trace_book;
        names_hooked_global(name)
            || book.native_hook_aliased
            || book.wait_aliased
            || book
                .waits
                .iter()
                .any(|(_, tail)| tail == variable_tail(name))
            || !self.only_native_hooks()
    }

    /// Record a link to a hooked cell, or an element of the hooked `env`
    /// array, made under a name the spelling check in
    /// [`Self::var_trace_may_fire`] would not recognise.
    fn note_native_hook_link(&mut self, binding: &VarBinding, target: VarId) {
        if !self.var_trace_book.waits.is_empty()
            && let Some(target) = self.var_arena.resolve(target)
            && self
                .var_trace_book
                .waits
                .iter()
                .any(|(cell, tail)| *tail != binding.name && self.shares_traces(*cell, target))
        {
            self.var_trace_book.wait_aliased = true;
        }
        if self.var_trace_book.native_hook_aliased || names_hooked_global(&binding.name) {
            return;
        }
        let Some(target) = self.var_arena.resolve(target) else {
            return;
        };
        let env = self.var_trace_book.env_hook;
        self.var_trace_book.native_hook_aliased = Some(target) == env
            || Some(target) == self.var_trace_book.precision_hook
            || self
                .var_arena
                .element_parent(target)
                .is_some_and(|(array, _)| Some(array) == env);
    }

    /// Put [`VarTraceCallback::Precision`] on the global `tcl_precision`, as
    /// `Tcl_CreateInterp` does on a release that has the variable
    /// ([`tcl_dialect::NumberSyntax::precision_variable`]), and as
    /// `TclPrecTraceProc` does again when the variable is unset. The
    /// variable stays undefined until a read creates it. On a release
    /// without it, a variable left by an earlier pin goes.
    fn install_precision_hook(&mut self) {
        let Some(name) = self.runtime_version.number_syntax().precision_variable() else {
            if self.var_trace_book.precision_hook.take().is_some() {
                self.unset_global_raw("::tcl_precision");
            }
            return;
        };
        let name = format!("::{name}");
        if self.trace_cell(&name).is_none() {
            let _ = self.ensure_trace_variable(&name);
        }
        let Some(id) = self.trace_cell(&name).and_then(|cell| cell.id) else {
            return;
        };
        let existing = self.var_traces.get(&id);
        if existing.is_some_and(|list| {
            list.iter()
                .any(|t| matches!(t.callback, VarTraceCallback::Precision))
        }) {
            return;
        }
        if existing.is_none() {
            self.var_arena.pin(id);
        }
        self.var_trace_book.next_id += 1;
        let trace = VarTrace {
            id: self.var_trace_book.next_id,
            ops: ["read", "write", "unset"].map(str::to_owned).to_vec(),
            callback: VarTraceCallback::Precision,
        };
        self.var_traces.entry(id).or_default().insert(0, trace);
        self.var_trace_book.precision_hook = Some(id);
        self.invalidate_guard_domain(GuardDomain::VariableTrace);
    }

    /// C's `TclPrecTraceProc` (`tclUtil.c`) on the cell `id`: a read stores
    /// the printing precision in the variable, a write validates the new
    /// value and adopts it, and an unset re-installs the trace.
    fn run_precision_hook(&mut self, op: &str, id: Option<VarId>) -> Result<(), String> {
        let current = Value::int(i64::from(self.precision));
        match (op, id) {
            ("unset", _) => self.install_precision_hook(),
            ("read", Some(id)) => {
                let _ = self.var_arena.replace_state(id, Local::Scalar(current));
            }
            ("write", Some(id)) => {
                let refused = if self.is_safe() {
                    "can't modify precision from a safe interpreter"
                } else {
                    let syntax = self.runtime_version.number_syntax();
                    let parsed = self.read_resolved_cell(id).and_then(|value| {
                        tcl_syntax::number::parse_precision(&value.to_str(), syntax)
                    });
                    if let Some(precision) = parsed {
                        self.precision = precision;
                        self.claim_number_grammar();
                        return Ok(());
                    }
                    "improper value for precision"
                };
                let _ = self.var_arena.replace_state(id, Local::Scalar(current));
                return Err(refused.to_owned());
            }
            _ => {}
        }
        Ok(())
    }

    /// C's `EnvTraceProc` (`tclEnv.c`) for the array cell `array`: an
    /// `array` operation re-syncs the whole array from the host; an element
    /// write sets the host variable, an element unset removes it, and an
    /// element read refreshes the element from the host. If the host lacks
    /// the variable, the read fails with `no such variable`, and 9.0 then
    /// removes the element. C stores through the name the access used, so a
    /// read through a link to the element (`by_name` false) changes nothing.
    /// A whole-array unset (`key` `None`) leaves the host alone. Every store into the array here
    /// is raw: no script trace runs and nothing is written back. [`Environ`]
    /// converts between the host's bytes and the array's text.
    ///
    /// Not modelled: 8.4/8.5's re-sync deleting and re-creating the
    /// whole variable (and with it every script trace on it).
    fn run_env_hook(
        &mut self,
        op: &str,
        array: Option<VarId>,
        name: &str,
        key: Option<&str>,
        by_name: bool,
    ) -> Result<(), String> {
        let host = self.host_rc();
        let env = Environ {
            env: host.env(),
            encoding: self.system_encoding(),
            release: self.runtime_version,
        };
        if op == "array" {
            if let Some(array) = array {
                self.resync_env_array(array, &env);
            }
            return Ok(());
        }
        let Some(key) = key else {
            return Ok(());
        };
        let host_key = TclText::from(key);
        match op {
            "write" => {
                if let Some(value) = array.and_then(|array| self.read_resolved_elem(array, key)) {
                    env.set(&host_key, &value.to_text())?;
                }
            }
            "read" => {
                let Some(value) = env.get(&host_key) else {
                    if by_name
                        && self.runtime_version.failed_env_read_unsets_element()
                        && let Some(array) = array
                        && self.read_resolved_elem(array, key).is_some()
                    {
                        self.remove_elem_raw_at(array, name, key);
                    }
                    return Err("no such variable".to_owned());
                };
                if by_name
                    && let Some(array) = array
                    && self
                        .read_resolved_elem(array, key)
                        .is_none_or(|current| current.to_text() != value)
                {
                    let _ = self.write_elem_raw_at(array, key, Value::text(value));
                }
            }
            "unset" => env.unset(&host_key),
            _ => {}
        }
        Ok(())
    }

    /// `TclSetupEnv`'s in-place re-sync (8.6+): every host variable is
    /// written into the array and every defined element the host lacks is
    /// removed, with no traces and no write-back.
    fn resync_env_array(&mut self, array: VarId, env: &Environ<'_>) {
        let mut host: Vec<(String, TclText)> = env
            .vars()
            .into_iter()
            .map(|(name, value)| (name.to_unicode().to_string(), value))
            .collect();
        host.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let stale: Vec<String> = match self.var_arena.get(array).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements
                .iter()
                .filter(|(key, raw)| {
                    host.binary_search_by(|(name, _)| name.as_str().cmp(key.as_str()))
                        .is_err()
                        && self.var_arena.resolve(**raw).is_some_and(|id| {
                            matches!(
                                self.var_arena.get(id).map(crate::vars::VarCell::state),
                                Some(Local::Scalar(_))
                            )
                        })
                })
                .map(|(key, _)| key.clone())
                .collect(),
            _ => return,
        };
        for key in stale {
            self.remove_elem_raw_at(array, "env", &key);
        }
        for (key, value) in host {
            if self
                .read_resolved_elem(array, &key)
                .is_none_or(|current| current.to_text() != value)
            {
                let _ = self.write_elem_raw_at(array, &key, Value::text(value));
            }
        }
    }

    /// Remove element `key` of the array cell `array` for a re-sync: the
    /// element's own unset traces run and go with it, the array's do not
    /// (C's `Tcl_UnsetVar2` from inside the array's trace, tclsh 8.6 and 9.0).
    fn remove_elem_raw_at(&mut self, array: VarId, name: &str, key: &str) {
        let raw = match self.var_arena.get(array).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.get(key).copied(),
            _ => None,
        };
        let Some(raw) = raw else {
            return;
        };
        let Some(id) = self.var_arena.resolve(raw) else {
            return;
        };
        self.unbind_array_element(array, key, raw, id);
        let cell = VarTraceCell {
            id: Some(id),
            array: Some(array),
            elem: Some(key.to_owned()),
        };
        self.fire_taken_unset(&format!("{name}({key})"), Some(name), cell, false);
    }

    /// Remove one `trace remove variable` callback matching `ops` + `command`.
    /// C walks the trace list head→tail and breaks at the first match, and its
    /// head is the newest registration — so among duplicates the **newest**
    /// goes, which is observable in both the surviving firing order and
    /// `trace info`. Our Vec is oldest-first, hence `rposition`.
    /// The old-style flag is deliberately not part of the match (C masks
    /// `TCL_TRACE_OLD_STYLE` out here), so either spelling removes the other's.
    pub(crate) fn remove_var_trace(&mut self, name: &str, ops: &[String], command: &str) {
        let Some(key) = self.trace_cell(name).and_then(|cell| cell.id) else {
            return;
        };
        self.unlink_var_trace(key, |t| {
            t.ops == ops
                && matches!(&t.callback, VarTraceCallback::Script { command: c, .. } if c == command)
        });
    }

    /// Remove the newest trace of the variable `key` that `is_it` picks.
    fn unlink_var_trace(&mut self, key: VarId, is_it: impl Fn(&VarTrace) -> bool) {
        let mut removed = false;
        let mut emptied = false;
        if let Some(list) = self.var_traces.get_mut(&key) {
            if let Some(index) = list.iter().rposition(is_it) {
                list.remove(index);
                removed = true;
            }
            if list.is_empty() {
                self.var_traces.remove(&key);
                emptied = true;
            }
        }
        if emptied {
            self.var_arena.unpin(key);
            if let Some((parent, element)) = self
                .var_arena
                .element_parent(key)
                .map(|(parent, element)| (parent, element.to_owned()))
            {
                self.discard_undefined_array_shell(parent, &element, key);
            } else {
                self.discard_undefined_variable(key);
            }
        }
        if removed {
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
    }

    /// Register a `trace add command|execution` callback on `name` — which,
    /// unlike a variable trace, must resolve to an existing command
    /// (tclsh-pinned: `unknown command "missing"`).
    pub(crate) fn add_cmd_trace(
        &mut self,
        execution: bool,
        name: &str,
        ops: Vec<String>,
        callback: String,
    ) -> Completion<Value> {
        let Some(key) = self.resolve_command_fqn(self.current_ns(), name) else {
            return crate::command::unknown_command(name);
        };
        let is_step = is_step_capable(&ops);
        // The trace belongs to the token standing at this key now, not to the
        // name (C hangs it off `cmdPtr->tracePtr`) — and inside a rename's
        // callbacks the vacating name reaches the destination's list.
        let key = self.renamed_command_key(CommandSidecarKey::visible(key));
        let token = self
            .command_token_identity(&key)
            .map(|identity| identity.generation);
        let first_execution_trace = execution && !self.command_has_execution_trace(&key);
        let first_step_trace = execution && is_step && !self.step_trace_active();
        let table = if execution {
            &mut self.exec_traces
        } else {
            &mut self.cmd_traces
        };
        table
            .entry(key)
            .or_default()
            .push(Rc::new(CmdTraceEntry::new(ops, callback, token)));
        self.invalidate_guard_domain(GuardDomain::CommandTrace);
        // The first step trace forces trace-visible compilation throughout
        // the interpreter, as Tcl's DONT_COMPILE_CMDS_INLINE does.
        if first_step_trace || first_execution_trace {
            self.bump_trace_deopt_epoch();
        }
        ok(Value::empty())
    }

    /// Remove one command/execution trace matching `ops` + `callback`.
    pub(crate) fn remove_cmd_trace(
        &mut self,
        execution: bool,
        name: &str,
        ops: &[String],
        callback: &str,
    ) -> Completion<Value> {
        let Some(key) = self.resolve_command_fqn(self.current_ns(), name) else {
            return crate::command::unknown_command(name);
        };
        let is_step = is_step_capable(ops);
        let key = self.renamed_command_key(CommandSidecarKey::visible(key));
        let table = if execution {
            &mut self.exec_traces
        } else {
            &mut self.cmd_traces
        };
        let mut removed = false;
        if let Some(list) = table.get_mut(&key) {
            // Newest-first first match, as `remove_var_trace` explains.
            if let Some(index) = list
                .iter()
                .rposition(|t| t.ops == ops && t.callback == callback)
            {
                // Mark before dropping the handle: a firing walk holds its own
                // `Rc` and consults the flag, not the table.
                list[index].untraced.set(true);
                list.remove(index);
                removed = true;
            }
            if list.is_empty() {
                table.remove(&key);
            }
        }
        if removed {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
        let last_execution_trace_removed =
            execution && removed && !self.command_has_execution_trace(&key);
        let last_step_trace_removed = execution && removed && is_step && !self.step_trace_active();
        // Bump only when removal permits a compiled form again. In particular,
        // a step callback can remove itself during argument substitution while
        // other step traces still keep the same dispatch mode in effect.
        if last_step_trace_removed || last_execution_trace_removed {
            self.bump_trace_deopt_epoch();
        }
        ok(Value::empty())
    }

    /// The `{ops callback}` pairs registered on command `name` (newest first),
    /// for `trace info command|execution`.
    pub(crate) fn cmd_trace_entries(&self, execution: bool, name: &str) -> Completion<Value> {
        // C resolves the name with `TCL_LEAVE_ERR_MSG` before reporting
        // (`TraceCommandObjCmd` `tclTrace.c` 9.0.4:661, `TraceExecutionObjCmd`
        // :454), so introspecting a command that does not exist errors with the
        // name as written — unlike `trace info variable`, which answers empty.
        let Some(key) = self.resolve_command_fqn(self.current_ns(), name) else {
            return crate::command::unknown_command(name);
        };
        let table = if execution {
            &self.exec_traces
        } else {
            &self.cmd_traces
        };
        let Some(list) = table.get(&self.renamed_command_key(CommandSidecarKey::visible(key)))
        else {
            return ok(Value::empty());
        };
        ok(Value::list(
            list.iter()
                .rev()
                .map(|t| {
                    Value::list(vec![
                        Value::list(t.ops.iter().map(|o| Value::string(o.clone())).collect()),
                        Value::string(t.callback.clone()),
                    ])
                })
                .collect(),
        ))
    }

    /// Run one **execution** trace callback (`enter`/`leave`/`enterstep`/
    /// `leavestep`) with `args` appended (list-quoted), in the current frame —
    /// C evaluates trace callbacks in the context where the traced operation
    /// occurred.  The entry is disabled while its own callback runs (C's
    /// re-entrancy rule), a nested fire returning ok.
    ///
    /// This is the one callback kind C wraps in `INTERP_TRACE_IN_PROGRESS`
    /// (`TraceExecutionProc`, tclTrace.c 9.0.4:1765), so the callback's own
    /// commands are not step-observed.
    pub(crate) fn run_cmd_trace_callback(
        &mut self,
        entry: &CmdTraceEntry,
        args: &[Value],
    ) -> Completion<Value> {
        // Result and options are owned by the caller's completion. Preserve
        // the live error trace as well, so a successful callback's nested
        // evaluation cannot overwrite the traced command's error metadata.
        self.keeping_error_trace(|vm| {
            let completion = vm.run_trace_callback(entry, args, true);
            let keep = completion.code.is_ok();
            (completion, keep)
        })
    }

    /// Run `work`, then put the error trace back as it was if `work` says so.
    pub(crate) fn keeping_error_trace<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> (T, bool),
    ) -> T {
        let error_info = self.error_info.clone();
        let error_logged = self.error_logged;
        let error_stack = self.error_stack.clone();
        let error_line = self.error_line;
        let (result, keep) = work(self);
        if keep {
            self.error_info = error_info;
            self.error_logged = error_logged;
            self.error_stack = error_stack;
            self.error_line = error_line;
        }
        result
    }

    /// Run one **command** (`rename`/`delete`) trace callback.  C's
    /// `CallCommandTraces` sets no interpreter flag, so — unlike an execution
    /// callback — a command this one dispatches is traced like any other: its
    /// `enter`/`leave` traces fire, and an enclosing step scope steps it.
    /// Re-entering *this* command's own rename/delete traces is suppressed per
    /// command by [`Self::firing_cmd_traces`] instead.
    pub(crate) fn run_command_trace_callback(
        &mut self,
        entry: &CmdTraceEntry,
        args: &[Value],
    ) -> Completion<Value> {
        self.run_trace_callback(entry, args, false)
    }

    /// The shared body of the two above; `interp_trace_in_progress` says
    /// whether this callback kind raises C's interpreter-wide gate.
    fn run_trace_callback(
        &mut self,
        entry: &CmdTraceEntry,
        args: &[Value],
        interp_trace_in_progress: bool,
    ) -> Completion<Value> {
        if entry.firing.get() {
            return ok(Value::empty());
        }
        entry.firing.set(true);
        let mut script = entry.callback.clone();
        for a in args {
            script.push(' ');
            script.push_str(&tcl_syntax::list::list_element(&a.to_str()));
        }
        // Saved/restored, not merely set — a callback can itself be dispatched
        // from inside another callback's evaluation only if re-entrant nesting
        // is legitimate, but the common case is one level; save-restore keeps
        // either correct, and keeps a command callback nested inside an
        // execution one from clearing the gate that one raised.
        let saved = self.trace_in_progress.get();
        self.trace_in_progress
            .set(saved || interp_trace_in_progress);
        // C evaluates the callback with `Tcl_EvalEx`, its commands directly.
        let res = match self.eval_source_directly(&script) {
            Ok(c) => c,
            Err(e) => err(e.message),
        };
        self.trace_in_progress.set(saved);
        entry.firing.set(false);
        res
    }

    /// Fire the `rename`/`delete` command traces held at `key` as
    /// `callback oldName newName op` — names fully qualified (tclsh-pinned:
    /// `::victim ::victim2 rename`; a delete passes `{}` for the new name).
    /// `old_display` is passed rather than derived from `key`: a rename fires
    /// from the destination's list (see [`Self::on_command_renamed_traces`])
    /// but still names the command it is leaving.  Callback errors are ignored
    /// (C: "Any errors in these traces are ignored").
    fn fire_command_traces_for(
        &mut self,
        key: &CommandSidecarKey,
        old_display: &str,
        new_display: &str,
        op: &str,
    ) {
        // C's per-`Command` `CMD_TRACE_ACTIVE`/`CMD_DYING`: a rename/delete of
        // *this* command from inside its own callback does not fire again. A
        // different command's traces still do.
        if self.cmd_traces.is_empty()
            || self.pending.cancellation.is_rewinding()
            || self.firing_cmd_traces.contains(key)
        {
            return;
        }
        let Some(entries) = self.cmd_traces.get(key).cloned() else {
            return;
        };
        self.firing_cmd_traces.push(key.clone());
        // C prepends each new command trace (`Tcl_TraceCommand`, tclTrace.c
        // 9.0.4:1016-1018) and `CallCommandTraces` walks the list head→tail
        // (tclBasic.c:3972-3974), so the newest fires first. Our Vec pushes
        // newest-last.
        for entry in entries.into_iter().rev() {
            if !entry.ops.iter().any(|o| o == op) {
                continue;
            }
            // C's `CallCommandTraces` walks the list hanging off the token it
            // was handed (tclBasic.c 9.0.4:3972-3993) and `Tcl_UntraceCommand`
            // unlinks a record at once, so a trace an earlier callback removed
            // does not fire in this pass — but a callback
            // that re-creates the command under this name only takes the
            // *table* entry over, leaving the dying token's list to finish
            // firing. Hence the per-entry flag rather than a table lookup.
            if entry.untraced() {
                continue;
            }
            let _ = self.run_command_trace_callback(
                &entry,
                &[
                    Value::string(old_display),
                    Value::string(new_display),
                    Value::string(op),
                ],
            );
        }
        self.firing_cmd_traces.pop();
    }

    /// A command at `key` is about to be deleted or overwritten: fire its
    /// `delete` traces (tclsh-pinned: redefining a traced proc fires them
    /// too) and drop every trace registered on it.
    pub(crate) fn on_command_removed(&mut self, key: &str) {
        self.on_command_removed_for(&CommandSidecarKey::visible(key));
    }

    fn on_command_removed_for(&mut self, key: &CommandSidecarKey) {
        // A key is a location, not an eternal command identity.  Do this
        // before delete callbacks: they may create, hide, expose, or rename a
        // replacement binding with the same key while this operation is still
        // in flight.  That replacement must not inherit the old handle.
        self.detach_active_sidecars(key);
        let dying = self
            .command_token_identity(key)
            .map(|identity| identity.generation);
        let mut removed_trace = false;
        if !self.cmd_traces.is_empty() {
            let display = match key {
                CommandSidecarKey::Visible(name) => self.command_display_key(name),
                CommandSidecarKey::Hidden(name) => name,
            };
            self.fire_command_traces_for(key, &format!("::{display}"), "", "delete");
            removed_trace |= self.drop_retired_cmd_traces(key, dying);
        }
        if !self.exec_traces.is_empty()
            && let Some(removed) = self.exec_traces.remove(key)
        {
            removed_trace = true;
            // Dropping a step-capable trace this way (delete/overwrite,
            // not `trace remove`) needs the same epoch bump.
            if removed.iter().any(|t| is_step_capable(&t.ops)) {
                self.bump_trace_deopt_epoch();
            }
        }
        if removed_trace {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
    }

    /// Drop the command traces the dying token carried — C's "free the whole
    /// `cmdPtr->tracePtr` list". A trace the delete callback added to the dying
    /// command goes with it; one it registered on a replacement it bound at the
    /// same key has a later generation and survives. An unidentifiable dying
    /// token takes the whole list.
    fn drop_retired_cmd_traces(&mut self, key: &CommandSidecarKey, dying: Option<u64>) -> bool {
        let Some(entries) = self.cmd_traces.get_mut(key) else {
            return false;
        };
        let before = entries.len();
        entries.retain(|entry| match (entry.token.get(), dying) {
            (Some(token), Some(dying)) => token > dying,
            _ => false,
        });
        let removed = entries.len() != before;
        if entries.is_empty() {
            self.cmd_traces.remove(key);
        }
        removed
    }

    /// Drop trace and active-call sidecars for a token whose delete trace has
    /// already fired at an earlier location. A callback can rename, hide, or
    /// expose that same generation; firing again at the destination would
    /// duplicate Tcl's one `CMD_DYING` callback pass.
    fn drop_relocated_command_sidecars(&mut self, key: &CommandSidecarKey, generation: u64) {
        self.detach_active_sidecars(key);
        let mut removed = self.drop_retired_cmd_traces(key, Some(generation));
        let mut dropped_step_trace = false;
        if let Some(entries) = self.exec_traces.get_mut(key) {
            let before = entries.len();
            dropped_step_trace = entries.iter().any(|entry| {
                entry.token.get().is_none_or(|token| token <= generation)
                    && is_step_capable(&entry.ops)
            });
            entries.retain(|entry| entry.token.get().is_some_and(|token| token > generation));
            removed |= entries.len() != before;
            if entries.is_empty() {
                self.exec_traces.remove(key);
            }
        }
        if dropped_step_trace {
            self.bump_trace_deopt_epoch();
        }
        if removed {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
    }

    /// A command moved `old_key` → `new_key` (`rename`): move every trace with
    /// it (tclsh-pinned: an execution trace keeps firing under the new name),
    /// then fire its `rename` traces with both fully-qualified names.
    ///
    /// The move comes *first* because C's traces hang off the shared `Command`
    /// rather than off either hash entry, so a callback reaches one list under
    /// either name: `trace info command <old>` and `… <new>` answer the same
    /// thing, and a `trace remove` through either name edits it.  Publishing
    /// the move and aliasing the source key onto the destination for the
    /// callbacks' duration reproduces that; `cmd_rename` keeps the source
    /// command registered across this call so the old name still resolves.
    pub(crate) fn on_command_renamed_traces(&mut self, old_key: &str, new_key: &str) {
        let old_display = format!("::{}", self.command_display_key(old_key));
        let new_display = format!("::{}", self.command_display_key(new_key));
        let old_key = CommandSidecarKey::visible(old_key);
        let new_key = CommandSidecarKey::visible(new_key);
        self.relocate_active_sidecars(&old_key, &new_key);
        self.relocate_rename_state(&old_key, &new_key);
        let mut moved_trace = false;
        if !self.cmd_traces.is_empty()
            && let Some(entries) = self.cmd_traces.remove(&old_key)
        {
            self.cmd_traces.insert(new_key.clone(), entries);
            moved_trace = true;
        }
        if !self.exec_traces.is_empty()
            && let Some(entries) = self.exec_traces.remove(&old_key)
        {
            self.exec_traces.insert(new_key.clone(), entries);
            moved_trace = true;
        }
        if moved_trace {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
        self.rename_windows.push((old_key, new_key.clone()));
        self.fire_command_traces_for(&new_key, &old_display, &new_display, "rename");
        self.rename_windows.pop();
    }

    /// The key a command's state lives under now, following any open rename
    /// window (see [`Self::rename_windows`]). Identity outside one.
    pub(crate) fn renamed_command_key(&self, key: CommandSidecarKey) -> CommandSidecarKey {
        match self.rename_windows.iter().find(|(from, _)| *from == key) {
            Some((_, to)) => to.clone(),
            None => key,
        }
    }

    /// A rename moved `old_key` → `new_key`: point every open window and every
    /// in-flight firing record that named the old key at the new one. C needs
    /// no equivalent — both its hash entries reference one `Command` object, so
    /// a nested rename cannot strand them — but the VM's key-addressed state
    /// would otherwise be left on a key the move just vacated: an enclosing
    /// window would stop answering through the source name, and the
    /// `firing_cmd_traces` record standing in for `CMD_TRACE_ACTIVE` would stop
    /// suppressing the command's own remaining callbacks.
    fn relocate_rename_state(&mut self, old_key: &CommandSidecarKey, new_key: &CommandSidecarKey) {
        for (_, destination) in &mut self.rename_windows {
            if destination == old_key {
                destination.clone_from(new_key);
            }
        }
        for firing in &mut self.firing_cmd_traces {
            if firing == old_key {
                firing.clone_from(new_key);
            }
        }
    }

    /// Whether this exact live command token has an execution trace.
    ///
    /// Command-specific traces are runtime state: source can install or remove
    /// one after a module was compiled. Central binding validation and typed
    /// command-head metadata consult this table, matching C Tcl's
    /// `CMD_HAS_EXEC_TRACES` decision without leaking trace-table knowledge
    /// into the compiler.
    pub(crate) fn command_has_execution_trace(&self, key: &CommandSidecarKey) -> bool {
        self.exec_traces
            .get(key)
            .is_some_and(|entries| !entries.is_empty())
    }

    /// Move trace registrations with a command through the hidden table.  A
    /// hide/expose is not a Tcl rename, so no callback is fired.
    fn move_command_traces(&mut self, old_key: &CommandSidecarKey, new_key: CommandSidecarKey) {
        self.relocate_active_sidecars(old_key, &new_key);
        self.relocate_rename_state(old_key, &new_key);
        // The list travels with the token, so re-stamp it to whatever token
        // now stands at the destination; a later deletion there still tells
        // this list from a replacement's.
        let token = self
            .command_token_identity(&new_key)
            .map(|identity| identity.generation);
        let mut moved = false;
        if let Some(entries) = self.cmd_traces.remove(old_key) {
            for entry in &entries {
                entry.token.set(token);
            }
            self.cmd_traces.insert(new_key.clone(), entries);
            moved = true;
        }
        if let Some(entries) = self.exec_traces.remove(old_key) {
            for entry in &entries {
                entry.token.set(token);
            }
            self.exec_traces.insert(new_key, entries);
            moved = true;
        }
        if moved {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
    }

    /// Create an active identity that follows this command through every
    /// visible/hidden/renamed sidecar relocation.
    pub(crate) fn active_sidecar(&mut self, key: CommandSidecarKey) -> CommandSidecarHandle {
        self.active_sidecar_handles
            .retain(|handle| handle.strong_count() != 0);
        let cell = Rc::new(RefCell::new(Some(key)));
        self.active_sidecar_handles.push(Rc::downgrade(&cell));
        CommandSidecarHandle(cell)
    }

    fn relocate_active_sidecars(
        &mut self,
        old_key: &CommandSidecarKey,
        new_key: &CommandSidecarKey,
    ) {
        self.active_sidecar_handles.retain(|weak| {
            let Some(handle) = weak.upgrade() else {
                return false;
            };
            if handle.borrow().as_ref() == Some(old_key) {
                *handle.borrow_mut() = Some(new_key.clone());
            }
            true
        });
    }

    /// Disconnect all active users of a deleted command binding.  Retaining
    /// the weak cells is harmless; they are pruned when the in-flight calls
    /// complete, while their `None` identity prevents later relocation.
    pub(crate) fn detach_active_sidecars(&mut self, key: &CommandSidecarKey) {
        self.active_sidecar_handles.retain(|weak| {
            let Some(handle) = weak.upgrade() else {
                return false;
            };
            if handle.borrow().as_ref() == Some(key) {
                *handle.borrow_mut() = None;
            }
            true
        });
    }

    /// The traces on `name` as `(ops, command)` pairs (newest first), for
    /// `trace info variable`.
    pub(crate) fn var_trace_info(&self, name: &str) -> Vec<(Vec<String>, String)> {
        let Some(key) = self.trace_cell(name).and_then(|cell| cell.id) else {
            return Vec::new();
        };
        self.var_traces.get(&key).map_or_else(Vec::new, |list| {
            list.iter()
                .rev()
                .filter_map(|t| match &t.callback {
                    VarTraceCallback::Script { command, .. } => {
                        Some((t.ops.clone(), command.clone()))
                    }
                    VarTraceCallback::HostEnv
                    | VarTraceCallback::Precision
                    | VarTraceCallback::Wait(_) => None,
                })
                .collect()
        })
    }

    /// Fire the variable traces for `name` on operation `op`, running each
    /// callback as `command name1 name2 op`. A read/write/array callback error
    /// aborts the access; unset errors are ignored. Re-entrant firing of the
    /// same resolved variable cell is suppressed.
    pub(crate) fn fire_var_traces(
        &mut self,
        name: &str,
        op: &str,
    ) -> Result<(), Completion<Value>> {
        self.fire_var_traces_reporting(name, op, None)
    }

    /// Read through one stable variable identity across a callback. If no cell
    /// existed before the read trace, the callback may create it and the name
    /// is resolved once afterwards; otherwise deletion/recreation of the same
    /// spelling must not steer the pending read to the replacement cell.
    pub(crate) fn read_var_traced(
        &mut self,
        name: &str,
    ) -> Result<Option<Value>, Completion<Value>> {
        Ok(self.read_var_traced_or_miss(name)?.ok())
    }

    /// [`Self::read_var_traced`] that also says why a read found no value.
    /// A read that selected a cell before its traces ran reports that cell's
    /// state afterwards, as `TclPtrGetVarIdx` does, so a callback that deletes
    /// or retypes the variable cannot turn the read into a lookup failure.
    pub(crate) fn read_var_traced_or_miss(
        &mut self,
        name: &str,
    ) -> Result<Result<Value, Option<VarMiss>>, Completion<Value>> {
        if let Some((base, key)) = elem_ref(name) {
            // Only a trace can change what the read selected, so the
            // pre-trace snapshot is taken only where one may fire; without
            // one the state after the read is the state before it, and a
            // successful read asks nothing.
            let snapshot = self
                .var_trace_may_fire(name)
                .then(|| self.selected_array(base).is_some());
            let cell = self.trace_cell(name);
            self.fire_var_traces(name, "read")?;
            let value = match cell {
                Some(VarTraceCell {
                    id: Some(id),
                    array,
                    ..
                }) => self.read_elem_cell_value(id, array),
                _ => self.var_get(name),
            };
            if let Some(value) = value {
                return Ok(Ok(value));
            }
            let selected = snapshot.unwrap_or_else(|| self.selected_array(base).is_some());
            if !selected {
                return Ok(Err(None));
            }
            self.look_up_absent_element(base, key);
            return Ok(Err(Some(self.selected_array_miss(base))));
        }
        let cell = self.trace_cell(name).and_then(|cell| cell.id);
        self.fire_var_traces(name, "read")?;
        let Some(id) = cell else {
            return Ok(self.var_get(name).ok_or(None));
        };
        Ok(self.read_cell_value(id).ok_or_else(|| {
            Some(if self.var_is_array(name) {
                VarMiss::IsArray
            } else {
                VarMiss::Undefined
            })
        }))
    }

    /// Element form of [`Self::read_var_traced`]. Keeping the already-split
    /// base/key pair avoids recomposing names whose array base contains an
    /// opening parenthesis, while the captured cell keeps post-trace lookup on
    /// the original identity.
    pub(crate) fn read_elem_traced(
        &mut self,
        name: &str,
        key: &str,
    ) -> Result<Option<Value>, Completion<Value>> {
        Ok(self.read_elem_traced_or_miss(name, key)?.ok())
    }

    /// [`Self::read_elem_traced`] that also says why the read found no value.
    /// Once an array was selected, the miss reads that array's state after
    /// the traces ran (`TclPtrGetVarIdx`): still defined, the element is
    /// missing; deleted, the variable is.
    pub(crate) fn read_elem_traced_or_miss(
        &mut self,
        name: &str,
        key: &str,
    ) -> Result<Result<Value, Option<VarMiss>>, Completion<Value>> {
        // `read_elem_traced_from` resolves the array before the traces run
        // anyway; its answer is the selection, so the read costs no second
        // lookup.
        let (selected, value) = self.read_elem_traced_from(name, key, self.current_level());
        let value = value?;
        if value.is_none() && selected {
            self.look_up_absent_element(name, key);
        }
        Ok(value.ok_or_else(|| selected.then(|| self.selected_array_miss(name))))
    }

    /// The array cell `base` names before an element read's traces run.
    fn selected_array(&self, base: &str) -> Option<VarId> {
        self.resolve_var_from(base, self.current_level())
            .filter(|resolved| resolved.elem.is_none())
            .and_then(|resolved| resolved.id)
            .filter(|&id| {
                self.var_arena
                    .get(id)
                    .is_some_and(|cell| matches!(cell.state(), Local::Array(_)))
            })
    }

    /// Why an element read found nothing once its traces ran, given that it
    /// selected array `base` first: C keeps the selected variable alive
    /// across the callbacks, so a defined variable of the name, array or
    /// not, leaves the element missing, and only a deleted one is missing.
    fn selected_array_miss(&self, base: &str) -> VarMiss {
        if self.has_var(base) {
            VarMiss::NoSuchElement
        } else {
            VarMiss::Undefined
        }
    }

    /// Frame-addressed, already-split element read. The boolean records whether
    /// the live source spelling named an array before callbacks; `array get`
    /// uses that to distinguish `READ` from `LOOKUP` metadata when it swallows
    /// a miss after an operation-trace alias retarget.
    fn read_elem_traced_from(
        &mut self,
        name: &str,
        key: &str,
        start: usize,
    ) -> (bool, Result<Option<Value>, Completion<Value>>) {
        let (live_was_array, cell) =
            self.resolve_var_from(name, start)
                .map_or((false, None), |resolved| {
                    if resolved.elem.is_some() {
                        return (false, None);
                    }
                    let Some(array) = resolved.id else {
                        return (false, None);
                    };
                    let (is_array, id) =
                        match self.var_arena.get(array).map(crate::vars::VarCell::state) {
                            Some(Local::Array(elements)) => (
                                true,
                                elements
                                    .get(key)
                                    .copied()
                                    .and_then(|id| self.var_arena.resolve(id)),
                            ),
                            Some(Local::Scalar(_) | Local::Undefined | Local::Link(_)) | None => {
                                (false, None)
                            }
                        };
                    (
                        is_array,
                        Some(VarTraceCell {
                            id,
                            array: Some(array),
                            elem: Some(key.to_owned()),
                        }),
                    )
                });
        let selected = cell.as_ref().and_then(|cell| cell.id);
        let array = cell.as_ref().and_then(VarTraceCell::array_id);
        if let Some(id) = selected {
            self.var_arena.retain_operation(id);
        }
        let trace = if self.var_trace_may_fire(name) {
            self.fire_elem_traces_from_cell(name, key, "read", cell)
        } else {
            Ok(())
        };
        let value = if trace.is_ok() {
            selected.map_or_else(
                || self.get_array_elem_from(start, name, key),
                |id| self.read_elem_cell_value(id, array),
            )
        } else {
            None
        };
        if let Some(id) = selected {
            self.var_arena.release_operation(id);
        }
        (live_was_array, trace.map(|()| value))
    }

    /// `info exists` form of a traced lookup. Trace errors are deliberately
    /// ignored, but a same-name replacement created by a callback must not
    /// change the answer for a cell that existed before the callback.
    pub(crate) fn exists_var_traced(&mut self, name: &str) -> bool {
        let cell = self.trace_cell(name).and_then(|cell| cell.id);
        let _ = self.fire_var_traces(name, "read");
        let exists = cell.map_or_else(
            || self.exists_var(name),
            |id| {
                self.var_arena
                    .get(id)
                    .is_some_and(|cell| matches!(cell.state(), Local::Scalar(_) | Local::Array(_)))
            },
        );
        if !exists && let Some((base, key)) = elem_ref(name) {
            self.look_up_absent_element(base, key);
        }
        exists
    }

    /// Note that a read of the element `key` of the array `base` found no
    /// value.
    fn look_up_absent_element(&mut self, base: &str, key: &str) {
        if let Some(id) = self.selected_array(base) {
            self.var_arena.look_up_absent_element(id, key);
        }
    }

    /// Fire the `array` operation traces checked by every `array` subcommand.
    /// Tcl's `LocateArray` does this when the exact reached cell has an array
    /// trace and is an array or undefined, but not for a defined scalar. A
    /// direct undefined element walks its parent then its own trace list; an
    /// alias to that element walks only the element list. Callback errors abort
    /// the subcommand and retain the callback's errorCode.
    fn fire_array_trace_at(
        &mut self,
        name: &str,
        id: Option<VarId>,
    ) -> Result<(), Completion<Value>> {
        if self.var_traces.is_empty() {
            return Ok(());
        }
        let Some(id) = id else {
            return Ok(());
        };
        let parent = self
            .var_arena
            .element_parent(id)
            .map(|(array, key)| (array, key.to_owned()));
        let cell = VarTraceCell {
            id: Some(id),
            array: parent.as_ref().map(|(array, _)| *array),
            elem: parent.map(|(_, key)| key),
        };
        let has_array_trace = self.var_traces.get(&id).is_some_and(|traces| {
            traces
                .iter()
                .any(|trace| trace.ops.iter().any(|op| op == "array"))
        });
        let traceable_state = self
            .var_arena
            .get(id)
            .is_some_and(|cell| matches!(cell.state(), Local::Undefined | Local::Array(_)));
        if !has_array_trace || !traceable_state {
            return Ok(());
        }
        self.fire_var_traces_from_cell(name, "array", None, None, Some(cell))
    }

    /// Locate and pin one array cell across its operation trace and command.
    /// This is the VM's `LocateArray` boundary: callbacks may remove the last
    /// binding or retarget the source alias, but the shared array core can
    /// still enumerate the cell Tcl originally reached.
    pub(crate) fn with_array_trace_target(
        &mut self,
        name: &str,
        operation: impl FnOnce(&mut Self, &ArrayTarget) -> Completion<Value>,
    ) -> Completion<Value> {
        let here = FrameId(self.current_level());
        let target = VarStore::array_target(self, here, name);
        let id = target.cell_id();
        let protected_binding = id.and_then(|id| self.array_operation_binding(id));
        if let Some(id) = id {
            self.var_arena.retain_operation(id);
        }
        let result = match self.fire_array_trace_at(name, id) {
            Ok(()) => operation(self, &target),
            Err(completion) => completion,
        };
        if let Some(id) = id {
            if let Some(binding) = protected_binding {
                self.release_array_operation_binding(&binding, id);
            }
            self.var_arena.release_operation(id);
        }
        result
    }

    /// Drop the undefined name-table shell retained for a direct array
    /// operation once its final operation reference leaves. Keeping that shell
    /// during the callback lets an unset-and-recreate refill the same Tcl
    /// variable cell; a namespace token that is deleted and recreated owns a
    /// different table and therefore remains a distinct identity.
    fn array_operation_binding(&self, id: VarId) -> Option<ArrayOperationBinding> {
        if let Some((parent, key)) = self.var_arena.element_parent(id)
            && matches!(
                self.var_arena.get(parent).map(crate::vars::VarCell::state),
                Some(Local::Array(elements)) if elements.get(key) == Some(&id)
            )
        {
            return Some(ArrayOperationBinding::Element);
        }
        self.find_variable_binding(id)
            .map(ArrayOperationBinding::Variable)
    }

    fn find_variable_binding(&self, id: VarId) -> Option<VarBinding> {
        let tables = self
            .frames
            .iter()
            .enumerate()
            .map(|(level, frame)| (VarTableOwner::Frame(level), &frame.locals))
            .chain(
                self.ns_vars
                    .iter()
                    .map(|(ns, table)| (VarTableOwner::Namespace(*ns), table)),
            );
        for (owner, table) in tables {
            if let Some((name, _)) = table.iter().find(|(_, raw)| **raw == id) {
                return Some(VarBinding {
                    owner,
                    name: name.clone(),
                });
            }
        }
        None
    }

    fn release_array_operation_binding(&mut self, binding: &ArrayOperationBinding, id: VarId) {
        let ArrayOperationBinding::Variable(binding) = binding else {
            // If the final trace was removed while this element operation held
            // the cell, Tcl leaves the undefined hash shell attached. It stays
            // a candidate for later array searches until an explicit unset or
            // parent teardown removes it.
            return;
        };
        if self.var_arena.discardable_variable(id, 1) {
            self.remove_variable_binding(binding, id);
        }
    }

    fn discard_undefined_variable(&mut self, id: VarId) {
        if self.var_arena.discardable_variable(id, 0)
            && let Some(binding) = self.find_variable_binding(id)
        {
            self.remove_variable_binding(&binding, id);
        }
    }

    fn remove_variable_binding(&mut self, binding: &VarBinding, id: VarId) {
        let removed = self
            .var_table_mut(binding.owner)
            .and_then(|table| {
                (table.get(&binding.name) == Some(&id)).then(|| table.remove(&binding.name))
            })
            .flatten();
        if let Some(raw) = removed {
            self.const_vars.remove(&id);
            self.var_arena.unbind(raw);
        }
    }

    /// Remove one unreferenced undefined element shell when its final trace is
    /// removed outside an operation that retains that element. An operation-
    /// retained shell deliberately survives its eventual release.
    fn discard_undefined_array_shell(&mut self, parent: VarId, key: &str, id: VarId) {
        let discard = matches!(
            self.var_arena.get(id).map(crate::vars::VarCell::state),
            Some(Local::Undefined)
        ) && !self.var_arena.has_link_refs(id)
            && !self.var_arena.has_operation_refs(id)
            && !self.var_traces.contains_key(&id);
        if discard && let Some(raw) = self.var_arena.array_discard_if(parent, key, id) {
            self.const_vars.remove(&id);
            self.var_arena.unbind(raw);
        }
    }

    /// [`fire_var_traces`](Self::fire_var_traces) with an explicit `name1` for
    /// the callbacks. Only the dispatched `unset a(k)` supplies one — see
    /// [`array_unset_elem_spelled`](Self::array_unset_elem_spelled).
    fn fire_var_traces_reporting(
        &mut self,
        name: &str,
        op: &str,
        reported_name1: Option<&str>,
    ) -> Result<(), Completion<Value>> {
        self.fire_var_traces_taken(name, op, reported_name1, None)
    }

    /// [`fire_var_traces`](Self::fire_var_traces) walking a trace list that has
    /// already been taken out of the table for the variable's own group — the
    /// unset path, where C moves the list to a dummy `Var` before the callbacks
    /// run (`UnsetVarStruct`, `tclVar.c` 9.0.4:2617-2648). The containing
    /// array's group, which C leaves on the array's own `Var`, is still walked
    /// live.
    fn fire_var_traces_taken(
        &mut self,
        name: &str,
        op: &str,
        reported_name1: Option<&str>,
        taken: Option<TakenVarTraces>,
    ) -> Result<(), Completion<Value>> {
        self.fire_var_traces_from_cell(name, op, reported_name1, taken, None)
    }

    fn fire_var_traces_from_cell(
        &mut self,
        name: &str,
        op: &str,
        reported_name1: Option<&str>,
        taken: Option<TakenVarTraces>,
        located: Option<VarTraceCell>,
    ) -> Result<(), Completion<Value>> {
        if taken.is_none() && !self.var_trace_may_fire(name) {
            return Ok(());
        }
        let (base, elem) = elem_ref(name).map_or_else(
            || (name.to_string(), String::new()),
            |(b, k)| (b.to_string(), k.to_string()),
        );
        self.fire_var_traces_from_parts(
            VarTraceInvocation {
                name,
                op,
                reported: (reported_name1.unwrap_or(&base), &elem),
                element_access: elem_ref(name).is_some(),
            },
            taken,
            located,
        )
    }

    /// Two-part array-element form of [`Self::fire_var_traces_from_cell`].
    /// Carrying `base` and `key` separately avoids reparsing a display spelling
    /// when the legal base name itself contains an opening parenthesis.
    fn fire_elem_traces_from_cell(
        &mut self,
        base: &str,
        key: &str,
        op: &str,
        located: Option<VarTraceCell>,
    ) -> Result<(), Completion<Value>> {
        let display = format!("{base}({key})");
        self.fire_var_traces_from_parts(
            VarTraceInvocation {
                name: &display,
                op,
                reported: (base, key),
                element_access: true,
            },
            None,
            located,
        )
    }

    fn fire_var_traces_from_parts(
        &mut self,
        invocation: VarTraceInvocation<'_>,
        taken: Option<TakenVarTraces>,
        located: Option<VarTraceCell>,
    ) -> Result<(), Completion<Value>> {
        // C's `VAR_TRACE_ACTIVE` belongs to the reached `Var`: the whole array
        // and every element are separate cells. A callback may therefore enter
        // a different element, while a recursive access to this exact cell is
        // suppressed regardless of operation.
        let Some(cell) = located.or_else(|| {
            taken.as_ref().map_or_else(
                || self.trace_cell(invocation.name),
                |taken| Some(taken.cell.clone()),
            )
        }) else {
            return Ok(());
        };
        // Unset moves the trace list to a dummy `Var` and clears its active
        // bit, so unsetting the cell from its own write callback still fires
        // that taken list, and it is the dummy that is active meanwhile. Other
        // recursive operations on the cell stay gated.
        let taken_unset = invocation.op == "unset" && taken.is_some();
        if self.traces_are_firing(&cell) && !taken_unset {
            return Ok(());
        }
        let array_active = cell
            .array_id()
            .is_some_and(|array| self.active_traces.iter().any(|at| at.id == Some(array)));
        if taken_unset {
            return self.fire_var_traces_inner(invocation, &cell, array_active, taken);
        }
        self.active_traces.push(cell.clone());
        let r = self.fire_var_traces_inner(invocation, &cell, array_active, taken);
        let popped = self.active_traces.pop();
        debug_assert_eq!(popped, Some(cell));
        r
    }

    /// Whether a trace callback of this very variable is running.
    fn traces_are_firing(&self, cell: &VarTraceCell) -> bool {
        self.active_traces.iter().any(|at| at.is_reached_by(cell))
    }

    /// Select the parent-array and reached-cell trace groups in Tcl order.
    /// Tcl 9 also recovers the parent and element name through a scalar-looking
    /// alias to an array element, and 8.6 the name alone; the release policy
    /// owns that distinction.
    fn variable_trace_groups(
        &self,
        element_access: bool,
        elem: &str,
        cell: &VarTraceCell,
        array_active: bool,
        taken: Option<TakenVarTraces>,
        op: &str,
    ) -> (Vec<TraceGroup>, String) {
        let mut groups = Vec::with_capacity(2);
        let mut name2 = elem.to_string();
        let include_array = taken.as_ref().is_none_or(|taken| taken.include_array);
        if element_access {
            if include_array
                && !array_active
                && let Some(array) = cell.array_id()
            {
                groups.push(TraceGroup::Live(array));
            }
        } else if let Some(rkey) = &cell.elem
            && self.runtime_version.traces_name_linked_array_element()
        {
            let recovers = self.runtime_version.traces_recover_linked_array_element();
            if recovers
                && op != "array"
                && include_array
                && !array_active
                && let Some(array) = cell.array_id()
            {
                groups.push(TraceGroup::Live(array));
            }
            if recovers || op != "unset" {
                name2.clone_from(rkey);
            }
        }
        match taken {
            Some(taken) => groups.push(TraceGroup::Taken(taken.entries)),
            None => {
                if let Some(id) = cell.id {
                    groups.push(TraceGroup::Live(id));
                }
            }
        }
        (groups, name2)
    }

    /// How the error of a failed trace names the access `name`.
    fn failed_trace_name<'n>(
        &self,
        name: &'n str,
        element_access: bool,
        cell: &VarTraceCell,
    ) -> std::borrow::Cow<'n, str> {
        match &cell.elem {
            Some(key)
                if !element_access
                    && self
                        .runtime_version
                        .trace_errors_name_linked_array_element() =>
            {
                format!("{name}({key})").into()
            }
            _ => name.into(),
        }
    }

    /// Inner firing loop for [`Self::fire_var_traces`]: run the whole-array
    /// traces, then the element-specific ones, with the variable already
    /// marked active by the caller.
    fn fire_var_traces_inner(
        &mut self,
        invocation: VarTraceInvocation<'_>,
        cell: &VarTraceCell,
        array_active: bool,
        taken: Option<TakenVarTraces>,
    ) -> Result<(), Completion<Value>> {
        let VarTraceInvocation {
            name,
            op,
            reported: (name1, elem),
            element_access,
        } = invocation;
        // For an element access C walks the containing array's trace list
        // first and the element's own list second (`TclCallVarTraces`,
        // tclTrace.c 9.0.4: the `arrayPtr` loop at :2581 precedes the
        // `varPtr` loop at :2623) — regardless of which was registered first.
        let (groups, name2) =
            self.variable_trace_groups(element_access, elem, cell, array_active, taken, op);
        let failed_name = self.failed_trace_name(name, element_access, cell);
        for group in groups {
            // Walk newest-first (the Vec is oldest-first), by identity: a
            // callback's `trace remove` unlinks its record from the live list
            // at once, and C's walk then skips it — so the id is re-found in
            // the table before every callback rather than trusting a snapshot.
            // A taken list is nobody's to remove any more, so it fires whole.
            // The native host-environment hook is the array's oldest trace,
            // so it runs after the script traces on `env` and before the
            // element's own group (tclsh 8.6 and 9.0).
            let steps: Vec<Step> = match &group {
                TraceGroup::Live(key) => self.var_traces.get(key).map_or_else(Vec::new, |list| {
                    VarTrace::firing_order(list)
                        .map(|t| Step::Live(t.id))
                        .collect()
                }),
                TraceGroup::Taken(list) => VarTrace::firing_order(list)
                    .filter(|t| t.ops.iter().any(|o| o == op))
                    .map(|t| Step::Taken(t.callback.clone()))
                    .collect(),
            };
            let live_key = match &group {
                TraceGroup::Live(key) => Some(*key),
                TraceGroup::Taken(_) => None,
            };
            for step in steps {
                let entry = match step {
                    Step::Live(id) => self
                        .var_traces
                        .get(&live_key.expect("live trace group has a key"))
                        .and_then(|list| list.iter().find(|t| t.id == id))
                        .filter(|t| t.ops.iter().any(|o| o == op))
                        .map(|t| t.callback.clone()),
                    Step::Taken(callback) => Some(callback),
                };
                let Some(callback) = entry else {
                    continue;
                };
                let (command, old_style) = match callback {
                    VarTraceCallback::Script { command, old_style } => (command, old_style),
                    VarTraceCallback::Wait(changed) => {
                        changed.set(true);
                        continue;
                    }
                    VarTraceCallback::Precision => {
                        let Err(message) = self.run_precision_hook(op, live_key) else {
                            continue;
                        };
                        self.seed_error_info(message.clone());
                        return Err(self.var_trace_failure(op, &failed_name, err(message)));
                    }
                    VarTraceCallback::HostEnv => {
                        // An element access reaches the hook through its
                        // array's group; a whole-array one through the
                        // array's own cell.
                        let element =
                            (live_key.is_some() && live_key != cell.id).then_some(name2.as_str());
                        let Err(message) =
                            self.run_env_hook(op, live_key, name1, element, element_access)
                        else {
                            continue;
                        };
                        if op == "unset" {
                            continue;
                        }
                        self.seed_error_info(message.clone());
                        return Err(self.var_trace_failure(op, &failed_name, err(message)));
                    }
                };
                let script = format!(
                    "{} {} {} {}",
                    command,
                    tcl_brace(name1),
                    tcl_brace(&name2),
                    tcl_cmd_core::trace::callback_op_word(op, old_style)
                );
                // C ends the unwinding of a deleted coroutine for an unset trace.
                let result = if op == "unset" && self.pending.cancellation.is_rewinding() {
                    self.with_cancellation(Cancellation::default(), |vm| vm.eval_source(&script))
                } else {
                    self.eval_source(&script)
                };
                let failed = match result {
                    Ok(c) if c.code.is_ok() => None,
                    Ok(c) => Some(c),
                    Err(error) => Some(crate::command::completion_from_tcl_error(error)),
                };
                if let Some(failure) = failed {
                    let was_error = failure.code == Code::Error;
                    match op {
                        "write" | "read" | "array" => {
                            if !was_error {
                                self.error_stack_restart_with_inner(Value::string(
                                    command.as_str(),
                                ));
                            }
                            return Err(self.var_trace_failure(op, &failed_name, failure));
                        }
                        _ => {} // unset trace errors are ignored
                    }
                }
            }
        }
        Ok(())
    }

    /// Wrap a failed read/write/array callback as the access's own error.
    ///
    /// C's `TclCallVarTraces` logs a `(write|read trace on "name")` frame,
    /// then clears `ERR_ALREADY_LOGGED` so the command that triggered the
    /// trace logs its own `invoked from within` frame as the error unwinds
    /// (set-2.4 / set-4.4); 8.4 drops the callback's errorInfo instead
    /// ([`tcl_dialect::TclVersion::has_var_trace_error_frames`]). From 8.6
    /// the failed access then sets the bare
    /// `TCL READ|WRITE VARNAME` code (`tclVar.c` 9.0.4:1472, :2073); 8.5
    /// keeps whatever code the callback left. 8.4's callback writes its code
    /// to `::errorCode` as it fails, and the access's fresh error then sets
    /// `NONE`, so only a command that swallows the failure leaves the
    /// callback's code there.
    fn var_trace_failure(
        &mut self,
        op: &str,
        name: &str,
        mut failure: Completion<Value>,
    ) -> Completion<Value> {
        if self.runtime_version.has_var_trace_error_frames() {
            self.append_var_trace_frame(op, name);
        } else {
            self.error_info = None;
            self.error_logged = ErrorLogged::No;
        }
        let verb = match op {
            "write" => "set",
            "array" => "trace array",
            _ => "read",
        };
        let message = failure.result.to_str().to_string();
        self.trace_callback_code =
            crate::command::resolved_error_code(&failure, self.runtime_version);
        failure.code = Code::Error;
        failure.result = Value::string(format!("can't {verb} \"{name}\": {message}"));
        let code = if !self.runtime_version.has_var_trace_error_frames() {
            if !self.limits.confined_stores {
                let callback = crate::command::resolved_error_code(&failure, self.runtime_version);
                self.write_scalar_from(0, "::errorCode", callback);
            }
            Some("NONE")
        } else if op != "array" && self.runtime_version >= tcl_dialect::TclVersion::V8_6 {
            Some(if op == "write" {
                "TCL WRITE VARNAME"
            } else {
                "TCL READ VARNAME"
            })
        } else {
            None
        };
        if let Some(code) = code {
            failure.options = crate::command::with_return_option(
                &crate::command::completion_options(&failure),
                "-errorcode",
                Value::string(code),
            );
        }
        failure
    }

    fn module_proc(&self, qname: &str, parameters: &str, body: &str) -> Option<CompiledUnit> {
        self.module_procs
            .get(&ProcedureCacheKey::from_runtime_key(
                qname, parameters, body,
            ))
            .cloned()
    }

    /// The body a `proc` definition stores. The enclosing module's assembly is
    /// admitted while that module is the one known; any other body compiles at
    /// the first call, as C's does ([`Self::ensure_proc_traced`]).
    pub(crate) fn define_procedure_body(
        &mut self,
        (name, parameter_source): (&str, &str),
        parameters: &[crate::command::Param],
        namespace: &str,
        src: &str,
    ) -> Result<CompiledUnit, TclError> {
        if self.compiler.is_none() || self.module_proc(name, parameter_source, src).is_some() {
            return self.prepare_procedure_body(
                Some((name, parameter_source)),
                parameters,
                namespace,
                src,
            );
        }
        Ok(CompiledUnit::new(
            Rc::default(),
            namespace.to_owned(),
            self.profile_generation,
            self.trace_deopt_epoch(),
            CompilerProvenance::Deferred(self.compiler_generation),
        ))
    }

    /// Compile or admit exactly one procedure body. Every proc-like runtime
    /// surface funnels through this owner so compilation always carries
    /// procedure context (`is_proc`, formal LVT names, namespace, profile and
    /// command-dispatch mode). `admission` enables exact-provenance AOT reuse
    /// for a named Tcl `proc` definition.
    pub(crate) fn prepare_procedure_body(
        &mut self,
        admission: Option<(&str, &str)>,
        parameters: &[crate::command::Param],
        namespace: &str,
        src: &str,
    ) -> Result<CompiledUnit, TclError> {
        // C compiles a body when the procedure is *called*, so a body whose
        // later commands do not parse must neither refuse the definition nor
        // run with the lenient lowering's invented meaning: compile the clean
        // prefix and carry the error for the unit to raise on entry (#1829).
        // A release that compiles the body whole refuses it before any of it
        // runs, the error raised on entry all the same.
        let (body_src, fatal_tail, _) =
            match self.release_compile_failure(src, CompileUnit::ProcedureBody) {
                Some(tail) => ("", Some(tail), 0),
                None => self.script_prefix_and_fatal_tail(src),
            };
        // The AOT admission path returns assembly the *enclosing module*
        // lowered, and that lowering is the lenient one — it would hand back a
        // body that quietly means something C never means. Only a body that
        // parses whole may be admitted from it.
        if fatal_tail.is_none()
            && let Some((name, parameter_source)) = admission
            && let Some(unit) = self.module_proc(name, parameter_source, src)
        {
            return Ok(unit);
        }
        let parameter_names: Vec<String> = parameters.iter().map(|p| p.name.clone()).collect();
        let force_plain = self.requires_plain_command_dispatch();
        let mut requested_dispatch = if force_plain {
            ProcedureDispatch::Plain
        } else {
            ProcedureDispatch::Optimised
        };
        let mut module = {
            let compiler = self
                .compiler
                .as_ref()
                .ok_or_else(|| TclError::new("procedure compilation requires a CompileService"))?;
            compiler
                .compile_procedure_for_profile(
                    ProcedureCompileTarget {
                        source: body_src,
                        parameters: &parameter_names,
                        namespace,
                    },
                    self.pin.profile,
                    requested_dispatch,
                )
                .map_err(|error| TclError::new(error.0))?
        };
        self.validate_module_profile(&module)?;
        Self::validate_module_namespace(&module, namespace)?;
        if !force_plain
            && !self.function_command_bindings_match(&module.top_level, module.manifest.as_deref())
        {
            requested_dispatch = ProcedureDispatch::Plain;
            let compiler = self.compiler.as_ref().expect("compiler checked above");
            module = compiler
                .compile_procedure_for_profile(
                    ProcedureCompileTarget {
                        source: body_src,
                        parameters: &parameter_names,
                        namespace,
                    },
                    self.pin.profile,
                    ProcedureDispatch::Plain,
                )
                .map_err(|error| TclError::new(error.0))?;
            self.validate_module_profile(&module)?;
            Self::validate_module_namespace(&module, namespace)?;
        }
        if (requested_dispatch == ProcedureDispatch::Plain
            || module.top_level.plain_command_dispatch)
            && (!module.plain_command_dispatch
                || !module.top_level.plain_command_dispatch
                || !module.top_level.command_bindings.is_empty()
                || !module.top_level.procedure_bindings.is_empty()
                || module.procedures.values().any(|asm| {
                    !asm.plain_command_dispatch
                        || !asm.command_bindings.is_empty()
                        || !asm.procedure_bindings.is_empty()
                }))
        {
            return Err(TclError::new(
                "CompileService procedure plain-dispatch capability returned optimised bytecode",
            ));
        }
        self.merge_procs(&module);
        Ok(self
            .compiled_unit(Rc::new(module.top_level), module.source_namespace)
            .with_manifest(module.manifest)
            .with_fatal_tail(fatal_tail))
    }

    /// Compile through the explicit plain-dispatch capability and verify the
    /// returned artifact actually carries no specialised binding assumptions.
    /// A missing or dishonest capability fails closed.
    pub(crate) fn compile_plain_module(
        &mut self,
        target: ScriptCompileTarget<'_>,
    ) -> Result<ModuleAsm, TclError> {
        self.compile_plain_module_with_file(target, None)
    }

    fn compile_plain_module_with_file(
        &mut self,
        target: ScriptCompileTarget<'_>,
        file: Option<FileCompileInput<'_>>,
    ) -> Result<ModuleAsm, TclError> {
        let Some(compiler) = self.compiler.as_ref() else {
            return Err(TclError::new(
                "command mutation recovery requires a plain-dispatch CompileService",
            ));
        };
        let module = match file {
            Some(file) => compiler.compile_file_for_profile(target, file, self.pin.profile, true),
            None => compiler.compile_plain_script_for_profile(target, self.pin.profile),
        }
        .map_err(|error| TclError::new(error.0))?;
        self.validate_module_profile(&module)?;
        Self::validate_module_namespace(&module, target.namespace)?;
        if !Self::module_dispatch_is_plain(&module) {
            return Err(TclError::new(
                "CompileService plain-dispatch capability returned optimised bytecode",
            ));
        }
        Ok(module)
    }

    fn module_dispatch_is_plain(module: &ModuleAsm) -> bool {
        module.plain_command_dispatch
            && std::iter::once(&module.top_level)
                .chain(module.procedures.values())
                .all(|asm| {
                    asm.plain_command_dispatch
                        && asm.command_bindings.is_empty()
                        && asm.procedure_bindings.is_empty()
                })
    }

    /// Compile an optimised function candidate and accept it only when its
    /// registry assumptions match the live command bindings in `namespace`.
    /// A `None` result means the caller must keep or produce plain-dispatch
    /// bytecode; running the candidate would bypass a replacement command.
    pub(crate) fn compile_fast_function_for_namespace(
        &mut self,
        src: &str,
        namespace: &str,
    ) -> Result<Option<CompiledFunction>, TclError> {
        let Some(compiler) = self.compiler.clone() else {
            return Err(TclError::new(
                "procedure recompilation requires a CompileService",
            ));
        };
        let module = compiler
            .compile_script_for_profile(
                ScriptCompileTarget {
                    source: src,
                    namespace,
                    evaluation: CommandEvaluation::Compiled,
                    procedures: ProcedureCompilation::AtFirstCall,
                },
                self.pin.profile,
            )
            .map_err(|error| TclError::new(error.0))?;
        self.validate_module_profile(&module)?;
        Self::validate_module_namespace(&module, namespace)?;
        let asm = Rc::new(module.top_level.clone());
        if self.function_command_bindings_match(&asm, module.manifest.as_deref()) {
            self.merge_procs(&module);
            Ok(Some((asm, module.manifest)))
        } else {
            Ok(None)
        }
    }

    pub(crate) fn compile_plain_function_cached(
        &mut self,
        target: ScriptCompileTarget<'_>,
    ) -> Result<Rc<FunctionAsm>, TclError> {
        let module = self.compile_plain_cached_module(target, None)?;
        self.merge_procs(&module);
        Ok(Rc::new(module.top_level.clone()))
    }

    fn compile_plain_cached_module(
        &mut self,
        target: ScriptCompileTarget<'_>,
        file: Option<FileCompileInput<'_>>,
    ) -> Result<Rc<ModuleAsm>, TclError> {
        let key = (
            target.namespace.to_owned(),
            target.source.to_owned(),
            target.evaluation,
        );
        if let Some(module) = self.script_caches.plain.get(&key) {
            Self::validate_module_namespace(&module, target.namespace)?;
            return Ok(module);
        }
        let module = Rc::new(self.compile_plain_module_with_file(target, file)?);
        self.script_caches.plain.insert(key, Rc::clone(&module));
        Ok(module)
    }

    /// Enforce the bytecode artifact's exact profile at every consumption
    /// boundary.  The permissive fallback profile is still a real compile
    /// target: bytecode lowered with its all-Tcl registry can contain an
    /// intrinsic unavailable in a named release, so it is only executable by
    /// a fallback-profile VM.
    pub(crate) fn validate_module_profile(&self, module: &ModuleAsm) -> Result<(), TclError> {
        if !std::ptr::eq(module.profile, self.pin.profile) {
            return Err(TclError::new(format!(
                "bytecode compiled for dialect profile {} cannot run under {}",
                module.profile.name, self.pin.profile.name
            )));
        }
        // What the whole unit rests on — the ABI and the world it was lexed
        // and specialised for — is checked here, once, and refuses it outright.
        // The fields that only some rungs rest on are checked per function, in
        // `function_command_bindings_match`.
        let Some(manifest) = &module.manifest else {
            return Ok(());
        };
        let held = self.pin.identity();
        match manifest
            .disagreements(held)
            .into_iter()
            .find(|field| field.rests_on().contains(Rung::Generic))
        {
            None => Ok(()),
            Some(field) => Err(TclError::new(format!(
                "bytecode manifest disagrees with the runtime on {}: compiled for {}, runtime holds {}",
                field.name(),
                manifest.describe(field),
                held.describe(field)
            ))),
        }
    }

    /// Enforce the command-resolution namespace captured by the compiler.
    /// Namespace is an executable specialisation axis just like dialect and
    /// command bindings: an unqualified command in identical source can name
    /// a different implementation in another namespace.
    pub(crate) fn validate_module_namespace(
        module: &ModuleAsm,
        expected: &str,
    ) -> Result<(), TclError> {
        if module.source_namespace == expected {
            Ok(())
        } else {
            Err(TclError::new(format!(
                "bytecode compiled for namespace {} cannot run in {}",
                display_namespace(&module.source_namespace),
                display_namespace(expected)
            )))
        }
    }

    /// Merge proc bodies produced by the VM's current compile service.
    pub(crate) fn merge_procs(&mut self, module: &ModuleAsm) {
        let manifest = module.manifest.clone();
        for (qname, asm) in &module.procedures {
            let Some(provenance) = module.procedure_provenance.get(qname) else {
                continue;
            };
            let Some(key) = ProcedureCacheKey::from_module_entry(qname, provenance) else {
                continue;
            };
            let namespace = key_holder_and_tail_unrooted(&key.name).0;
            let unit = self
                .compiled_unit(Rc::new(asm.clone()), namespace)
                .with_manifest(manifest.clone());
            // This compiler invocation is the newest authoritative artifact
            // for the exact source identity. A CompileService is allowed to
            // change its lowering semantics between invocations, so retaining
            // an older same-source artifact would make the cache outlive its
            // compiler provenance.
            self.module_procs.insert(key, unit);
        }
    }

    /// Admit proc bodies from an embedder-owned module without attributing
    /// them to the current compile service.
    pub(crate) fn merge_foreign_procs(&mut self, module: &ModuleAsm) {
        let manifest = module.manifest.clone();
        for (qname, asm) in &module.procedures {
            let Some(provenance) = module.procedure_provenance.get(qname) else {
                continue;
            };
            let Some(key) = ProcedureCacheKey::from_module_entry(qname, provenance) else {
                continue;
            };
            let namespace = key_holder_and_tail_unrooted(&key.name).0;
            let unit = self
                .admitted_foreign_unit(Rc::new(asm.clone()), namespace)
                .with_manifest(manifest.clone());
            // `run_module` promises the supplied module's semantics. Two
            // foreign modules may carry the same proc source while having
            // been produced by different compilers, so the module currently
            // being admitted must replace an older exact-source cache entry.
            self.module_procs.insert(key, unit);
        }
    }

    /// Ensure `proc`'s compiled body matches the interp's current command,
    /// dialect-profile, and compile-service generations, recompiling `body_src` with plain
    /// command dispatch ([`CompileService::compile_plain_dispatch_for_profile`])
    /// or the fast compiler, per [`Self::requires_plain_command_dispatch`] —
    /// when it doesn't. This is the general recompile-on-demand mechanism
    /// C Tcl needs too: it forces a step-traced proc "out of
    /// bytecode" (`DONT_COMPILE_CMDS_INLINE`) on its next entry after a
    /// step-capable trace is added anywhere, and reverts it the same way once
    /// the last one is removed. Returns `proc` unchanged when it is already
    /// current. A required plain compile fails closed: running the old body
    /// would bypass the replacement command that caused invalidation.
    /// A current, binding-valid foreign admission may run unchanged only when
    /// no compile service is installed; retaining the foreign marker ensures a
    /// later `set_compiler` still refreshes it.
    pub(crate) fn ensure_proc_traced(
        &mut self,
        proc: Rc<ProcDef>,
    ) -> Result<Rc<ProcDef>, TclError> {
        let want_epoch = self.trace_deopt_epoch();
        let want_profile = self.profile_generation;
        let want_compiler = self.compiler_generation;
        let bindings_match =
            self.function_command_bindings_match(&proc.body.asm, proc.body.manifest.as_deref());
        let foreign_without_compiler = self.compiler.is_none()
            && proc
                .body
                .compiler
                .is_current_foreign_admission(want_compiler);
        let compiler_matches =
            proc.body.compiler.is_current_service(want_compiler) || foreign_without_compiler;
        let namespace_matches = proc.body.source_namespace == proc.namespace;
        if (proc.body.command_epoch == want_epoch || foreign_without_compiler)
            && proc.body.profile_generation == want_profile
            && compiler_matches
            && namespace_matches
            && bindings_match
            && !self.step_trace_active()
        {
            return Ok(proc);
        }
        let mut fresh = (*proc).clone();
        let needs_compile = self.step_trace_active()
            || proc.body.profile_generation != want_profile
            || !compiler_matches
            || !namespace_matches
            || !bindings_match
            || (proc.body.command_epoch != want_epoch && proc.body.asm.plain_command_dispatch);
        if needs_compile {
            fresh.body = match proc.body.compiler {
                CompilerProvenance::Deferred(_) => self.first_call_body(&proc)?,
                _ => self.prepare_procedure_body(
                    None,
                    &proc.params,
                    &proc.namespace,
                    &proc.body_src.to_str(),
                )?,
            };
        }
        fresh.body.command_epoch = want_epoch;
        Ok(Rc::new(fresh))
    }

    /// The body of a procedure that has not run since it was defined. An equal
    /// body that ran before serves again while what it assumes still holds.
    fn first_call_body(&mut self, proc: &ProcDef) -> Result<CompiledUnit, TclError> {
        let source = proc.body_src.to_str();
        if self.requires_plain_command_dispatch() {
            return self.prepare_procedure_body(None, &proc.params, &proc.namespace, &source);
        }
        let hash = FirstCallBody::hash(proc, &source);
        let seen = self.script_caches.bodies.get(&hash);
        if let Some(Some(body)) = &seen
            && body.serves(proc, &source)
            && self.function_command_bindings_match(&body.unit.asm, body.unit.manifest.as_deref())
        {
            return Ok(body.unit.clone());
        }
        let unit = self.prepare_procedure_body(None, &proc.params, &proc.namespace, &source)?;
        let kept = (seen.is_some() && !unit.asm.plain_command_dispatch).then(|| {
            Rc::new(FirstCallBody {
                namespace: proc.namespace.clone(),
                parameters: proc.params.iter().map(|p| p.name.clone()).collect(),
                source: source.to_string(),
                unit: unit.clone(),
            })
        });
        self.script_caches.bodies.insert(hash, kept);
        Ok(unit)
    }

    /// Refresh a stored procedure and memoise it in the command domain from
    /// which this invocation was resolved. Hidden and visible commands may
    /// share the same spelling, so publishing by `ProcDef::name` would leak a
    /// hidden proc back into the visible table (and overwrite a replacement).
    pub(crate) fn ensure_proc_ready_in(
        &mut self,
        proc: Rc<ProcDef>,
        sidecar: Option<&CommandSidecarKey>,
        sidecar_handle: Option<&CommandSidecarHandle>,
    ) -> Result<Rc<ProcDef>, TclError> {
        let fresh = self.ensure_proc_traced(proc)?;
        // A traced invocation's handle follows the command through hide/expose
        // and becomes detached when a callback deletes it.  Never fall back to
        // the pre-callback key in that case: doing so would resurrect the stale
        // proc or overwrite a replacement installed by the callback.
        let memo_sidecar = match sidecar_handle {
            Some(handle) => handle.key(),
            None => sidecar.cloned(),
        };
        match memo_sidecar.as_ref() {
            Some(CommandSidecarKey::Hidden(token)) => {
                self.hidden_commands
                    .insert(token.clone(), Command::Proc(Rc::clone(&fresh)));
            }
            Some(CommandSidecarKey::Visible(name)) => {
                let name = name.clone();
                self.memoise_visible_proc(&name, &fresh);
            }
            None => {
                let name = fresh.name.clone();
                self.memoise_visible_proc(&name, &fresh);
            }
        }
        Ok(fresh)
    }

    /// Store a refreshed procedure back in the table its binding lives in. The
    /// procedure's own token says which that is (C's `cmdPtr->nsPtr`): one
    /// whose namespace is retained is not in the flat command map at all, and
    /// writing it there would republish it under a spelling a recreation may
    /// already own.
    fn memoise_visible_proc(&mut self, name: &str, fresh: &Rc<ProcDef>) {
        let command = Command::Proc(Rc::clone(fresh));
        match self.ns_deferral.owners.get(&fresh.ns_id).copied() {
            Some(root) => {
                if let Some(record) = self.ns_deferral.retained.get_mut(&root) {
                    record.commands.insert(name.to_owned(), command);
                }
            }
            None => {
                self.commands.insert(name.to_owned(), command);
            }
        }
    }

    // Frames.

    pub(crate) fn current_level(&self) -> usize {
        self.frames.len() - 1
    }

    pub(crate) fn current_frame_id(&self) -> Option<u64> {
        self.frames.last().map(|frame| frame.id)
    }

    pub(crate) fn frame_id_at(&self, level: usize) -> Option<u64> {
        self.frames.get(level).map(|frame| frame.id)
    }

    pub(crate) fn frame_distance(&self, id: u64) -> Option<usize> {
        self.frames.iter().rev().position(|frame| frame.id == id)
    }

    pub(crate) fn literal_body_location(
        &self,
        body: &Value,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        self.literal_argument_location(0, body)
    }

    /// Where the script that is the sole word `words` of an `uplevel` is written.
    pub(crate) fn uplevel_location(
        &self,
        words: &[Value],
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        let [body] = words else {
            return None;
        };
        // A literal compiled with an `uplevel` that the release compiles into a
        // procedure does not keep the lines it folds.
        let compiled = || {
            self.runtime_version >= tcl_dialect::TclVersion::V9_1
                && self.command_frame.as_ref().is_some_and(|frame| {
                    frame.in_procedure_body()
                        && frame.runs_compiled_command()
                        && frame
                            .literal_argument(self.lexer_config(), 0, body)
                            .is_some()
                })
        };
        let in_direct_eval = || {
            let frame = self.command_frame.as_ref()?;
            frame
                .in_direct_eval()
                .then(|| self.literal_body_location(body))?
        };
        self.direct_literal_body_location(body)
            .or_else(|| self.forwarded_literal_location(body))
            .or_else(in_direct_eval)
            .or_else(|| {
                (!compiled())
                    .then(|| self.folded_script(&body.to_str()))
                    .flatten()
            })
    }

    /// The origin of `script`, the last word of the command running now, which
    /// C places at the word that `place` is.
    pub(crate) fn located_by(
        &self,
        place: crate::cmd_frames::FrameOrigin,
        script: &Value,
    ) -> crate::cmd_frames::FrameOrigin {
        let script = self.literal_body_location(script);
        crate::cmd_frames::FrameOrigin {
            folds: script.and_then(|script| script.folds),
            ..place
        }
    }

    /// Where the body of a definition made now is written.
    pub(crate) fn definition_location(
        &self,
        body: &Value,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        let origin = self
            .literal_body_location(body)
            .map(crate::cmd_frames::FrameOrigin::of_definition)
            .filter(|origin| origin.file.is_some() || origin.folds.is_some());
        origin.or_else(|| self.folded_script(&body.to_str()))
    }

    pub(crate) fn direct_source_frame_active(&self) -> bool {
        self.command_frame
            .as_ref()
            .is_some_and(|frame| frame.context.direct_source)
    }

    pub(crate) fn direct_literal_body_location(
        &self,
        body: &Value,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        let frame = self.command_frame.as_ref()?;
        frame
            .evaluates_words_directly()
            .then(|| frame.literal_argument(self.lexer_config(), 0, body))
            .flatten()
    }

    /// Locate a script an active call received as a literal argument, however
    /// many variables have carried it since (C's `TclArgumentGet`). The value
    /// must be the argument itself: equal text has no location.
    pub(crate) fn forwarded_literal_location(
        &self,
        script: &Value,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        std::iter::successors(self.command_frame.clone(), |frame| frame.physical_caller())
            .filter(|frame| frame.context.procedure_body)
            .find_map(|body| {
                let caller = body.physical_caller()?;
                let scope = body.context.scope?;
                let argv = self.active_call_words(scope)?;
                argv.iter()
                    .rev()
                    .enumerate()
                    .filter(|(_, argument)| argument.is_same_object(script))
                    .find_map(|(from_end, _)| {
                        caller.literal_argument(self.lexer_config(), from_end, script)
                    })
                    .and_then(|origin| {
                        if caller.evaluates_words_directly() {
                            Some(origin)
                        } else {
                            origin.folds.is_some().then(|| origin.relative())
                        }
                    })
            })
    }

    /// The origin of a script of no known place, which counts its own lines, if
    /// it is the value of a literal word that folded some.
    pub(crate) fn folded_script(&self, script: &str) -> Option<crate::cmd_frames::FrameOrigin> {
        self.command_frame
            .as_ref()
            .and_then(|frame| frame.folded_word(self.lexer_config(), script))
            .or_else(|| self.script_caches.folded.origin(script))
    }

    /// Keep the lines that `script`, a word of the command running now, folds
    /// for a later evaluation of it.
    pub(crate) fn keep_folded_lines(&mut self, script: &str) {
        let origin = self.command_frame.as_ref();
        let origin = origin.and_then(|frame| frame.folded_word(self.lexer_config(), script));
        if let Some(folds) = origin.and_then(|origin| origin.folds) {
            self.script_caches.folded.keep(&folds);
        }
    }

    /// The words of the active call whose frame is `id`, also while an
    /// `uplevel` hides that frame.
    fn active_call_words(&self, id: u64) -> Option<&[Value]> {
        let current = self.frames.iter().map(|frame| (frame.id, &frame.call_argv));
        let set_aside = self.set_aside_calls.iter().map(|(id, words)| (*id, words));
        current
            .chain(set_aside)
            .find_map(|(frame, words)| (frame == id).then_some(words.as_slice()))
    }

    /// Where the literal body `args[word]` of the command running now is
    /// written, unless the release `compiled` the command with it.
    pub(crate) fn command_body_origin(
        &self,
        args: &[Value],
        word: usize,
        compiled: bool,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        if compiled {
            return None;
        }
        self.literal_argument_location(args.len() - 1 - word, &args[word])
            .or_else(|| self.folded_script(&args[word].to_str()))
    }

    /// Where the element `index` of the literal list that ends the command
    /// running now is written. In no file, a command not compiled with the
    /// script around it leaves the element to count its own lines, and none of
    /// the element's folded lines count.
    pub(crate) fn command_list_body_origin(
        &self,
        args: &[Value],
        index: usize,
        compiled: bool,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        let list = args.last()?;
        let mut origin = self.command_body_origin(args, args.len() - 1, compiled);
        if let Some(origin) = origin.as_mut().filter(|origin| origin.file.is_none()) {
            if self.runs_command_directly() {
                return Some(crate::cmd_frames::FrameOrigin::default());
            }
            if origin.in_procedure {
                return None;
            }
            origin.folds = None;
        }
        origin?.list_element(&list.to_str(), index)
    }

    /// The lines before `args[word]` of the command running now, or before an
    /// `element` of that list, in the script holding the command: 0 where the
    /// word is no literal.
    pub(crate) fn literal_line_base(
        &self,
        args: &[Value],
        word: usize,
        element: Option<usize>,
    ) -> u32 {
        let config = self.lexer_config();
        let origin = self.command_frame.as_ref().and_then(|frame| {
            let line = frame.literal_word_line(config, word + 1, args.len() + 1)?;
            let origin = crate::cmd_frames::FrameOrigin {
                line_base: line.saturating_sub(1),
                ..Default::default()
            };
            match element {
                Some(index) => origin.list_element(&args[word].to_str(), index),
                None => Some(origin),
            }
        });
        origin.map_or(0, |origin| origin.line_base)
    }

    /// Whether the command running now is evaluated straight from its script's
    /// text.
    fn runs_command_directly(&self) -> bool {
        self.command_frame.as_ref().is_some_and(|frame| {
            !frame.in_compiled_body()
                && (self.runtime_version < tcl_dialect::TclVersion::V8_6
                    || frame.physical_caller().is_none())
        })
    }

    /// Where `info frame` places the script `args[word]` of the command
    /// running now: in the code the release `compiled` the command into, or a
    /// level down.
    pub(crate) fn command_body_frame(
        &self,
        args: &[Value],
        word: usize,
        compiled: bool,
    ) -> crate::cmd_frames::ScriptFrame {
        use crate::cmd_frames::ScriptFrame;
        if !compiled {
            return self.command_body_origin(args, word, compiled).into();
        }
        self.command_frame
            .as_ref()
            .and_then(|frame| {
                let line =
                    frame.literal_word_line(self.lexer_config(), word + 1, args.len() + 1)?;
                Some(ScriptFrame::Substitution {
                    place: Some(frame.nested_place(frame.body_line(line), &args[word].to_str())),
                    display_file: None,
                })
            })
            .unwrap_or_default()
    }

    pub(crate) fn literal_argument_location(
        &self,
        from_end: usize,
        value: &Value,
    ) -> Option<crate::cmd_frames::FrameOrigin> {
        self.command_frame
            .as_ref()?
            .literal_argument(self.lexer_config(), from_end, value)
    }

    /// The location of a body run by a command that finds it by the literal
    /// word `from_end` words before its last (C's `invoker` and `word`).
    pub(crate) fn body_frame(
        &self,
        from_end: usize,
        word: &Value,
        body: &Value,
        evaluation: CommandEvaluation,
    ) -> crate::cmd_frames::ScriptFrame {
        self.literal_argument_location(from_end, word)
            .map(|origin| self.located_by(origin, body))
            .or_else(|| self.folded_script(&body.to_str()))
            .map_or(crate::cmd_frames::ScriptFrame::Eval, |origin| {
                self.located_frame(origin, evaluation)
            })
    }

    /// Where an `eval` of `words` finds its script: a sole literal word, or one
    /// an active procedure was called with, keeps its place in the file.
    pub(crate) fn eval_words_frame(
        &self,
        words: &[Value],
        evaluation: CommandEvaluation,
    ) -> crate::cmd_frames::ScriptFrame {
        self.eval_words_origin(words)
            .map_or(crate::cmd_frames::ScriptFrame::Eval, |origin| {
                self.located_frame(origin, evaluation)
            })
    }

    /// [`Self::eval_words_frame`] for an `eval` in an interpreter, where a sole
    /// word that is no literal passes for the command's name.
    pub(crate) fn interp_eval_frame(
        &self,
        words: &[Value],
        evaluation: CommandEvaluation,
    ) -> crate::cmd_frames::ScriptFrame {
        self.eval_words_origin(words)
            .or_else(|| {
                (words.len() == 1 && evaluation == CommandEvaluation::Compiled)
                    .then(|| self.command_frame.as_ref()?.command_origin())
                    .flatten()
            })
            .map_or(crate::cmd_frames::ScriptFrame::Eval, |origin| {
                self.located_frame(origin, evaluation)
            })
    }

    fn eval_words_origin(&self, words: &[Value]) -> Option<crate::cmd_frames::FrameOrigin> {
        let [body] = words else {
            return None;
        };
        self.literal_body_location(body)
            .or_else(|| self.forwarded_literal_location(body))
            .or_else(|| self.folded_script(&body.to_str()))
    }

    pub(crate) fn located_frame(
        &self,
        origin: crate::cmd_frames::FrameOrigin,
        evaluation: CommandEvaluation,
    ) -> crate::cmd_frames::ScriptFrame {
        if evaluation != CommandEvaluation::Direct {
            crate::cmd_frames::ScriptFrame::Source(origin)
        } else if origin.file.is_none() {
            crate::cmd_frames::ScriptFrame::Source(origin.relative())
        } else if self.direct_source_frame_active() {
            crate::cmd_frames::ScriptFrame::DirectSource(origin)
        } else {
            crate::cmd_frames::ScriptFrame::Source(origin)
        }
    }

    fn new_call_frame(&mut self, proc_name: Option<String>, argv: Vec<Value>) -> CallFrame {
        let id = self.next_frame_id;
        self.next_frame_id = id.wrapping_add(1);
        CallFrame::new(id, self.frames.len(), ROOT_NS, proc_name, argv)
    }

    /// Whether each of `words` that `mask` marks, one bit per index, names a
    /// compiled local of the procedure the current frame activates
    /// ([`tcl_bytecode::ReleaseCompiled::frame_local_words`]).
    pub(crate) fn frame_compiled_locals_named(&self, mask: u8, words: &[Value]) -> bool {
        if mask == 0 {
            return true;
        }
        let Some(body) = self.frames.last().and_then(|f| f.compiled_body.as_ref()) else {
            return false;
        };
        (0..u8::BITS).filter(|bit| mask >> bit & 1 == 1).all(|bit| {
            usize::try_from(bit)
                .ok()
                .and_then(|index| words.get(index))
                .is_some_and(|word| body.lvt.is_source_local(&word.to_str()))
        })
    }

    /// How a script the release compiles in the current frame finds the
    /// variable `name`, or the array of an element: by its slot where it is a
    /// compiled local of the procedure.
    pub(crate) fn compiled_variable_lookup(&self, name: &str) -> VarLookup {
        let base = elem_ref(name).map_or(name, |(base, _)| base);
        if self.frame_compiled_locals_named(1, &[Value::string(base)]) {
            VarLookup::Slot
        } else {
            VarLookup::Name
        }
    }

    /// Whether the current frame activates a compiled procedure body, whose
    /// locals a script compiled in it finds.
    pub(crate) fn in_compiled_frame(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|f| f.compiled_body.is_some())
    }

    /// Whether the current frame is a **procedure** activation.
    ///
    /// A proc frame carries its name; the global frame and a `namespace eval`
    /// body do not (the latter runs in the current frame and pushes none). This
    /// is the condition `Tcl_GlobalObjCmd` tests before doing anything at all —
    /// outside a proc, `global` is a no-op.
    pub(crate) fn in_proc_frame(&self) -> bool {
        self.frames.last().is_some_and(|f| f.proc_name.is_some())
    }

    pub(crate) fn push_call_frame(
        &mut self,
        proc_name: Option<String>,
        call_argv: Vec<Value>,
    ) -> usize {
        let frame = self.new_call_frame(proc_name, call_argv);
        let level = frame.level;
        self.frames.push(frame);
        self.recursion_depth += 1;
        level
    }

    /// Record the compiled body of the procedure the current frame activates.
    pub(crate) fn set_frame_compiled_body(&mut self, body: Rc<tcl_bytecode::FunctionAsm>) {
        if let Some(frame) = self.frames.last_mut() {
            frame.compiled_body = Some(body);
        }
    }

    pub(crate) fn pop_call_frame(&mut self) {
        if self.frames.len() > 1 {
            let frame = self.frames.pop().expect("non-global frame exists");
            self.recursion_depth = self.recursion_depth.saturating_sub(1);
            // Tcl switches to the caller before firing a departing frame's
            // unset callbacks. The namespace stacks are retired separately by
            // the activation owner, so hide their top entry only for this walk.
            let has_departing_ns = self.ns_stack.len() > self.frames.len();
            let departing_ns = has_departing_ns.then(|| self.ns_stack.pop()).flatten();
            let departing_ns_id = has_departing_ns.then(|| self.ns_id_stack.pop()).flatten();
            self.destroy_call_frame(frame);
            if let Some(ns) = departing_ns {
                self.ns_stack.push(ns);
            }
            if let Some(ns_id) = departing_ns_id {
                self.ns_id_stack.push(ns_id);
            }
        }
    }

    /// Destroy every live activation above `len`, running the same variable
    /// lifecycle as an ordinary return. Error unwinding and `uplevel` cleanup
    /// must not bypass trace firing, link unbinding, or arena collection by
    /// truncating the frame vector directly.
    fn drain_call_frames_to(&mut self, len: usize) {
        while self.frames.len() > len {
            self.pop_call_frame();
            self.pop_ns();
        }
    }

    /// Settle any Tcl call frames left in a coroutine flow whose bytecode
    /// activation stack has completed. The flow is still installed here, so
    /// namespace activation counts return to their exact tokens and can trigger
    /// deferred namespace teardown before the resumer's flow is restored.
    pub(crate) fn finish_coroutine_flow(&mut self) {
        self.drain_call_frames_to(1);
    }

    /// Hand the error trace a coroutine's flow built up to its resumer, once
    /// that flow has finished with `code` and the resumer's flow is back; only
    /// an error carries one. C keeps one `errorInfo` per interp, so the trace
    /// crosses the coroutine boundary like a proc boundary: the resume command
    /// then logs its own `invoked from within` frame.
    pub(crate) fn adopt_flow_error_trace(&mut self, code: Code, p: &mut ParkedFlow) {
        if code != Code::Error {
            return;
        }
        self.error_info = p.error_info.take();
        self.error_line = p.error_line;
        std::mem::swap(&mut self.error_stack, &mut p.error_stack);
        self.error_logged = ErrorLogged::No;
    }

    /// Fire `unset` variable traces on the current frame's genuine locals just
    /// before the frame is destroyed — C Tcl unsets a call frame's locals when
    /// the frame is deleted, firing their unset traces (coroutine-4.1/4.2, and
    /// the general proc-return case). Links are skipped: they alias a variable
    /// owned by another frame, whose trace fires when *that* frame goes. The
    /// fired traces are then dropped, since their variables no longer exist.
    /// Guarded on `var_traces` being non-empty, so it is free in the common case.
    fn destroy_call_frame(&mut self, frame: CallFrame) {
        for (name, raw) in frame.locals {
            if matches!(
                self.var_arena.get(raw).map(crate::vars::VarCell::state),
                Some(Local::Link(_))
            ) {
                self.purge_variable_cell(raw);
                self.var_arena.unbind(raw);
                continue;
            }
            self.destroy_owned_variable(&name, raw, None);
        }
    }

    /// Unbind the variables of a gone object from the method frames `ids` where
    /// the body has no compiled local for them: C looks those up again.
    pub(crate) fn drop_tcloo_instance_links(&mut self, ids: &[u64]) {
        let InterpState {
            frames, var_arena, ..
        } = &mut **self;
        let mut dropped = Vec::new();
        for frame in frames.iter_mut().filter(|frame| ids.contains(&frame.id)) {
            frame.locals.retain(|_, raw| {
                let origin = var_arena.get(*raw).map(crate::vars::VarCell::link_origin);
                let gone = origin == Some(FrameLinkOrigin::TclOoInstance);
                if gone {
                    dropped.push(*raw);
                }
                !gone
            });
        }
        for raw in dropped {
            self.purge_variable_cell(raw);
            self.var_arena.unbind(raw);
        }
    }

    /// Push a non-proc call frame for a `namespace eval`/`inscope` body running
    /// in namespace `ns` (canonical, no leading `::`). Like a proc call this is a
    /// real frame — `info level` counts it and `uplevel`/`upvar` can target it —
    /// but it is marked [`ns_eval`](CallFrame::ns_eval) so an unqualified variable
    /// in its body resolves to a namespace variable rather than a frame local.
    /// `call_argv` is the invoking command words (for `info level N`).
    pub(crate) fn push_ns_eval_frame(&mut self, ns: &str, call_argv: Vec<Value>) -> usize {
        let mut frame = self.new_call_frame(None, call_argv);
        let level = frame.level;
        frame.ns_eval = Some(ns.to_owned());
        self.frames.push(frame);
        self.recursion_depth += 1;
        level
    }

    /// The current call-nesting depth (proc recursion bound).
    pub(crate) fn recursion_depth(&self) -> usize {
        self.recursion_depth
    }

    /// Enter one native method call ([`OO_DISPATCH_DEPTH_LIMIT`]). Checked
    /// before incrementing; pair with [`Self::exit_oo_dispatch`] (even on
    /// an early-error return) to keep the counter balanced.
    pub(crate) fn enter_oo_dispatch(&mut self) -> Result<(), Completion<Value>> {
        if OO_DISPATCH_DEPTH_LIMIT
            .exceeded(u32::try_from(self.oo_dispatch_depth + 1).unwrap_or(u32::MAX))
        {
            return Err(err("too many nested evaluations (infinite loop?)"));
        }
        self.oo_dispatch_depth += 1;
        Ok(())
    }

    /// Leave one native method call — see
    /// [`Self::enter_oo_dispatch`].
    pub(crate) fn exit_oo_dispatch(&mut self) {
        self.oo_dispatch_depth = self.oo_dispatch_depth.saturating_sub(1);
    }

    /// This interp's recursion bound (`interp recursionlimit`).
    pub(crate) fn recursion_limit(&self) -> usize {
        self.recursion_limit
    }

    /// `interp recursionlimit` get / set on this interp. `newlimit` is the
    /// optional new limit, read as the release reads it;
    /// returns the resulting limit or the error the caller should raise.
    pub(crate) fn recursion_limit_apply(
        &mut self,
        newlimit: Option<&Value>,
    ) -> Result<i64, TclError> {
        match newlimit {
            None => Ok(i64::try_from(self.recursion_limit).unwrap_or(i64::MAX)),
            Some(word) => {
                let release = self.runtime_version();
                let n = interp_limit::read_recursion_limit(self, release, word)?;
                self.recursion_limit = usize::try_from(n).unwrap_or(usize::MAX);
                Ok(n)
            }
        }
    }

    /// The filename object reported by `info script`.
    pub(crate) fn current_script(&self) -> Value {
        self.script_filename.clone().unwrap_or_else(Value::empty)
    }

    /// Normalise the same filename object returned by `info script`.
    pub(crate) fn normalised_script_filename(&self) -> Option<Rc<[u8]>> {
        self.normalise_filename(self.script_filename.as_ref()?)
    }

    /// Convert the original filename object to a path while keeping its spelling.
    pub(crate) fn normalise_filename(&self, filename: &Value) -> Option<Rc<[u8]>> {
        let release = self.runtime_version;
        let host = self.host();
        if let Some(path) = filename
            .normalised_path()
            .and_then(|path| path.bytes_if_current(release, host.env()))
        {
            return Some(path);
        }
        let name = filename.to_text();
        let path = tcl_cmd_core::path::NormalisedPath::new(
            name.as_bytes(),
            release,
            host.env(),
            host.filesystem(),
        )
        .ok()?;
        let bytes = Rc::clone(path.bytes());
        filename.set_normalised_path(path);
        Some(bytes)
    }

    /// Replace the filename reported by `info script`.
    pub(crate) fn set_current_script(&mut self, name: Value) {
        self.script_filename = Some(name);
    }

    /// The `tailcall` scheduled on the current procedure frame (see
    /// [`crate::frame::CallFrame::tailcall`]).
    pub(crate) fn current_frame_tailcall(&mut self) -> Option<&mut Option<(String, Vec<Value>)>> {
        self.frames.last_mut().map(|frame| &mut frame.tailcall)
    }

    /// Whether the current call frame is a procedure's (not the global frame
    /// or a `namespace eval` body) — what `tailcall` may replace.
    pub(crate) fn current_frame_is_proc(&self) -> bool {
        self.frames.last().is_some_and(|frame| {
            frame.level > 0 && frame.proc_name.is_some() && frame.ns_eval.is_none()
        })
    }

    /// The namespace a script run at the existing frame `target` resolves
    /// in: the one [`Self::enter_level`] leaves current.
    pub(crate) fn namespace_at_level(&self, target: usize) -> String {
        let ns_cut = (target + 1).min(self.ns_stack.len());
        ns_cut
            .checked_sub(1)
            .map_or_else(String::new, |i| self.ns_stack[i].clone())
    }

    /// Make the existing frame `target` current by setting aside every frame
    /// above it until [`Self::leave_level`] re-attaches them. The shift is
    /// plain data, so an activation running at `target` can carry it across a
    /// coroutine suspension.
    pub(crate) fn enter_level(&mut self, target: usize) -> LevelShift {
        let up_delta = self.frames.len() - 1 - target;
        let mut frames = self.frames.split_off(target + 1);
        let outer_calls = self.set_aside_calls.len();
        self.set_aside_calls.extend(
            frames
                .iter_mut()
                .map(|frame| (frame.id, std::mem::take(&mut frame.call_argv))),
        );
        // The namespace name/id stacks are kept aligned 1:1 with the call-frame
        // stack (every proc call and `namespace eval` pushes one of each), so the
        // target frame's namespace is `ns_stack[target]`. Set both aside with
        // the frames so the uplevel'd script resolves commands/variables in the
        // target frame's namespace — what makes `uplevel 1`/tcltest's body eval
        // inside a `namespace eval` reach that namespace's procs and variables.
        let ns_cut = (target + 1).min(self.ns_stack.len());
        let ns_stack = self.ns_stack.split_off(ns_cut);
        let ns_id_stack = self.ns_id_stack.split_off(ns_cut);
        if up_delta != 0 {
            let target_frame_count = self.frames.len();
            self.error_stack
                .enter_shifted_context(target_frame_count, up_delta);
        }
        LevelShift {
            target,
            ns_cut,
            frames,
            ns_stack,
            ns_id_stack,
            recursion_depth: self.recursion_depth,
            shifted: up_delta != 0,
            outer_calls,
        }
    }

    /// Make the frame that called the running method current, for the method
    /// `next` runs there. `-errorstack` shows no change of level.
    pub(crate) fn enter_calling_frame(&mut self) -> LevelShift {
        let target = self.current_level().saturating_sub(1);
        let contexts = self.error_stack.clone();
        let shift = self.enter_level(target);
        self.error_stack = contexts;
        LevelShift {
            shifted: false,
            ..shift
        }
    }

    /// Undo [`Self::enter_level`].
    pub(crate) fn leave_level(&mut self, mut shift: LevelShift) {
        if shift.shifted {
            self.error_stack.leave_shifted_context();
        }
        // Destroy any activation the script left in place through the ordinary
        // lifecycle, then re-attach the frames set aside above.
        self.drain_call_frames_to(shift.target + 1);
        let outer_calls = shift.outer_calls.min(self.set_aside_calls.len());
        let calls = self.set_aside_calls.split_off(outer_calls);
        for (frame, (_, call_argv)) in shift.frames.iter_mut().zip(calls) {
            frame.call_argv = call_argv;
        }
        self.frames.extend(shift.frames);
        self.ns_stack.truncate(shift.ns_cut);
        self.ns_stack.extend(shift.ns_stack);
        self.ns_id_stack.truncate(shift.ns_cut);
        self.ns_id_stack.extend(shift.ns_id_stack);
        self.recursion_depth = shift.recursion_depth;
    }

    /// Exchange the live per-flow execution context with `p` — the coroutine
    /// context switch (`cmd_coro::resume`). Its own inverse: two calls restore
    /// the original. The **shared** global frame (`frames[0]`) and global
    /// namespace (`ns_stack[0]`/`ns_id_stack[0]`) stay in place — only the
    /// supra-global tails move — so globals, `uplevel #0`, and `::x` stay
    /// coherent across flows and each coroutine roots at frame level 1.
    /// The remaining flow state (error trace, OO call/def stacks) swaps
    /// wholesale. Registries, channels, commands, etc. are shared and untouched
    /// (they are not part of a flow), as is the filename for `info script`.
    ///
    /// Modelled on [`Self::enter_level`]'s split-off/restore of `frames` +
    /// both namespace stacks + `recursion_depth`.
    pub(crate) fn swap_flow(&mut self, p: &mut ParkedFlow) {
        // Frames / namespace stacks: exchange the tails above the shared
        // global entry.
        let mut ftail = self.frames.split_off(1);
        std::mem::swap(&mut ftail, &mut p.frames);
        self.frames.append(&mut ftail);
        let ns_cut = 1.min(self.ns_stack.len());
        let mut nstail = self.ns_stack.split_off(ns_cut);
        std::mem::swap(&mut nstail, &mut p.ns_stack);
        self.ns_stack.append(&mut nstail);
        let mut ns_id_tail = self.ns_id_stack.split_off(ns_cut);
        std::mem::swap(&mut ns_id_tail, &mut p.ns_id_stack);
        self.ns_id_stack.append(&mut ns_id_tail);
        // Scalars / stacks: plain exchange.
        std::mem::swap(&mut self.ns_script_frames, &mut p.ns_script_frames);
        std::mem::swap(&mut self.set_aside_calls, &mut p.set_aside_calls);
        std::mem::swap(&mut self.recursion_depth, &mut p.recursion_depth);
        std::mem::swap(&mut self.error_info, &mut p.error_info);
        std::mem::swap(&mut self.error_logged, &mut p.error_logged);
        std::mem::swap(&mut self.error_stack, &mut p.error_stack);
        std::mem::swap(&mut self.error_line, &mut p.error_line);
        std::mem::swap(&mut self.invoked_name, &mut p.invoked_name);
        self.oo.swap_exec(&mut p.oo);
    }

    /// The unqualified names of commands (or, with `procs_only`, just user
    /// procedures) defined **directly** in namespace `canonical` (unrooted; `""`
    /// = global) — the `Namespaces::commands_in`/`procs_in` enumeration, filtering
    /// the flat command map. Direct members only (`foo::sub::x` is not in `foo`).
    #[cfg(test)]
    pub(crate) fn names_directly_in(&self, canonical: &str, procs_only: bool) -> Vec<String> {
        let path = tcl_syntax::naming::key_segments(canonical);
        let namespace = self.ns_intern.get(&path).copied().unwrap_or(ROOT_NS);
        self.names_directly_in_token(namespace, procs_only)
    }

    /// The visible commands of the current namespace, by their simple names.
    pub(crate) fn current_namespace_commands(&self) -> Vec<String> {
        self.names_directly_in_token(self.current_ns_id(), false)
    }

    fn names_directly_in_token(&self, namespace: NsId, procs_only: bool) -> Vec<String> {
        self.commands
            .iter()
            .filter(|(key, command)| {
                self.builtin_command_visible_for_surface(self.command_display_key(key), command)
            })
            .filter(|(_, c)| !procs_only || matches!(c, Command::Proc(_)))
            .filter_map(|(key, _)| {
                self.command_slot(key)
                    .filter(|slot| slot.namespace == namespace)
                    .map(|slot| slot.simple.clone())
            })
            .collect()
    }

    /// The `ProcDef` for a user proc, if `name` resolves to one (`info body`/`args`).
    pub(crate) fn proc_def(&self, name: &str) -> Option<Rc<crate::command::ProcDef>> {
        match self.lookup_command(name) {
            Some(Command::Proc(p)) => Some(p),
            _ => None,
        }
    }

    /// The invocation argv of the frame at absolute `level` (`info level N`).
    pub(crate) fn frame_argv(&self, level: usize) -> Option<Vec<Value>> {
        self.frames.get(level).map(|f| f.call_argv.clone())
    }

    /// The variable names of the current (active) frame — the `Frames::var_names`
    /// enumeration. Genuine locals (scalars, arrays) always; `upvar`/`global`/
    /// `variable` links iff `include_links` (`info vars` lists links by their
    /// local alias, `info locals` does not).
    pub(crate) fn frame_var_names(&self, include_links: bool) -> Vec<String> {
        self.frames.last().map_or_else(Vec::new, |f| {
            if !include_links && let Some(body) = &f.compiled_body {
                let lvt = &body.lvt;
                let compiled = lvt
                    .entries()
                    .iter()
                    .filter(|name| lvt.is_source_local(name));
                let dynamic = f
                    .locals
                    .keys()
                    .filter(|name| !lvt.is_source_local(name) && !lvt.is_synthetic(name));
                return compiled
                    .chain(dynamic)
                    .filter(|name| {
                        matches!(
                            f.locals
                                .get(*name)
                                .and_then(|id| self.var_arena.get(*id))
                                .map(crate::vars::VarCell::state),
                            Some(Local::Scalar(_) | Local::Array(_))
                        )
                    })
                    .cloned()
                    .collect();
            }
            f.locals
                .iter()
                .filter(|(name, _)| {
                    f.compiled_body
                        .as_ref()
                        .is_none_or(|body| !body.lvt.is_synthetic(name))
                })
                .filter(|(_, id)| {
                    self.var_arena.get(**id).is_some_and(|cell| {
                        if include_links {
                            cell.is_listed()
                        } else {
                            matches!(cell.state(), Local::Scalar(_) | Local::Array(_))
                        }
                    })
                })
                .map(|(n, _)| n.clone())
                .collect()
        })
    }

    /// Set a local directly in the current frame (proc argument binding).
    pub(crate) fn set_local(&mut self, name: &str, value: Value) {
        let binding = VarBinding {
            owner: VarTableOwner::Frame(self.current_level()),
            name: name.to_owned(),
        };
        let _ = self.bind_new_var(&binding, Local::Scalar(value));
    }

    /// Install a cross-frame link in the current frame (`upvar`/`global`).
    pub(crate) fn add_link(
        &mut self,
        local: &str,
        level: usize,
        target: &str,
    ) -> Result<(), UpvarLinkError> {
        self.add_link_with_origin(local, level, target, FrameLinkOrigin::Ordinary)
    }

    /// Install the automatic instance-variable projection for a `TclOO` method.
    pub(crate) fn add_tcloo_instance_link(
        &mut self,
        local: &str,
        level: usize,
        target: &str,
        compiled_slot: bool,
    ) -> Result<(), UpvarLinkError> {
        let origin = if compiled_slot {
            FrameLinkOrigin::TclOoInstanceCompiled
        } else {
            FrameLinkOrigin::TclOoInstance
        };
        self.add_link_with_origin(local, level, target, origin)
    }

    fn add_link_with_origin(
        &mut self,
        local: &str,
        level: usize,
        target: &str,
        origin: FrameLinkOrigin,
    ) -> Result<(), UpvarLinkError> {
        let target = if matches!(
            origin,
            FrameLinkOrigin::TclOoInstance | FrameLinkOrigin::TclOoInstanceCompiled
        ) {
            self.ensure_tcloo_storage_var_from(target, level)
                .ok_or(UpvarLinkError::TargetNamespace)?
        } else {
            self.link_target_from(target, level)?
        };
        let binding = VarBinding {
            owner: VarTableOwner::Frame(self.current_level()),
            name: local.to_owned(),
        };
        self.bind_link_var_with_origin(&binding, target, origin)
    }

    /// Materialise the direct object-namespace storage cell used by a `TclOO`
    /// projection without collapsing a link it contains. Reads through the
    /// method-local link still resolve transitively, while `info consts` can
    /// test whether the declared storage binding itself is constant.
    fn ensure_tcloo_storage_var_from(&mut self, name: &str, start: usize) -> Option<VarId> {
        if elem_ref(name).is_some() {
            return None;
        }
        let binding = self.var_binding_from(name, start)?;
        self.var_table(binding.owner)
            .and_then(|table| table.get(&binding.name))
            .copied()
            .or_else(|| self.bind_new_var(&binding, Local::Undefined))
    }

    /// Materialise and link the namespace cell named by `variable`. Relative
    /// names use the exact namespace token of the current activation, including
    /// one retained after its public spelling was deleted and recreated.
    pub(crate) fn link_namespace_variable(
        &mut self,
        local: &str,
        written: &str,
    ) -> Result<(), UpvarLinkError> {
        let (owner, name, target) = self.declare_variable(written)?;
        if self.current_level() == 0 && owner == ROOT_NS && local == name {
            return Ok(());
        }
        let binding = VarBinding {
            owner: VarTableOwner::Frame(self.current_level()),
            name: local.to_owned(),
        };
        self.bind_link_var(&binding, target)
    }

    /// Declare the namespace variable `written`, unset if it is new.
    pub(crate) fn declare_variable(
        &mut self,
        written: &str,
    ) -> Result<(NsId, String, VarId), UpvarLinkError> {
        let tail =
            String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(written.as_bytes()))
                .into_owned();
        let mut qualifiers = tcl_syntax::naming::qualifier_segments_owned(written);
        if !tail.is_empty() {
            qualifiers.pop();
        }
        let current = self.current_ns_id();
        let mut parent = if written.starts_with("::") {
            Vec::new()
        } else {
            self.ns_path(current)
        };
        parent.extend(qualifiers);
        let owner = self.namespace_token_at_path(&parent, written.starts_with("::"));
        let Some(owner) = owner else {
            return Err(UpvarLinkError::TargetNamespace);
        };
        let target_binding = VarBinding {
            owner: VarTableOwner::Namespace(owner),
            name: tail,
        };
        let target = self
            .bound_var_id(&target_binding)
            .or_else(|| self.bind_new_var(&target_binding, Local::Undefined));
        let Some(target) = target else {
            return Err(UpvarLinkError::TargetNamespace);
        };
        self.var_arena.declare_namespace_variable(target);
        Ok((owner, target_binding.name, target))
    }

    /// Resolve and install one `upvar` link, preserving Tcl's semantic homes.
    ///
    /// Resolving the target to its stable frame/namespace owner before
    /// installing the link gives a representation-independent answer to the
    /// lifetime check: any final non-zero procedure frame is a procedure local.
    /// The check precedes alias shape/namespace validation, as C's `MakeUpvar`
    /// does (`TCL UPVAR INVERTED`).
    pub(crate) fn link_upvar(
        &mut self,
        target_level: usize,
        other: &str,
        local: &str,
    ) -> Result<(), UpvarLinkError> {
        let (other_base, other_key) =
            elem_ref(other).map_or((other, None), |(base, key)| (base, Some(key)));
        let Some(binding) = self.var_binding_from(other_base, target_level) else {
            return Err(UpvarLinkError::TargetNamespace);
        };
        let owner_is_proc = match binding.owner {
            VarTableOwner::Frame(level) => self
                .frames
                .get(level)
                .is_some_and(|frame| frame.proc_name.is_some()),
            VarTableOwner::Namespace(_) => false,
        };
        let target = self.link_target_at_binding(&binding, other_key)?;
        let refused = owner_is_proc
            || self.runtime_version.upvar_refuses_orphaned_target()
                && self.var_arena.is_orphaned(target);
        self.install_upvar_link(target, refused, local)
    }

    /// Install an `upvar`-family link to an already-resolved internal key.
    ///
    /// `upvar` reaches this after resolving a written target name, while the
    /// `NSUPVAR` opcode and `namespace upvar` already carry a constructed
    /// namespace-variable key. Keeping the latter on a key-form path avoids
    /// reinterpreting literal-colon namespace identities as Tcl source while
    /// still giving every link consumer the same alias validation and storage
    /// semantics.
    pub(crate) fn link_upvar_key(
        &mut self,
        owner_level: usize,
        target_name: &str,
        local: &str,
    ) -> Result<(), UpvarLinkError> {
        let owner_is_proc = self
            .frames
            .get(owner_level)
            .is_some_and(|frame| frame.proc_name.is_some());
        let target = self.link_target_from(target_name, owner_level)?;
        self.install_upvar_link(target, owner_is_proc, local)
    }

    /// Link from an already-resolved namespace token. `namespace upvar` first
    /// resolves its namespace operand through the namespace arena; keeping the
    /// token here prevents a retained namespace from being re-selected by its
    /// now-reusable display spelling.
    pub(crate) fn link_namespace_upvar(
        &mut self,
        namespace: NsId,
        other: &str,
        local: &str,
    ) -> Result<(), UpvarLinkError> {
        let (base, element) =
            elem_ref(other).map_or((other, None), |(base, key)| (base, Some(key)));
        let Some(binding) = self.namespace_var_binding_from_token(namespace, base) else {
            return Err(UpvarLinkError::TargetNamespace);
        };
        let target = self.link_target_at_binding(&binding, element)?;
        self.install_upvar_link(target, false, local)
    }

    fn install_upvar_link(
        &mut self,
        target: VarId,
        no_namespace_alias: bool,
        local: &str,
    ) -> Result<(), UpvarLinkError> {
        let alias_is_namespace =
            tcl_syntax::naming::is_qualified(local.as_bytes()) || !self.in_proc_frame();
        if no_namespace_alias && alias_is_namespace {
            return Err(UpvarLinkError::Inverted);
        }
        if self.runtime_version() >= tcl_dialect::TclVersion::V8_5
            && tcl_syntax::naming::split_element_ref(local).is_some()
        {
            return Err(UpvarLinkError::LocalElement);
        }
        if !self.var_parent_exists(local) {
            return Err(UpvarLinkError::LocalNamespace);
        }

        if alias_is_namespace {
            let alias = tcl_syntax::naming::qualify(self.current_ns(), local);
            let Some(binding) = self.var_binding_from(&alias, self.current_level()) else {
                return Err(UpvarLinkError::LocalNamespace);
            };
            self.bind_link_var(&binding, target)?;
        } else {
            let binding = VarBinding {
                owner: VarTableOwner::Frame(self.current_level()),
                name: local.to_owned(),
            };
            self.bind_link_var(&binding, target)?;
        }
        Ok(())
    }

    /// Install a link without discarding observable local state. Tcl reuses an
    /// untraced undefined shell, and it may retarget an existing link, but a
    /// defined scalar/array or a trace-only shell is an `upvar` error.
    fn bind_link_var(&mut self, binding: &VarBinding, target: VarId) -> Result<(), UpvarLinkError> {
        self.bind_link_var_with_origin(binding, target, FrameLinkOrigin::Ordinary)
    }

    fn bind_link_var_with_origin(
        &mut self,
        binding: &VarBinding,
        target: VarId,
        origin: FrameLinkOrigin,
    ) -> Result<(), UpvarLinkError> {
        if let Some(raw) = self
            .var_table(binding.owner)
            .and_then(|table| table.get(&binding.name))
            .copied()
        {
            if raw == target {
                return Err(UpvarLinkError::SelfLink);
            }
            match self.var_arena.get(raw).map(crate::vars::VarCell::state) {
                Some(Local::Link(_)) => {}
                Some(Local::Undefined) => {
                    if self
                        .var_arena
                        .resolve(raw)
                        .is_some_and(|id| self.var_traces.contains_key(&id))
                    {
                        return Err(UpvarLinkError::Traced);
                    }
                }
                Some(Local::Scalar(_) | Local::Array(_)) => {
                    let traced = self
                        .var_arena
                        .resolve(raw)
                        .is_some_and(|id| self.var_traces.contains_key(&id));
                    return Err(if traced {
                        UpvarLinkError::Traced
                    } else {
                        UpvarLinkError::Exists
                    });
                }
                None => return Err(UpvarLinkError::Exists),
            }
        }
        self.bind_new_link(binding, target, origin)
            .map(|_| ())
            .ok_or(UpvarLinkError::TargetNamespace)
    }

    /// Whether a `namespace eval`/`inscope` body is *directly* executing in the
    /// current frame. Returns `false` inside a proc called from such a body —
    /// a proc activation has its own scope where unqualified names are locals,
    /// not namespace variables. Equality with the innermost recorded entry
    /// distinguishes direct execution from a nested activation.
    pub(crate) fn in_ns_script(&self) -> bool {
        self.ns_script_frames.last() == Some(&self.frames.len())
    }

    /// Enter/leave a `namespace eval`/`inscope` body (around its evaluation).
    /// The body runs in the current frame, so we remember that frame depth.
    pub(crate) fn enter_ns_script(&mut self) {
        let depth = self.frames.len();
        self.ns_script_frames.push(depth);
    }
    pub(crate) fn leave_ns_script(&mut self) {
        self.ns_script_frames.pop();
    }

    fn var_table(&self, owner: VarTableOwner) -> Option<&VarTable> {
        match owner {
            VarTableOwner::Frame(level) => self.frames.get(level).map(|frame| &frame.locals),
            VarTableOwner::Namespace(ROOT_NS) => self.frames.first().map(|frame| &frame.locals),
            VarTableOwner::Namespace(id) => self.ns_vars.get(&id),
        }
    }

    fn var_table_mut(&mut self, owner: VarTableOwner) -> Option<&mut VarTable> {
        match owner {
            VarTableOwner::Frame(level) => {
                self.frames.get_mut(level).map(|frame| &mut frame.locals)
            }
            VarTableOwner::Namespace(ROOT_NS) => {
                self.frames.first_mut().map(|frame| &mut frame.locals)
            }
            VarTableOwner::Namespace(id) => self.ns_vars.get_mut(&id),
        }
    }

    fn namespace_var_token(&self, start: usize, parent: &[String], absolute: bool) -> Option<NsId> {
        if parent.is_empty() {
            return Some(ROOT_NS);
        }
        if absolute {
            return self.ns_intern.get(parent).copied();
        }
        let current_id = self.ns_id_stack.get(start).copied().unwrap_or(ROOT_NS);
        if self.ns_path(current_id) == parent {
            return Some(current_id);
        }
        if let Some(record) = self.retained_record_of(current_id)
            && let Some(id) = record.subtree.get(parent)
        {
            return Some(*id);
        }
        self.ns_intern.get(parent).copied()
    }

    /// Resolve a written base name to the frame or namespace-token table that
    /// owns its binding. No cell is created here.
    fn var_binding_from(&self, name: &str, start: usize) -> Option<VarBinding> {
        if tcl_syntax::naming::is_qualified(name.as_bytes()) {
            let tail =
                String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(name.as_bytes()))
                    .into_owned();
            let mut qualifiers = tcl_syntax::naming::qualifier_segments_owned(name);
            if !tail.is_empty() {
                qualifiers.pop();
            }
            let context = self.ns_id_stack.get(start).copied().unwrap_or(ROOT_NS);
            let absolute = name.starts_with("::");
            let mut parent = if absolute {
                Vec::new()
            } else {
                self.ns_path(context)
            };
            let context_length = parent.len();
            parent.extend(qualifiers);
            let primary = self.namespace_var_token(start, &parent, absolute);
            let holds = |id| {
                self.var_table(VarTableOwner::Namespace(id))
                    .is_some_and(|table| table.contains_key(&tail))
            };
            let id = if !absolute
                && context_length != 0
                && self.ns_var_global_fallback()
                && !primary.is_some_and(holds)
            {
                self.namespace_var_token(start, &parent[context_length..], true)
                    .filter(|id| holds(*id))
                    .or(primary)?
            } else {
                primary?
            };
            return Some(VarBinding {
                owner: VarTableOwner::Namespace(id),
                name: tail,
            });
        }

        if start == 0 {
            return Some(VarBinding {
                owner: VarTableOwner::Namespace(ROOT_NS),
                name: name.to_owned(),
            });
        }
        let frame = self.frames.get(start)?;
        if frame.locals.contains_key(name) {
            return Some(VarBinding {
                owner: VarTableOwner::Frame(start),
                name: name.to_owned(),
            });
        }
        if frame.ns_eval.is_some() {
            let id = self.ns_id_stack.get(start).copied().unwrap_or(ROOT_NS);
            let ns_has = self
                .var_table(VarTableOwner::Namespace(id))
                .is_some_and(|table| table.contains_key(name));
            let global_has = self
                .var_table(VarTableOwner::Namespace(ROOT_NS))
                .is_some_and(|table| table.contains_key(name));
            let owner = if self.ns_var_global_fallback() && !ns_has && global_has {
                VarTableOwner::Namespace(ROOT_NS)
            } else {
                VarTableOwner::Namespace(id)
            };
            return Some(VarBinding {
                owner,
                name: name.to_owned(),
            });
        }
        Some(VarBinding {
            owner: VarTableOwner::Frame(start),
            name: name.to_owned(),
        })
    }

    fn namespace_child_token(&self, parent: NsId, simple: &str) -> Option<NsId> {
        self.retained_record_of(parent)
            .and_then(|record| {
                record.subtree.values().find_map(|candidate| {
                    (self.ns_parents.get(candidate.0 as usize).copied().flatten() == Some(parent)
                        && self
                            .ns_arena
                            .get(candidate.0 as usize)
                            .and_then(|path| path.last())
                            .is_some_and(|tail| tail == simple))
                    .then_some(*candidate)
                })
            })
            .or_else(|| self.ns_children.get(&(parent, simple.to_owned())).copied())
    }

    fn namespace_var_binding_from_token(&self, namespace: NsId, name: &str) -> Option<VarBinding> {
        if !tcl_syntax::naming::is_qualified(name.as_bytes()) {
            return Some(VarBinding {
                owner: VarTableOwner::Namespace(namespace),
                name: name.to_owned(),
            });
        }
        let simple =
            String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(name.as_bytes()))
                .into_owned();
        let mut qualifiers = tcl_syntax::naming::qualifier_segments_owned(name);
        if !simple.is_empty() {
            qualifiers.pop();
        }
        let mut owner = if name.starts_with("::") {
            ROOT_NS
        } else {
            namespace
        };
        for segment in qualifiers {
            owner = self.namespace_child_token(owner, &segment)?;
        }
        Some(VarBinding {
            owner: VarTableOwner::Namespace(owner),
            name: simple,
        })
    }

    fn bound_var_id(&self, binding: &VarBinding) -> Option<VarId> {
        let id = *self.var_table(binding.owner)?.get(&binding.name)?;
        self.var_arena.resolve(id)
    }

    fn resolve_var_from(&self, name: &str, start: usize) -> Option<ResolvedVar> {
        let (base, elem) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        let binding = self.var_binding_from(base, start)?;
        let base_id = self.bound_var_id(&binding);
        let id = match (base_id, elem) {
            (Some(base_id), Some(key)) => match self.var_arena.get(base_id)?.state() {
                VarState::Array(elements) => elements
                    .get(key)
                    .copied()
                    .and_then(|id| self.var_arena.resolve(id)),
                _ => None,
            },
            (id, None) => id,
            (None, Some(_)) => None,
        };
        Some(ResolvedVar {
            binding,
            base_id,
            id,
            elem: elem.map(str::to_owned),
        })
    }

    fn bind_new_var(&mut self, binding: &VarBinding, state: VarState) -> Option<VarId> {
        let id = self.var_arena.alloc(state)?;
        self.install_new_var(binding, id);
        Some(id)
    }

    fn bind_new_link(
        &mut self,
        binding: &VarBinding,
        target: VarId,
        origin: FrameLinkOrigin,
    ) -> Option<VarId> {
        let id = self.var_arena.alloc_link(target, origin)?;
        self.install_new_var(binding, id);
        self.note_native_hook_link(binding, target);
        Some(id)
    }

    fn install_new_var(&mut self, binding: &VarBinding, id: VarId) {
        let old = self
            .var_table_mut(binding.owner)
            .expect("resolved variable owner has a table")
            .insert(binding.name.clone(), id);
        self.var_arena.bind(id);
        if let Some(old) = old {
            self.purge_variable_cell(old);
            self.var_arena.unbind(old);
        }
    }

    fn ensure_base_var_from(&mut self, name: &str, start: usize) -> Option<(VarBinding, VarId)> {
        let binding = self.var_binding_from(name, start)?;
        let id = self
            .bound_var_id(&binding)
            .or_else(|| self.bind_new_var(&binding, VarState::Undefined))?;
        Some((binding, id))
    }

    /// Resolve an upvar target once and materialise its undefined cell. An
    /// element target creates the containing array and its own stable element
    /// cell, just as Tcl's `MakeUpvar` does.
    fn ensure_target_var_from(&mut self, name: &str, start: usize) -> Option<VarId> {
        let (base, elem) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        let (binding, _) = self.ensure_base_var_from(base, start)?;
        self.ensure_target_var_at_binding(&binding, elem)
    }

    /// As [`Self::ensure_target_var_from`], with the reason for a refusal.
    pub(crate) fn link_target_from(
        &mut self,
        name: &str,
        start: usize,
    ) -> Result<VarId, UpvarLinkError> {
        let (base, element) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        let binding = self
            .var_binding_from(base, start)
            .ok_or(UpvarLinkError::TargetNamespace)?;
        self.link_target_at_binding(&binding, element)
    }

    fn link_target_at_binding(
        &mut self,
        binding: &VarBinding,
        element: Option<&str>,
    ) -> Result<VarId, UpvarLinkError> {
        self.ensure_target_var_at_binding(binding, element)
            .ok_or(if element.is_some() {
                UpvarLinkError::TargetNotArray
            } else {
                UpvarLinkError::TargetNamespace
            })
    }

    fn ensure_target_var_at_binding(
        &mut self,
        binding: &VarBinding,
        element: Option<&str>,
    ) -> Option<VarId> {
        let base_id = self
            .bound_var_id(binding)
            .or_else(|| self.bind_new_var(binding, VarState::Undefined))?;
        let Some(key) = element else {
            return Some(base_id);
        };
        match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
            // An element holds no array of its own.
            Some(Local::Undefined) if self.var_arena.element_parent(base_id).is_some() => {
                return None;
            }
            Some(Local::Undefined) => {
                if !self
                    .var_arena
                    .replace_state(base_id, Local::Array(VarTable::new()))
                {
                    return None;
                }
            }
            Some(Local::Array(_)) => {}
            Some(Local::Scalar(_) | Local::Link(_)) | None => return None,
        }
        if let Some(id) = match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.get(key).copied(),
            _ => None,
        } {
            return self.var_arena.resolve(id);
        }
        let element_id = self
            .var_arena
            .alloc_element(Local::Undefined, base_id, key.to_owned())?;
        let inserted = self
            .var_arena
            .array_insert(base_id, key.to_owned(), element_id);
        if inserted {
            self.var_arena.bind(element_id);
            Some(element_id)
        } else {
            self.var_arena.discard_unbound(element_id);
            None
        }
    }

    /// Remove the binding reached by a resolved access while preserving a
    /// target cell that still has `upvar` links. Linked cells become undefined
    /// in place so every alias continues to share the same identity.
    fn unbind_resolved(&mut self, resolved: &ResolvedVar) -> bool {
        let Some(id) = resolved.id else {
            return false;
        };
        let Some(state) = self.var_arena.get(id).map(crate::vars::VarCell::state) else {
            return false;
        };
        let existed = matches!(state, Local::Scalar(_) | Local::Array(_));
        self.drop_array_descendant_traces(id);
        let recover_linked_array = self.runtime_version.traces_recover_linked_array_element();
        self.var_arena.invalidate_searches_for_unset(
            id,
            resolved.base_id.filter(|_| resolved.elem.is_some()),
            recover_linked_array,
        );
        // This storage-only path runs no child unset callbacks, so release
        // the detached table and its bindings immediately.
        if let Some(Local::Array(elements)) = self.var_arena.unset_state(id) {
            for element in elements.into_values() {
                self.var_arena.unbind(element);
            }
        }

        let raw = if let Some(key) = &resolved.elem {
            let Some(base_id) = resolved.base_id else {
                return existed;
            };
            match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
                Some(Local::Array(elements)) => elements.get(key).copied(),
                _ => None,
            }
        } else {
            self.var_table(resolved.binding.owner)
                .and_then(|table| table.get(&resolved.binding.name))
                .copied()
        };
        let Some(raw) = raw else {
            return existed;
        };
        if matches!(
            self.var_arena.get(raw).map(crate::vars::VarCell::state),
            Some(Local::Link(_))
        ) || self.var_arena.has_link_refs(id)
            || self.var_arena.has_operation_refs(id)
        {
            return existed;
        }
        if let Some(key) = &resolved.elem {
            if let Some(base_id) = resolved.base_id {
                let _ = self.var_arena.array_remove(base_id, key);
            }
        } else if let Some(table) = self.var_table_mut(resolved.binding.owner) {
            table.remove(&resolved.binding.name);
        }
        self.const_vars.remove(&id);
        self.var_arena.unbind(raw);
        existed
    }

    /// Canonicalise a written variable name in the namespace belonging to
    /// explicit frame `level`. This is the frame-addressed half of the shared
    /// variable resolver: `upvar 1 rel::x` resolves `rel` in the caller's
    /// namespace, not the active callee's.
    fn canonical_var_name_from(&self, name: &str, level: usize) -> String {
        if !tcl_syntax::naming::is_qualified(name.as_bytes()) {
            return name.to_owned();
        }
        let namespace = self.ns_stack.get(level).map_or("", String::as_str);
        tcl_syntax::naming::qualify(namespace, name)
    }

    /// Validate the namespace portion of a qualified variable write.  Tcl's
    /// `TclGetNamespaceForQualName` rejects a missing parent namespace rather
    /// than creating it implicitly. `key` is the element word of a write to
    /// `name(key)`.
    fn validate_var_parent(&self, name: &str, key: Option<&str>) -> Result<(), Completion<Value>> {
        if tcl_syntax::naming::is_qualified(name.as_bytes())
            && self.var_binding_from(name, self.current_level()).is_none()
        {
            return Err(completion_from_cmd_error(CmdError::variable(
                VarOp::Set,
                name,
                key,
                VarMiss::ParentNamespace,
                VarLookup::Name,
            )));
        }
        Ok(())
    }

    /// Whether the parent namespace of a variable base exists. Element syntax
    /// is removed before qualification, so `v(x::y)` keeps `::` as key data.
    pub(crate) fn var_parent_exists(&self, name: &str) -> bool {
        self.var_parent_exists_from(self.current_level(), name)
    }

    /// [`Self::var_parent_exists`] in the namespace context of explicit frame
    /// `level`. Target validation and target lookup must use the same context;
    /// otherwise `upvar` can validate one namespace and install a link into
    /// another.
    fn var_parent_exists_from(&self, level: usize, name: &str) -> bool {
        let base = tcl_syntax::naming::split_element_ref(name).map_or(name, |(base, _)| base);
        if !tcl_syntax::naming::is_qualified(base.as_bytes()) {
            return true;
        }
        let rooted = self.canonical_var_name_from(base, level);
        let (parent, _) = tcl_syntax::naming::key_holder_and_tail(&rooted);
        self.namespace_exists(parent.strip_prefix("::").unwrap_or(parent))
    }

    /// Read a scalar (following links). A link may resolve to an array element
    /// name (`upvar 0 arr(key) alias`), in which case the element is read.
    #[must_use]
    pub fn get_var(&self, name: &str) -> Option<Value> {
        self.get_var_from(self.current_level(), name)
    }

    /// Write a scalar with no trace firing (frame argument binding, rollback).
    /// A link resolving to an array element name writes that element.
    fn write_scalar_raw(&mut self, name: &str, value: Value) {
        let Some(resolved) = self.resolve_var_from(name, self.current_level()) else {
            return;
        };
        if let Some(id) = resolved.id {
            self.drop_array_descendant_traces(id);
            let _ = self.var_arena.replace_state(id, Local::Scalar(value));
        } else if let Some(key) = resolved.elem {
            if let Some(base_id) = resolved.base_id {
                let Some(element_id) =
                    self.var_arena
                        .alloc_element(Local::Scalar(value), base_id, key.clone())
                else {
                    return;
                };
                let inserted = self.var_arena.array_insert(base_id, key, element_id);
                if inserted {
                    self.var_arena.bind(element_id);
                } else {
                    self.var_arena.discard_unbound(element_id);
                }
            }
        } else {
            let _ = self.bind_new_var(&resolved.binding, Local::Scalar(value));
        }
    }

    /// Whether a scalar write to `name` would land on an existing array variable
    /// — a `can't set "x": variable is array` error rather than a silent
    /// overwrite (the resolution mirrors [`write_scalar_raw`](Self::write_scalar_raw)).
    fn scalar_write_hits_array(&self, name: &str) -> bool {
        let Some(resolved) = self.resolve_var_from(name, self.current_level()) else {
            return false;
        };
        resolved.elem.is_none()
            && matches!(
                resolved
                    .id
                    .and_then(|id| self.var_arena.get(id))
                    .map(crate::vars::VarCell::state),
                Some(Local::Array(_))
            )
    }

    /// Mark `name`'s scalar cell as a `const` (immutable).
    pub(crate) fn mark_constant(&mut self, name: &str) {
        if let Some(id) = self
            .resolve_var_from(name, self.current_level())
            .and_then(|resolved| resolved.id)
        {
            self.const_vars.insert(id);
        }
    }

    /// Whether `name` resolves to a `const` cell.
    pub(crate) fn is_constant(&self, name: &str) -> bool {
        self.is_constant_from(self.current_level(), name)
    }

    /// Whether `name`, resolved as if `start` were active, is a `const` cell.
    fn is_constant_from(&self, start: usize, name: &str) -> bool {
        self.resolve_var_from(name, start)
            .and_then(|resolved| resolved.id)
            .is_some_and(|id| self.const_vars.contains(&id))
    }

    /// Write a scalar, firing `write` traces afterwards. A callback error
    /// fails the *command* but leaves the new value stored: C swaps the value
    /// into the cell before calling the traces and its error path jumps
    /// straight to `cleanup`, which never restores the old one
    /// (`TclPtrSetVarIdx`, `tclVar.c` 9.0.4:1913 — value in at :2023-2032,
    /// traces at :2040-2046, `cleanup:` at :2070; same shape in 8.6.16). A
    /// cell the write created therefore survives too.
    ///
    /// A name that spells an array element writes the element, creating the
    /// array, as `Tcl_ObjSetVar2` reads a name with no element word: every
    /// command that stores into a variable it is named (`catch`, `foreach`,
    /// `lassign`, `scan`, …) takes `a(k)` so.
    pub fn set_var(&mut self, name: &str, value: Value) -> Result<(), Completion<Value>> {
        if let Some((base, key)) = elem_ref(name) {
            let (base, key) = (base.to_owned(), key.to_owned());
            return self.set_array_elem(&base, &key, value);
        }
        self.confine_store(name, self.current_level())?;
        self.validate_var_parent(name, None)?;
        if self
            .resolve_var_from(name, self.current_level())
            .filter(|resolved| resolved.elem.is_none())
            .and_then(|resolved| resolved.id)
            .is_some_and(|id| !self.var_arena.element_is_attached(id))
        {
            return Err(completion_from_cmd_error(CmdError::variable(
                VarOp::Set,
                name,
                None,
                VarMiss::DetachedElement,
                VarLookup::Name,
            )));
        }
        if self.is_constant(name) {
            return Err(completion_from_cmd_error(CmdError::variable(
                VarOp::Set,
                name,
                None,
                VarMiss::Constant,
                VarLookup::Name,
            )));
        }
        if self.scalar_write_hits_array(name) {
            return Err(completion_from_cmd_error(CmdError::variable(
                VarOp::Set,
                name,
                None,
                VarMiss::IsArray,
                VarLookup::Name,
            )));
        }
        self.write_scalar_raw(name, value);
        if !self.var_trace_may_fire(name) {
            return Ok(());
        }
        self.fire_var_traces(name, "write")
    }

    /// Remove a scalar; returns whether it existed.
    ///
    /// C's `UnsetVarStruct` (`tclVar.c` 9.0.4:2560-2745) marks the variable
    /// undefined and moves its trace list off the cell **before** the unset
    /// callbacks run, then frees whatever list is left. So a callback sees the
    /// variable already gone, a value it stores survives the unset, and the
    /// revived variable carries no traces — not even a write trace that would
    /// otherwise have fired on that store. The trace key is resolved *before*
    /// the removal: resolution can depend on the cell still existing.
    pub fn unset_var(&mut self, name: &str) -> bool {
        let Some(resolved) = self.resolve_var_from(name, self.current_level()) else {
            return false;
        };
        self.unset_resolved(name, &resolved)
    }

    fn unset_resolved(&mut self, name: &str, resolved: &ResolvedVar) -> bool {
        let traced_cell = self.trace_cell_from_resolved(resolved);
        let Some((existed, old_state)) = self.detach_variable_state(resolved) else {
            return false;
        };

        if let Some(cell) = traced_cell {
            self.fire_taken_unset(name, None, cell, true);
        }

        // An array's old element table is detached from the parent before its
        // callback, then visited one cell at a time. Later old elements remain
        // live while an earlier callback runs, and callback-created elements
        // belong to the revived array rather than this destruction pass.
        if let Local::Array(elements) = old_state {
            for (element, raw_id) in elements {
                let Some(id) = self.var_arena.resolve(raw_id) else {
                    self.var_arena.unbind(raw_id);
                    continue;
                };
                let _ = self.var_arena.take_state(id);
                let cell = VarTraceCell {
                    id: Some(id),
                    array: resolved.id,
                    elem: Some(element.clone()),
                };
                let spelling = format!("{name}({element})");
                self.fire_taken_unset(&spelling, Some(name), cell, false);
                // A whole-array destruction retires the old element even when
                // its callback wrote through an alias. A surviving alias keeps
                // this identity as a detached, undefined element; it cannot
                // retarget a later same-name element.
                let _ = self.var_arena.replace_state(id, Local::Undefined);
                self.const_vars.remove(&id);
                self.var_arena.unbind(raw_id);
            }
        }
        existed
    }

    /// Retire one binding whose frame/namespace owner has already been
    /// detached. The stable cell identity remains available while callbacks
    /// run, but any value or trace recreated through an alias is forcibly
    /// discarded because the owner itself is dying.
    fn destroy_owned_variable(&mut self, name: &str, raw_id: VarId, reported_name1: Option<&str>) {
        let Some(id) = self.var_arena.resolve(raw_id) else {
            self.purge_variable_cell(raw_id);
            self.var_arena.unbind(raw_id);
            return;
        };
        let old_state = self.var_arena.take_state(id).unwrap_or(Local::Undefined);
        let cell = VarTraceCell {
            id: Some(id),
            array: None,
            elem: None,
        };
        self.fire_taken_unset(name, reported_name1, cell, true);

        if let Local::Array(elements) = old_state {
            for (element, raw_element) in elements {
                let Some(element_id) = self.var_arena.resolve(raw_element) else {
                    self.var_arena.unbind(raw_element);
                    continue;
                };
                let _ = self.var_arena.take_state(element_id);
                let cell = VarTraceCell {
                    id: Some(element_id),
                    array: Some(id),
                    elem: Some(element.clone()),
                };
                let spelling = format!("{name}({element})");
                self.fire_taken_unset(&spelling, reported_name1.or(Some(name)), cell, false);
                self.purge_variable_cell(raw_element);
                self.var_arena.unbind(raw_element);
            }
        }
        self.purge_variable_cell(raw_id);
        self.var_arena.unbind(raw_id);
    }

    /// Discard one cell owned by a dying frame/namespace without firing newly
    /// installed traces. Array children are purged recursively; link cells are
    /// unbound without touching their targets.
    fn purge_variable_cell(&mut self, raw_id: VarId) {
        if let Some(Local::Link(target)) =
            self.var_arena.get(raw_id).map(crate::vars::VarCell::state)
        {
            let target = *target;
            let _ = self.var_arena.replace_state(raw_id, Local::Undefined);
            self.discard_undefined_variable(target);
            return;
        }
        let Some(id) = self.var_arena.resolve(raw_id) else {
            let _ = self.var_arena.replace_state(raw_id, Local::Undefined);
            return;
        };
        self.drop_var_traces(id);
        if let Some(Local::Array(elements)) = self.var_arena.take_state(id) {
            for child in elements.into_values() {
                self.purge_variable_cell(child);
                self.var_arena.unbind(child);
            }
        }
        let _ = self.var_arena.replace_state(id, Local::Undefined);
        self.const_vars.remove(&id);
    }

    /// Remove every callback pinned to one stable variable cell. Lifecycle
    /// paths that intentionally do not execute callbacks still must release
    /// their pin before the final binding is dropped.
    fn drop_var_traces(&mut self, id: VarId) {
        if self.var_traces.remove(&id).is_some() {
            self.var_arena.unpin(id);
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
    }

    /// Retire trace pins below an array before a no-callback storage mutation
    /// releases the element bindings. The arena owns state/bindings and this
    /// VM owner owns callbacks, so every raw replacement funnels through this
    /// bridge instead of leaving trace-pinned, unreachable element cells.
    fn drop_array_descendant_traces(&mut self, id: VarId) {
        let children: Vec<VarId> = match self.var_arena.get(id).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.values().copied().collect(),
            Some(Local::Undefined | Local::Scalar(_) | Local::Link(_)) | None => Vec::new(),
        };
        for raw in children {
            if let Some(child) = self.var_arena.resolve(raw) {
                self.drop_array_descendant_traces(child);
                self.drop_var_traces(child);
                self.const_vars.remove(&child);
            }
        }
    }

    fn detach_variable_state(&mut self, resolved: &ResolvedVar) -> Option<(bool, VarState)> {
        let id = resolved.id?;
        let raw = if let Some(key) = &resolved.elem {
            let base_id = resolved.base_id?;
            match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
                Some(Local::Array(elements)) => elements.get(key).copied(),
                _ => None,
            }
        } else {
            self.var_table(resolved.binding.owner)
                .and_then(|table| table.get(&resolved.binding.name))
                .copied()
        }?;
        let raw_is_link = matches!(
            self.var_arena.get(raw).map(crate::vars::VarCell::state),
            Some(Local::Link(_))
        );
        let recover_linked_array = self.runtime_version.traces_recover_linked_array_element();
        self.var_arena.invalidate_searches_for_unset(
            id,
            resolved.base_id.filter(|_| resolved.elem.is_some()),
            recover_linked_array,
        );
        let old = self.var_arena.unset_state(id)?;
        let existed = matches!(old, Local::Scalar(_) | Local::Array(_));
        if !raw_is_link
            && !self.var_arena.has_link_refs(id)
            && !self.var_arena.has_operation_refs(id)
        {
            if let Some(key) = &resolved.elem {
                if let Some(base_id) = resolved.base_id {
                    let _ = self.var_arena.array_remove(base_id, key);
                }
            } else if let Some(table) = self.var_table_mut(resolved.binding.owner) {
                table.remove(&resolved.binding.name);
            }
            self.const_vars.remove(&id);
            self.var_arena.unbind(raw);
        }
        Some((existed, old))
    }

    fn fire_taken_unset(
        &mut self,
        name: &str,
        reported_name1: Option<&str>,
        cell: VarTraceCell,
        include_array: bool,
    ) {
        let Some(id) = cell.id else {
            return;
        };
        let taken = self.var_traces.remove(&id);
        let has_array_trace = include_array
            && cell
                .array_id()
                .is_some_and(|array| self.var_traces.contains_key(&array));
        let had_taken = taken.is_some();
        if !had_taken && !has_array_trace {
            return;
        }
        if had_taken {
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
        let _ = self.fire_var_traces_taken(
            name,
            "unset",
            reported_name1,
            Some(TakenVarTraces {
                cell,
                entries: taken.unwrap_or_default(),
                include_array,
            }),
        );
        if had_taken {
            self.var_arena.unpin(id);
        }
    }

    /// Unset a single variable by name, the shared core of the `unset` command
    /// and the unset opcodes. An `a(k)` array element is removed via
    /// [`array_unset_elem`](Self::array_unset_elem) (which splits the base/key);
    /// a scalar/array variable is removed via [`unset_var`](Self::unset_var).
    /// When `complain` is set and the variable did not exist, this returns the
    /// Tcl diagnostic that distinguishes a missing variable, a scalar used as
    /// an array, and a missing array element.
    pub(crate) fn unset_one(
        &mut self,
        name: &str,
        complain: bool,
    ) -> Result<(), Completion<Value>> {
        self.unset_one_as(name, complain, VarLookup::Name)
    }

    /// [`Self::unset_one`] for a variable found by `lookup`.
    pub(crate) fn unset_one_as(
        &mut self,
        name: &str,
        complain: bool,
        lookup: VarLookup,
    ) -> Result<(), Completion<Value>> {
        // Confined stores refuse a removal outside the activation, whether
        // or not the variable is there to remove.
        self.confine_unset(name, self.current_level())?;
        if let Some((array, key)) = elem_ref(name) {
            let miss =
                complain.then(|| self.variable_error(VarOp::Unset, array, Some(key), lookup));
            let existed = self.array_unset_elem_spelled(array, key);
            if !existed && let Some(miss) = miss {
                return Err(completion_from_cmd_error(miss));
            }
            return Ok(());
        }
        // A constant cannot be unset; `-nocomplain` leaves it intact (var-26.12).
        if self.is_constant(name) {
            if complain {
                return Err(completion_from_cmd_error(CmdError::variable(
                    VarOp::Unset,
                    name,
                    None,
                    VarMiss::Constant,
                    lookup,
                )));
            }
            return Ok(());
        }
        let miss = complain.then(|| self.variable_error(VarOp::Unset, name, None, lookup));
        if !self.unset_var(name)
            && let Some(miss) = miss
        {
            return Err(completion_from_cmd_error(miss));
        }
        Ok(())
    }

    // frame-addressed storage (the `VarStore` `FrameId`-honouring path)
    //
    // These resolve `name` starting from an *explicit* frame (following links),
    // touching only storage: no current-eval-context namespace fallback and no
    // trace firing (both are current-frame concerns). The `VarStore` impl uses
    // them only for a non-current `FrameId`; a `FrameId` equal to the current
    // frame delegates to the full inherent accessors above, so the common case
    // keeps its exact behaviour (fallback + traces).

    /// Frame-addressed scalar read (the storage half of [`get_var`](Self::get_var)).
    pub(crate) fn get_var_from(&self, start: usize, name: &str) -> Option<Value> {
        let id = self.resolve_var_from(name, start)?.id?;
        self.read_cell_value(id)
    }

    /// Frame-addressed scalar write (the storage half of
    /// [`write_scalar_raw`](Self::write_scalar_raw)).
    pub(crate) fn write_scalar_from(&mut self, start: usize, name: &str, value: Value) {
        let Some(resolved) = self.resolve_var_from(name, start) else {
            return;
        };
        if let Some(id) = resolved.id {
            self.drop_array_descendant_traces(id);
            let _ = self.var_arena.replace_state(id, Local::Scalar(value));
        } else if resolved.elem.is_none() {
            let _ = self.bind_new_var(&resolved.binding, Local::Scalar(value));
        }
    }

    /// Frame-addressed scalar existence (the storage half of
    /// [`var_exists`](Self::var_exists)).
    pub(crate) fn exists_from(&self, start: usize, name: &str) -> bool {
        self.resolve_var_from(name, start)
            .and_then(|resolved| resolved.id)
            .and_then(|id| self.var_arena.get(id))
            .is_some_and(|cell| matches!(cell.state(), Local::Scalar(_) | Local::Array(_)))
    }

    /// Frame-addressed unset (storage only — no unset-trace firing).
    pub(crate) fn unset_from(&mut self, start: usize, name: &str) -> bool {
        let Some(resolved) = self.resolve_var_from(name, start) else {
            return false;
        };
        self.unbind_storage_resolved(&resolved)
    }

    /// Storage-only destruction shared by frame-addressed whole-variable and
    /// element façades. No callback runs, so the reached cell's trace pin is
    /// retired after the binding/state transition.
    fn unbind_storage_resolved(&mut self, resolved: &ResolvedVar) -> bool {
        let id = resolved.id;
        let existed = self.unbind_resolved(resolved);
        if let Some(id) = id {
            self.drop_var_traces(id);
        }
        existed
    }

    /// Whether a scalar or array variable named `name` exists (`info exists`).
    pub(crate) fn has_var(&self, name: &str) -> bool {
        self.resolve_var_from(name, self.current_level())
            .and_then(|resolved| resolved.id)
            .and_then(|id| self.var_arena.get(id))
            .is_some_and(|cell| matches!(cell.state(), Local::Scalar(_) | Local::Array(_)))
    }

    /// Whether `name` resolves to an array variable (the `set a` array/scalar
    /// diagnostic; `array exists`).
    pub(crate) fn var_is_array(&self, name: &str) -> bool {
        self.resolve_var_from(name, self.current_level())
            .and_then(|resolved| resolved.id)
            .and_then(|id| self.var_arena.get(id))
            .is_some_and(|cell| matches!(cell.state(), Local::Array(_)))
    }

    /// Why an access of `base` (`key` for an element) by `op` found nothing,
    /// read from the current state. An unset trace may delete or retype the
    /// parent array, so an unset classifies its miss before teardown starts.
    pub(crate) fn variable_miss(&self, op: VarOp, base: &str, key: Option<&str>) -> VarMiss {
        self.classify_variable_miss(op, base, key, false)
    }

    fn classify_variable_miss(
        &self,
        op: VarOp,
        base: &str,
        key: Option<&str>,
        creates: bool,
    ) -> VarMiss {
        let binding = self.var_binding_from(base, self.current_level());
        if creates && binding.is_none() && tcl_syntax::naming::is_qualified(base.as_bytes()) {
            return VarMiss::ParentNamespace;
        }
        let cell_id = binding
            .as_ref()
            .and_then(|binding| self.bound_var_id(binding));
        if key.is_some() && cell_id.is_some_and(|id| self.var_arena.element_parent(id).is_some()) {
            return VarMiss::NotArray;
        }
        let cell = cell_id.and_then(|id| self.var_arena.get(id));
        let (shape, found) = match cell.map(crate::vars::VarCell::state) {
            Some(Local::Scalar(_)) => (VarShape::Scalar, key.map(|_| false)),
            Some(Local::Array(elements)) => {
                (VarShape::Array, key.map(|key| elements.contains_key(key)))
            }
            _ => {
                let undefined = cell.is_some()
                    || self
                        .frames
                        .last()
                        .and_then(|frame| frame.compiled_body.as_ref())
                        .is_some_and(|body| body.lvt.is_source_local(base));
                let shape = if undefined {
                    VarShape::Undefined
                } else {
                    VarShape::Missing
                };
                (shape, key.map(|_| false))
            }
        };
        classify_miss(op, shape, found)
    }

    /// Whether `base` is a scalar, which an element access fails to look up.
    pub(crate) fn scalar_used_as_array(&self, base: &str) -> bool {
        self.has_var(base) && !self.var_is_array(base)
    }

    /// The error of a failed access of `base` (`key` for an element) by
    /// `op`, classified by [`Self::variable_miss`].
    pub(crate) fn variable_error(
        &self,
        op: VarOp,
        base: &str,
        key: Option<&str>,
        lookup: VarLookup,
    ) -> CmdError {
        CmdError::variable(op, base, key, self.variable_miss(op, base, key), lookup)
    }

    /// The error of a failed read of `name`, an element when spelt `a(k)`,
    /// looked up by name.
    pub(crate) fn read_miss_error(&self, name: &str) -> CmdError {
        let (base, key) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        self.variable_error(VarOp::Read, base, key, VarLookup::Name)
    }

    /// The error of a traced read of `name` by `lookup`, from the miss
    /// [`Self::read_var_traced_or_miss`] reported or else the current state.
    pub(crate) fn traced_read_miss(
        &self,
        name: &str,
        miss: Option<VarMiss>,
        lookup: VarLookup,
    ) -> Completion<Value> {
        let (base, key) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        let miss = miss.unwrap_or_else(|| self.variable_miss(VarOp::Read, base, key));
        completion_from_cmd_error(CmdError::variable(VarOp::Read, base, key, miss, lookup))
    }

    /// [`Self::read_miss_error`] as an error completion.
    pub(crate) fn read_miss(&self, name: &str) -> Completion<Value> {
        completion_from_cmd_error(self.read_miss_error(name))
    }

    /// Ensure `name` is an array (creating an empty one if unset) — `array set
    /// name {}` with an empty value list still materialises the array (C's
    /// `TclArraySet`). A scalar `name` errors `variable isn't array`; this is the
    /// empty-list path, which C words under the command (`can't array set "n"`),
    /// unlike the per-element write that names `n(key)`.
    pub(crate) fn ensure_array(&mut self, name: &str) -> Result<(), Completion<Value>> {
        let Some((binding, id)) = self.ensure_base_var_from(name, self.current_level()) else {
            return Err(err(format!(
                "can't array set \"{name}\": parent namespace doesn't exist"
            )));
        };
        match self.var_arena.get(id).map(crate::vars::VarCell::state) {
            Some(Local::Array(_)) => {}
            Some(Local::Undefined) if self.var_arena.element_parent(id).is_none() => {
                let _ = self
                    .var_arena
                    .replace_state(id, Local::Array(VarTable::new()));
            }
            Some(Local::Scalar(_) | Local::Undefined) => {
                return Err(err_with_code(
                    format!("can't array set \"{name}\": variable isn't array"),
                    "TCL WRITE ARRAY",
                ));
            }
            Some(Local::Link(_)) | None => {
                let _ = self.bind_new_var(&binding, Local::Array(VarTable::new()));
            }
        }
        Ok(())
    }

    /// Materialise the unresolved variable cell used by `trace add variable`.
    /// This is deliberately not a write: Tcl keeps the cell unset, so `info
    /// exists` remains false until the caller actually stores a value.
    pub(crate) fn ensure_trace_variable(&mut self, name: &str) -> Result<(), Completion<Value>> {
        self.ensure_trace_variable_as(name, name)
    }

    /// As [`Self::ensure_trace_variable`] for the variable `name`, which the
    /// script wrote as `written`.
    fn ensure_trace_variable_as(
        &mut self,
        written: &str,
        name: &str,
    ) -> Result<(), Completion<Value>> {
        if let Some((base, _)) = elem_ref(name) {
            let base = self.trace_qualify(base);
            self.ensure_trace_namespace(written, &base)?;
            self.ensure_array(&base)
                .map_err(|_| err(format!("can't trace \"{written}\": variable isn't array")))?;
            let _ = self.ensure_target_var_from(name, self.current_level());
            return Ok(());
        }
        let lookup = self.trace_qualify(name);
        self.ensure_trace_namespace(written, &lookup)?;
        let _ = self.ensure_base_var_from(&lookup, self.current_level());
        Ok(())
    }

    /// Whether the namespace a variable of this name would live in exists.
    pub(crate) fn parent_namespace_exists(&self, name: &str) -> bool {
        self.var_binding_from(name, self.current_level()).is_some()
    }

    fn ensure_trace_namespace(
        &self,
        written_name: &str,
        resolved_name: &str,
    ) -> Result<(), Completion<Value>> {
        if !self.parent_namespace_exists(resolved_name) {
            return Err(err(format!(
                "can't trace \"{written_name}\": parent namespace doesn't exist"
            )));
        }
        Ok(())
    }

    /// Whether `name` exists, resolving an `arr(key)` element reference to the
    /// element — the `info exists` / `existStk` semantic.
    pub(crate) fn exists_var(&self, name: &str) -> bool {
        if let Some((base, key)) = elem_ref(name) {
            return self.array_elem_exists_from(self.current_level(), base, key);
        }
        self.has_var(name)
    }

    /// Read `name`, resolving an `arr(key)` reference to the array element —
    /// the runtime-name analogue used by `set`/`incr`/`append`/`lappend`.
    pub(crate) fn var_get(&self, name: &str) -> Option<Value> {
        if let Some((base, key)) = elem_ref(name) {
            return self.get_array_elem(base, key);
        }
        self.get_var(name)
    }

    /// Write `name`, resolving an `arr(key)` reference to the array element.
    pub(crate) fn var_set(&mut self, name: &str, value: Value) -> Result<(), Completion<Value>> {
        if let Some((base, key)) = elem_ref(name) {
            return self.set_array_elem(base, key, value);
        }
        self.set_var(name, value)
    }

    /// Store `value` in `name` and return the value the variable **reads back**
    /// afterwards, which is what `set`/`append`/`lappend`/`incr` evaluate to.
    /// A write trace that rewrites the variable therefore changes the command's
    /// result, and one that unsets it — or turns it into an array — makes the
    /// result empty: C returns `varPtr->value.objPtr` only while the variable
    /// is still a defined scalar and the interp's empty object otherwise
    /// (`TclPtrSetVarIdx`, `tclVar.c` 9.0.4:2050-2065; 8.6.16:2006-2012).
    /// Named after the runtime's `Interp::store_var_result` so both engines'
    /// read-back owners are greppable together.
    pub(crate) fn store_var_result(
        &mut self,
        name: &str,
        value: Value,
    ) -> Result<Value, Completion<Value>> {
        if let Some((base, key)) = elem_ref(name) {
            let (base, key) = (base.to_owned(), key.to_owned());
            return self.store_elem_result(&base, &key, value);
        }
        if !self.var_trace_may_fire(name) {
            // With no traces nothing can have moved the cell: the read-back is
            // the stored value, so skip the second resolution.
            self.set_var(name, value.clone())?;
            return Ok(value);
        }
        // Resolve the cell *once*, as C does: `TclObjLookupVarEx` hands
        // `TclPtrSetVarIdx` a `Var *`, and the read-back is that same `Var`.
        // Re-running the name lookup would let a write callback steer it
        // elsewhere — at 8.x a callback that creates `ns::x` beside the `::x`
        // a bare name had reached through the namespace fallback, or that
        // unsets the `ns::x` the name did reach, moves the second lookup to a
        // different variable. Measured on tclsh 8.6.16.
        let cell = self.resolved_cell(name);
        self.set_var(name, value)?;
        Ok(cell
            .and_then(|id| self.read_resolved_cell(id))
            .unwrap_or_else(Value::empty))
    }

    /// The frame + key a scalar name resolves to **right now** — C's `Var *`.
    /// Mirrors the resolution [`write_scalar_raw`](Self::write_scalar_raw) and
    /// [`write_array_raw`](Self::write_array_raw) perform, so a cell captured
    /// before a store is exactly the one the store wrote.
    fn resolved_cell(&mut self, name: &str) -> Option<VarId> {
        self.ensure_target_var_from(name, self.current_level())
    }

    /// Read the scalar at an already-resolved [`resolved_cell`](Self::resolved_cell) —
    /// the tail of [`get_var`](Self::get_var) with the name lookup already done.
    fn read_resolved_cell(&self, id: VarId) -> Option<Value> {
        match self.var_arena.get(id)?.state() {
            Local::Scalar(value) => Some(value.clone()),
            _ => None,
        }
    }

    /// A Tcl read of an undefined element, including through an alias, can
    /// return the enclosing array's default without defining the element.
    fn read_cell_value(&self, id: VarId) -> Option<Value> {
        self.read_resolved_cell(id).or_else(|| {
            let (parent, _) = self.var_arena.element_parent(id)?;
            if !self.var_arena.element_is_attached(id) {
                return None;
            }
            self.var_arena.get(parent)?.array_default().cloned()
        })
    }

    /// An explicit element read keeps the parent it located before running
    /// traces. If a callback unsets the element, that same array can still
    /// supply a default.
    fn read_elem_cell_value(&self, id: VarId, array: Option<VarId>) -> Option<Value> {
        self.read_resolved_cell(id)
            .or_else(|| self.var_arena.get(array?)?.array_default().cloned())
    }

    /// [`read_resolved_cell`](Self::read_resolved_cell) for element `key` of an
    /// already-resolved array cell — the tail of
    /// [`get_array_elem`](Self::get_array_elem).
    fn read_resolved_elem(&self, base_id: VarId, key: &str) -> Option<Value> {
        let Local::Array(elements) = self.var_arena.get(base_id)?.state() else {
            return None;
        };
        let id = self.var_arena.resolve(*elements.get(key)?)?;
        self.read_resolved_cell(id)
    }

    /// [`store_var_result`](Self::store_var_result) for an already-split
    /// `name(key)` element, so a key holding parentheses never round-trips
    /// through an `a(k)` spelling.
    pub(crate) fn store_elem_result(
        &mut self,
        name: &str,
        key: &str,
        value: Value,
    ) -> Result<Value, Completion<Value>> {
        if !self.var_trace_may_fire(name) {
            self.set_array_elem(name, key, value.clone())?;
            return Ok(value);
        }
        // The array's own cell is resolved once, for the same reason
        // [`store_var_result`](Self::store_var_result) explains.
        let cell = self.resolved_cell(name);
        self.set_array_elem(name, key, value)?;
        Ok(cell
            .and_then(|id| self.read_resolved_elem(id, key))
            .unwrap_or_else(Value::empty))
    }

    /// Read `name` for a **read-modify-write** command (`incr`, and the
    /// `lappend` paths that reach C's `TclPtrGetVarIdx`): fire the read trace
    /// and treat an error it raises as "no current value" rather than as a
    /// failure — `TclPtrIncrObjVarIdx` substitutes 0 for the `NULL` fetch
    /// (`tclVar.c` 9.0.4:2262-2272) and `Tcl_LappendObjCmd` builds the list
    /// from the new values alone (:2944-2957, bug 3057639). The swallowed
    /// error stays logged: tclsh 8.6.16 and 9.0.4 both leave `::errorInfo`
    /// ending in the `(read trace on "x")` frame while the `incr` succeeds.
    /// Mirror of the runtime's `Interp::read_for_update`.
    pub(crate) fn read_for_update(&mut self, name: &str) -> Option<Value> {
        match self.read_var_traced(name) {
            Ok(value) => value,
            Err(failure) => {
                self.publish_swallowed_trace_error(&failure);
                None
            }
        }
    }

    /// Read `name` for `incr`. Where the selected release creates an absent
    /// cell this is [`read_for_update`](Self::read_for_update); before 8.5
    /// `incr` fetches like `set name` (8.4's `TclIncrVar2`), so a missing
    /// variable or element and a read-trace error both raise. The release
    /// question is the registry's `safe_on_uninit` fact for `incr`, asked only
    /// on a miss.
    pub(crate) fn read_for_incr(&mut self, name: &str) -> Result<Option<Value>, Completion<Value>> {
        match self.read_var_traced(name) {
            Ok(Some(value)) => Ok(Some(value)),
            Ok(None) => {
                let creates = self.incr_creates_absent();
                let (base, key) =
                    elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
                let miss = self.classify_variable_miss(VarOp::Read, base, key, creates);
                if creates && !matches!(miss, VarMiss::NotArray | VarMiss::ParentNamespace) {
                    Ok(None)
                } else {
                    Err(self.cmd_error(CmdError::variable(
                        VarOp::Read,
                        base,
                        key,
                        miss,
                        VarLookup::Name,
                    )))
                }
            }
            Err(failure) if self.incr_creates_absent() => {
                self.publish_swallowed_trace_error(&failure);
                Ok(None)
            }
            Err(completion) => Err(completion),
        }
    }

    /// `incr`'s read-modify-write of `name` by `amount`, shared by the command
    /// and every `INCR` opcode so that each path reads its words in C's order
    /// ([`tcl_dialect::TclVersion::incr_reads_increment_first`]). From 8.5 `TclIncrObj`
    /// refuses a non-number before a non-integer, the stored value before the
    /// increment at each step, so `incr v abc` on `1.5` refuses `abc`. A
    /// refused increment adds `(reading increment)` to `errorInfo` and a failed
    /// read `(reading value of variable to increment)`, on every release. 8.4
    /// stores the sum of a held integer as a C `int` (`TclPtrIncrVar`), unless
    /// compiled bytecode adds to an untraced variable itself.
    pub(crate) fn incr_by(
        &mut self,
        name: &str,
        amount: &Value,
        dispatch: IncrDispatch,
    ) -> Result<Value, Completion<Value>> {
        const READING_INCREMENT: &str = "\n    (reading increment)";
        const READING_VALUE: &str = "\n    (reading value of variable to increment)";
        let version = self.runtime_version();
        let classic = version.incr_reads_increment_first();
        if classic && let Err(e) = amount.as_int() {
            let refusal = crate::command::completion_from_tcl_error(e);
            return Err(self.with_error_info_frame(refusal, READING_INCREMENT));
        }
        let local_immediate = version >= tcl_dialect::TclVersion::V9_0
            && dispatch == IncrDispatch::LocalImmediate
            && elem_ref(name).is_none();
        let inline = (local_immediate || (classic && dispatch != IncrDispatch::Command))
            && !self.incr_has_traces(name, classic);
        let current = match self.read_for_incr(name) {
            Ok(current) => current,
            Err(refusal) => return Err(self.with_error_info_frame(refusal, READING_VALUE)),
        };
        // Tcl 9's direct INST_INCR_SCALAR1_IMM wraps the sum of two wide
        // integers. Other opcodes and the command dispatch widen it.
        if local_immediate
            && inline
            && let Some(augend) = current.as_ref().and_then(|value| value.as_int().ok())
            && let Some(increment) = amount.held_int()
        {
            return self.store_var_result(name, Value::int(augend.wrapping_add(increment)));
        }
        if !classic
            && let Some((refused, increment)) =
                crate::value_ops::incr_refused_operand(current.as_ref(), amount)
        {
            let refusal = self.cmd_error(crate::value_ops::incr_refusal(refused).into());
            return Err(if increment {
                self.with_error_info_frame(refusal, READING_INCREMENT)
            } else {
                refusal
            });
        }
        // Tcl 8.4's TclPtrIncrVar uses Tcl_SetIntObj for a held C long.
        // Compiled untraced accesses and a fresh numeric read keep the long.
        let narrow_classic_long = classic
            && !inline
            && current
                .as_ref()
                .filter(|value| value.holds_integer())
                .and_then(|value| value.as_int().ok())
                .is_some_and(|value| {
                    tcl_syntax::value::host_long_is_wide() || i32::try_from(value).is_ok()
                });
        let mut sum = tcl_syntax::value::ValueOps::int_add(self, current.as_ref(), amount)
            .map_err(|e| self.cmd_error(e.into()))?;
        if narrow_classic_long && let Some(wide) = sum.held_int() {
            #[expect(clippy::cast_possible_truncation, reason = "C's `(int)` of a `long`")]
            let narrowed = wide as i32;
            sum = Value::int(i64::from(narrowed));
        }
        self.store_var_result(name, sum)
    }

    /// Tcl 8.4 falls back for any trace on the cell or its array. Tcl 9's
    /// immediate scalar instruction falls back for read and write traces.
    fn incr_has_traces(&self, name: &str, classic: bool) -> bool {
        if !self.var_trace_may_fire(name) {
            return false;
        }
        let Some(cell) = self.trace_cell(name) else {
            return false;
        };
        cell.id
            .into_iter()
            .chain(cell.array)
            .filter_map(|id| self.var_traces.get(&id))
            .flatten()
            .any(|trace| {
                classic
                    || trace
                        .ops
                        .iter()
                        .any(|op| matches!(op.as_str(), "read" | "write"))
            })
    }

    /// `refusal` with `frame` added to `errorInfo` (`Tcl_AddErrorInfo`).
    pub(crate) fn with_error_info_frame(
        &mut self,
        refusal: Completion<Value>,
        frame: &str,
    ) -> Completion<Value> {
        if refusal.code == tcl_runtime_api::Code::Error {
            self.seed_error_info_frame(&refusal.result.to_str(), frame);
        }
        refusal
    }

    pub(crate) fn incr_creates_absent(&self) -> bool {
        let rows = tcl_registry::default_registry()
            .get("incr")
            .and_then(|spec| spec.safe_on_uninit);
        tcl_registry::value_transfer::creates_absent_in(rows, self.runtime_version())
    }

    /// [`read_for_update`](Self::read_for_update) for an already-split
    /// `name(key)` element.
    pub(crate) fn read_elem_for_update(&mut self, name: &str, key: &str) -> Option<Value> {
        self.read_elem_swallowing_trace_error(name, key)
    }

    /// Read one array element while retaining but not propagating a read-trace
    /// error. Tcl uses this both for read-modify-write commands and `array for`:
    /// the access behaves as missing, while `::errorInfo` keeps the callback's
    /// trace stack.
    pub(crate) fn read_elem_swallowing_trace_error(
        &mut self,
        name: &str,
        key: &str,
    ) -> Option<Value> {
        match self.read_elem_traced(name, key) {
            Ok(value) => value,
            Err(failure) => {
                self.publish_swallowed_trace_error(&failure);
                None
            }
        }
    }

    /// Publish the `errorInfo` and `errorCode` a read trace left behind when
    /// the read-modify-write command that fired it swallowed the error. C
    /// mirrors `iPtr->errorInfo` into the global as each frame is added
    /// (`TclLogCommandInfo`) and the failed access has set its code (`TCL
    /// READ VARNAME` from 8.6, the callback's own before, which 8.4 wrote as
    /// the trace failed), so both stay visible even though the command went
    /// on to succeed; the interp's own accumulator is then reset so the next
    /// error starts a fresh trace.
    fn publish_swallowed_trace_error(&mut self, failure: &Completion<Value>) {
        if let Some(info) = self.take_error_info() {
            self.publish_error_info(&info);
        }
        if self.runtime_version.has_var_trace_error_frames() && !self.limits.confined_stores {
            let code = crate::command::resolved_error_code(failure, self.runtime_version);
            self.write_scalar_from(0, "::errorCode", code);
        }
    }

    // Arrays (link-aware via `locate`)

    pub(crate) fn array_default_at(&self, target: &ArrayTarget) -> Result<Option<Value>, VarMiss> {
        let cell = target.cell_id().and_then(|id| self.var_arena.get(id));
        match cell.map(crate::vars::VarCell::state) {
            Some(Local::Array(_)) => {
                Ok(cell.and_then(crate::vars::VarCell::array_default).cloned())
            }
            Some(Local::Scalar(_)) => Err(VarMiss::NotArray),
            _ => Err(VarMiss::Undefined),
        }
    }

    pub(crate) fn unset_array_default_at(&mut self, target: &ArrayTarget) {
        if let Some(id) = target.cell_id() {
            self.var_arena.set_array_default(id, None);
        }
    }

    pub(crate) fn set_array_default(
        &mut self,
        name: &str,
        value: Value,
    ) -> Result<(), Completion<Value>> {
        let start = self.current_level();
        self.confine_store(name, start)?;
        let (base, key) = elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key)));
        let Some((binding, id)) = self.ensure_base_var_from(base, start) else {
            return Err(crate::command::lookup_error(
                format!("can't array default set \"{name}\": parent namespace doesn't exist"),
                "VARNAME",
                base,
            ));
        };
        let state = self.var_arena.get(id).map(crate::vars::VarCell::state);
        let not_array = || format!("can't array default set \"{name}\": variable isn't array");
        if let Some(key) = key {
            let error_name = if matches!(state, Some(Local::Array(_)))
                || (matches!(state, Some(Local::Undefined))
                    && self.var_arena.element_parent(id).is_none())
            {
                // Tcl's lookup creates a missing array and may briefly bind
                // an undefined element before rejecting the spelling.
                if let Some(element) = self.ensure_target_var_at_binding(&binding, Some(key)) {
                    self.discard_undefined_array_shell(id, key, element);
                }
                name
            } else {
                base
            };
            return Err(crate::command::lookup_error(
                not_array(),
                "VARNAME",
                error_name,
            ));
        }
        match state {
            Some(Local::Array(_)) => {}
            Some(Local::Undefined) => {
                let _ = self
                    .var_arena
                    .replace_state(id, Local::Array(VarTable::new()));
            }
            _ => return Err(err_with_code(not_array(), "TCL WRITE ARRAY")),
        }
        self.var_arena.set_array_default(id, Some(value));
        Ok(())
    }

    pub(crate) fn get_array_elem(&self, name: &str, key: &str) -> Option<Value> {
        self.get_array_elem_from(self.current_level(), name, key)
    }

    fn get_array_elem_from(&self, start: usize, name: &str, key: &str) -> Option<Value> {
        let base_id = self.resolve_var_from(name, start)?.base_id?;
        self.read_resolved_elem(base_id, key)
            .or_else(|| self.var_arena.get(base_id)?.array_default().cloned())
    }

    fn array_elem_exists_from(&self, start: usize, name: &str, key: &str) -> bool {
        self.resolve_var_from(name, start)
            .and_then(|resolved| resolved.base_id)
            .is_some_and(|id| self.array_elem_exists_at_id(id, key))
    }

    /// Write an array element with no trace firing.
    pub(crate) fn write_array_raw(
        &mut self,
        name: &str,
        key: &str,
        value: Value,
    ) -> Result<(), Completion<Value>> {
        self.write_array_raw_from(self.current_level(), name, key, value)
    }

    fn write_array_raw_from(
        &mut self,
        start: usize,
        name: &str,
        key: &str,
        value: Value,
    ) -> Result<(), Completion<Value>> {
        self.confine_store(name, start)?;
        self.validate_var_parent(name, Some(key))?;
        let miss = |miss| {
            completion_from_cmd_error(CmdError::variable(
                VarOp::Set,
                name,
                Some(key),
                miss,
                VarLookup::Name,
            ))
        };
        let Some((_, base_id)) = self.ensure_base_var_from(name, start) else {
            return Err(miss(VarMiss::NoSuchVariable));
        };
        match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
            Some(Local::Scalar(_)) => return Err(miss(VarMiss::NotArray)),
            Some(Local::Undefined) => {
                if self.var_arena.element_parent(base_id).is_some() {
                    return Err(miss(VarMiss::NotArray));
                }
                let _ = self
                    .var_arena
                    .replace_state(base_id, Local::Array(VarTable::new()));
            }
            Some(Local::Array(_)) => {}
            Some(Local::Link(_)) | None => return Ok(()),
        }
        self.write_elem_raw_at(base_id, key, value)
    }

    /// Store `value` into element `key` of the array cell `array`, creating
    /// the element if need be, with no trace firing.
    fn write_elem_raw_at(
        &mut self,
        array: VarId,
        key: &str,
        value: Value,
    ) -> Result<(), Completion<Value>> {
        let existing = match self.var_arena.get(array).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.get(key).copied(),
            _ => return Ok(()),
        };
        if let Some(id) = existing.and_then(|id| self.var_arena.resolve(id)) {
            let _ = self.var_arena.replace_state(id, Local::Scalar(value));
            return Ok(());
        }
        let Some(id) = self
            .var_arena
            .alloc_element(Local::Scalar(value), array, key.to_owned())
        else {
            return Err(err("too many variable cells"));
        };
        if self.var_arena.array_insert(array, key.to_owned(), id) {
            self.var_arena.bind(id);
        } else {
            self.var_arena.discard_unbound(id);
        }
        Ok(())
    }

    /// Write an array element, firing `write` traces afterwards. Like
    /// [`Self::set_var`], a callback error fails the command without
    /// un-storing the element.
    pub(crate) fn set_array_elem(
        &mut self,
        name: &str,
        key: &str,
        value: Value,
    ) -> Result<(), Completion<Value>> {
        self.write_array_raw(name, key, value)?;
        if !self.var_trace_may_fire(name) {
            return Ok(());
        }
        self.fire_var_traces(&format!("{name}({key})"), "write")
    }

    /// Remove array element `name(key)` through a **two-part** access — C's
    /// `TclObjUnsetVar2(part1, part2, …)`, which `array unset` and the
    /// `INST_UNSET_ARRAY*` opcodes use. The traces report `name1 = name`.
    pub(crate) fn array_unset_elem(&mut self, name: &str, key: &str) -> bool {
        self.array_unset_elem_reporting(name, key, None)
    }

    /// Remove array element `name(key)` named by the **one-part** `a(k)`
    /// spelling — the dispatched `unset a(k)` and `INST_UNSET_STK`. From Tcl
    /// 9.0 `UnsetVarStruct` recovers the element's key into `part2`
    /// (`tclVar.c` 9.0.4:2638-2642), which stops `TclCallVarTraces` splitting
    /// the spelling, so the callbacks see `name1 = a(k)`; 8.4/8.5/8.6 split it
    /// and see `name1 = a`.
    pub(crate) fn array_unset_elem_spelled(&mut self, name: &str, key: &str) -> bool {
        let spelling = format!("{name}({key})");
        let active = self
            .trace_cell(&spelling)
            .is_some_and(|cell| self.traces_are_firing(&cell));
        if self.runtime_version.traces_recover_linked_array_element() && !active {
            self.array_unset_elem_reporting(name, key, Some(&spelling))
        } else {
            self.array_unset_elem_reporting(name, key, None)
        }
    }

    fn array_unset_elem_reporting(
        &mut self,
        name: &str,
        key: &str,
        reported: Option<&str>,
    ) -> bool {
        let Some(base_id) = self
            .resolve_var_from(name, self.current_level())
            .and_then(|resolved| resolved.base_id)
        else {
            return false;
        };
        self.array_unset_elem_reporting_at(base_id, name, key, reported)
    }

    fn array_unset_elem_reporting_at(
        &mut self,
        base_id: VarId,
        name: &str,
        key: &str,
        reported: Option<&str>,
    ) -> bool {
        // As for a scalar: the element goes, and its own traces come out of the
        // table, before the callbacks run. The *array's* traces stay — C leaves
        // them on the array's own `Var` — so they are still live in the walk and
        // still visible to `trace info`. The trace key is resolved while the
        // element is still present.
        let raw = match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.get(key).copied(),
            _ => None,
        };
        let id = raw.and_then(|raw| self.var_arena.resolve(raw));
        let spelling = format!("{name}({key})");
        let traced = (!self.var_traces.is_empty()).then(|| {
            id.map(|id| VarTraceCell {
                id: Some(id),
                array: Some(base_id),
                elem: Some(key.to_owned()),
            })
        });
        let existed = match (raw, id) {
            (Some(raw), Some(id)) => self.unbind_array_element(base_id, key, raw, id),
            _ => false,
        };
        let Some(Some(cell)) = traced else {
            return existed;
        };
        self.fire_taken_unset(&spelling, reported, cell, true);
        existed
    }

    fn unbind_array_element(&mut self, base_id: VarId, key: &str, raw: VarId, id: VarId) -> bool {
        let Some(state) = self.var_arena.get(id).map(crate::vars::VarCell::state) else {
            return false;
        };
        let existed = matches!(state, Local::Scalar(_) | Local::Array(_));
        self.drop_array_descendant_traces(id);
        self.var_arena.invalidate_array_searches(base_id);
        let _ = self.var_arena.unset_state(id);
        if matches!(
            self.var_arena.get(raw).map(crate::vars::VarCell::state),
            Some(Local::Link(_))
        ) || self.var_arena.has_link_refs(id)
            || self.var_arena.has_operation_refs(id)
        {
            return existed;
        }
        let _ = self.var_arena.array_remove(base_id, key);
        self.const_vars.remove(&id);
        self.var_arena.unbind(raw);
        existed
    }

    fn resolve_array_elem_from(&self, start: usize, name: &str, key: &str) -> Option<ResolvedVar> {
        let base = self.resolve_var_from(name, start)?;
        let base_id = base.base_id?;
        let raw = match self.var_arena.get(base_id).map(crate::vars::VarCell::state) {
            Some(Local::Array(elements)) => elements.get(key).copied(),
            _ => None,
        };
        let raw = raw?;
        Some(ResolvedVar {
            binding: base.binding,
            base_id: Some(base_id),
            id: self.var_arena.resolve(raw),
            elem: Some(key.to_owned()),
        })
    }

    fn unset_array_elem_from(&mut self, start: usize, name: &str, key: &str) -> bool {
        let Some(resolved) = self.resolve_array_elem_from(start, name, key) else {
            return false;
        };
        self.unbind_storage_resolved(&resolved)
    }

    /// Frame-addressed array-key enumeration. The explicit frame selects both
    /// proc-local and namespace-token ownership before the stable array cell is
    /// read, so equal spellings in two frames never collapse.
    fn array_keys_from(&self, start: usize, name: &str) -> Option<Vec<String>> {
        let resolved = self.resolve_var_from(name, start)?;
        if resolved.elem.is_some() {
            return None;
        }
        let id = resolved.id?;
        self.array_keys_at_id(id)
    }

    fn array_keys_at_id(&self, id: VarId) -> Option<Vec<String>> {
        let Local::Array(elements) = self.var_arena.get(id)?.state() else {
            return None;
        };
        let mut keys = self
            .var_arena
            .ordered_element_keys(id)
            .unwrap_or_else(|| elements.keys().cloned().collect());
        keys.retain(|key| {
            elements
                .get(key)
                .and_then(|raw| self.var_arena.resolve(*raw))
                .and_then(|id| self.read_resolved_cell(id))
                .is_some()
        });
        Some(keys)
    }

    fn array_search_keys_at_id(&self, id: VarId) -> Option<Vec<String>> {
        let Local::Array(elements) = self.var_arena.get(id)?.state() else {
            return None;
        };
        Some(elements.keys().cloned().collect())
    }

    fn array_elem_exists_at_id(&self, id: VarId, key: &str) -> bool {
        let Some(Local::Array(elements)) = self.var_arena.get(id).map(crate::vars::VarCell::state)
        else {
            return false;
        };
        elements
            .get(key)
            .and_then(|raw| self.var_arena.resolve(*raw))
            .and_then(|element| self.read_resolved_cell(element))
            .is_some()
    }

    /// Append one `while executing` / `invoked from within` frame for the
    /// command `cmd_text` to the accumulating `errorInfo` trace (C's
    /// `TclLogCommandInfo`). The first frame seeds the trace from the error
    /// message `msg` and reads "while executing"; later frames read "invoked
    /// from within". A command level already logged in the same bytecode frame
    /// (`error_logged`) is not re-logged. Command text over 150 bytes is
    /// truncated with `...`, as in C.
    pub(crate) fn log_command_info(&mut self, cmd_text: &str, msg: &str, line: u32) {
        self.log_command_info_with_context(cmd_text, Value::string(cmd_text), msg, line);
    }

    /// Value-preserving form of [`Self::log_command_info`]. `cmd_text` remains
    /// the source spelling for `errorInfo`; `context` is the post-substitution
    /// operation stored in TIP 348's first `INNER` entry.
    pub(crate) fn log_command_info_with_context(
        &mut self,
        cmd_text: &str,
        context: Value,
        msg: &str,
        line: u32,
    ) {
        if self.error_logged() {
            return;
        }
        self.error_stack_log_value(context);
        self.log_command_info_only(cmd_text, msg, line);
    }

    /// ErrorInfo-only half of command logging, for a parse error whose TIP 348
    /// context is recorded where it is raised.
    pub(crate) fn log_command_info_only(&mut self, cmd_text: &str, msg: &str, line: u32) {
        self.arity_error = None;
        if self.error_logged() {
            return;
        }
        // The innermost logged command's line drives the enclosing `(procedure …
        // line N)` / `("while" body line N)` frames (C's `iPtr->errorLine`).
        if line != 0 {
            self.error_line = line;
        }
        if line != 0 || self.error_is_body_fault() {
            self.error_line_source = ErrorLineSource::Command;
        }
        let started = self.error_info.is_some();
        let info = self.error_info.get_or_insert_with(|| msg.to_string());
        let verb = if started {
            "invoked from within"
        } else {
            "while executing"
        };
        info.push_str("\n    ");
        info.push_str(verb);
        info.push_str("\n\"");
        info.push_str(&tcl_runtime_api::logged_command_text(cmd_text));
        info.push('"');
        self.error_logged = ErrorLogged::Yes;
    }

    /// Append a `("<label>" body line N)` frame to the trace — the frame an
    /// *uncompiled* `while`/`for`/`foreach` (the runtime command form) adds when
    /// its body errors (C's interpreted `Tcl_WhileObjCmd` &c). `N` is the
    /// innermost logged command's line. Clears `error_logged` so the enclosing
    /// command then logs its own `invoked from within` frame.
    pub(crate) fn append_body_frame(&mut self, label: &str) {
        self.append_body_frame_line(label, self.error_line);
    }

    /// Let the command around the one just logged log itself too.
    pub(crate) fn pass_error_frame(&mut self) {
        self.error_logged = self.error_logged.past_frame();
    }

    /// Append a `(<text> line N)` frame, `N` the innermost logged command's
    /// line, and clear `error_logged` so the enclosing command then logs its
    /// own `invoked from within` frame.
    pub(crate) fn append_frame_line(&mut self, text: &str) {
        self.append_frame_text(&format!("{text} line {}", self.error_line));
    }

    /// Append a `(<text>)` frame and clear `error_logged` so the enclosing
    /// command then logs its own `invoked from within` frame.
    pub(crate) fn append_frame_text(&mut self, text: &str) {
        let info = self.error_info.get_or_insert_with(String::new);
        info.push_str("\n    (");
        info.push_str(text);
        info.push(')');
        self.error_logged = self.error_logged.past_frame();
    }

    /// Append a `("<label>" body line N)` frame with an explicit `line` — for an
    /// *inlined* body (`FunctionAsm::error_regions`), whose body-relative line is
    /// the innermost command's line minus the body's `line_base` (the uncompiled
    /// [`Self::append_body_frame`] uses `error_line` directly, since that path
    /// compiles the body standalone so its lines are already body-relative).
    pub(crate) fn append_body_frame_line(&mut self, label: &str, line: u32) {
        let info = self.error_info.get_or_insert_with(String::new);
        info.push_str("\n    (\"");
        info.push_str(label);
        info.push_str("\" body line ");
        info.push_str(&line.to_string());
        info.push(')');
        self.error_logged = self.error_logged.past_frame();
    }

    /// Seed `errorInfo` for an error that *originates* in a command (not from a
    /// sub-command) with a context frame (C's `Tcl_AppendObjToErrorInfo`): start
    /// it from `msg` if unset or empty, append `frame` verbatim, and clear `error_logged`
    /// so the enclosing command then logs its `invoked from within` frame.
    /// Used by `apply` for the `(parsing lambda expression "…")` frame.
    pub(crate) fn seed_error_info_frame(&mut self, msg: &str, frame: &str) {
        self.arity_error = None;
        if self.error_info.as_ref().is_some_and(String::is_empty) {
            self.error_info = None;
        }
        let info = self.error_info.get_or_insert_with(|| msg.to_string());
        info.push_str(frame);
        self.error_logged = ErrorLogged::No;
    }

    /// The current call frame's proc name (unqualified), or `None` at the global
    /// frame / a non-proc activation.
    pub(crate) fn current_proc_name(&self) -> Option<String> {
        self.frames
            .last()
            .and_then(|f| f.proc_name.as_ref())
            // `proc_name` is an unrooted key: construction-inverse tail.
            .map(|q| key_holder_and_tail_unrooted(q).1)
    }

    /// Append a `(compiling body of proc "<name>", line N)` frame — the frame
    /// a procedure whose body failed to compile adds (`TclProcCompileProc`),
    /// its name cut at 50 bytes.
    pub(crate) fn append_compile_body_frame(&mut self, name: &str, line: u32) {
        use std::fmt::Write as _;
        let mut cut = name.len().min(50);
        while !name.is_char_boundary(cut) {
            cut -= 1;
        }
        let ellipsis = if cut < name.len() { "..." } else { "" };
        let info = self.error_info.get_or_insert_with(String::new);
        let _ = write!(
            info,
            "\n    (compiling body of proc \"{}{ellipsis}\", line {line})",
            &name[..cut]
        );
        self.error_logged = ErrorLogged::No;
    }

    /// Append a `(procedure "<name>" line N)` frame — the frame a proc body adds
    /// to errorInfo as an error unwinds out of it (C's `errorInfo` proc frame).
    /// `line` is the proc-relative line of the innermost logged command. Clears
    /// `error_logged` so the call site then logs its `invoked from within` frame.
    pub(crate) fn append_proc_frame(&mut self, name: &str, line: u32) {
        self.append_callable_frame("procedure", name, line);
    }

    /// Log a command a builtin ran from its own words (an `lsort -command`
    /// comparator, a `regsub -command` prefix) as C's `Tcl_EvalObjv` logs the
    /// command it evaluated; the builtin then adds its context frame.
    pub(crate) fn log_callback_command(&mut self, words: &[Value], message: &str) {
        self.log_command_info(&Value::list(words.to_vec()).to_str(), message, 0);
    }

    /// Start the `errorInfo` trace from `message` unless one is under way, so
    /// the next logged command reads `invoked from within`.
    pub(crate) fn seed_error_info_if_unset(&mut self, message: &str) {
        if self.error_info.is_none() && !self.error_logged() {
            self.error_info = Some(message.to_owned());
        }
    }

    /// Append a `(lambda term "<lambda>" line N)` frame — the frame an `apply`
    /// lambda body adds in place of a procedure's (C's `MakeLambdaError`).
    pub(crate) fn append_lambda_frame(&mut self, lambda: &str, line: u32) {
        self.append_callable_frame("lambda term", lambda, line);
    }

    /// C's `MakeProcError`/`MakeLambdaError`: the name is cut at 60 bytes
    /// with `...`.
    /// `name` as a callable's `errorInfo` frame shows it, cut at 60 bytes.
    pub(crate) fn frame_name(name: &str) -> String {
        const LIMIT: usize = 60;
        if name.len() <= LIMIT {
            return name.to_owned();
        }
        let mut end = LIMIT;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &name[..end])
    }

    fn append_callable_frame(&mut self, kind: &str, name: &str, line: u32) {
        let shown = Self::frame_name(name);
        let info = self.error_info.get_or_insert_with(String::new);
        info.push_str("\n    (");
        info.push_str(kind);
        info.push_str(" \"");
        info.push_str(&shown);
        info.push_str("\" line ");
        info.push_str(&line.to_string());
        info.push(')');
        self.error_logged = ErrorLogged::No;
    }

    /// The lambda expression of the `apply` lambda whose body the current call
    /// frame runs, with the internal procedure key it runs under, if it is one.
    pub(crate) fn current_lambda_term(&self) -> Option<(Value, String)> {
        let key = self.frames.last()?.proc_name.as_ref()?;
        let lambda = self.proc_def(&format!("::{key}"))?.lambda_term.clone()?;
        Some((lambda, key.clone()))
    }

    /// Append a `(<op> trace on "<name>")` frame — the context frame C's
    /// `TclCallVarTraces` adds to `errorInfo` when a variable read/write trace
    /// callback errors, before the triggering command (`set x 1`) logs its own
    /// `invoked from within` frame. Clears `error_logged` so that command's
    /// frame is logged next (set-2.4 / set-4.4).
    pub(crate) fn append_var_trace_frame(&mut self, op: &str, name: &str) {
        let info = self.error_info.get_or_insert_with(String::new);
        info.push_str("\n    (");
        info.push_str(op);
        info.push_str(" trace on \"");
        info.push_str(name);
        info.push_str("\")");
        self.error_logged = ErrorLogged::No;
    }

    /// The innermost logged command's source line (C's `iPtr->errorLine`).
    pub(crate) fn error_line(&self) -> u32 {
        self.error_line
    }

    /// Whether a command of the current error set the error line, which
    /// otherwise is a previous error's.
    pub(crate) fn error_line_logged(&self) -> bool {
        self.error_line_source != ErrorLineSource::Previous
    }

    /// Set the innermost error line directly.
    pub(crate) fn set_error_line(&mut self, line: u32) {
        self.error_line = line;
    }

    /// Count the error's line from the line the word at `index` of the current
    /// command's `argc` words starts on.
    pub(crate) fn offset_error_line(&mut self, index: usize, argc: usize) {
        let config = self.lexer_config();
        if let Some(frame) = &self.command_frame {
            let line = frame.body_line(frame.argument_line(config, index, argc));
            self.error_line = line.saturating_add(self.error_line.saturating_sub(1));
        }
    }

    /// Record the word a builtin is being invoked under (its source `objv[0]`).
    pub(crate) fn set_invoked_name(&mut self, name: &str) {
        self.invoked_name = Some(name.to_owned());
    }

    /// The word the current builtin was invoked under, if recorded.
    pub(crate) fn invoked_name(&self) -> Option<&str> {
        self.invoked_name.as_deref()
    }

    /// Clear `ERR_ALREADY_LOGGED` at a frame boundary (a nested `eval`/`[subst]`
    /// returned an error), so the enclosing command logs its own frame.
    pub(crate) fn clear_error_logged(&mut self) {
        self.error_logged = self.error_logged.past_frame();
    }

    /// Keep the `errorInfo` so far for the unwinding procedure's `leave` traces.
    pub(crate) fn note_leaving_error_info(&mut self) {
        if !self.exec_traces.is_empty() {
            let info = self.error_info.clone();
            self.pending.leaving_error_info = LeavingErrorInfo::Noted(info);
        }
    }

    /// Forget the `errorInfo` so far, so that the next command logged starts it.
    pub(crate) fn drop_error_info(&mut self) {
        self.error_info = None;
    }

    /// Mark the current error's command logged (C's `ERR_ALREADY_LOGGED`).
    pub(crate) fn mark_error_logged(&mut self) {
        if self.error_logged == ErrorLogged::No {
            self.error_logged = ErrorLogged::Yes;
        }
    }

    /// Mark the current error logged until a procedure boundary
    /// ([`ErrorLogged::ThroughFrames`]).
    pub(crate) fn mark_error_logged_through_frames(&mut self) {
        self.error_logged = ErrorLogged::ThroughFrames;
    }

    /// Whether the current error's command is already logged (C's
    /// `ERR_ALREADY_LOGGED`).
    pub(crate) fn error_logged(&self) -> bool {
        self.error_logged != ErrorLogged::No
    }

    /// Seed the `errorInfo` trace with an explicit value and mark it logged —
    /// C's `error msg info` / `return -errorinfo`, which set the trace directly
    /// and suppress the command's own `while executing` frame.
    /// Raise a [`ScriptCommandPlan`]'s malformed tail, logging the frame C
    /// names the offending command in.
    ///
    /// C compiles a parse failure into a runtime error through
    /// `Tcl_LogCommandInfo`, so the `while executing` / `"<command>"` pair is
    /// part of `-errorinfo` exactly as it is for an ordinary runtime error in
    /// the same position (#2172). Logging goes through the same helper an
    /// ordinary command error uses, which owns the 150-byte truncation.
    ///
    /// A tail with no recorded command text falls back to seeding the bare
    /// message: an empty pair of quotes would be a visible wrong answer.
    pub(crate) fn raise_fatal_tail(&mut self, tail: FatalTail) -> Completion<Value> {
        if let Some(info) = &tail.compile_info {
            self.error_info = Some(format!("{}{info}", tail.message));
            self.error_logged = ErrorLogged::No;
            if tail.line != 0 {
                self.error_line = tail.line;
                self.error_line_source = ErrorLineSource::Command;
            }
        } else if tail.command_text.is_empty() {
            self.seed_error_info(tail.message.clone());
        } else {
            self.log_fatal_tail(&tail);
        }
        match tail.error_code {
            Some(code) => err_with_code(tail.message, &code),
            None => err(tail.message),
        }
    }

    fn log_fatal_tail(&mut self, tail: &FatalTail) {
        self.log_command_info_only(&tail.command_text, &tail.message, tail.line);
        if self.runtime_version() >= tcl_dialect::TclVersion::V8_5 {
            self.error_line_source = ErrorLineSource::BodyFault;
        }
    }

    /// Raise a parse failure before a transparent script activation can start.
    pub(crate) fn raise_fatal_body_tail(
        &mut self,
        tail: FatalTail,
        label: &str,
    ) -> Completion<Value> {
        let line = tail.line.max(1);
        let completion = self.raise_fatal_tail(tail);
        self.append_body_frame_line(label, line);
        completion
    }

    /// Whether the error that leaves a body is the body's own parse fault. From
    /// 8.5 on a command compiles such a body into code that raises it, and the
    /// command is logged as well.
    pub(crate) fn error_is_body_fault(&self) -> bool {
        self.error_line_source == ErrorLineSource::BodyFault
    }

    pub(crate) fn seed_error_info(&mut self, info: String) {
        self.error_info = Some(info);
        self.error_logged = ErrorLogged::Yes;
        self.error_line_source = ErrorLineSource::default();
    }

    /// Borrow the accumulated `errorInfo` without consuming the error episode.
    pub(crate) fn error_info_value(&self) -> Option<&str> {
        self.error_info.as_deref()
    }

    /// Whether the selected Tcl release exposes TIP 348 error stacks.
    pub(crate) fn supports_error_stack(&self) -> bool {
        self.runtime_version().has_error_stack()
    }

    /// Adopt an explicit, already-validated `return -errorstack` list.
    pub(crate) fn seed_error_stack_parts(&mut self, parts: Vec<Value>) {
        let _ = self.error_stack.adopt(parts);
    }

    /// Adopt an explicit stack stored in a completion options dictionary.
    pub(crate) fn seed_error_stack(&mut self, stack: &Value) {
        let Ok(parts) = validate_error_stack(stack.as_list().map(|items| items.as_ref().clone()))
        else {
            return;
        };
        self.seed_error_stack_parts(parts);
    }

    /// Record a logged command in the Tcl 8.6+ error stack, as C's
    /// `TclLogCommandInfo` does: the first log of an episode adds its `INNER`
    /// context, and every log adds where it ran — `UP n` in a frame an
    /// `uplevel` shifted to, else `CALL` with the procedure's invocation.
    pub(crate) fn error_stack_log_value(&mut self, context: Value) {
        if !self.supports_error_stack() {
            return;
        }
        let _ = self
            .error_stack
            .begin_inner(Value::string("INNER"), context);
        if let Some(delta) = self.error_stack.shifted_context_delta(self.frames.len()) {
            let delta = i64::try_from(delta).unwrap_or(i64::MAX);
            let _ = self
                .error_stack
                .push_pair(Value::string("UP"), Value::int(delta));
        } else if let Some(invocation) = self
            .frame_argv(self.current_level())
            .filter(|argv| self.current_level() > 0 && !argv.is_empty())
        {
            let _ = self
                .error_stack
                .push_pair(Value::string("CALL"), Value::list(invocation));
        }
    }

    /// Replace the current episode when a non-error trace completion is
    /// transformed into a new error by the variable subsystem.
    pub(crate) fn error_stack_restart_with_inner(&mut self, context: Value) {
        if !self.supports_error_stack() {
            return;
        }
        self.error_stack
            .restart_inner(Value::string("INNER"), context);
    }

    /// Forget the error so far: a compiled command's instruction `inner`
    /// raised the one that replaces it.
    pub(crate) fn restart_error(&mut self, inner: &str) {
        self.error_info = None;
        self.error_logged = ErrorLogged::No;
        self.error_stack_restart_with_inner(Value::string(inner));
    }

    /// Return the last TIP 348 stack as a Tcl list value.
    pub(crate) fn error_stack_value(&self) -> Value {
        Value::list(self.error_stack.entries().to_vec())
    }

    /// Prefer the live stack. Before the first runtime log, an explicit carried
    /// stack wins; otherwise the lazily retained prior stack remains visible.
    pub(crate) fn error_stack_for_completion(&self, carried: Option<Value>) -> Value {
        let carried =
            carried.and_then(|value| value.as_list().ok().map(|items| items.as_ref().clone()));
        Value::list(self.error_stack.snapshot_or(carried))
    }

    /// Reset transient metadata for a distinct nested evaluation. The error
    /// stack itself resets lazily so `info errorstack` retains the last value.
    fn reset_error_state_for_eval(&mut self) {
        self.error_stack.mark_reset();
        self.error_info = None;
        self.error_logged = ErrorLogged::No;
        self.error_line = 1;
        self.error_line_source = ErrorLineSource::default();
    }

    /// Take the accumulated `errorInfo` trace (if any) and reset it for the next
    /// error — used when `catch` reports an error.
    pub(crate) fn take_error_info(&mut self) -> Option<String> {
        self.error_logged = ErrorLogged::No;
        self.error_line_source = ErrorLineSource::default();
        self.error_stack.mark_reset();
        self.error_info.take()
    }

    /// Publish `errorInfo` / `errorCode` into the global frame. Not while
    /// stores are confined to the activation: the two are globals, so a
    /// caught error would leave behind state the next invocation reads. The
    /// error's own options still carry both.
    pub(crate) fn publish_error(&mut self, info: &str, code: &Value) {
        if self.limits.confined_stores {
            return;
        }
        self.publish_error_info(info);
        self.publish_error_code(code);
    }

    /// Publish `failure` as far as it has been logged, as C keeps `errorInfo`
    /// and `errorCode` current while an error unwinds.
    pub(crate) fn publish_unwinding_error(&mut self, failure: &Completion<Value>) {
        if failure.code != Code::Error {
            return;
        }
        let info = match &self.pending.leaving_error_info {
            LeavingErrorInfo::Current => self.error_info.clone(),
            LeavingErrorInfo::Noted(info) => info.clone(),
        };
        if let Some(info) = info {
            let code =
                crate::command::opt_get(&failure.options, "-errorcode").unwrap_or_else(|| {
                    crate::command::resolved_error_code(failure, self.runtime_version)
                });
            self.publish_error(&info, &code);
        }
    }

    /// Publish the `errorCode` global alone; nothing while stores are
    /// confined, as [`Self::publish_error`].
    pub(crate) fn publish_error_code(&mut self, code: &Value) {
        if !self.limits.confined_stores {
            self.write_scalar_from(0, "::errorCode", code.clone());
        }
    }

    /// Publish the `errorInfo` global alone, leaving `errorCode` as it is;
    /// nothing while stores are confined, as [`Self::publish_error`].
    pub(crate) fn publish_error_info(&mut self, info: &str) {
        if self.limits.confined_stores {
            return;
        }
        self.write_scalar_from(0, "::errorInfo", Value::string(info));
    }

    fn reset_standard_channel_configs(&mut self) {
        *self.standard_channels.borrow_mut() = tcl_cmd_core::channel::StandardChannelConfigs::new(
            self.runtime_version,
            self.system_encoding,
        );
    }

    /// The current `encoding system` value shared by this VM's interpreter
    /// tree.
    #[must_use]
    pub(crate) const fn system_encoding(&self) -> tcl_cmd_core::encoding::Encoding {
        self.system_encoding
    }

    /// Set the system encoding used by channels opened in the future. File
    /// channels and standard ones already used keep their configuration.
    pub(crate) fn set_system_encoding(&mut self, encoding: tcl_cmd_core::encoding::Encoding) {
        self.system_encoding = encoding;
        self.standard_channels
            .borrow_mut()
            .follow_system(self.runtime_version, encoding);
    }

    pub(crate) fn write_output_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut out = self.out.borrow_mut();
        out.write_all(bytes)?;
        out.flush()
    }

    /// Write Tcl-originated text through the mutable `stdout` channel.
    /// Embedders and CLI adapters use this instead of bypassing `fconfigure`.
    ///
    /// # Errors
    /// A channel conversion or raw sink failure.
    pub fn write_stdout_text(
        &mut self,
        text: &str,
        newline: bool,
    ) -> Result<(), tcl_cmd_core::CmdError> {
        crate::cmd_chan::chan_puts(
            self,
            "stdout",
            &tcl_syntax::text::TclText::from(text),
            newline,
        )
    }

    /// Write Tcl-originated diagnostics through the mutable `stderr` channel.
    ///
    /// # Errors
    /// A channel conversion failure.
    pub fn write_stderr_text(
        &mut self,
        text: &str,
        newline: bool,
    ) -> Result<(), tcl_cmd_core::CmdError> {
        crate::cmd_chan::chan_puts(
            self,
            "stderr",
            &tcl_syntax::text::TclText::from(text),
            newline,
        )
    }

    /// Report a diagnostic through `stderr`, including Tcl's fallback marker
    /// when strict channel conversion can write only a representable prefix.
    /// The marker itself takes the configured newline translation, just like
    /// Tcl's `Tcl_Main` and background-error reporter.
    pub fn report_stderr_text(&mut self, text: &str) {
        if self.write_stderr_text(text, true).is_err() {
            let _ = self.write_stderr_text("\n\t(encoding error in stderr)", true);
        }
    }

    /// Register a freshly opened channel, returning its minted id (`file3`, …).
    pub(crate) fn add_channel(&mut self, chan: crate::cmd_chan::Channel) -> String {
        let id = format!("file{}", self.chan_counter);
        self.chan_counter += 1;
        self.channels
            .insert(id.clone(), Rc::new(RefCell::new(chan)));
        id
    }

    /// An open channel by id (`None` for unknown ids and the predefined
    /// std channels, which callers handle by name).
    pub(crate) fn channel(&self, id: &str) -> Option<Rc<RefCell<crate::cmd_chan::Channel>>> {
        self.channels.get(id).cloned()
    }

    /// The channels this interpreter can name that match `pattern` (`file
    /// channels`), the predefined ones first.
    pub(crate) fn channel_names(&self, pattern: Option<&str>) -> Value {
        let mut open: Vec<&str> = self.channels.keys().map(String::as_str).collect();
        open.sort_unstable();
        Value::list(
            ["stdin", "stdout", "stderr"]
                .into_iter()
                .filter(|name| self.std_channels.contains(name))
                .chain(open)
                .filter(|name| {
                    pattern.is_none_or(|pattern| tcl_syntax::glob::string_match(pattern, name))
                })
                .map(Value::string)
                .collect(),
        )
    }

    /// Drop this interpreter's hold on a channel, which closes a file no other
    /// interpreter shares. Returns `true` if the channel existed.
    pub(crate) fn remove_channel(&mut self, id: &str) -> bool {
        self.std_channels.remove(id) || self.channels.remove(id).is_some()
    }

    /// `interp share` and `interp transfer`: let `to` use the channel `from`
    /// knows as `id`, and for a transfer take it away from `from`.
    pub(crate) fn pass_channel(&mut self, from: InterpId, id: &str, to: InterpId, transfer: bool) {
        if let Some(channel) = self.in_interp(from, |vm| vm.channel(id)) {
            self.in_interp(to, |vm| vm.channels.insert(id.to_owned(), channel));
        } else {
            self.in_interp(to, |vm| vm.std_channels.insert(id));
        }
        if transfer {
            self.in_interp(from, |vm| vm.remove_channel(id));
        }
    }

    /// Whether the interpreter `id` knows a channel called `name`.
    pub(crate) fn interp_has_channel(&mut self, id: InterpId, name: &str) -> bool {
        self.in_interp(id, |vm| {
            vm.std_channels.contains(name) || vm.channels.contains_key(name)
        })
    }

    /// Register a user procedure under its canonical (namespace-qualified)
    /// name, and ensure its namespace exists. The namespace is taken with the
    /// shared separator-run-aware split, so a colon-run name never declares a
    /// bogus `a:`-style namespace.
    pub(crate) fn define_proc(&mut self, proc: ProcDef) {
        let key = proc.name.clone();
        let holder = self.ns_name(proc.command_ns_id);
        if !holder.is_empty() {
            self.declare_namespace_key(&holder);
        }
        let cmd = Command::Proc(Rc::new(proc));
        self.register_command(&key, cmd);
    }

    /// Parse and evaluate a Tcl expression string against this VM.
    ///
    /// An expression that does not parse is a Tcl error, exactly as in C — see
    /// [`Self::expr_syntax_error`] for the message and error-code fidelity.
    ///
    /// The parser and operator validation share the emulated release's
    /// grammar, or the F5 grammar when the VM is pinned to an F5 profile.
    pub fn eval_expr(&mut self, src: &str) -> Result<Value, TclError> {
        self.eval_expr_node(src, false).map(|(_, value)| value)
    }

    /// The line the last of the `argc` words of the `subst` running now
    /// starts on, where the release compiles that `subst` (8.6).
    pub(crate) fn compiled_template_line(&self, argc: usize) -> Option<u32> {
        self.command_frame
            .as_ref()
            .filter(|frame| {
                self.runtime_version >= tcl_dialect::TclVersion::V8_6
                    && frame.runs_compiled_command()
                    && !(self.runs_command_directly() && frame.last_word_folds(self.lexer_config()))
            })?
            .last_literal_line(self.lexer_config(), argc)
    }

    /// Evaluate the expression of the `expr` command running now. 8.5 keeps no
    /// `info frame` level for one it compiles.
    pub(crate) fn eval_command_expr(&mut self, src: &str) -> Result<Value, TclError> {
        let replaces = self.runtime_version < tcl_dialect::TclVersion::V8_6
            && self
                .command_frame
                .as_ref()
                .is_some_and(|frame| frame.runs_compiled_command());
        self.eval_expr_result(src, replaces)
    }

    /// [`Self::eval_expr`] as a compiled `expr` command returns it.
    pub(crate) fn eval_expr_command(&mut self, src: &str) -> Result<Value, TclError> {
        self.eval_expr_result(src, false)
    }

    /// Only a value no operator produced is read as a number once more
    /// (`INST_TRY_CVT_TO_NUMERIC`).
    fn eval_expr_result(&mut self, src: &str, replaces: bool) -> Result<Value, TclError> {
        let (node, value) = self.eval_expr_node(src, replaces)?;
        if node.is_computed() {
            Ok(value)
        } else {
            crate::expr::cvt_to_numeric(value)
        }
    }

    fn eval_expr_node(
        &mut self,
        src: &str,
        replaces: bool,
    ) -> Result<(tcl_syntax::expr::ExprNode, Value), TclError> {
        self.claim_number_grammar();
        let has_f5_grammar = self.pin.profile.f5_core_expr_grammar().is_some();
        // Stock 8.4 also needs its own parser's numeral and syntax checks.
        if self.runtime_version.parses_expressions_as_8_4()
            && !has_f5_grammar
            && let Err(error) = tcl_syntax::expr::syntax_84::parse_tcl84(src)
        {
            return Err(match error.error_code {
                Some(code) => TclError::with_error_code(error.message, code),
                None => TclError::new(error.message),
            });
        }
        let surface = self.expression_surface();
        let profile = surface.profile();
        let node = parse_expr_for_profile(src, Some(profile));
        if matches!(node, tcl_syntax::expr::ExprNode::Raw { .. }) {
            return Err(self.expr_syntax_error(src, profile));
        }
        if let Err(error) = surface.validate(&node) {
            let message = error.message(src);
            self.seed_parsing_expression_frame(src, &message);
            return Err(if self.runtime_version.tags_expression_parse_errors() {
                TclError::with_error_code(message, error.error_code())
            } else {
                TclError::new(message)
            });
        }
        let mut ops = ExprEval::new(self, src);
        ops.replaces_command = replaces;
        let value = eval(&node, &mut ops)?;
        Ok((node, value))
    }

    fn expression_surface(&self) -> RuntimeExprSurface {
        if self.pin.profile.f5_core_expr_grammar().is_some() {
            RuntimeExprSurface::for_profile(self.pin.profile)
        } else {
            RuntimeExprSurface::for_tcl_version(self.runtime_version)
        }
    }

    pub(crate) fn expression_is_valid(&self, src: &str) -> bool {
        let surface = self.expression_surface();
        let node = parse_expr_for_profile(src, Some(surface.profile()));
        !matches!(node, tcl_syntax::expr::ExprNode::Raw { .. }) && surface.validate(&node).is_ok()
    }

    /// C Tcl's syntax error for an expression `parse_expr` could not parse.
    ///
    /// `parse_expr`'s [`ExprNode::Raw`](tcl_syntax::expr::ExprNode::Raw)
    /// fallback is deliberately reason-free (the analysis pipeline needs it
    /// never to fail), so the reason is recovered here by a diagnosis-only
    /// re-scan of the same tokens — `tcl_syntax::expr::ExprSyntaxError`, which
    /// reproduces `ParseExpr`'s messages, its `_@_` insert mark, and its
    /// `TCL PARSE EXPR <detail>` code (`tclCompExpr.c:1397-1471`). The
    /// `(parsing expression "…")` `errorInfo` frame C appends at the same site
    /// is seeded here too.
    ///
    /// The scan uses the same dialect as the parse it explains.
    fn expr_syntax_error(&mut self, src: &str, profile: &tcl_dialect::DialectProfile) -> TclError {
        let error = tcl_syntax::expr::ExprSyntaxError::diagnose_for_profile(src, Some(profile));
        let message = error.message(src);
        self.seed_parsing_expression_frame(src, &message);
        match error.error_code_in(self.runtime_version) {
            Some(code) => TclError::with_error_code(message, code),
            None => TclError::new(message),
        }
    }

    /// Add C's `(parsing expression "…")` `errorInfo` frame for a rejected
    /// expression (`tclCompExpr.c:1461-1466`).
    fn seed_parsing_expression_frame(&mut self, src: &str, message: &str) {
        let frame = tcl_syntax::expr::ExprSyntaxError::error_info_frame(src);
        self.seed_error_info_frame(message, &frame);
    }

    /// Compile `src` via the injected [`CompileService`], from the cache when
    /// possible — the shared body of [`eval_source`](Self::eval_source) and
    /// [`compile_script_cached`](Self::compile_script_cached). Picks
    /// [`CompileService::compile_plain_dispatch_for_profile`] and
    /// [`ScriptCaches::plain`] instead of the fast pair whenever
    /// [`Self::requires_plain_command_dispatch`] is true,
    /// so a step-traced proc's `if`/`while`/`foreach`/`eval`/`uplevel`/
    /// `catch`/`try`/… bodies — every one of which funnels through this
    /// method via its runtime builtin — compile trace-visible too,
    /// without each call site needing to know that.
    fn compile_cached(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
    ) -> Result<Rc<ModuleAsm>, TclError> {
        let namespace = self.current_ns().to_owned();
        self.compile_cached_in_namespace(src, &namespace, evaluation, None)
    }

    /// Namespace-explicit core of [`Self::compile_cached`]. Most dynamic Tcl
    /// scripts inherit the active frame; synthetic wrappers such as a
    /// coroutine's already-resolved initial command execute at the global
    /// frame and enter here with that explicit provenance instead.
    fn compile_cached_in_namespace(
        &mut self,
        src: &str,
        namespace: &str,
        evaluation: CommandEvaluation,
        file: Option<FileCompileInput<'_>>,
    ) -> Result<Rc<ModuleAsm>, TclError> {
        // A release whose compiles fail whole runs a script it evaluates
        // directly one command at a time, each command compiling its own
        // scripts as it runs them: the plain dispatch of every command.
        let plain = self.requires_plain_command_dispatch()
            || (evaluation == CommandEvaluation::Direct
                && self.runtime_version().compile_errors_fail_scripts());
        let target = ScriptCompileTarget {
            source: src,
            namespace,
            evaluation,
            procedures: ProcedureCompilation::AtFirstCall,
        };
        if plain {
            return self.compile_plain_cached_module(target, file);
        }
        let key = (namespace.to_owned(), src.to_owned(), evaluation);
        if let Some(m) = self.script_caches.fast.get(&key) {
            Self::validate_module_namespace(&m, namespace)?;
            if !self.function_command_bindings_match(&m.top_level, m.manifest.as_deref()) {
                return self.compile_plain_cached_module(target, file);
            }
            return Ok(m);
        }
        let Some(c) = self.compiler.as_ref() else {
            return Err(TclError::new(
                "eval / command substitution requires a CompileService",
            ));
        };
        let compiled = match file {
            Some(file) => c.compile_file_for_profile(target, file, self.pin.profile, false),
            None => c.compile_script_for_profile(target, self.pin.profile),
        };
        let m = Rc::new(compiled.map_err(|e| TclError::new(e.0))?);
        self.validate_module_profile(&m)?;
        Self::validate_module_namespace(&m, namespace)?;
        if !self.function_command_bindings_match(&m.top_level, m.manifest.as_deref()) {
            return self.compile_plain_cached_module(target, file);
        }
        self.script_caches.fast.insert(key, Rc::clone(&m));
        Ok(m)
    }

    /// Settle a completion that reached the outermost level, as C's level-0
    /// `Tcl_EvalEx` does for `tclsh` (`TclUpdateReturnInfo`, then
    /// `ProcessUnexpectedResult`): a `return` takes its `-code` once its
    /// `-level` runs out, `break` and `continue` become `invoked "break"
    /// outside of a loop` errors and any other code `command returned bad code:
    /// N`, under `TCL UNEXPECTED_RESULT_CODE N` from 8.6. An error left
    /// uncaught publishes `errorInfo` and `errorCode`, which the next command
    /// at the same prompt can read.
    pub fn settle_top_level(&mut self, mut completion: Completion<Value>) -> Completion<Value> {
        if completion.code == Code::Return {
            let level = crate::command::opt_get(&completion.options, "-level")
                .and_then(|v| v.as_int().ok())
                .unwrap_or(1);
            if level <= 1 {
                completion.code = crate::command::opt_get(&completion.options, "-code")
                    .and_then(|v| v.as_int().ok())
                    .and_then(|n| i32::try_from(n).ok())
                    .map_or(Code::Ok, Code::from_int);
            }
        }
        if !matches!(completion.code, Code::Ok | Code::Error) {
            completion = self.unexpected_result(completion.code);
            self.seed_error_info(completion.result.to_str().to_string());
        }
        if completion.code == Code::Error {
            let info = self
                .error_info_value()
                .map_or_else(|| completion.result.to_str().to_string(), str::to_owned);
            let code = crate::command::opt_get(&completion.options, "-errorcode")
                .unwrap_or_else(|| Value::string("NONE"));
            self.publish_error(&info, &code);
        }
        completion
    }

    /// Compile and run a Tcl source string via the injected [`CompileService`]
    /// (the runtime-`eval` / command-substitution path) in the *current* frame.
    pub fn eval_source(&mut self, src: &str) -> Result<Completion<Value>, TclError> {
        self.eval_source_as(src, CommandEvaluation::Compiled)
    }

    /// Run a `[…]` of an expression evaluated as code of its own, which takes
    /// its command's `info frame` level where it `replaces` it.
    pub(crate) fn eval_expression_command(
        &mut self,
        src: &str,
        replaces: bool,
    ) -> Result<Completion<Value>, TclError> {
        let location = if replaces {
            crate::cmd_frames::ScriptFrame::ReplacingExpression
        } else {
            crate::cmd_frames::ScriptFrame::Eval
        };
        let role = crate::exec::ActivationRole::Plain;
        self.eval_source_in_role(src, CommandEvaluation::Compiled, role, None, location)
    }

    /// The commands `tclsh` reads from its stdin, as `tclvm` reads them: line
    /// by line until the lines read form complete commands, each such chunk
    /// evaluated by [`Self::eval_interactive`]. A chunk that does not complete
    /// normally publishes its error and hands its result to `report`, and the
    /// next runs, as `tclsh` prints the error and reads on; an `exit` ends the
    /// run, and an incomplete last chunk never runs.
    pub fn eval_source_commands(&mut self, src: &str, mut report: impl FnMut(&mut Self, &str)) {
        for chunk in stdin_chunks(src, &self.lexer_config()) {
            let completion = self.eval_interactive(chunk);
            if self.exit_pending() {
                return;
            }
            if !completion.code.is_ok() {
                self.publish_caught_error(&completion);
                report(self, &completion.result.to_str());
            }
        }
    }

    /// Keep the literal objects of a chunk `tclsh` read from its stdin alive
    /// while its history keeps the command: `Tcl_RecordAndEvalObj` adds the
    /// command object, its bytecode with it, as an event, and `history`
    /// keeps the last 20.
    pub(crate) fn record_history(&mut self, literals: Rc<crate::compiled::LiteralValues>) {
        const HISTORY_KEEP: usize = 20;
        let history = &mut self.script_caches.history;
        if history.len() == HISTORY_KEEP {
            history.pop_front();
        }
        history.push_back(literals);
    }

    /// [`Self::eval_source`] for the script file `tclsh` is given, whose own
    /// commands the emulated release evaluates as `Tcl_EvalEx` does, one at a
    /// time and without compiling them, where it compiles every body they
    /// evaluate and every script `source` reads ([`CommandEvaluation`]).
    pub fn eval_source_directly(&mut self, src: &str) -> Result<Completion<Value>, TclError> {
        self.eval_source_as(src, CommandEvaluation::Direct)
    }

    /// Evaluate a command `tclsh` reads from its input, with no command
    /// active: a completion leaving it is settled as C settles one at
    /// `numLevels == 0`. Its literals stay alive while `tclsh`'s history
    /// keeps the command ([`Self::record_history`]).
    pub fn eval_interactive(&mut self, src: &str) -> Completion<Value> {
        // Reading a command from stdin uses the standard channels.
        let _ = self.standard_channels.borrow().get("stdin");
        self.pending.record_history = true;
        let completion = self
            .eval_source_in_role(
                src,
                CommandEvaluation::Compiled,
                crate::exec::ActivationRole::TopLevel { direct: false },
                None,
                crate::cmd_frames::ScriptFrame::Eval,
            )
            .unwrap_or_else(|e| err(e.message));
        self.pending.record_history = false;
        completion
    }

    /// Note that a directly evaluated script is running the command that
    /// `asm`'s instruction `pc` starts.
    pub(crate) fn enter_script_command(&mut self, asm: &Rc<FunctionAsm>, pc: usize) {
        self.script_command = Some((Rc::clone(asm), pc));
    }

    /// The text and line of the outermost command a directly evaluated script
    /// last ran.
    pub(crate) fn script_command(&self) -> Option<(String, u32)> {
        let (asm, pc) = self.script_command.as_ref()?;
        let instruction = asm.instructions.get(*pc)?;
        Some((instruction.source_cmd_text.clone(), instruction.source_line))
    }

    /// Run a script file's contents as C's `Tcl_FSEvalFileEx` does: a
    /// `return` reaching the file is settled as at a procedure boundary, and
    /// an error adds the `(file "…" line N)` frame. `top_level` runs the file
    /// `tclsh` is given, with no command active: its own commands are
    /// evaluated as [`Self::eval_source_directly`] does, and a completion
    /// leaving one is settled as C settles one at `numLevels == 0`.
    pub fn eval_file(&mut self, path: &str, src: &str, top_level: bool) -> Completion<Value> {
        let c = self.eval_file_with_input(path, Value::string(path), src, top_level, None);
        self.settle_native_invoke(c)
    }

    /// Run the script file `tclsh` is given, from its bytes, in the encoding
    /// the release reads scripts in.
    pub fn eval_main_file(&mut self, path: &str, bytes: &[u8]) -> Completion<Value> {
        let text = tcl_cmd_core::channel::decode_source_text(
            bytes,
            path,
            self.runtime_version(),
            self.system_encoding(),
            None,
        );
        match text {
            Ok(text) => text.with_unicode(|text| self.eval_file(path, text, true)),
            Err(error) => crate::command::completion_from_cmd_error(error),
        }
    }

    /// Let `stdin` read `source`. Without one it is always at its end.
    pub fn set_input(&mut self, source: tcl_cmd_core::channel::source::InputSource) {
        *self.standard_input.borrow_mut() = crate::cmd_chan::StandardInput::new(source);
    }

    /// The next line of a script on `stdin`, read as `gets stdin` reads it;
    /// `None` at the end, or when the channel is closed or refuses the bytes.
    #[must_use]
    pub fn read_script_line(&self) -> Option<String> {
        crate::cmd_chan::script_line(self)
    }

    /// The value of a word of the command line, which C Tcl reads in the system
    /// encoding with whatever bytes it has.
    #[must_use]
    pub fn argument(&self, word: &std::ffi::OsStr) -> Value {
        #[cfg(unix)]
        {
            let bytes = std::os::unix::ffi::OsStrExt::as_bytes(word);
            Value::text(tcl_cmd_core::channel::decode_argument(
                bytes,
                self.runtime_version(),
                self.system_encoding(),
            ))
        }
        #[cfg(not(unix))]
        Value::string(word.to_string_lossy().into_owned())
    }

    pub(crate) fn eval_sourced_file(
        &mut self,
        path: &str,
        filename: Value,
        src: &str,
        bytes: &[u8],
    ) -> Completion<Value> {
        self.eval_file_with_input(
            path,
            filename,
            src,
            false,
            Some(FileCompileInput { path, bytes }),
        )
    }

    fn eval_file_with_input(
        &mut self,
        path: &str,
        filename: Value,
        src: &str,
        top_level: bool,
        file: Option<FileCompileInput<'_>>,
    ) -> Completion<Value> {
        let (evaluation, role) = if top_level {
            self.script_command = None;
            (
                CommandEvaluation::Direct,
                crate::exec::ActivationRole::TopLevel { direct: true },
            )
        } else if tcl_registry::release_compilation::evaluates_script_directly(
            self.runtime_version,
            "source",
            1,
        ) {
            (
                CommandEvaluation::Direct,
                crate::exec::ActivationRole::Plain,
            )
        } else {
            (
                CommandEvaluation::Compiled,
                crate::exec::ActivationRole::Plain,
            )
        };
        let previous_filename = self.script_filename.replace(filename);
        let physical_path = self
            .normalised_script_filename()
            .unwrap_or_else(|| Rc::from(path.as_bytes()));
        let origin = crate::cmd_frames::FrameOrigin {
            file: Some(physical_path),
            ..crate::cmd_frames::FrameOrigin::default()
        };
        let location = if evaluation == CommandEvaluation::Direct {
            crate::cmd_frames::ScriptFrame::DirectSource(origin)
        } else {
            crate::cmd_frames::ScriptFrame::Source(origin)
        };
        let exit = SourceExit {
            path: path.to_owned(),
            previous_filename,
        };
        if top_level {
            let c = self
                .eval_source_in_role(src, evaluation, role, file, location)
                .unwrap_or_else(|e| err(e.message));
            return exit.settle(self, c);
        }
        let start = self.script_activation(src, evaluation, role, file, location);
        let exit = crate::exec::CommandExit::Source(exit);
        self.defer_script(start, exit)
    }

    /// [`Self::eval_source`], the script's own commands evaluated as
    /// `evaluation` says.
    pub(crate) fn eval_source_as(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
    ) -> Result<Completion<Value>, TclError> {
        self.eval_source_at(src, evaluation, crate::cmd_frames::ScriptFrame::Eval)
    }

    /// [`Self::eval_source_as`] for a script found at `location`.
    pub(crate) fn eval_source_at(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        location: crate::cmd_frames::ScriptFrame,
    ) -> Result<Completion<Value>, TclError> {
        self.eval_source_in_role(
            src,
            evaluation,
            crate::exec::ActivationRole::Plain,
            None,
            location,
        )
    }

    /// Evaluate an event callback's script, which 8.4 evaluates directly. In
    /// an interpreter with nothing else running, its completion is settled as
    /// C settles one at `numLevels == 0`, an unexpected code logging the
    /// command 8.4 ran or the whole compiled script.
    pub(crate) fn eval_event_script(&mut self, src: &str) -> Completion<Value> {
        use crate::exec::ActivationRole;
        let direct = !self.runtime_version().has_return_options_dictionary();
        let slot = &self.interps[self.cur.0];
        let outermost = !slot.is_root() && slot.active == 1;
        let evaluation = if direct {
            CommandEvaluation::Direct
        } else {
            CommandEvaluation::Compiled
        };
        let role = if direct && outermost {
            self.script_command = None;
            ActivationRole::TopLevel { direct: true }
        } else {
            ActivationRole::Plain
        };
        let mut completion = self
            .eval_source_in_role(
                src,
                evaluation,
                role,
                None,
                crate::cmd_frames::ScriptFrame::Uplevel(self.script_caches.folded.origin(src)),
            )
            .unwrap_or_else(crate::command::completion_from_tcl_error);
        if !direct && outermost {
            if completion.code == Code::Return {
                self.update_return_info(&mut completion);
            }
            if !matches!(completion.code, Code::Ok | Code::Error) {
                completion = self.unexpected_result(completion.code);
                self.log_command_info(src, &completion.result.to_str(), 1);
            }
        }
        completion
    }

    pub(crate) fn eval_source_with_location(
        &mut self,
        source: &str,
        evaluation: CommandEvaluation,
        location: Option<crate::cmd_frames::FrameOrigin>,
    ) -> Result<Completion<Value>, TclError> {
        let location = location.map_or(
            crate::cmd_frames::ScriptFrame::Eval,
            crate::cmd_frames::ScriptFrame::Source,
        );
        self.eval_source_in_role(
            source,
            evaluation,
            crate::exec::ActivationRole::Plain,
            None,
            location,
        )
    }

    /// Leave the script of a compiled word's command substitution for the
    /// instruction running now to push, as [`Self::enter_script`].
    pub(crate) fn enter_command_substitution(
        &mut self,
        src: &str,
        first_line: Option<u32>,
    ) -> Completion<Value> {
        let location = self.word_substitution_location(src, first_line, None);
        let role = crate::exec::ActivationRole::Plain;
        let start = self.script_activation(src, CommandEvaluation::Compiled, role, None, location);
        self.defer_script(start, crate::exec::CommandExit::Substitution(first_line))
    }

    fn word_substitution_location(
        &self,
        src: &str,
        first_line: Option<u32>,
        display_file: Option<Rc<[u8]>>,
    ) -> crate::cmd_frames::ScriptFrame {
        let display_file = display_file.filter(|_| self.direct_source_frame_active());
        let expression_line = self
            .command_frame
            .as_ref()
            .and_then(|frame| frame.expression_line());
        let place = first_line.and_then(|line| {
            let frame = self.command_frame.as_ref()?;
            Some(frame.nested_place(frame.body_line(line), src))
        });
        expression_line.map_or(
            crate::cmd_frames::ScriptFrame::Substitution {
                place,
                display_file,
            },
            crate::cmd_frames::ScriptFrame::Expression,
        )
    }

    pub(crate) fn eval_command_substitution(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        first_line: Option<u32>,
        display_file: Option<Rc<[u8]>>,
    ) -> Result<Completion<Value>, TclError> {
        let location = self.word_substitution_location(src, first_line, display_file);
        self.eval_source_in_role(
            src,
            evaluation,
            crate::exec::ActivationRole::Plain,
            None,
            location,
        )
    }

    /// [`Self::eval_source_as`], the script's activation standing for `role`.
    fn eval_source_in_role(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        role: crate::exec::ActivationRole,
        file: Option<FileCompileInput<'_>>,
        location: crate::cmd_frames::ScriptFrame,
    ) -> Result<Completion<Value>, TclError> {
        Ok(
            match self.script_activation(src, evaluation, role, file, location)? {
                ScriptStart::Run(activation, fatal_tail) => {
                    let mut comp = self.run_activation(*activation);
                    // Only a prefix that ran to completion reaches the parse
                    // error: an error (or any non-`ok` completion) in an earlier
                    // command is what C reports, the malformed tail never being
                    // parsed at all.
                    if comp.code == Code::Ok
                        && let Some(tail) = fatal_tail
                    {
                        comp = self.raise_fatal_tail(tail);
                    }
                    // Crossing back out of a nested script is a frame boundary:
                    // clear `ERR_ALREADY_LOGGED` so the enclosing command (the
                    // `eval`/`[subst]`/proc call site) logs its own `invoked from
                    // within` frame.
                    if comp.code == Code::Error {
                        self.clear_error_logged();
                    }
                    comp
                }
                ScriptStart::Done(completion) => completion,
            },
        )
    }

    /// Leave `src` for the command running now to push as an activation, which
    /// `exit` settles when it completes, or at once where nothing of it runs.
    pub(crate) fn enter_script(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        location: Option<crate::cmd_frames::FrameOrigin>,
        exit: crate::exec::CommandExit,
    ) -> Completion<Value> {
        self.enter_compiled_script(src, evaluation, location, 0, exit)
    }

    /// [`Self::enter_script`] for a script whose lines the release counts from
    /// the one holding it, `line_base` lines further up.
    pub(crate) fn enter_compiled_script(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        location: Option<crate::cmd_frames::FrameOrigin>,
        line_base: u32,
        exit: crate::exec::CommandExit,
    ) -> Completion<Value> {
        let location = location.map_or(
            crate::cmd_frames::ScriptFrame::Eval,
            crate::cmd_frames::ScriptFrame::Source,
        );
        let role = crate::exec::ActivationRole::Plain;
        let mut start = self.script_activation(src, evaluation, role, None, location);
        if let Ok(ScriptStart::Run(activation, _)) = &mut start {
            activation.set_script_line_base(line_base);
        }
        self.defer_script(start, exit)
    }

    /// The activation of a control command's body, or the completion of one
    /// that does not run.
    pub(crate) fn body_activation(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        location: crate::cmd_frames::ScriptFrame,
    ) -> Result<Box<crate::exec::Frame>, Completion<Value>> {
        let role = crate::exec::ActivationRole::Plain;
        match self.script_activation(src, evaluation, role, None, location) {
            Ok(ScriptStart::Run(mut activation, fatal_tail)) => {
                activation.set_fatal_tail(fatal_tail);
                Ok(activation)
            }
            Ok(ScriptStart::Done(completion)) => Err(completion),
            Err(error) => Err(crate::command::completion_from_tcl_error(error)),
        }
    }

    fn defer_script(
        &mut self,
        start: Result<ScriptStart, TclError>,
        exit: crate::exec::CommandExit,
    ) -> Completion<Value> {
        match start {
            Ok(ScriptStart::Run(activation, fatal_tail)) => {
                self.defer_activation(*activation, fatal_tail, exit);
                ok(Value::empty())
            }
            Ok(ScriptStart::Done(completion)) => exit.settle(self, completion),
            Err(error) => exit.settle(self, err(error.message)),
        }
    }

    /// Compile what parses of `src` into the activation that runs it.
    fn script_activation(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        role: crate::exec::ActivationRole,
        file: Option<FileCompileInput<'_>>,
        location: crate::cmd_frames::ScriptFrame,
    ) -> Result<ScriptStart, TclError> {
        self.claim_number_grammar();
        self.reset_error_state_for_eval();
        if let Some(completion) = self.poll_cancellation() {
            return Ok(ScriptStart::Done(completion));
        }
        let profile = self.pin.profile;
        self.script_caches.folded.note(src, profile, evaluation);
        let location = match location {
            crate::cmd_frames::ScriptFrame::Eval => self.folded_script(src).into(),
            location => location,
        };
        if let Some(file) = file
            && let Some(module) = self.restore_sourced_module(src, evaluation, file)
        {
            return Ok(self.start_script_prefix(&module, src, evaluation, role, None, location));
        }
        // C parses one command immediately before evaluating it, so every
        // command ahead of a malformed one runs before the parse error is
        // raised (#1603). Compile and run that prefix, then raise. A release
        // whose compiles fail whole raises the failure before any of it runs.
        let refusal = (evaluation == CommandEvaluation::Compiled)
            .then(|| self.release_compile_failure(src, CompileUnit::Script))
            .flatten();
        let (prefix, fatal_tail, prefix_commands) = match refusal {
            Some(tail) => ("", Some(tail), 0),
            None => self.script_prefix_and_fatal_tail(src),
        };
        // No command parsed, so none ran and there is no prefix completion to
        // carry: report the error on the channel this entry point has always
        // used for a script it could not compile at all. Only a script that
        // *did* run something reports through the completion below.
        //
        // The test is the command count, not the prefix's length: when the
        // *first* command is the malformed one the prefix still spans any
        // leading whitespace and comments, so ` \n set x "` has a nonzero
        // prefix that runs nothing at all.
        if prefix_commands == 0
            && let Some(tail) = fatal_tail
        {
            // Nothing ran, but C still names the command that failed to parse.
            let message = tail.message.clone();
            if tail.compile_info.is_some() {
                let _ = self.raise_fatal_tail(tail);
            } else if !tail.command_text.is_empty() {
                self.log_fatal_tail(&tail);
            }
            return Err(TclError::new(message));
        }
        // A persisted full-source hit proves parsing succeeded for this
        // release. Keep malformed prefixes on the ordinary compiler path.
        let module = if let Some(file) = file.filter(|_| fatal_tail.is_none()) {
            let namespace = self.current_ns().to_owned();
            self.compile_cached_in_namespace(prefix, &namespace, evaluation, Some(file))?
        } else {
            self.compile_cached(prefix, evaluation)?
        };
        Ok(self.start_script_prefix(&module, prefix, evaluation, role, fatal_tail, location))
    }

    fn restore_sourced_module(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
        file: FileCompileInput<'_>,
    ) -> Option<Rc<ModuleAsm>> {
        let plain = self.requires_plain_command_dispatch()
            || (evaluation == CommandEvaluation::Direct
                && self.runtime_version().compile_errors_fail_scripts());
        let namespace = self.current_ns();
        let target = ScriptCompileTarget {
            source: src,
            namespace,
            evaluation,
            procedures: ProcedureCompilation::AtFirstCall,
        };
        let module = self.compiler.as_ref()?.restore_file_for_profile(
            target,
            file,
            self.pin.profile,
            plain,
        )?;
        self.validate_module_profile(&module).ok()?;
        Self::validate_module_namespace(&module, namespace).ok()?;
        if plain {
            Self::module_dispatch_is_plain(&module).then(|| Rc::new(module))
        } else {
            self.function_command_bindings_match(&module.top_level, module.manifest.as_deref())
                .then(|| Rc::new(module))
        }
    }

    fn start_script_prefix(
        &mut self,
        module: &ModuleAsm,
        prefix: &str,
        evaluation: CommandEvaluation,
        role: crate::exec::ActivationRole,
        fatal_tail: Option<FatalTail>,
        location: crate::cmd_frames::ScriptFrame,
    ) -> ScriptStart {
        let words = (evaluation == CommandEvaluation::Direct)
            .then(|| self.take_direct_words(prefix))
            .flatten();
        match self.module_activation(module, role, words, location) {
            Ok(activation) => ScriptStart::Run(Box::new(activation), fatal_tail),
            Err(refused) => ScriptStart::Done(refused),
        }
    }

    /// What a release that compiles a script whole
    /// ([`tcl_dialect::TclVersion::compile_errors_fail_scripts`]) makes of
    /// `src` compiled as `unit`: the tail it raises in place of running it.
    fn release_compile_failure(&mut self, src: &str, unit: CompileUnit) -> Option<FatalTail> {
        if !self.runtime_version().compile_errors_fail_scripts() {
            return None;
        }
        let key = (src.to_owned(), unit);
        if let Some(refusal) = self.script_caches.refusals.get(&key) {
            return refusal;
        }
        let refusal = self
            .compiler
            .as_ref()?
            .compile_failure_for_profile(src, self.pin.profile, unit)
            .map(FatalTail::compile_failure);
        self.script_caches.refusals.insert(key, refusal.clone());
        refusal
    }

    /// Where `src` stops parsing, or `None` without a [`CompileService`]. A body
    /// that `if` or a loop runs as a script is asked about on every pass.
    fn script_command_plan(&mut self, src: &str) -> Option<Rc<ScriptCommandPlan>> {
        if let Some(plan) = self.script_caches.plans.get(src) {
            return Some(plan);
        }
        let plan = self
            .compiler
            .as_ref()?
            .script_command_plan_for_profile(src, self.pin.profile);
        let plan = Rc::new(plan);
        self.script_caches
            .plans
            .insert(src.to_owned(), Rc::clone(&plan));
        Some(plan)
    }

    /// Split `src` into the leading commands that parse and the parse error C
    /// raises once they have run.
    ///
    /// The compiler owns the dialect-aware split ([`ScriptCommandPlan`]); this
    /// is the non-compiling half of [`Self::prepare_script_commands_as`], for
    /// callers that drive a whole module rather than a deferred activation.
    /// Falls back to the whole source when no [`CompileService`] is attached or
    /// the service hands back a boundary that is not a character boundary — the
    /// caller then compiles `src` exactly as it did before.
    fn script_prefix_and_fatal_tail<'s>(
        &mut self,
        src: &'s str,
    ) -> (&'s str, Option<FatalTail>, usize) {
        let Some(plan) = self.script_command_plan(src) else {
            return (src, None, usize::from(!src.is_empty()));
        };
        if plan.complete_prefix_len > src.len() || !src.is_char_boundary(plan.complete_prefix_len) {
            return (src, None, usize::from(!src.is_empty()));
        }
        (
            &src[..plan.complete_prefix_len],
            plan.fatal_tail.clone(),
            plan.complete_prefix_commands,
        )
    }

    /// Compile a deferred/reusable script and bind its assembly to the dialect-
    /// profile generation, command-semantics epoch, and command-resolution
    /// namespace at which the cache lookup validated its assumptions. Consumers
    /// must carry this owner through to frame creation; using the VM's later
    /// ambient state there can acknowledge changes the assembly has never seen.
    pub(crate) fn compile_script_cached(&mut self, src: &str) -> Result<CompiledUnit, TclError> {
        self.compile_script_cached_as(src, CommandEvaluation::Compiled)
    }

    /// How `TclEvalObjEx` evaluates `words` as one script
    /// ([`crate::value::script_evaluation`]). Where it runs them directly the
    /// values its words are carry to the unit compiled from their text
    /// ([`Self::take_direct_words`]), so the command receives those values
    /// themselves rather than ones read again from the text.
    pub(crate) fn script_evaluation(&mut self, words: &[Value]) -> CommandEvaluation {
        // 8.4 looks for a list only in a script it does not compile.
        if self.runtime_version < tcl_dialect::TclVersion::V8_5 {
            self.pending.direct_script = None;
            return CommandEvaluation::Compiled;
        }
        self.note_direct_script(words)
    }

    fn note_direct_script(&mut self, words: &[Value]) -> CommandEvaluation {
        let direct = crate::value::direct_script_words(words);
        let evaluation = if direct.is_some() {
            CommandEvaluation::Direct
        } else {
            CommandEvaluation::Compiled
        };
        self.pending.direct_script = direct.map(|values| {
            let text = words
                .iter()
                .map(|word| word.to_str().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            (text, values)
        });
        evaluation
    }

    /// How the emulated release evaluates the script `words` make for an
    /// invocation of `command`: as [`Self::script_evaluation`] says, or
    /// directly where it evaluates that command's script without compiling it
    /// ([`tcl_registry::release_compilation::evaluates_script_directly`]).
    pub(crate) fn script_evaluation_for(
        &mut self,
        command: &str,
        words: &[Value],
    ) -> CommandEvaluation {
        if tcl_registry::release_compilation::evaluates_script_directly(
            self.runtime_version,
            command,
            words.len(),
        ) {
            self.note_direct_script(words);
            CommandEvaluation::Direct
        } else {
            self.script_evaluation(words)
        }
    }

    /// The values [`Self::script_evaluation`] noted for the direct script
    /// `src`, if it is that script.
    pub(crate) fn take_direct_words(&mut self, src: &str) -> Option<Vec<Value>> {
        let (text, values) = self.pending.direct_script.take()?;
        (text == src).then_some(values)
    }

    /// [`Self::compile_script_cached`], the script's own commands evaluated as
    /// `evaluation` says ([`crate::value::script_evaluation`]).
    pub(crate) fn compile_script_cached_as(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
    ) -> Result<CompiledUnit, TclError> {
        let namespace = self.current_ns().to_owned();
        self.compile_script_cached_in_namespace_as(src, &namespace, evaluation)
    }

    /// Compile a deferred script in an explicit constructed namespace, carrying
    /// that provenance into the returned activation owner.
    pub(crate) fn compile_script_cached_in_namespace_as(
        &mut self,
        src: &str,
        namespace: &str,
        evaluation: CommandEvaluation,
    ) -> Result<CompiledUnit, TclError> {
        self.reset_error_state_for_eval();
        let module = self.compile_cached_in_namespace(src, namespace, evaluation, None)?;
        self.validate_module_profile(&module)?;
        Self::validate_module_namespace(&module, namespace)?;
        self.merge_procs(&module);
        let unit = self
            .compiled_unit(
                Rc::new(module.top_level.clone()),
                module.source_namespace.clone(),
            )
            .with_manifest(module.manifest.clone());
        if evaluation == CommandEvaluation::Direct
            && let Some(words) = self.take_direct_words(src)
        {
            unit.literal_values.bind_words(words);
        }
        Ok(unit)
    }

    /// Prepare a catchable/handleable script without rejecting a valid command
    /// prefix merely because a later command is malformed. The compiler owns
    /// the dialect-aware split; this runtime only compiles and executes the
    /// returned prefix through its normal cache/deoptimisation path, the
    /// script's own commands evaluated as `evaluation` says.
    pub(crate) fn prepare_script_commands_as(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
    ) -> Result<PreparedScript, TclError> {
        let namespace = self.current_ns().to_owned();
        self.prepare_script_commands_in_namespace_as(src, &namespace, evaluation)
    }

    /// [`Self::prepare_script_commands_as`] for a command that settles the
    /// script's completion in an activation of its own: one with no command
    /// before its parse error, or none at all, has an empty prefix.
    pub(crate) fn prepare_activation_script(
        &mut self,
        src: &str,
        evaluation: CommandEvaluation,
    ) -> Result<(CompiledUnit, Option<FatalTail>), TclError> {
        let prepared = self.prepare_script_commands_as(src, evaluation)?;
        let prefix = match prepared.prefix {
            Some(prefix) => prefix,
            None => self.compile_script_cached_as("", evaluation)?,
        };
        Ok((prefix, prepared.fatal_tail))
    }

    /// [`Self::prepare_script_commands_as`] for a compiled script that will
    /// run in `namespace` rather than the current one.
    pub(crate) fn prepare_script_commands_in_namespace(
        &mut self,
        src: &str,
        namespace: &str,
    ) -> Result<PreparedScript, TclError> {
        self.prepare_script_commands_in_namespace_as(src, namespace, CommandEvaluation::Compiled)
    }

    pub(crate) fn prepare_script_commands_in_namespace_as(
        &mut self,
        src: &str,
        namespace: &str,
        evaluation: CommandEvaluation,
    ) -> Result<PreparedScript, TclError> {
        if evaluation == CommandEvaluation::Compiled
            && let Some(tail) = self.release_compile_failure(src, CompileUnit::Script)
        {
            return Ok(PreparedScript {
                prefix: None,
                fatal_tail: Some(tail),
            });
        }
        let Some(plan) = self.script_command_plan(src) else {
            return Err(TclError::new(
                "eval / command substitution requires a CompileService",
            ));
        };
        if plan.complete_prefix_len > src.len() || !src.is_char_boundary(plan.complete_prefix_len) {
            return Err(TclError::new(
                "CompileService returned an invalid script command boundary",
            ));
        }
        let prefix = if plan.complete_prefix_len == 0 {
            None
        } else {
            Some(self.compile_script_cached_in_namespace_as(
                &src[..plan.complete_prefix_len],
                namespace,
                evaluation,
            )?)
        };
        Ok(PreparedScript {
            prefix,
            fatal_tail: plan.fatal_tail.clone(),
        })
    }
}

/// The chunks `tclsh` evaluates from its stdin
/// ([`tcl_lexer::stdin_chunk_ends`]).
fn stdin_chunks<'a>(
    src: &'a str,
    config: &tcl_lexer::LexerConfig,
) -> impl Iterator<Item = &'a str> + use<'a> {
    let mut start = 0;
    tcl_lexer::stdin_chunk_ends(src.as_bytes(), config)
        .into_iter()
        .map(move |end| {
            let chunk = &src[start..end];
            start = end;
            chunk
        })
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}

/// The Family-B variable store over the call-frame stack. `FrameId` is the
/// absolute frame level (`GLOBAL_FRAME` = 0); access resolves from that frame,
/// following links. A `FrameId` naming the *current* frame delegates to the full
/// by-name accessors (namespace fallback + traces); any other frame uses the
/// frame-addressed storage helpers (no current-eval-context fallback/traces).
impl VarStore for Vm {
    type Value = Value;

    fn get(&self, frame: FrameId, name: &str) -> Option<Value> {
        if frame.0 == self.current_level() {
            self.get_var(name)
        } else {
            self.get_var_from(frame.0, name)
        }
    }

    fn set(&mut self, frame: FrameId, name: &str, value: Value) {
        if frame.0 == self.current_level() {
            let _ = self.set_var(name, value);
        } else {
            self.write_scalar_from(frame.0, name, value);
        }
    }

    fn unset(&mut self, frame: FrameId, name: &str) -> bool {
        if frame.0 == self.current_level() {
            self.unset_var(name)
        } else {
            self.unset_from(frame.0, name)
        }
    }

    fn unset_command(&mut self, frame: FrameId, name: &str) -> Result<bool, VarUnsetError> {
        if self.is_constant_from(frame.0, name) {
            return Err(VarUnsetError::IsConstant);
        }
        Ok(self.unset(frame, name))
    }

    fn unset_confined(&self, frame: FrameId, name: &str) -> bool {
        self.store_confined(name, frame.0)
    }

    fn exists(&self, frame: FrameId, name: &str) -> bool {
        if frame.0 == self.current_level() {
            // The *complete* existence check: a scalar, an array, or an array
            // element (`exists_var`) — not the scalar-only `var_exists`, which
            // would miss arrays like `::env` (a `VarStore` contract bug surfaced
            // by routing `info exists` through this method).
            self.exists_var(name)
        } else {
            self.exists_from(frame.0, name)
        }
    }

    // Element access carries `(base, key)` through to the array table. Rebuilding
    // `base(key)` and feeding it through the scalar-name parser loses bases that
    // themselves contain `(` (`z(b` + `a` was reparsed as array `z`, key `b(a`).
    // The active frame keeps the inherent accessors' namespace fallback and
    // traces; a non-active frame resolves the base from that frame directly.

    fn get_elem(&self, frame: FrameId, name: &str, key: &str) -> Option<Value> {
        if frame.0 == self.current_level() {
            self.get_array_elem(name, key)
        } else {
            self.get_array_elem_from(frame.0, name, key)
        }
    }

    fn set_elem(&mut self, frame: FrameId, name: &str, key: &str, value: Value) {
        if frame.0 == self.current_level() {
            let _ = self.set_array_elem(name, key, value);
            return;
        }
        let _ = self.write_array_raw_from(frame.0, name, key, value);
    }

    fn unset_elem(&mut self, frame: FrameId, name: &str, key: &str) -> bool {
        if frame.0 == self.current_level() {
            return self.array_unset_elem(name, key);
        }
        self.unset_array_elem_from(frame.0, name, key)
    }

    fn exists_elem(&self, frame: FrameId, name: &str, key: &str) -> bool {
        self.array_elem_exists_from(frame.0, name, key)
    }

    fn array_keys(&self, frame: FrameId, name: &str) -> Option<Vec<String>> {
        self.array_keys_from(frame.0, name)
    }

    fn array_target(&self, frame: FrameId, name: &str) -> ArrayTarget {
        self.resolve_var_from(name, frame.0)
            .and_then(|resolved| resolved.id)
            .map_or_else(
                || ArrayTarget::named(frame, name),
                |id| ArrayTarget::cell(frame, name, id),
            )
    }

    fn array_keys_at(&self, target: &ArrayTarget) -> Option<Vec<String>> {
        target.cell_id().map_or_else(
            || self.array_keys_from(target.frame().0, target.name()),
            |id| self.array_keys_at_id(id),
        )
    }

    fn array_search_keys_at(&self, target: &ArrayTarget) -> Option<Vec<String>> {
        target.cell_id().map_or_else(
            || self.array_keys_from(target.frame().0, target.name()),
            |id| self.array_search_keys_at_id(id),
        )
    }

    fn array_elem_exists_at(&self, target: &ArrayTarget, key: &str) -> bool {
        target.cell_id().map_or_else(
            || self.array_elem_exists_from(target.frame().0, target.name(), key),
            |id| self.array_elem_exists_at_id(id, key),
        )
    }

    fn array_revision_at(&self, target: &ArrayTarget) -> Option<u64> {
        target
            .cell_id()
            .and_then(|id| self.var_arena.array_revision(id))
    }

    fn unset_elem_at(&mut self, target: &ArrayTarget, key: &str) -> bool {
        if let Some(id) = target.cell_id() {
            self.array_unset_elem_reporting_at(id, target.name(), key, None)
        } else {
            self.unset_array_elem_from(target.frame().0, target.name(), key)
        }
    }

    fn array_read_elem_at(&mut self, target: &ArrayTarget, key: &str) -> ArrayElementRead<Value> {
        let (live_was_array, read) =
            self.read_elem_traced_from(target.name(), key, target.frame().0);
        let invalidation = VarStore::array_keys_at(self, target).is_none().then(|| {
            match target
                .cell_id()
                .and_then(|id| self.var_arena.get(id))
                .map(crate::vars::VarCell::state)
            {
                Some(Local::Scalar(_) | Local::Link(_)) => ArrayInvalidation::Retyped,
                Some(Local::Undefined | Local::Array(_)) | None => ArrayInvalidation::Unset,
            }
        });
        match read {
            Err(failure) if invalidation.is_some() => {
                let info = self
                    .error_info_value()
                    .map(|value| value.as_bytes().to_vec())
                    .or_else(|| Some(failure.result.to_str().as_bytes().to_vec()));
                ArrayElementRead::TraceError(ArrayReadFailure::new(
                    failure.result.to_str().to_string(),
                    b"TCL READ VARNAME".to_vec(),
                    info,
                    Some(i64::from(self.error_line())),
                ))
            }
            Err(failure) => {
                let info = self
                    .take_error_info()
                    .unwrap_or_else(|| failure.result.to_str().to_string());
                let line = i64::from(self.error_line());
                let code = if self.runtime_version >= tcl_dialect::TclVersion::V8_6 {
                    Value::string("TCL READ VARNAME")
                } else {
                    self.trace_callback_code.clone()
                };
                self.publish_error(&info, &code);
                ArrayElementRead::Missing(ArrayReadMiss::trace_error(Some(info.into_bytes()), line))
            }
            Ok(_) if let Some(invalidation) = invalidation => {
                ArrayElementRead::ArrayInvalidated(invalidation)
            }
            Ok(Some(value)) => ArrayElementRead::Value(value),
            Ok(None) => {
                let miss = if live_was_array {
                    ArrayReadMiss::missing()
                } else {
                    let code =
                        tcl_syntax::list::join_list(["TCL", "LOOKUP", "VARNAME", target.name()]);
                    ArrayReadMiss::lookup(code.into_bytes())
                };
                ArrayElementRead::Missing(miss)
            }
        }
    }
}

impl tcl_cmd_core::array::search::ArraySearchStore for Vm {
    fn with_array_state<T>(
        &self,
        target: &ArrayTarget,
        operation: impl FnOnce(&tcl_cmd_core::array::search::ArrayState, &dyn Fn(&[u8]) -> bool) -> T,
    ) -> Option<T> {
        let id = target.cell_id()?;
        let state = self.var_arena.get(id)?.array_state()?;
        Some(operation(state, &|key| {
            std::str::from_utf8(key).is_ok_and(|key| self.array_elem_exists_at_id(id, key))
        }))
    }
}

/// Runtime introspection backing the `info` family (`info level`/`info level N`).
///
/// Handle-free — the reconciliation finding is that `Introspect` fits *both*
/// runtime models as-drafted (no `FrameId`/`NsId` reshape needed), so it is the
/// first Family-B role trait both the VM and `runtime/rust` satisfy with shared
/// semantics: [`level`](Introspect::level) is the current stack depth and
/// [`level_argv`](Introspect::level_argv) the retained invoking words at an
/// absolute level, `None` for a level with no call (the global frame).
impl Introspect for Vm {
    type Value = Value;

    fn level(&self) -> usize {
        self.current_level()
    }

    fn level_argv(&self, level: usize) -> Option<Value> {
        self.frame_argv(level)
            .filter(|av| !av.is_empty())
            .map(Value::list)
    }
}

/// Proc introspection (`info body`/`args`/`default`) over the VM's retained
/// [`ProcDef`](crate::command::ProcDef). The body (`body_src`) and any defaults
/// are flattened to owned bytes so the shared `info` core can rebuild the result
/// values through `ValueOps` — a string round-trip that is observably identical
/// (only the value's string content is significant to these subcommands).
impl Procs for Vm {
    fn proc_info(&self, name: &str) -> Option<ProcInfo> {
        let p = self.proc_def(name)?;
        Some(ProcInfo {
            body: p.body_src.to_str().as_bytes().to_vec(),
            params: p
                .params
                .iter()
                .map(|pp| ProcParam {
                    name: pp.name.as_bytes().to_vec(),
                    default: pp.default.as_ref().map(|d| d.to_str().as_bytes().to_vec()),
                })
                .collect(),
        })
    }
}

/// Command dispatch: resolve `name` in the current namespace context and run it
/// with `argv` (name-stripped) to a [`Completion`]. Builtins run inline, procs
/// run to completion in a nested activation, aliases re-evaluate their target,
/// and an unknown name yields an error completion. The owned-`Value` model keeps
/// the refcount discipline implicit (`Rc` clones), unlike the runtime's
/// `*mut TclObj` impl.
impl Commands for Vm {
    type Value = Value;

    fn dispatch(&mut self, name: &str, argv: &[Value]) -> Completion<Value> {
        self.invoke_command(name, argv)
    }

    fn dispatch_id(&mut self, cmd: CommandId, argv: &[Value]) -> Completion<Value> {
        let Some(key) = self.command_fqn(cmd.0) else {
            return err("invalid command id");
        };
        let Some(command) = self.commands.get(&key).cloned().or_else(|| {
            self.ns_deferral
                .retained
                .values()
                .find_map(|record| record.commands.get(&key).cloned())
        }) else {
            return err("invalid command id");
        };
        let display = format!("::{}", self.command_display_key(&key));
        self.invoke_resolved_command(&display, CommandSidecarKey::visible(key), command, argv)
    }
}

/// Variable traces: fire `var`'s `op` (`read`/`write`/`unset`) traces, aborting
/// the access if a callback errors. The VM's [`fire_var_traces`](Vm::fire_var_traces)
/// already produces the user-facing `can't read/set "var": <msg>` completion
/// (and swallows `unset`/`array` errors, matching C); the trait keeps only its
/// error result value (`options` is irrelevant to an aborted access).
impl Traces for Vm {
    type Value = Value;

    fn fire(&mut self, var: &str, op: &str) -> Result<(), Value> {
        self.fire_var_traces(var, op).map_err(|c| c.result)
    }
}

/// The call-frame stack. The VM tracks namespace context by both its display
/// name and stable `NsId`, so [`push`](Frames::push) preserves the exact handle
/// supplied by the caller (including a retained dead token) instead of
/// re-resolving its spelling. [`pop`](Frames::pop) unwinds both. [`link`] installs
/// an `upvar`-style alias in the current frame (the only frame `upvar` targets)
/// — the VM stores variables (globals included) in their frame's locals, so a
/// plain level-addressed link suffices.
impl Frames for Vm {
    fn push(&mut self, ns: NsId) -> FrameId {
        let name = self.ns_name(ns);
        let level = self.push_call_frame(None, Vec::new());
        self.ns_stack.push(name);
        self.ns_id_stack.push(ns);
        FrameId(level)
    }

    fn pop(&mut self) {
        self.pop_ns();
        self.pop_call_frame();
    }

    fn current(&self) -> FrameId {
        FrameId(self.current_level())
    }

    fn link(&mut self, here: FrameId, target: FrameId, local: &str, target_name: &str) {
        debug_assert_eq!(
            here.0,
            self.current_level(),
            "upvar installs in the current frame"
        );
        let linked = self.add_link(local, target.0, target_name);
        debug_assert!(linked.is_ok(), "validated frame link must install");
    }

    fn in_proc(&self) -> bool {
        // A proc activation carries its name; the global (0) and `namespace eval`
        // frames do not (the latter runs in the current frame, pushing no frame).
        self.frames.last().is_some_and(|f| f.proc_name.is_some())
    }

    fn var_names(&self, include_links: bool) -> Vec<String> {
        self.frame_var_names(include_links)
    }

    fn const_names(&self) -> Vec<String> {
        self.frames.last().map_or_else(Vec::new, |frame| {
            frame
                .locals
                .iter()
                .filter(|(_, raw)| {
                    let Some(cell) = self.var_arena.get(**raw) else {
                        return false;
                    };
                    match cell.state() {
                        Local::Link(target) => {
                            cell.link_origin() == FrameLinkOrigin::TclOoInstance
                                && self.const_vars.contains(target)
                        }
                        Local::Undefined | Local::Scalar(_) | Local::Array(_) => {
                            self.const_vars.contains(raw)
                        }
                    }
                })
                .map(|(name, _)| name.clone())
                .collect()
        })
    }
}

/// Namespace name resolution over the VM's structured namespace arena.
/// [`current`](Namespaces::current) returns the interned id of the current
/// namespace (interned when pushed). [`find_command`](Namespaces::find_command)
/// resolves `name` from `cxt` to its command key and interns that to a stable
/// `CommandId`. Note: the handle is produced for command *identity* only —
/// nothing dispatches by it yet (the `Commands` trait dispatches by name), the
/// open `find_command`/`CommandId` consumer question.
impl Namespaces for Vm {
    fn find_command(&self, cxt: NsId, name: &str) -> Option<CommandId> {
        let key = self.resolve_command_from_token(cxt, name, true)?;
        let token = self
            .command_identity
            .generations
            .get(&key)
            .copied()
            .or_else(|| {
                self.ns_deferral
                    .retained
                    .values()
                    .find_map(|record| record.generations.get(&key).copied())
            })?;
        Some(CommandId(self.intern_cmd(token)))
    }

    fn current(&self) -> NsId {
        self.ns_id_stack.last().copied().unwrap_or(ROOT_NS)
    }

    fn name(&self, ns: NsId) -> String {
        // The arena holds the canonical (unrooted) name; `namespace current`
        // reports the absolute form (`""` → `"::"`).
        let canonical = self.ns_name(ns);
        if canonical.is_empty() {
            "::".to_string()
        } else {
            format!("::{canonical}")
        }
    }

    fn command_name(&self, cmd: CommandId) -> Option<String> {
        match self.command_sidecar_key(cmd.0)? {
            CommandSidecarKey::Visible(key) => {
                Some(format!("::{}", self.command_display_key(&key)))
            }
            CommandSidecarKey::Hidden(name) => Some(format!("::{name}")),
        }
    }

    // Namespace-tree navigation over the arena. Every namespace is interned on
    // creation (`push_ns`/`declare_namespace`), so these are pure `&self`
    // lookups over explicit parent/child edges.
    fn find_namespace(&self, cxt: NsId, name: &str) -> Option<NsId> {
        if name.is_empty() {
            return (cxt == ROOT_NS).then_some(ROOT_NS);
        }
        let path = self.namespace_path_from_written(cxt, name);
        self.namespace_token_at_path(&path, name.starts_with("::"))
    }

    fn namespace_is_live(&self, ns: NsId) -> bool {
        !self.dead_namespaces.contains(&ns)
            && !self.ns_deferral.dying.contains(&ns)
            && !self.unreleased_namespaces.contains(&ns)
    }

    fn parent(&self, ns: NsId) -> Option<NsId> {
        self.ns_parents.get(ns.0 as usize).copied().flatten()
    }

    fn children(&self, ns: NsId) -> Vec<NsId> {
        if let Some(record) = self.retained_record_of(ns) {
            return retained_children_of(record, ns, &self.ns_parents, &self.ns_arena);
        }
        self.child_namespace_ids(ns)
    }

    fn children_hash_order(&self, ns: NsId) -> Vec<NsId> {
        if let Some(record) = self.retained_record_of(ns) {
            return retained_children_of(record, ns, &self.ns_parents, &self.ns_arena);
        }
        self.child_namespace_ids_hash_order(ns)
    }

    // Command enumeration selects structured command slots by namespace token;
    // the returned values are presentation-only unqualified tails.
    fn commands_in(&self, ns: NsId) -> Vec<String> {
        self.retained_names_directly_in(ns, false)
            .unwrap_or_else(|| self.names_directly_in_token(ns, false))
    }

    fn path_of(&self, ns: NsId) -> Vec<NsId> {
        self.retained_record_of(ns)
            .and_then(|record| record.paths.get(&ns))
            .or_else(|| self.ns_paths.get(&ns))
            .cloned()
            .unwrap_or_default()
    }

    fn procs_in(&self, ns: NsId) -> Vec<String> {
        self.retained_names_directly_in(ns, true)
            .unwrap_or_else(|| self.names_directly_in_token(ns, true))
    }

    fn vars_in(&self, ns: NsId) -> Vec<String> {
        self.var_table(VarTableOwner::Namespace(ns))
            .map_or_else(Vec::new, |table| {
                table
                    .iter()
                    .filter(|(_, id)| {
                        self.var_arena
                            .get(**id)
                            .is_some_and(crate::vars::VarCell::is_listed)
                    })
                    .map(|(name, _)| name.clone())
                    .collect()
            })
    }

    fn consts_in(&self, ns: NsId) -> Vec<String> {
        self.var_table(VarTableOwner::Namespace(ns))
            .map_or_else(Vec::new, |table| {
                table
                    .iter()
                    .filter(|(_, raw)| self.const_vars.contains(raw))
                    .map(|(name, _)| name.clone())
                    .collect()
            })
    }

    // `Tcl_FindNamespaceVar`'s single probe over the namespace token's table.
    //
    // A `Link` counts. C's exclusion is of `CompiledLocal`s — a *proc*-local
    // `upvar`/`global` alias, which lives in the proc's compiled frame and is
    // never in a namespace `varTable`. A namespace-scoped link is a different
    // animal: `namespace upvar :: x y` (or an `upvar` at the global level)
    // puts a real `VAR_LINK` cell in the namespace's own table, which
    // `Tcl_FindNamespaceVar` and `info vars` both see (tclsh 9.0.4:
    // `namespace which -variable y` → `::n::y`). Proc-locals cannot leak in
    // here regardless, because procedure locals live in frame tables.
    //
    fn namespace_var_exists(&self, ns: NsId, simple: &str) -> bool {
        self.var_table(VarTableOwner::Namespace(ns))
            .and_then(|table| table.get(simple))
            .is_some_and(|id| self.var_arena.get(*id).is_some())
    }

    fn command_origin(&self, cmd: CommandId) -> Option<CommandId> {
        let key = self.command_fqn(cmd.0)?;
        // The trait's `None` means "not an imported command", which is C's
        // `cmdPtr->deleteProc == DeleteImportedCmd` test — *not* "the walk
        // ended where it started". Comparing names cannot stand in for it: a
        // visible import whose chain ends at an equally-named hidden token
        // would compare equal while genuinely being an import. The presence of
        // a provenance record is the VM's exact spelling of C's predicate.
        self.visible_import_binding(&key)?;
        let origin = self.ultimate_import_origin(&CommandSidecarKey::visible(key));
        let token = self.command_token_identity(&origin)?.generation;
        Some(CommandId(self.intern_cmd(token)))
    }
}

#[cfg(test)]
mod family_b_tests {
    use super::*;
    use crate::command::NativeCommand;
    use tcl_compiler::compile_service::BytecodeCompileService;
    use tcl_runtime_api::GLOBAL_FRAME;

    const GUARDED_IDENTITY: GuardIdentity = GuardIdentity::new(1, 41);

    #[test]
    fn procedure_cache_keys_preserve_constructed_literal_colon_namespaces() {
        let global_provenance = ProcedureProvenance {
            name: "::p".to_owned(),
            parameters: String::new(),
            body: "return SAME".to_owned(),
        };
        let colon_provenance = ProcedureProvenance {
            // Root `::` + literal-colon namespace `:` + separator `::` + p.
            name: ":::::p".to_owned(),
            parameters: String::new(),
            body: "return SAME".to_owned(),
        };
        let global = ProcedureCacheKey::from_module_entry("::p", &global_provenance)
            .expect("global compiler key is valid");
        let colon = ProcedureCacheKey::from_module_entry(":::::p", &colon_provenance)
            .expect("literal-colon compiler key is valid");

        assert_eq!(global.name, "p");
        assert_eq!(colon.name, ":::p");
        assert_ne!(global, colon);
        assert_eq!(
            colon,
            ProcedureCacheKey::from_runtime_key(":::p", "", "return SAME")
        );

        let malformed = ProcedureProvenance {
            name: "::other".to_owned(),
            ..global_provenance
        };
        assert!(ProcedureCacheKey::from_module_entry("::p", &malformed).is_none());
    }

    /// `if 1 "set a $i"` makes a new script on every pass.
    #[test]
    fn a_loop_over_new_scripts_does_not_fill_the_script_caches() {
        for version in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
            let mut vm = Vm::new();
            vm.set_compiler(Box::new(BytecodeCompileService::default()));
            vm.set_runtime_version(version);
            let passes = 3 * crate::recent::GENERATION;
            let ran = vm.eval_file(
                "loop.tcl",
                &format!(
                    "for {{set i 0}} {{$i < {passes}}} {{incr i}} {{if 1 \"set a $i\"}}; set a"
                ),
                true,
            );
            assert_eq!(&*ran.result.to_str(), (passes - 1).to_string());
            let caches = &vm.script_caches;
            for held in [
                caches.fast.len(),
                caches.plain.len(),
                caches.refusals.len(),
                caches.plans.len(),
            ] {
                assert!(held <= 2 * crate::recent::GENERATION, "{version:?}: {held}");
            }
        }
    }

    #[test]
    fn procedure_cache_keys_distinguish_raw_formal_lists_independently() {
        let body = "return SAME";
        assert_ne!(
            ProcedureCacheKey::from_runtime_key("p", "x", body),
            ProcedureCacheKey::from_runtime_key("p", "{x default}", body),
        );
    }

    /// A child is another interpreter of the same build, so it states the
    /// world its parent is pinned to, the overlay included.
    #[test]
    fn a_child_states_the_context_its_parent_is_pinned_to() {
        const OVERLAY: u64 = 0x0C0_1706;
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        tcl_registry::registry_for_profile_with_overlay(profile, OVERLAY, |_| {});
        let mut context = tcl_registry::model::runtime_context_for_profile(profile);
        context.overlay_generation = OVERLAY;
        context.packages = vec![("vendor".to_owned(), "2.1".to_owned())];
        let mut vm = Vm::new();
        vm.pin_context(&context).expect("installed, so it pins");

        let name = vm
            .create_child(Some("child".to_owned()), false)
            .expect("create child");
        let id = vm.child_id(&name).expect("the child is in the arena");
        let (stated, held) = vm.in_interp(id, |child| {
            (
                child.runtime_context().clone(),
                child.held_identity().clone(),
            )
        });
        assert_eq!(stated, context);
        assert_eq!(&held, vm.held_identity());
    }

    #[test]
    fn invokehidden_rechecks_a_hidden_builtin_against_the_child_profile() {
        let mut vm = Vm::new();
        let child_name = vm
            .create_child(Some("child".to_string()), false)
            .expect("create child");
        let child = vm.child_id(&child_name).unwrap();
        vm.in_interp(child, |child_vm| {
            child_vm.set_dialect_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
            );
            child_vm.hide_command("lassign", "held").unwrap();
            child_vm.set_dialect_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
            );
        });
        let named = vm
            .invoke_hidden_in_child("child", "held", &[], None)
            .unwrap();
        assert_eq!(named.code, Code::Error);
        let by_id = vm.invoke_hidden_by_id(child, "held", &[], None).unwrap();
        assert_eq!(by_id.code, Code::Error);
        assert!(
            vm.st_of(child)
                .unwrap()
                .hidden_commands
                .contains_key("held")
        );
        assert!(!vm.st_of(child).unwrap().commands.contains_key("held"));
    }

    #[test]
    fn root_invokehidden_rechecks_identity_and_restores_hidden_state_after_error() {
        let mut vm = Vm::new();
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        );
        vm.hide_command("lassign", "held").unwrap();
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );

        let result = vm.invoke_hidden_in_child("", "held", &[], None).unwrap();
        assert_eq!(result.code, Code::Error);
        assert!(vm.hidden_commands.contains_key("held"));
        assert!(!vm.commands.contains_key("held"));
        assert!(!vm.builtin_identities.contains_key("held"));
        assert!(!vm.imported_commands.contains_key("held"));
    }

    fn eval_value(vm: &mut Vm, script: &str) -> String {
        let completion = vm.eval_source(script).expect("script compiles");
        assert_eq!(completion.code, Code::Ok, "{script}: {completion:?}");
        completion.result.to_str().to_string()
    }

    #[test]
    fn only_a_changed_root_profile_reestablishes_standard_channel_defaults() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        let v90 = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let v86 = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        vm.set_dialect_profile(v90);

        assert_eq!(
            eval_value(
                &mut vm,
                "fconfigure stdout -encoding ascii -translation crlf -profile replace; \
                 list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
            ),
            "ascii crlf replace"
        );

        vm.set_dialect_profile(v90);
        assert_eq!(
            eval_value(
                &mut vm,
                "list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
            ),
            "ascii crlf replace",
            "re-pinning the root to the same profile reset live channel state"
        );

        let child = vm
            .create_child(Some("child".to_owned()), false)
            .expect("create child");
        assert!(vm.set_child_dialect_profile(&child, v86));
        assert_eq!(
            eval_value(
                &mut vm,
                "list [fconfigure stdout -encoding] [fconfigure stdout -translation] \
                      [fconfigure stdout -profile]",
            ),
            "ascii crlf replace",
            "pinning a child profile reset the VM-wide standard channel"
        );

        vm.set_dialect_profile(v86);
        assert_eq!(
            eval_value(&mut vm, "fconfigure stdout -translation"),
            "lf",
            "changing the root profile did not establish release defaults"
        );
    }

    fn prepare_stale_hidden_proc(vm: &mut Vm) {
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        );
        assert_eq!(eval_value(vm, "proc p {} { return hidden }"), "");
        vm.hide_command("p", "held").unwrap();
        assert_eq!(eval_value(vm, "proc p {} { return replacement }"), "");
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
    }

    fn prepare_trace_deleted_hidden_proc(vm: &mut Vm) {
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        );
        assert_eq!(eval_value(vm, "proc p {} { return hidden }"), "");
        assert_eq!(
            eval_value(
                vm,
                "proc replace args { rename p {}; interp expose {} held p; rename p {}; proc p {} { return replacement } }"
            ),
            ""
        );
        assert_eq!(eval_value(vm, "trace add execution p enter replace"), "");
        vm.hide_command("p", "held").unwrap();
        assert_eq!(eval_value(vm, "proc p {} { return initial }"), "");
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
    }

    #[test]
    fn a_procedure_no_module_holds_compiles_at_its_first_call() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        assert_eq!(
            eval_value(&mut vm, "set definer proc; $definer p {} { return 1 }"),
            ""
        );
        let provenance = |vm: &Vm| match vm.commands.get("p") {
            Some(Command::Proc(proc)) => proc.body.compiler,
            _ => panic!("p is a procedure"),
        };
        assert!(matches!(provenance(&vm), CompilerProvenance::Deferred(_)));
        assert_eq!(eval_value(&mut vm, "p"), "1");
        assert!(provenance(&vm).is_current_service(vm.compiler_generation));
    }

    #[test]
    fn refreshed_hidden_proc_stays_hidden_and_preserves_visible_replacement() {
        let mut vm = Vm::new();
        prepare_stale_hidden_proc(&mut vm);
        let hidden = vm.invoke_hidden_in_child("", "held", &[], None).unwrap();
        assert_eq!(hidden.code, Code::Ok);
        assert_eq!(hidden.result.to_str().as_ref(), "hidden");
        assert_eq!(eval_value(&mut vm, "p"), "replacement");
        assert!(matches!(
            vm.hidden_commands.get("held"),
            Some(Command::Proc(proc))
                if proc.body.profile_generation == vm.profile_generation
        ));

        let child_name = vm
            .create_child(Some("child".to_owned()), false)
            .expect("create child");
        let child = vm.child_id(&child_name).unwrap();
        vm.in_interp(child, prepare_stale_hidden_proc);

        let named = vm
            .invoke_hidden_in_child("child", "held", &[], None)
            .unwrap();
        assert_eq!(named.code, Code::Ok);
        assert_eq!(named.result.to_str().as_ref(), "hidden");
        assert_eq!(
            vm.in_interp(child, |child| eval_value(child, "p")),
            "replacement"
        );

        vm.in_interp(child, |child| {
            child.set_dialect_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
            );
        });
        let by_id = vm.invoke_hidden_by_id(child, "held", &[], None).unwrap();
        assert_eq!(by_id.code, Code::Ok);
        assert_eq!(by_id.result.to_str().as_ref(), "hidden");
        assert_eq!(
            vm.in_interp(child, |child| eval_value(child, "p")),
            "replacement"
        );
        let state = vm.st_of(child).unwrap();
        assert!(matches!(
            state.hidden_commands.get("held"),
            Some(Command::Proc(proc))
                if proc.body.profile_generation == state.profile_generation
        ));
    }

    #[test]
    fn trace_deleted_hidden_refresh_never_resurrects_or_overwrites_replacement() {
        let mut vm = Vm::new();
        prepare_trace_deleted_hidden_proc(&mut vm);
        let root = vm.invoke_hidden_in_child("", "held", &[], None).unwrap();
        assert_eq!(root.code, Code::Error);
        assert_eq!(
            root.result.to_str().as_ref(),
            "attempt to invoke a deleted command"
        );
        assert_eq!(eval_value(&mut vm, "p"), "replacement");
        assert!(!vm.hidden_commands.contains_key("held"));

        for by_id in [false, true] {
            let child_name = vm.create_child(None, false).expect("create child");
            let child = vm.child_id(&child_name).unwrap();
            vm.in_interp(child, prepare_trace_deleted_hidden_proc);
            let result = if by_id {
                vm.invoke_hidden_by_id(child, "held", &[], None).unwrap()
            } else {
                vm.invoke_hidden_in_child(&child_name, "held", &[], None)
                    .unwrap()
            };
            assert_eq!(result.code, Code::Error);
            assert_eq!(
                result.result.to_str().as_ref(),
                "attempt to invoke a deleted command"
            );
            assert_eq!(
                vm.in_interp(child, |child| eval_value(child, "p")),
                "replacement"
            );
            assert!(
                !vm.st_of(child)
                    .unwrap()
                    .hidden_commands
                    .contains_key("held")
            );
        }
    }

    #[test]
    fn relocated_hidden_refresh_persists_at_the_live_visible_key() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        );
        assert_eq!(eval_value(&mut vm, "proc p {} { return hidden }"), "");
        assert_eq!(
            eval_value(
                &mut vm,
                "proc expose args { rename p {}; interp expose {} held p; trace remove execution p enter expose }"
            ),
            ""
        );
        assert_eq!(
            eval_value(&mut vm, "trace add execution p enter expose"),
            ""
        );
        vm.hide_command("p", "held").unwrap();
        assert_eq!(eval_value(&mut vm, "proc p {} { return replacement }"), "");
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );

        let result = vm.invoke_hidden_in_child("", "held", &[], None).unwrap();
        assert_eq!(result.code, Code::Ok);
        assert_eq!(result.result.to_str().as_ref(), "hidden");
        assert!(!vm.hidden_commands.contains_key("held"));
        assert_eq!(eval_value(&mut vm, "p"), "hidden");
    }

    #[test]
    fn imported_proc_profile_refresh_updates_the_resolved_import_not_its_source_name() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
        );
        assert_eq!(
            eval_value(
                &mut vm,
                "namespace eval src {proc p {} {return original}; namespace export p}; \\
                 namespace eval dst {namespace import ::src::p}; \\
                 rename ::src::p ::src::q; proc ::src::p {} {return replacement}",
            ),
            ""
        );

        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_eq!(eval_value(&mut vm, "::dst::p"), "original");
        assert_eq!(eval_value(&mut vm, "::src::p"), "replacement");
        assert_eq!(eval_value(&mut vm, "::src::q"), "original");
        assert!(matches!(
            vm.commands.get("dst::p"),
            Some(Command::Proc(proc))
                if proc.body.profile_generation == vm.profile_generation
        ));
    }

    struct TestNative;

    impl NativeCommand for TestNative {
        fn invoke(&self, _vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
            ok(Value::empty())
        }
    }

    struct OriginNative(Rc<RefCell<Option<String>>>);

    impl NativeCommand for OriginNative {
        fn invoke(&self, vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
            *self.0.borrow_mut() = Some(vm.command_origin_key("held"));
            ok(Value::empty())
        }
    }

    #[test]
    fn invokehidden_rechecks_a_hidden_native_identity_for_both_child_paths() {
        let mut vm = Vm::new();
        let child_name = vm
            .create_child(Some("child".to_string()), false)
            .expect("create child");
        let child = vm.child_id(&child_name).unwrap();
        vm.in_interp(child, |child_vm| {
            child_vm.set_dialect_profile(
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            );
            child_vm.register_native_command("isfinite", Rc::new(TestNative));
            child_vm.restore_builtin_identity("isfinite", "tcl::mathfunc::isfinite".to_string());
            child_vm.hide_command("isfinite", "held").unwrap();
            child_vm.set_dialect_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            );
        });

        assert_eq!(
            vm.invoke_hidden_in_child("child", "held", &[], None)
                .unwrap()
                .code,
            Code::Error
        );
        assert_eq!(
            vm.invoke_hidden_by_id(child, "held", &[], None)
                .unwrap()
                .code,
            Code::Error
        );
        let state = vm.st_of(child).unwrap();
        assert!(state.hidden_commands.contains_key("held"));
        assert!(!state.commands.contains_key("held"));
        assert!(!state.builtin_identities.contains_key("held"));
    }

    #[test]
    fn invokehidden_temporarily_restores_imported_command_provenance() {
        let observed = Rc::new(RefCell::new(None));
        let mut vm = Vm::new();
        vm.register_native_command("src::probe", Rc::new(OriginNative(Rc::clone(&observed))));
        vm.declare_namespace_exports("src", &["*"]);
        assert_eq!(
            vm.import_commands("::src::*", false).unwrap(),
            vec!["probe"]
        );
        vm.hide_command("probe", "held").unwrap();

        assert!(
            vm.invoke_hidden_in_child("", "held", &[], None)
                .unwrap()
                .code
                .is_ok()
        );
        // Direct hidden dispatch must not publish hidden provenance under the
        // token: normal command lookup from the body sees only visible state.
        assert_eq!(observed.borrow().as_deref(), Some("held"));
        assert_eq!(
            vm.hidden_imported_commands
                .get("held")
                .map(|binding| binding.origin.key.name()),
            Some("src::probe")
        );
        assert!(!vm.imported_commands.contains_key("held"));
        assert!(!vm.commands.contains_key("held"));
    }

    fn guarded_builtin(_vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        ok(Value::empty())
    }

    #[test]
    fn command_guard_requires_identity_and_has_exact_lifecycle() {
        let mut vm = Vm::new();
        vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        assert_eq!(
            vm.prepare_command_guard("guarded", GuardIdentity::new(1, 42), domains),
            Err(GuardError::IdentityMismatch)
        );
        let token = vm
            .prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
            .unwrap();
        assert!(vm.check_command_guard(token, "guarded"));
        assert!(vm.release_command_guard(token));
        assert!(!vm.release_command_guard(token));
        assert!(!vm.check_command_guard(token, "guarded"));
    }

    /// A request for a Family-B intrinsic covers the variable-trace domain or
    /// is refused, whatever the caller asked for, and a Value member needs no
    /// such domain. Covered, the guard is refused while a variable trace
    /// exists and goes stale when one is added.
    #[test]
    fn a_family_b_guard_request_must_cover_the_variable_trace_domain() {
        use tcl_registry::IntrinsicId;
        let mut vm = Vm::new();
        let version = vm.runtime_version();
        let identity = |member: IntrinsicId| {
            GuardIdentity::registry_intrinsic_with_semantics(
                member.stable_id(),
                member.guard_semantics_key(version),
            )
        };
        let (stores, value) = (
            identity(IntrinsicId::DictSet),
            identity(IntrinsicId::ListLength),
        );
        vm.register_guarded_builtin("stores", guarded_builtin, stores);
        vm.register_guarded_builtin("pure", guarded_builtin, value);
        let command = GuardDomains::one(GuardDomain::CommandEnvironment);
        let traced = command.with(GuardDomain::VariableTrace);

        assert_eq!(
            vm.prepare_command_guard("stores", stores, command),
            Err(GuardError::DomainsInsufficient)
        );
        let token = vm
            .prepare_command_guard("pure", value, command)
            .expect("a Value member requires no variable-trace domain");
        assert!(vm.release_command_guard(token));

        let token = vm
            .prepare_command_guard("stores", stores, traced)
            .expect("a request covering the family's domain");
        assert!(vm.check_command_guard(token, "stores"));
        vm.add_var_trace(
            "watched",
            vec!["write".to_owned()],
            "callback".to_owned(),
            false,
        );
        assert!(!vm.check_command_guard(token, "stores"));
        assert_eq!(
            vm.prepare_command_guard("stores", stores, traced),
            Err(GuardError::PrerequisiteUnsatisfied)
        );
        assert!(vm.prepare_command_guard("pure", value, command).is_ok());
    }

    /// The registry's members that only observe a variable and still run its
    /// traces do so here: `info exists` a read trace, the array queries an
    /// array trace, as `tclsh` does.
    #[test]
    fn every_trace_firing_intrinsic_fires_a_trace_here() {
        use tcl_registry::IntrinsicId;
        for member in IntrinsicId::ALL
            .iter()
            .copied()
            .filter(|member| member.family().fires_traces())
        {
            let (setup, op, command) = match member {
                IntrinsicId::InfoExists => ("set v 1", "read", "info exists v"),
                IntrinsicId::ArrayExists => ("array set v {k 1}", "array", "array exists v"),
                IntrinsicId::ArrayNames => ("array set v {k 1}", "array", "array names v"),
                IntrinsicId::ArraySize => ("array set v {k 1}", "array", "array size v"),
                other => panic!("{other:?} fires traces and needs a probe here"),
            };
            let mut vm = Vm::new();
            vm.set_compiler(Box::new(BytecodeCompileService::default()));
            eval_value(
                &mut vm,
                &format!(
                    "proc note {{n1 n2 op}} {{lappend ::fired $op}}; set ::fired {{}}; \
                     {setup}; trace add variable v {op} note"
                ),
            );
            eval_value(&mut vm, command);
            assert_eq!(eval_value(&mut vm, "set ::fired"), op, "{member:?}");
        }
    }

    /// A guard is bound to its command's token. A definition, rename or alias
    /// of another command leaves it and its attestation alone; replacing,
    /// renaming away or hiding the command drops it, and restoring the same
    /// token brings it back; a profile pin keeps the attestation.
    #[test]
    fn an_unrelated_mutation_keeps_the_guard_and_a_rebinding_drops_it() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        let token = vm
            .prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
            .unwrap();

        vm.register("unrelated", guarded_builtin);
        eval_value(&mut vm, "proc foo {} {return 1}");
        eval_value(&mut vm, "rename foo bar");
        eval_value(&mut vm, "interp alias {} baz {} bar");
        eval_value(&mut vm, "rename baz {}");
        assert!(vm.check_command_guard(token, "guarded"));
        assert!(
            vm.prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
                .is_ok()
        );

        // A change to the lookup environment itself stales the token over it,
        // and the attestation stays.
        eval_value(&mut vm, "namespace path ::");
        assert!(!vm.check_command_guard(token, "guarded"));
        let token = vm
            .prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
            .expect("still attested");

        // The profile pin keeps the attestation and a token that does not
        // depend on interpreter policy.
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(vm.check_command_guard(token, "guarded"));
        assert!(
            vm.prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
                .is_ok()
        );

        // Renaming the command away drops the guard at its name, and the
        // attestation goes with the command; restoring the name restores it.
        eval_value(&mut vm, "rename guarded moved");
        assert!(!vm.check_command_guard(token, "guarded"));
        assert_eq!(
            vm.prepare_command_guard("guarded", GUARDED_IDENTITY, domains),
            Err(GuardError::IdentityUnavailable)
        );
        assert!(
            vm.prepare_command_guard("moved", GUARDED_IDENTITY, domains)
                .is_ok()
        );
        eval_value(&mut vm, "rename moved guarded");
        assert!(vm.check_command_guard(token, "guarded"));

        // Hiding it drops the guard, exposing it restores it.
        eval_value(&mut vm, "interp hide {} guarded");
        assert!(!vm.check_command_guard(token, "guarded"));
        eval_value(&mut vm, "interp expose {} guarded");
        assert!(vm.check_command_guard(token, "guarded"));

        // A different command at the name is never attested.
        eval_value(&mut vm, "proc guarded {} {return 1}");
        assert!(!vm.check_command_guard(token, "guarded"));
        assert_eq!(
            vm.prepare_command_guard("guarded", GUARDED_IDENTITY, domains),
            Err(GuardError::IdentityUnavailable)
        );
    }

    /// The three lookup domains move together on each namespace event the
    /// WASM runtime moves them on, and `UnknownHandling` alone when the
    /// `::unknown` command is defined, renamed or deleted (#2292). The same
    /// rows run in `runtime/rust`.
    #[test]
    fn lookup_events_move_the_namespace_and_unknown_handling_domains() {
        const LOOKUP: [GuardDomain; 3] = [
            GuardDomain::CommandEnvironment,
            GuardDomain::Namespace,
            GuardDomain::UnknownHandling,
        ];
        const UNKNOWN: &[GuardDomain] = &[GuardDomain::UnknownHandling];
        const NONE: &[GuardDomain] = &[];
        let rows: [(&str, &str, &[GuardDomain]); 11] = [
            ("", "namespace eval created {}", &LOOKUP),
            ("", "namespace eval src {}", NONE),
            ("", "namespace delete src", &LOOKUP),
            ("", "namespace export guarded", &LOOKUP),
            ("", "namespace path ::src", &LOOKUP),
            ("", "namespace import src::p", &LOOKUP),
            (
                "namespace import src::p",
                "namespace forget src::p",
                &LOOKUP,
            ),
            ("", "namespace unknown handler", &LOOKUP),
            ("", "proc unknown args {return 0}", UNKNOWN),
            ("proc unknown args {}", "rename unknown {}", UNKNOWN),
            ("proc unknown args {}", "rename unknown moved", UNKNOWN),
        ];
        let mut wrong = Vec::new();
        for (prepare, event, moved) in rows {
            let mut vm = Vm::new();
            vm.set_compiler(Box::new(BytecodeCompileService::default()));
            vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);
            eval_value(
                &mut vm,
                "namespace eval src {proc p {} {}; namespace export p}",
            );
            eval_value(&mut vm, prepare);
            let tokens = LOOKUP.map(|domain| {
                vm.prepare_command_guard("guarded", GUARDED_IDENTITY, GuardDomains::one(domain))
                    .expect("the lookup domains are guardable")
            });
            eval_value(&mut vm, event);
            assert!(vm.attested_identities("guarded").is_some(), "{event}");
            for (domain, token) in LOOKUP.into_iter().zip(tokens) {
                let kept = vm.check_command_guard(token, "guarded");
                if kept == moved.contains(&domain) {
                    let verb = if kept { "kept" } else { "moved" };
                    wrong.push(format!("{domain:?} {verb} across {event}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    thread_local! {
        static PROBED_TOKEN: std::cell::Cell<Option<GuardToken>> =
            const { std::cell::Cell::new(None) };
    }

    /// Check the probed token against the command `guarded` from wherever this
    /// runs.
    fn probe_guarded(vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        let token = PROBED_TOKEN.get().expect("a token to probe");
        ok(Value::string(if vm.check_command_guard(token, "guarded") {
            "1"
        } else {
            "0"
        }))
    }

    /// The attestation belongs to the token the name reaches, so a definition
    /// in a namespace that shadows the command drops the guard for calls made
    /// from that namespace and only from it.
    #[test]
    fn a_shadowing_definition_drops_the_guard_only_for_calls_from_its_namespace() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);
        vm.register("probe", probe_guarded);
        // Creating the namespace moves the lookup domains; defining in it does not.
        eval_value(&mut vm, "namespace eval ns {}");
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        let token = vm
            .prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
            .unwrap();
        PROBED_TOKEN.set(Some(token));

        assert_eq!(eval_value(&mut vm, "probe"), "1");
        assert_eq!(
            eval_value(
                &mut vm,
                "namespace eval ns {proc guarded {} {return shadow}; probe}"
            ),
            "0"
        );
        assert_eq!(eval_value(&mut vm, "probe"), "1");
        assert!(vm.check_command_guard(token, "guarded"));
    }

    #[test]
    fn trace_registration_invalidates_the_matching_guard_domain() {
        let mut vm = Vm::new();
        vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);

        let command_token = vm
            .prepare_command_guard(
                "guarded",
                GUARDED_IDENTITY,
                GuardDomains::one(GuardDomain::CommandTrace),
            )
            .unwrap();
        let added = vm.add_cmd_trace(
            false,
            "guarded",
            vec!["rename".to_owned()],
            "callback".to_owned(),
        );
        assert_eq!(added.code, Code::Ok);
        assert!(!vm.check_command_guard(command_token, "guarded"));

        let variable_token = vm
            .prepare_command_guard(
                "guarded",
                GUARDED_IDENTITY,
                GuardDomains::one(GuardDomain::VariableTrace),
            )
            .unwrap();
        vm.add_var_trace(
            "watched",
            vec!["write".to_owned()],
            "callback".to_owned(),
            false,
        );
        assert!(!vm.check_command_guard(variable_token, "guarded"));
    }

    #[test]
    fn unsupported_guard_domains_are_poisoned() {
        let mut vm = Vm::new();
        vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);

        for domain in [GuardDomain::Interpreter, GuardDomain::ObjectDispatch] {
            assert_eq!(
                vm.prepare_command_guard("guarded", GUARDED_IDENTITY, GuardDomains::one(domain)),
                Err(GuardError::Poisoned),
                "{domain:?} must decline until its mutation ownership is centralised",
            );
        }
    }

    #[test]
    fn string_length_base_guard_declines_and_generic_dispatch_remains_available() {
        let mut vm = Vm::new();
        let identity = GuardIdentity::registry_intrinsic_with_semantics(
            tcl_registry::IntrinsicId::StringLength.stable_id(),
            tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
        );
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment)
            .with(GuardDomain::Namespace)
            .with(GuardDomain::CommandTrace)
            .with(GuardDomain::Interpreter);

        assert_eq!(
            vm.prepare_command_guard("string", identity, domains),
            Err(GuardError::Poisoned),
        );

        let completion = vm.dispatch("string", &[Value::string("length"), Value::string("abc")]);
        assert_eq!(completion.code, Code::Ok);
        assert_eq!(completion.result.as_int().unwrap(), 3);
    }

    #[test]
    fn string_length_intrinsic_uses_the_selected_runtime_character_model() {
        let mut vm = Vm::new();
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        for intrinsic in [
            tcl_registry::IntrinsicId::StringLength,
            tcl_registry::IntrinsicId::StringIndex,
        ] {
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                intrinsic.stable_id(),
                intrinsic.guard_semantics_key(vm.runtime_version()),
            );
            let token = vm
                .prepare_command_guard("string", identity, domains)
                .unwrap();
            assert!(vm.check_command_guard(token, "string"));
        }

        let value = Value::string("é🙂");
        let completion = vm
            .execute_intrinsic(
                tcl_registry::IntrinsicId::StringLength,
                std::slice::from_ref(&value),
            )
            .expect("StringLength is implemented");
        assert_eq!(completion.result.as_int().unwrap(), 2);

        vm.set_runtime_version(tcl_dialect::TclVersion::V8_6);
        let completion = vm
            .execute_intrinsic(
                tcl_registry::IntrinsicId::StringLength,
                std::slice::from_ref(&value),
            )
            .expect("StringLength is implemented for Tcl 8");
        assert_eq!(completion.result.as_int().unwrap(), 3);
        let completion = vm.dispatch("string", &[Value::string("length"), Value::string("é🙂")]);
        assert_eq!(completion.result.as_int().unwrap(), 3);

        vm.set_runtime_version(tcl_dialect::TclVersion::V9_0);
        let completion = vm.dispatch("string", &[Value::string("length"), Value::string("é🙂")]);
        assert_eq!(completion.result.as_int().unwrap(), 2);
        assert!(
            vm.execute_intrinsic(tcl_registry::IntrinsicId::ListLength, &[])
                .is_none()
        );
    }

    #[test]
    fn renaming_spec_registered_string_stales_its_intrinsic_guard() {
        let mut vm = Vm::new();
        let identity = GuardIdentity::registry_intrinsic_with_semantics(
            tcl_registry::IntrinsicId::StringLength.stable_id(),
            tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
        );
        let token = vm
            .prepare_command_guard(
                "string",
                identity,
                GuardDomains::one(GuardDomain::CommandEnvironment),
            )
            .unwrap();
        let command = vm
            .take_command("string")
            .expect("registered string command");
        vm.register_command("moved", command);
        assert!(!vm.check_command_guard(token, "string"));
        assert!(!vm.check_command_guard(token, "moved"));
        assert_eq!(
            vm.prepare_command_guard(
                "string",
                identity,
                GuardDomains::one(GuardDomain::CommandEnvironment)
            ),
            Err(GuardError::IdentityUnavailable)
        );
    }

    /// The pin keeps the spec-registered `string`'s attestation for the
    /// release it pins: a fresh guard is issued after it, where a pinned VM
    /// used to hold none.
    #[test]
    fn a_profile_pin_keeps_the_spec_registered_string_attested() {
        let mut vm = Vm::new();
        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let identity = GuardIdentity::registry_intrinsic_with_semantics(
            tcl_registry::IntrinsicId::StringLength.stable_id(),
            tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
        );
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        let token = vm
            .prepare_command_guard("string", identity, domains)
            .expect("string stays attested after the pin");
        assert!(vm.check_command_guard(token, "string"));
    }

    #[test]
    fn dict_intrinsic_guards_follow_the_live_ensemble_and_its_targets() {
        use tcl_registry::IntrinsicId;

        for mutation in [
            "namespace ensemble configure ::dict -map {get ::list}",
            "rename ::tcl::dict::get ::tcl::dict::original; proc ::tcl::dict::get args {}",
        ] {
            let mut vm = Vm::new();
            vm.set_compiler(Box::new(BytecodeCompileService::default()));
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                IntrinsicId::DictGet.stable_id(),
                IntrinsicId::DictGet.guard_semantics_key(vm.runtime_version()),
            );
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            let token = vm
                .prepare_command_guard("dict", identity, domains)
                .expect("the shipped ensemble implements dict get");
            assert!(vm.check_command_guard(token, "dict"));

            eval_value(&mut vm, mutation);
            assert!(!vm.check_command_guard(token, "dict"), "{mutation}");
            assert_eq!(
                vm.prepare_command_guard("dict", identity, domains),
                Err(GuardError::IdentityUnavailable),
                "{mutation}",
            );
        }
    }

    /// The sweep reads the generation the VM is pinned to and nothing an
    /// overlay installed: a pack's command is not a runtime implementation, and
    /// only the runtime may attest.
    #[test]
    fn identities_come_from_the_pinned_generation_never_an_overlay() {
        use tcl_registry::{CommandSpec, IntrinsicId, SemanticOperationId};
        let mut vm = Vm::new();
        // A generation an overlay installed under this VM's own profile,
        // holding a spec that declares an intrinsic, and a builtin of that name
        // in the VM.
        let overlaid = tcl_registry::registry_for_profile_with_overlay(
            vm.dialect_profile(),
            0xC0DE,
            |registry| {
                registry.insert(CommandSpec {
                    name: "overlay_length",
                    semantic_operation: Some(SemanticOperationId::Intrinsic(
                        IntrinsicId::StringLength,
                    )),
                    ..CommandSpec::DEFAULT
                });
            },
        );
        vm.register("overlay_length", guarded_builtin);

        vm.attach_identities();
        assert!(
            vm.attested_identities("overlay_length").is_none(),
            "the sweep of the pinned generation attests nothing an overlay declares"
        );
        assert!(
            vm.attested_identities("string").is_some(),
            "and still attests the shipped command"
        );

        // Control: the fixture is sound, a sweep over the overlay's own store
        // would attest the builtin.
        vm.attach_identities_from(&overlaid);
        assert!(vm.attested_identities("overlay_length").is_some());
    }

    /// A name is attested only while the command bound at it is the builtin the
    /// VM registered there: a procedure defined over it, or another builtin
    /// renamed into it, gains nothing, and the original, put back, has what it
    /// had.
    #[test]
    fn the_sweep_attests_only_the_builtin_it_registered() {
        use tcl_registry::IntrinsicId;
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        let length = GuardIdentity::registry_intrinsic_with_semantics(
            IntrinsicId::StringLength.stable_id(),
            IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
        );
        let attested = |vm: &Vm| {
            vm.attested_identities("string")
                .is_some_and(|identities| identities.contains(&length))
        };
        assert!(attested(&vm));

        eval_value(&mut vm, "rename string original");
        assert!(!attested(&vm), "moved away, the name reaches nothing");
        eval_value(&mut vm, "proc string args {return x}");
        vm.attach_identities();
        assert!(
            !attested(&vm),
            "a procedure at the name gains no attestation"
        );

        eval_value(&mut vm, "rename string {}; rename puts string");
        vm.attach_identities();
        assert!(
            !attested(&vm),
            "another builtin renamed into the name is attested as itself and not as `string`"
        );

        eval_value(&mut vm, "rename string puts; rename original string");
        assert!(
            attested(&vm),
            "the original, restored, is attested as it was"
        );
    }

    /// Every builtin this VM registers at the name of a spec that declares an
    /// intrinsic is attested for every identity the spec's intrinsics have.
    #[test]
    fn every_registered_builtin_with_an_intrinsic_is_attested_for_all_of_them() {
        let vm = Vm::new();
        let registry = crate::environment::store_for_profile(vm.dialect_profile());
        let report = tcl_runtime_api::BackingReport::from_entries(vm.backing_report());
        let mut attested_names = 0;
        for name in registry.command_names() {
            let spec = registry.get_exact(name).expect("a named spec");
            let expected: BTreeSet<GuardIdentity> = spec
                .intrinsic_ids()
                .into_iter()
                .flat_map(|id| {
                    id.guard_semantics_variants().iter().map(move |semantics| {
                        GuardIdentity::registry_intrinsic_with_semantics(id.stable_id(), *semantics)
                    })
                })
                .collect();
            if expected.is_empty() || report.of(name) != RegisteredBacking::Builtin {
                continue;
            }
            let actual = vm
                .attested_identities(name)
                .unwrap_or_else(|| panic!("{name} is registered and has intrinsics"));
            assert!(expected.is_subset(&actual), "{name}");
            attested_names += 1;
        }
        assert!(attested_names >= 10, "{attested_names}");
        assert!(
            vm.attested_identities("set").is_none(),
            "no intrinsic, nothing"
        );
    }

    /// Every builtin registered under a spelling the registry names it by has
    /// that spelling in the registry, which is what the release surface gates
    /// it with.
    #[test]
    fn a_spelled_builtin_names_a_spec_the_registry_has() {
        let vm = Vm::new();
        let registry = crate::environment::store_for_profile(vm.dialect_profile());
        let spelled: Vec<&String> = vm
            .builtin_identities
            .values()
            .filter(|identity| identity.starts_with("::"))
            .collect();
        assert!(spelled.len() >= 15, "{}", spelled.len());
        for identity in spelled {
            assert!(
                registry
                    .get_exact(identity)
                    .is_some_and(|spec| spec.name == identity.as_str()),
                "{identity}"
            );
        }
    }

    /// The backing report says what the command table holds: handlers and the
    /// engine's `TclOO` roots, absences, and nothing a script defines.
    #[test]
    fn the_backing_report_says_what_the_command_table_holds() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        let before = tcl_runtime_api::BackingReport::from_entries(vm.backing_report());
        assert_eq!(before.of("set"), RegisteredBacking::Builtin);
        assert_eq!(before.of("::tcl::dict::get"), RegisteredBacking::Builtin);
        assert_eq!(before.of("oo::class"), RegisteredBacking::Object);
        assert_eq!(before.of("oo::object"), RegisteredBacking::Object);
        assert_eq!(before.of("tclLog"), RegisteredBacking::Absent);

        eval_value(&mut vm, "proc mine {} {}");
        eval_value(&mut vm, "oo::class create Mine");
        eval_value(&mut vm, "interp alias {} aliased {} set");
        let after = tcl_runtime_api::BackingReport::from_entries(vm.backing_report());
        for name in ["mine", "Mine", "aliased"] {
            assert_eq!(after.of(name), RegisteredBacking::Absent, "{name}");
        }
        assert_eq!(after, before, "a script adds nothing to the report");
    }

    /// The pin keeps every attestation and the pinned surface decides which of
    /// them a guard reaches: a command the release lacks has none, and answers
    /// again under a release that has it.
    #[test]
    fn a_pin_to_a_release_without_the_command_leaves_it_unattested() {
        let mut vm = Vm::new();
        // `lassign` is a command Tcl 8.4 does not have.
        vm.register_guarded_builtin("lassign", guarded_builtin, GUARDED_IDENTITY);
        let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
        let token = vm
            .prepare_command_guard("lassign", GUARDED_IDENTITY, domains)
            .expect("attested in the default release");
        assert!(vm.check_command_guard(token, "lassign"));

        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        assert!(!vm.check_command_guard(token, "lassign"));
        assert_eq!(
            vm.prepare_command_guard("lassign", GUARDED_IDENTITY, domains),
            Err(GuardError::IdentityUnavailable)
        );

        vm.set_dialect_profile(
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        assert!(
            vm.prepare_command_guard("lassign", GUARDED_IDENTITY, domains)
                .is_ok()
        );
    }

    #[test]
    fn command_trace_stales_the_string_intrinsic_guard() {
        let mut vm = Vm::new();
        let identity = GuardIdentity::registry_intrinsic_with_semantics(
            tcl_registry::IntrinsicId::StringLength.stable_id(),
            tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
        );
        let token = vm
            .prepare_command_guard(
                "string",
                identity,
                GuardDomains::one(GuardDomain::CommandTrace),
            )
            .unwrap();
        let added = vm.add_cmd_trace(
            false,
            "string",
            vec!["rename".to_owned()],
            "callback".to_owned(),
        );
        assert_eq!(added.code, Code::Ok);
        assert!(!vm.check_command_guard(token, "string"));
    }

    #[test]
    fn runtime_version_threads_into_the_release_globals() {
        // §5.4 VM parity: the default is the 9.0.4 reference release the
        // VM's semantics are re-derived from…
        let vm = Vm::new();
        assert_eq!(vm.runtime_version(), tcl_dialect::TclVersion::V9_0);
        assert_eq!(
            vm.get_var("tcl_version").map(|v| v.to_str().to_string()),
            Some("9.0".to_owned())
        );
        assert_eq!(
            vm.get_var("tcl_patchLevel").map(|v| v.to_str().to_string()),
            Some("9.0.5".to_owned())
        );
        // …while a profile selects its own emulated core release. iRules is
        // an embedded Tcl 8.4 surface, so routing it through the profile must
        // also update the release globals rather than retaining the default.
        let mut vm = Vm::new();
        vm.set_runtime_version(tcl_dialect::DialectProfile::irules().vm_runtime_version);
        assert_eq!(vm.runtime_version(), tcl_dialect::TclVersion::V8_4);
        assert_eq!(
            vm.get_var("tcl_version").map(|v| v.to_str().to_string()),
            Some("8.4".to_owned())
        );
        assert_eq!(
            vm.get_var("tcl_patchLevel").map(|v| v.to_str().to_string()),
            Some("8.4.20".to_owned())
        );
    }

    #[test]
    fn introspect_level_and_argv() {
        let mut vm = Vm::new();
        // Top level: depth 0, the global frame has no invoking call.
        assert_eq!(Introspect::level(&vm), 0);
        assert!(Introspect::level_argv(&vm, 0).is_none());
        // A proc-call frame with its invoking words.
        vm.push_call_frame(
            Some("p".to_string()),
            vec![Value::string("p"), Value::string("x")],
        );
        assert_eq!(Introspect::level(&vm), 1);
        assert_eq!(&*Introspect::level_argv(&vm, 1).unwrap().to_str(), "p x");
        vm.pop_call_frame();
        assert_eq!(Introspect::level(&vm), 0);
    }

    #[test]
    fn varstore_honours_frame_id() {
        let mut vm = Vm::new();
        // Write into the global frame while it is current.
        vm.set(GLOBAL_FRAME, "g", Value::string("global"));
        // Enter a proc-call frame; the global var is not in it.
        vm.push_call_frame(Some("p".to_string()), vec![Value::string("p")]);
        let here = FrameId(vm.current_level());
        assert_ne!(here, GLOBAL_FRAME);
        vm.set(here, "loc", Value::string("local"));
        // FrameId is honoured: each frame sees only its own var.
        assert_eq!(
            vm.get(GLOBAL_FRAME, "g").map(|v| v.to_str().to_string()),
            Some("global".to_string())
        );
        assert!(vm.get(here, "g").is_none());
        assert!(vm.exists(here, "loc"));
        assert!(!vm.exists(GLOBAL_FRAME, "loc"));
        // Reach back into the global frame from the child frame.
        vm.set(GLOBAL_FRAME, "g2", Value::string("two"));
        vm.pop_call_frame();
        assert_eq!(
            vm.get(GLOBAL_FRAME, "g2").map(|v| v.to_str().to_string()),
            Some("two".to_string())
        );
        assert!(vm.unset(GLOBAL_FRAME, "g2"));
        assert!(!vm.exists(GLOBAL_FRAME, "g2"));
    }

    #[test]
    fn varstore_array_elements() {
        let mut vm = Vm::new();
        assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "k"));
        vm.set_elem(GLOBAL_FRAME, "a", "k", Value::string("v"));
        assert!(vm.exists_elem(GLOBAL_FRAME, "a", "k"));
        assert_eq!(
            vm.get_elem(GLOBAL_FRAME, "a", "k")
                .map(|v| v.to_str().to_string()),
            Some("v".to_string())
        );
        assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "nope"));
        assert!(vm.unset_elem(GLOBAL_FRAME, "a", "k"));
        assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "k"));

        // The pair is never recomposed and reparsed: every parenthesis shape is
        // a valid array base when the caller already supplied it separately.
        for base in ["z(b", "z)b", "z(b)c"] {
            vm.set_elem(GLOBAL_FRAME, base, "a", Value::string(base));
            assert_eq!(
                vm.get_elem(GLOBAL_FRAME, base, "a")
                    .map(|value| value.to_str().to_string()),
                Some(base.to_owned())
            );
            assert!(vm.exists_elem(GLOBAL_FRAME, base, "a"));
            assert!(vm.unset_elem(GLOBAL_FRAME, base, "a"));
        }
    }

    /// While the host-environment hook is the only variable trace, an
    /// access keeps the untraced fast path unless its spelling or an alias
    /// can reach the hooked array.
    #[test]
    fn the_lone_env_hook_leaves_other_variables_on_the_fast_path() {
        let mut vm = Vm::new();
        assert!(vm.only_native_hooks());
        assert_eq!(vm.var_trace_info("env"), Vec::new());
        assert!(!vm.var_trace_may_fire("x"));
        assert!(!vm.var_trace_may_fire("a(k)"));
        assert!(vm.var_trace_may_fire("env(HOME)"));
        assert!(vm.var_trace_may_fire("::env"));

        vm.push_call_frame(Some("p".to_owned()), vec![Value::string("p")]);
        assert!(vm.link_upvar(0, "env", "env").is_ok());
        assert!(
            !vm.var_trace_may_fire("x"),
            "a link spelled env needs no flag"
        );
        assert!(vm.link_upvar(0, "env(HOME)", "home").is_ok());
        assert!(vm.var_trace_may_fire("home"));
        assert!(vm.var_trace_may_fire("x"));
        vm.pop_call_frame();

        let mut vm = Vm::new();
        vm.add_var_trace("y", vec!["write".to_owned()], "callback".to_owned(), false);
        assert!(!vm.only_native_hooks());
        assert!(vm.var_trace_may_fire("x"));
    }

    #[test]
    fn raw_scalar_replacement_retires_array_element_trace_cells() {
        let mut vm = Vm::new();
        let baseline = vm.var_arena.len();
        assert!(vm.set_array_elem("a", "k", Value::string("old")).is_ok());
        vm.add_var_trace(
            "a(k)",
            vec!["unset".to_owned()],
            "callback".to_owned(),
            false,
        );
        assert_eq!(vm.var_arena.len(), baseline + 2);

        vm.write_scalar_raw("a", Value::string("scalar"));

        assert_eq!(vm.get_var("a").unwrap().to_str().as_ref(), "scalar");
        assert!(vm.only_native_hooks());
        assert_eq!(vm.var_arena.len(), baseline + 1);
    }

    #[test]
    fn noncurrent_varstore_unset_retires_array_element_trace_cells() {
        let mut vm = Vm::new();
        let baseline = vm.var_arena.len();
        assert!(vm.set_array_elem("a", "k", Value::string("old")).is_ok());
        vm.add_var_trace(
            "a(k)",
            vec!["unset".to_owned()],
            "callback".to_owned(),
            false,
        );
        vm.push_call_frame(Some("p".to_owned()), vec![Value::string("p")]);
        assert!(vm.unset(GLOBAL_FRAME, "a"));

        assert!(vm.only_native_hooks());
        assert_eq!(vm.var_arena.len(), baseline);
        vm.pop_call_frame();
    }

    #[test]
    fn noncurrent_varstore_unset_elem_retires_the_reached_trace_cell() {
        let mut vm = Vm::new();
        let baseline = vm.var_arena.len();
        vm.set_elem(GLOBAL_FRAME, "a", "k", Value::string("old"));
        vm.add_var_trace(
            "a(k)",
            vec!["unset".to_owned()],
            "callback".to_owned(),
            false,
        );
        vm.push_call_frame(Some("p".to_owned()), vec![Value::string("p")]);

        assert!(vm.unset_elem(GLOBAL_FRAME, "a", "k"));
        assert!(vm.only_native_hooks());
        assert_eq!(vm.var_arena.len(), baseline + 1, "the empty array remains");
        assert_eq!(vm.array_keys(GLOBAL_FRAME, "a"), Some(Vec::new()));
        vm.pop_call_frame();
    }

    #[test]
    fn noncurrent_varstore_unset_reports_trace_only_cells_missing() {
        let mut vm = Vm::new();
        let baseline = vm.var_arena.len();
        vm.add_var_trace("x", vec!["unset".to_owned()], "callback".to_owned(), false);
        assert!(vm.ensure_array("a").is_ok());
        vm.add_var_trace(
            "a(k)",
            vec!["unset".to_owned()],
            "callback".to_owned(),
            false,
        );
        vm.push_call_frame(Some("p".to_owned()), vec![Value::string("p")]);

        assert!(!vm.unset(GLOBAL_FRAME, "x"));
        assert!(!vm.unset_elem(GLOBAL_FRAME, "a", "k"));
        assert!(vm.only_native_hooks());
        assert_eq!(vm.var_arena.len(), baseline + 1, "the empty array remains");
        vm.pop_call_frame();
    }

    #[test]
    fn varstore_array_keys_honours_the_requested_frame() {
        let mut vm = Vm::new();
        vm.set_elem(GLOBAL_FRAME, "same", "global-a", Value::string("A"));
        vm.set_elem(GLOBAL_FRAME, "same", "global-b", Value::string("B"));
        vm.push_call_frame(Some("p".to_owned()), vec![Value::string("p")]);
        let local = FrameId(vm.current_level());
        vm.set_elem(local, "same", "local", Value::string("L"));

        assert!(vm.exists(GLOBAL_FRAME, "same"));
        assert!(vm.exists(local, "same"));
        assert_eq!(
            vm.array_keys(GLOBAL_FRAME, "same"),
            Some(vec!["global-b".to_owned(), "global-a".to_owned()])
        );
        assert_eq!(vm.array_keys(local, "same"), Some(vec!["local".to_owned()]));
        vm.pop_call_frame();
    }

    #[test]
    fn namespace_var_enumeration_uses_the_exact_retained_token() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        assert_eq!(
            eval_value(
                &mut vm,
                "namespace eval N {\
                     variable old OLD;\
                     proc p {} {\
                         namespace delete ::N;\
                         namespace eval ::N {variable fresh NEW};\
                         yield paused\
                     }\
                 }",
            ),
            ""
        );
        let old = Namespaces::find_namespace(&vm, ROOT_NS, "::N").unwrap();
        assert_eq!(eval_value(&mut vm, "coroutine c ::N::p"), "paused");
        let fresh = Namespaces::find_namespace(&vm, ROOT_NS, "::N").unwrap();

        assert_ne!(old, fresh);
        assert_eq!(Namespaces::vars_in(&vm, old), vec!["old".to_owned()]);
        assert_eq!(Namespaces::vars_in(&vm, fresh), vec!["fresh".to_owned()]);

        assert_eq!(eval_value(&mut vm, "c"), "");
    }

    #[test]
    fn commands_dispatch_builtin_and_unknown() {
        let mut vm = Vm::new();
        // A builtin runs inline and yields its result.
        let c = vm.dispatch("list", &[Value::string("a"), Value::string("b c")]);
        assert_eq!(c.code, Code::Ok);
        assert_eq!(&*c.result.to_str(), "a {b c}");
        // An unknown command name is an error completion.
        let c = vm.dispatch("no_such_command", &[]);
        assert_eq!(c.code, Code::Error);
        assert_eq!(
            &*c.result.to_str(),
            "invalid command name \"no_such_command\""
        );
    }

    #[test]
    fn frames_push_pop_current_link() {
        let mut vm = Vm::new();
        let to_s = |v: Option<Value>| v.map(|v| v.to_str().to_string());
        // A global, set while the global frame is current.
        vm.set(GLOBAL_FRAME, "g", Value::string("orig"));
        let outer = Frames::current(&vm);
        assert_eq!(outer, GLOBAL_FRAME);
        // Push a proc-call frame in a fresh namespace (interned to an NsId, which
        // round-trips through the arena back to its name on push).
        let ns = vm.intern_ns("foo");
        let inner = Frames::push(&mut vm, ns);
        assert_ne!(inner, outer);
        assert_eq!(Frames::current(&vm), inner);
        // `upvar`: link `gg` (inner) to the outer frame's global `g`; reads and
        // writes through `gg` reach `g`.
        Frames::link(&mut vm, inner, outer, "gg", "g");
        assert_eq!(to_s(vm.get(inner, "gg")), Some("orig".to_string()));
        vm.set(inner, "gg", Value::string("changed"));
        // Pop back to the global frame: the link is gone, the global updated.
        Frames::pop(&mut vm);
        assert_eq!(Frames::current(&vm), outer);
        assert_eq!(to_s(vm.get(GLOBAL_FRAME, "g")), Some("changed".to_string()));
    }

    #[test]
    fn namespaces_current_and_find_command() {
        let mut vm = Vm::new();
        // At the top level the current namespace is the global root.
        assert_eq!(Namespaces::current(&vm), ROOT_NS);
        // Builtins resolve from the global namespace to stable, distinct ids.
        let a = Namespaces::find_command(&vm, ROOT_NS, "list").expect("list resolves");
        assert_eq!(a, Namespaces::find_command(&vm, ROOT_NS, "list").unwrap());
        assert_ne!(
            a,
            Namespaces::find_command(&vm, ROOT_NS, "llength").unwrap()
        );
        assert!(Namespaces::find_command(&vm, ROOT_NS, "no_such_command").is_none());
        // `current` tracks the namespace pushed by `Frames::push`.
        let foo = vm.intern_ns("foo");
        Frames::push(&mut vm, foo);
        assert_eq!(Namespaces::current(&vm), foo);
        Frames::pop(&mut vm);
        assert_eq!(Namespaces::current(&vm), ROOT_NS);
    }

    #[test]
    fn commands_dispatch_id_composes() {
        let mut vm = Vm::new();
        // Resolve a command to a handle, then invoke it *by that handle* — the
        // find_command -> dispatch_id composition.
        let id = Namespaces::find_command(&vm, ROOT_NS, "list").expect("list resolves");
        let c = vm.dispatch_id(id, &[Value::string("a"), Value::string("b")]);
        assert_eq!(c.code, Code::Ok);
        assert_eq!(&*c.result.to_str(), "a b");
        // A fabricated id yields an error completion (no such command).
        let c = vm.dispatch_id(CommandId(9999), &[]);
        assert_eq!(c.code, Code::Error);
        assert_eq!(&*c.result.to_str(), "invalid command id");
    }

    #[test]
    fn smoke_eval_canonical_snippet() {
        let mut vm = Vm::new();
        let result = vm
            .eval_expr("21 * 2")
            .expect("canonical expr must evaluate");
        assert_eq!(result.to_str().as_ref(), "42");
    }
}
