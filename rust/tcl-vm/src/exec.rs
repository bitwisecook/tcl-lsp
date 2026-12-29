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

//! The non-recursive (NRE / trampoline) execution engine.
//!
//! The VM owns an explicit stack of **activation records** and trampolines over
//! it, mirroring C Tcl's `TEBCresume`. A proc call pushes a new [`Frame`] (and a
//! [`crate::interp::Vm`] call-frame) instead of recursing, so deep recursion /
//! `tailcall` / coroutines need no host-stack rewrite (steering §8b). Completion
//! codes unwind the activation stack: `Return` is absorbed at a proc boundary
//! (→ `Ok`), `Error`/`Break`/`Continue` propagate to the top of this `run`
//! (where `catch`, which invoked us via `eval_source`, observes them).

use std::collections::HashMap;
use std::rc::Rc;

use tcl_bytecode::{
    ErrorRegion, ErrorRegionFrame, ErrorStackContext, FunctionAsm, INDEX_END, INDEX_END_BAND,
    Instruction, ModuleAsm, Op, Operand,
};
use tcl_cmd_core::string::CaseMode;
use tcl_cmd_core::{CmdError, VarLookup, VarMiss, VarOp};
use tcl_registry::usage::CompiledCall;
use tcl_runtime_api::{Code, CommandEvaluation, Completion, FatalTail, ScriptCompileTarget};
use tcl_syntax::expr::{BinOp, UnaryOp};

use crate::arity::Rewrite;
use crate::cmd_control::ControlStep;
use crate::cmd_frames::{CommandFrame, FrameOwner, ScriptFrame};
use crate::command::{Command, ProcDef, command_lookup_error};
use crate::expr;
use crate::interp::{
    CmdTraceEntry, CommandSidecarHandle, CommandSidecarKey, DispatchedWords, IncrDispatch, Vm, err,
    ok,
};
use crate::value::Value;

/// Active `foreach` iteration state (C Tcl `ForeachInfo` + the loop counters).
struct ForeachState {
    /// Loop-variable groups (from the `FOREACH_START` aux).
    var_groups: Vec<Vec<String>>,
    /// The value list for each group.
    lists: Vec<Vec<Value>>,
    /// Current iteration (0-based).
    iter_num: usize,
    /// Total iterations = max over groups of ceil(listLen / numVars).
    iter_max: usize,
    /// Instruction index of the loop body (just after `FOREACH_START`).
    body_idx: usize,
    /// This is a collecting loop (`lmap`): `LMAP_COLLECT` appends each
    /// fall-through iteration's result to `accum`, and `FOREACH_END` pushes
    /// `list(accum)` as the loop result. `false` for a plain `foreach`.
    collect: bool,
    /// Collected per-iteration results for a collecting loop (the `lmap`
    /// accumulator). Lives here rather than on the operand stack so it survives a
    /// `break`/`continue` that leaves the stack at a statement boundary.
    accum: Vec<Value>,
}

/// Iterator state for a compiled `dict for` / `dict map` loop, keyed by the
/// local slot named in the `dictFirst` / `dictNext` operand. Holds the dict's
/// key/value pairs in insertion order plus the current position — the analogue
/// of C Tcl's `Tcl_DictSearch` stored in the iterator temp var.
struct DictIterState {
    pairs: Vec<(Value, Value)>,
    pos: usize,
}

/// One live in-frame catch range (see [`Frame::catch_ranges`]): where its
/// handler starts, the depths to restore on absorption, and the instruction
/// index of its `BEGIN_CATCH4` (the loop-vs-catch innermost-ness tiebreak for
/// a caught `break`/`continue` — see [`Vm::absorb_catch_range`]). Absorption
/// trims the operand stack *and* the in-flight `foreach` / `{*}`-expansion
/// stacks, as C's exception handling pops `auxObjList` entries opened inside
/// the range.
struct CatchRange {
    target_idx: usize,
    stack_len: usize,
    foreach_len: usize,
    expand_len: usize,
    begin_idx: usize,
    /// The range has fired and execution is in its handler. It stays on the
    /// stack so its `END_CATCH` pops it (C leaves the catchStack entry for
    /// `endCatch`), but it can no longer absorb — an exception raised *inside*
    /// the handler belongs to the enclosing range, as C's pc-containment test
    /// decides (the handler lies outside the range's code region).
    in_handler: bool,
    /// The completion this range absorbed, read by its own epilogue:
    /// `PUSH_RESULT` pushes the result, `PUSH_RETURN_CODE` the code,
    /// `PUSH_RETURN_OPTS` the options dict (the analogue of the interp result +
    /// `Tcl_GetReturnOptions` state a C catch range leaves behind).
    ///
    /// Scoped to the range rather than the frame so it cannot leak: the
    /// epilogue reads run *before* the paired `END_CATCH`, so the firing range
    /// is still innermost when they execute, and a range that never fired
    /// reports `None` — an OK completion. Frame-wide state would make a
    /// successful `catch` inherit an earlier (or inner) catch's `-code` /
    /// `-errorinfo` on its fall-through path, since both paths share
    /// `PUSH_RETURN_OPTS`.
    caught: Option<CaughtState>,
}

/// A completion absorbed by a catch range, pre-digested for the compiled catch
/// epilogue: the result value, the numeric return code, and the full options
/// dict (`catch_error_options` shape for an error — `-errorinfo`/`-errorcode`/
/// `-errorline` attached — `completion_options` otherwise).
struct CaughtState {
    result: Value,
    code: Code,
    options: Value,
}

/// One activation record: a bytecode function in mid-execution. `pub(crate)` so
/// a suspended coroutine can own its frozen activation stack (`Vec<Frame>`); the
/// fields stay private to `exec` (a coroutine only stores/moves whole frames and
/// pushes its resume value via [`Frame::push_operand`]).
pub(crate) struct Frame {
    asm: Rc<FunctionAsm>,
    location: ScriptFrame,
    command_location: Option<Rc<CommandFrame>>,
    /// The objects the unit has pushed for its literal words.
    literal_values: Rc<crate::compiled::LiteralValues>,
    /// Canonical unrooted namespace whose command bindings this bytecode was
    /// specialised against.
    source_namespace: String,
    /// Dialect-profile generation under which this activation's bytecode was
    /// compiled.
    /// Stored frames cannot be rewound/recompiled after a profile switch (in
    /// particular a suspended coroutine has a live PC and operand stack), so
    /// the trampoline rejects stale execution before another specialised
    /// opcode can run.
    profile_generation: u64,
    /// Command-binding generation last validated for this live activation.
    command_epoch: u64,
    /// Compiler-service generation that produced this activation's bytecode.
    compiler_generation: u64,
    /// The manifest of the module this activation's unit came from.
    manifest: Option<std::sync::Arc<tcl_runtime_api::ArtefactIdentityManifest>>,
    off2idx: Rc<HashMap<i32, usize>>,
    /// `FOREACH_START` index → paired `FOREACH_STEP` index (the implicit jump).
    foreach_pairs: Rc<HashMap<usize, usize>>,
    pc: usize,
    stack: Vec<Value>,
    /// Literal command tokens resolved at their command-head push, before the
    /// remaining words perform substitutions. Entries are keyed by the
    /// matching command continuation so nested substitutions compose without
    /// relying on names or rerunning an already-completed substitution.
    entered_commands: Vec<EnteredCommand>,
    /// Active `foreach` loops in this activation (innermost last).
    foreach_stack: Vec<ForeachState>,
    /// Compiled `dict for`/`map` iterators, keyed by their local slot.
    dict_iters: HashMap<i32, DictIterState>,
    /// Stack-depth markers for in-progress `{*}` argument expansions (innermost
    /// last). `EXPAND_START` records the word-list start; `INVOKE_EXPANDED`
    /// pops it to recover the (post-expansion) argument count.
    expand_markers: Vec<usize>,
    /// Active in-frame catch ranges (innermost last) — the analogue of C Tcl's
    /// per-execution `catchStack` + `ExceptionRange` table. Pushed by a
    /// `BEGIN_CATCH4` carrying an out-of-band handler label
    /// (`Instruction::catch_target`), popped by `END_CATCH`. An exceptional
    /// completion unwinding into this frame is absorbed by the innermost range:
    /// the stack is trimmed to its depth, the completion is recorded on that
    /// range ([`CatchRange::caught`]), and execution resumes at the handler.
    catch_ranges: Vec<CatchRange>,
    /// Under a release that keeps the commands running bytecode compiled, the
    /// units this activation's instructions run in and when it entered each.
    release_units: crate::release_units::ReleaseUnits,
    /// Last value dropped by `POP` — the `DONE` result when the stack is empty.
    last_result: Value,
    /// Carried return options in this evaluation frame. An ordinary successful
    /// command preserves them; a command that supplies options replaces them,
    /// and a fresh proc/eval/catch frame begins empty. Keeping the options beside
    /// `last_result` makes compiled catch ranges and transparent child
    /// activations observe the same completion as native command dispatch.
    last_options: Value,
    /// Whether this activation owns a `Vm` call-frame (a proc body) that must be
    /// popped, and whose boundary absorbs `Return`.
    is_proc: bool,
    /// Whether the release compiled this activation's script as part of a
    /// procedure body: the body of a command it compiled into one, which this
    /// VM runs as an activation of its own.
    part_of_procedure: bool,
    /// A *transparent* script activation (`eval`/`uplevel`/`catch`/`subst` body
    /// run on the explicit stack so a `yield` inside it stays yieldable). It owns
    /// no `Vm` call-frame; on completion its result is delivered to the parent
    /// exactly as an inline command's would be — an `ok` result is pushed to the
    /// parent's operand stack, and a `break`/`continue` is offered to the parent's
    /// enclosing loop rather than unwinding through it. Mutually exclusive with
    /// `is_proc`.
    is_script: bool,
    /// The line before a nested script that Tcl compiles into its enclosing
    /// body. Add it when translating the child activation's error line.
    script_line_base: u32,
    /// Ambient frame namespace replaced by a transparent boundary-replay
    /// activation.  Replay changes command resolution without adding a Tcl
    /// call frame, so the namespace entry at the current frame depth is
    /// replaced in place and restored when this activation unwinds.
    replay_namespace_restore: Option<(String, tcl_runtime_api::NsId)>,
    /// For a script activation, the `errorInfo` body label the uncompiled command
    /// would add on error (`("eval" body line N)` / `("uplevel" body line N)`).
    /// `None` for a command-substitution `EVAL_STK`, which adds no body frame.
    body_label: Option<&'static str>,
    /// Entered invocation retained when a tailcall removes its issuing frame.
    body_invocation: Option<(String, u32)>,
    /// What this activation stands for beyond its own commands.
    role: ActivationRole,
    /// The stack operands the instruction that just failed consumed, which
    /// C's TIP 348 `INNER` context lists after its name.
    failed_operands: Vec<Value>,
    /// Words an unknown-command handler's invocation of this procedure adds
    /// before the words that missed.
    handler_words: usize,
    /// A scheduled `tailcall`'s namespace and words, dispatched on this
    /// instruction-less activation's first tick.
    deferred_tailcall: Option<(String, Vec<Value>)>,
    /// Set on a **catch** activation: the body runs on the explicit stack (like a
    /// script frame) but its completion — of *any* code — is absorbed by the catch
    /// epilogue (`Vm::finish_catch`) rather than propagated. Carries the optional
    /// result / options variable names to bind.
    catch: Option<Box<CatchCtx>>,
    /// Set on a **subst** activation: a scanner-driven frame (no bytecode) that
    /// scans a `subst` template, running each top-level `[…]` as a yieldable child
    /// script frame and folding its completion back in by subst rules. Resumable
    /// once per bracket, so a `yield` inside a bracket freezes the whole scan with
    /// the coroutine.
    subst: Option<Box<crate::subst::SubstState>>,
    /// Set on an **each-loop** activation: a scanner-driven frame (no bytecode,
    /// like `subst`) running a `foreach`/`lmap` runtime-fallback loop, one
    /// iteration's body per yieldable child script frame, folding each result
    /// back in by `each_loop`'s collect/continue/break rules.
    each_loop: Option<Box<EachLoopState>>,
    /// Set on a **try-phase** activation: runs one phase (body/handler/
    /// `finally`) of a `try` construct's real bytecode (unlike `subst`/
    /// `each_loop`, not scanner-driven — the phase's script dispatches
    /// normally). On completion, `Vm::unwind` calls `cmd_try::advance_try`
    /// with the taken state, which decides whether to push a fresh try-phase
    /// activation for the next phase or deliver the construct's final
    /// completion.
    ///
    /// A completed phase is transparent to the caller's enclosing loop when
    /// no handler/finally clause consumes its `break`/`continue`, just like an
    /// `eval` body. The common unwind hand-off below owns that decision for all
    /// child activations, including a proc boundary that turned
    /// `return -code continue` into `TCL_CONTINUE`.
    try_ctx: Option<Box<crate::cmd_try::TryState>>,
    /// Set on a **package** activation: one discovery script (`package
    /// unknown` callback or selected `package ifneeded` loader) of a `package
    /// require`. On completion, `Vm::unwind` hands the require to
    /// `cmd_package::finish_phase`, which pushes the next script or delivers
    /// the require's own completion — the `try_ctx` pattern.
    package: Option<Box<crate::cmd_package::RequireState>>,
    /// Set on the body of a `dict with` or `dict update`: the variables it
    /// writes back to the dictionary when it completes, however it does.
    dict_body: Option<Box<crate::cmd_dict::WriteBack>>,
    /// Set on the activation of an `if`, `while` or `for` run as a command:
    /// its state, and what the condition or body it last pushed completed
    /// with.
    control: Option<Box<(crate::cmd_control::Control, Option<Completion<Value>>)>>,
    /// What the command that pushed this activation still does once it
    /// completes ([`CommandExit`]).
    exit: Option<Box<CommandExit>>,
    /// The call frames set aside while this activation runs at a lower level
    /// (a package script runs at `#0`), re-attached when it completes. Kept
    /// on the activation so it survives a coroutine suspension.
    level_restore: Option<Box<crate::interp::LevelShift>>,
    /// Execution-trace leave contexts this activation settles on completion
    /// (M16.3): each traced dispatch that deferred its body to this frame. A
    /// try command transfers its context between phase frames, hence a Vec.
    /// Fired (and step scopes popped) as the owning frame unwinds.
    exec_leave: Vec<ExecLeaveCtx>,
    /// A command name to delete once this activation completes, regardless of
    /// completion code — `apply`'s temporary lambda proc, torn
    /// down the same way whether the call returned, errored, or unwound a
    /// `break`/`continue`/`return`. `None` for every other script activation.
    cleanup_proc: Option<String>,
    /// The parse error to raise once this activation's commands have run, for
    /// a script whose *later* commands do not parse.  C parses one command at
    /// a time, so the clean prefix runs first and this is what it raises
    /// afterwards (#1603).  Applied only to an `ok` completion: an error in an
    /// earlier command is what C reports, the malformed tail never having been
    /// parsed.  `None` for every script that parses whole.
    fatal_tail: Option<FatalTail>,
}

/// One traced dispatch's leave-side state: the invoked command string, the
/// text a failing trace's frame names it by, the
/// still-attached owner eligible for live leave lookup, and how many step
/// scopes the dispatch pushed (popped before firing).
pub(crate) struct ExecLeaveCtx {
    cmd_string: String,
    source: String,
    leave_owner: Option<CommandSidecarHandle>,
    step_scopes: usize,
}

/// A step trace remains attached to the command invocation that installed it.
/// A copied trace entry alone is not enough: its command may be deleted and
/// replaced while an inner command is running.
#[derive(Clone)]
pub(crate) struct ExecStepScope {
    pub(crate) entry: Rc<CmdTraceEntry>,
    pub(crate) key: CommandSidecarHandle,
}

impl ExecStepScope {
    fn active_for(&self, op: &str) -> bool {
        self.key.is_attached() && self.entry.has_op(op) && !self.entry.firing()
    }
}

/// A `catch`'s bind targets, carried on its activation until it completes.
pub(crate) struct CatchCtx {
    resvar: Option<Value>,
    optvar: Option<Value>,
    fatal_tail: Option<FatalTail>,
    compiled: bool,
    evaluates_word: bool,
}

/// The end of a command whose body runs as an activation of its own, settled
/// when that activation completes, however it does.
pub(crate) enum CommandExit {
    Method(crate::cmd_oo::MethodExit),
    Namespace(crate::cmd_namespace::ScriptExit),
    Definition(crate::cmd_oo::DefinitionExit),
    Source(crate::interp::SourceExit),
    /// Nothing more, but the command is logged for an error.
    Command,
    Expression,
    /// Words that the command called in its place.
    Words,
    Switch(crate::cmd_switch::SwitchExit),
    /// A compiled word's command substitution, and the line it starts on.
    Substitution(Option<u32>),
}

impl CommandExit {
    pub(crate) fn settle(self, vm: &mut Vm, c: Completion<Value>) -> Completion<Value> {
        match self {
            Self::Method(exit) => exit.settle(vm, c),
            Self::Namespace(exit) => exit.settle(vm, c),
            Self::Definition(exit) => exit.settle(vm, c),
            Self::Source(exit) => exit.settle(vm, c),
            Self::Switch(exit) => exit.settle(vm, c),
            Self::Command => c,
            Self::Expression | Self::Words => {
                if c.code == Code::Error {
                    vm.clear_error_logged();
                }
                c
            }
            Self::Substitution(first_line) => {
                crate::subst::settle_substitution(vm, &c, first_line);
                c
            }
        }
    }

    /// End the method that issued a `tailcall`; what its callers still do is
    /// left for the command that replaces it.
    fn pass_on(self, vm: &mut Vm) -> Option<Box<Self>> {
        match self {
            Self::Method(exit) => exit.pass_on(vm).map(|exit| Box::new(Self::Method(exit))),
            _ => Some(Box::new(self)),
        }
    }
}

/// An `eval`/`uplevel`/`apply`-style body deferred to the explicit stack.
///
/// Parked in `Vm.pending.eval` by the builtin and drained into a transparent
/// script activation, whose result replaces the builtin's placeholder.
pub(crate) struct EvalReq {
    pub(crate) script: crate::compiled::CompiledUnit,
    pub(crate) location: ScriptFrame,
    /// The `errorInfo` body-frame label (`Some("eval")`/`Some("uplevel")`), or
    /// `None` for a command substitution.
    pub(crate) label: Option<&'static str>,
    /// A command name to delete once the activation completes — `apply`'s
    /// temporary lambda proc.
    pub(crate) cleanup_proc: Option<String>,
    /// The parse error to raise once the body's clean prefix has run, for a
    /// body whose later commands do not parse (see [`Frame::fatal_tail`]).
    pub(crate) fatal_tail: Option<FatalTail>,
    /// The existing call-frame level the body runs at (`uplevel N`), the
    /// frames above it set aside until it completes; `None` runs it in the
    /// current frame.
    pub(crate) level: Option<usize>,
}

/// A `catch` body deferred to the explicit stack: the compiled body plus the
/// variable names to bind once it completes. Mirrors [`EvalReq`], but
/// its completion is absorbed (see [`Frame::catch`]).
pub(crate) struct CatchReq {
    pub(crate) script: crate::compiled::CompiledUnit,
    pub(crate) resvar: Option<Value>,
    pub(crate) optvar: Option<Value>,
    pub(crate) fatal_tail: Option<FatalTail>,
    pub(crate) compiled: bool,
    /// The release compiles this `catch` and evaluates its script word inside
    /// the catch range of the code that holds it.
    pub(crate) evaluates_word: bool,
    pub(crate) location: ScriptFrame,
}

/// A `subst` deferred to the explicit stack: the template plus its three
/// substitution switches. Parked in `Vm.pending.subst` by `cmd_subst` and drained
/// into a subst activation (see [`Frame::subst`]), so a `yield` inside a `[…]`
/// stays yieldable.
pub(crate) struct SubstReq {
    pub(crate) template: tcl_syntax::text::TclText,
    pub(crate) backslashes: bool,
    pub(crate) commands: bool,
    pub(crate) variables: bool,
    /// The line the template starts on where the release compiles it with the
    /// command; `None` where it is code of its own.
    pub(crate) first_line: Option<u32>,
}

/// One `foreach`/`lmap` variable-binding group: its loop variable names and
/// this group's flattened value list (`each_loop`'s `(varList, list)` pair).
pub(crate) struct EachLoopGroup {
    pub(crate) vars: Vec<String>,
    pub(crate) values: Vec<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EachLoopMode {
    Plain,
    Map,
    Filter,
    /// `dict for`: the pairs of a dictionary, its body results dropped.
    DictFor,
    /// `dict map`: each body result kept under the key variable's value.
    DictMap,
}

/// A `foreach`/`lmap` runtime-fallback loop deferred to the explicit stack:
/// each iteration's body runs as a yieldable child script frame. A
/// value-consuming `lmap`, e.g. `set r [lmap x {1 2} { yield $x }]`, is
/// reached via generic command dispatch rather than the compiler's inline
/// `LMAP_COLLECT` loop, so its body needs this yieldable path rather than
/// `Vm::eval_source`'s nested drive. Parked in `Vm.pending.each_loop` by
/// `each_loop` and drained into an each-loop activation (see
/// [`Frame::each_loop`]).
pub(crate) struct EachLoopReq {
    pub(crate) name: &'static str,
    pub(crate) mode: EachLoopMode,
    pub(crate) groups: Vec<EachLoopGroup>,
    pub(crate) iterations: usize,
    pub(crate) body: crate::compiled::CompiledUnit,
    /// The parse error to raise after the commands of `body`.
    pub(crate) fatal_tail: Option<FatalTail>,
    pub(crate) invocation: Option<(String, u32)>,
    /// Whether the release compiled the loop, which then logs no error frame.
    pub(crate) compiled: bool,
    /// Where the body is written, for a loop the release runs.
    pub(crate) location: ScriptFrame,
}

/// [`EachLoopReq`]'s live iteration state, carried on the activation
/// ([`Frame::new_each_loop`]) between ticks.
struct EachLoopState {
    name: &'static str,
    mode: EachLoopMode,
    groups: Vec<EachLoopGroup>,
    iterations: usize,
    body: crate::compiled::CompiledUnit,
    fatal_tail: Option<FatalTail>,
    compiled: bool,
    location: ScriptFrame,
    /// Line before the in-procedure script word, in its enclosing source.
    body_line_base: u32,
    /// The next iteration to run (`0..iterations`); set to `iterations` early
    /// by a `break` to end the loop on the next tick without running more
    /// bodies.
    it: usize,
    collected: Vec<Value>,
}

/// The outcome of folding an each-loop body child's completion into its loop
/// frame (see [`Vm::fold_each_loop`]): either resume the loop (re-tick the
/// frame for the next iteration, or its final result) or drop the frame and
/// keep unwinding with this completion (an error, or an uncaught `return`).
enum EachLoopFold {
    Resume,
    Unwind(Completion<Value>),
}

/// The outcome of folding a subst `[…]` bracket completion into its subst frame
/// (see [`Vm::fold_subst_bracket`]): either resume the scan (re-tick the frame)
/// or drop the frame and keep unwinding with this completion.
enum SubstFold {
    Resume,
    Unwind(Completion<Value>),
}

/// One literal command whose token was resolved when its head was pushed. The
/// relocation-aware sidecar follows rename/hide/expose while `command` retains
/// the callable token itself across deletion or replacement.
struct EnteredCommand {
    /// First instruction after the argument-substitution region.
    resume: usize,
    continuation: usize,
    name: String,
    command: Command,
    sidecar: CommandSidecarHandle,
}

impl Frame {
    /// How the method call this activation runs ends.
    fn method_exit(&mut self) -> Option<&mut crate::cmd_oo::MethodExit> {
        match self.exit.as_deref_mut()? {
            CommandExit::Method(exit) => Some(exit),
            CommandExit::Namespace(exit) => exit.method.as_mut(),
            CommandExit::Definition(exit) => exit.method.as_mut(),
            _ => None,
        }
    }

    pub(crate) fn new(unit: crate::compiled::CompiledUnit, is_proc: bool) -> Self {
        let crate::compiled::CompiledUnit {
            asm,
            source_namespace,
            profile_generation,
            command_epoch,
            compiler,
            fatal_tail,
            manifest,
            literal_values,
        } = unit;
        let off2idx = Rc::new(build_off2idx(&asm));
        let foreach_pairs = Rc::new(pair_foreach(&asm));
        Self {
            asm,
            location: ScriptFrame::Eval,
            command_location: None,
            literal_values,
            source_namespace,
            profile_generation,
            command_epoch,
            compiler_generation: compiler.generation(),
            manifest,
            off2idx,
            foreach_pairs,
            pc: 0,
            stack: Vec::new(),
            entered_commands: Vec::new(),
            foreach_stack: Vec::new(),
            dict_iters: HashMap::new(),
            expand_markers: Vec::new(),
            catch_ranges: Vec::new(),
            release_units: crate::release_units::ReleaseUnits::new(is_proc),
            last_result: Value::empty(),
            last_options: Value::empty(),
            is_proc,
            part_of_procedure: false,
            is_script: false,
            script_line_base: 0,
            replay_namespace_restore: None,
            body_label: None,
            body_invocation: None,
            role: ActivationRole::Plain,
            failed_operands: Vec::new(),
            handler_words: 0,
            deferred_tailcall: None,
            catch: None,
            subst: None,
            each_loop: None,
            try_ctx: None,
            package: None,
            dict_body: None,
            control: None,
            exit: None,
            level_restore: None,
            exec_leave: Vec::new(),
            cleanup_proc: None,
            // A unit compiled from only the clean prefix of a malformed body
            // carries the error to raise once that prefix has run.
            fatal_tail,
        }
    }

    /// Report stale bytecode in this activation. The list-only foreach/lmap
    /// driver is generation-invariant; its separately-owned body activation is
    /// still checked when entered.
    fn stale_compilation_message(
        &self,
        current_profile: u64,
        current_compiler: u64,
    ) -> Option<&'static str> {
        if self.each_loop.is_some() {
            None
        } else if self.profile_generation != current_profile {
            Some("cannot continue bytecode after dialect profile changed")
        } else if self.compiler_generation != current_compiler {
            Some("cannot continue bytecode after compile service changed")
        } else {
            None
        }
    }

    fn namespace_stale_message(&self, current_namespace: &str) -> Option<&'static str> {
        (self.each_loop.is_none() && self.source_namespace != current_namespace)
            .then_some("cannot continue bytecode after namespace changed")
    }

    /// Build a bytecode frame from the generations owned by its compiled
    /// script. Keeping this extraction here prevents individual deferred
    /// consumers from accidentally substituting the VM's current generations.
    pub(crate) fn set_fatal_tail(&mut self, tail: Option<FatalTail>) {
        self.fatal_tail = tail;
    }

    fn from_compiled_unit(unit: crate::compiled::CompiledUnit) -> Self {
        Self::new(unit, false)
    }

    fn new_procedure(proc: &ProcDef, owner: Option<FrameOwner>) -> Self {
        let mut frame = Self::new(proc.body.clone(), true);
        frame.location = ScriptFrame::Procedure {
            origin: proc.body_location.clone(),
            owner: owner.unwrap_or_else(|| {
                proc.lambda_term.as_ref().map_or_else(
                    || FrameOwner::Proc(Rc::clone(&proc.identity)),
                    |term| FrameOwner::Lambda(term.clone()),
                )
            }),
        };
        frame
    }

    /// A coroutine's base activation; `top_level` when the coroutine was
    /// created with no other command active.
    pub(crate) fn coroutine_base(unit: crate::compiled::CompiledUnit, top_level: bool) -> Self {
        let mut frame = Self::new(unit, false);
        frame.location = ScriptFrame::Transparent;
        if top_level {
            frame.role = ActivationRole::TopLevel { direct: false };
        }
        frame
    }

    /// A transparent script activation (see [`Frame::is_script`]) for a body run
    /// yieldably on the explicit stack (`EVAL_STK`, and the `eval`/`uplevel`
    /// builtins routed through it). `label` is the `errorInfo` body-frame label
    /// (`Some("eval")`/`Some("uplevel")`), or `None` for a command substitution.
    pub(crate) fn new_script(
        script: crate::compiled::CompiledUnit,
        label: Option<&'static str>,
    ) -> Self {
        let mut f = Self::from_compiled_unit(script);
        f.is_script = true;
        f.body_label = label;
        f
    }

    /// A **catch** activation: the body runs on the explicit stack (yieldable),
    /// but its completion is absorbed by the catch epilogue rather than delivered
    /// to the parent (see [`Frame::catch`]).
    pub(crate) fn new_catch(req: CatchReq, caller: Option<&Self>) -> Self {
        let mut f = Self::from_compiled_unit(req.script);
        // The release compiles a literal script with the code that holds it,
        // whose lines it then counts.
        if req.compiled && !req.evaluates_word {
            f.script_line_base = caller
                .and_then(|frame| frame.asm.instructions.get(frame.pc.saturating_sub(1)))
                .map_or(0, |invoke| invoke.nested_script_line.saturating_sub(1));
        }
        f.location = req.location;
        f.catch = Some(Box::new(CatchCtx {
            resvar: req.resvar,
            optvar: req.optvar,
            fatal_tail: req.fatal_tail,
            compiled: req.compiled,
            evaluates_word: req.evaluates_word,
        }));
        f
    }

    /// A **subst** activation: a scanner-driven frame (empty placeholder asm — it
    /// never executes bytecode) carrying the resumable scan state. `tick` runs the
    /// scanner instead of the bytecode dispatch when `subst` is set.
    pub(crate) fn new_subst(req: SubstReq, placeholder: crate::compiled::CompiledUnit) -> Self {
        let mut f = Self::new(placeholder, false);
        f.location = ScriptFrame::Transparent;
        f.subst = Some(Box::new(crate::subst::SubstState::new(
            req.template,
            req.backslashes,
            req.commands,
            req.variables,
            req.first_line,
        )));
        f
    }

    /// The line before the command this frame last ran, which the lines of a
    /// body the release compiled with the command count from.
    fn compiled_body_line_base(&self) -> u32 {
        self.asm
            .instructions
            .get(self.pc.saturating_sub(1))
            .map_or(0, |instruction| {
                let line = if instruction.nested_script_line == 0 {
                    instruction.error_info_text().1
                } else {
                    instruction.nested_script_line
                };
                line.saturating_sub(1)
            })
    }

    /// An **each-loop** activation: a scanner-driven frame (empty placeholder
    /// asm, like `subst`) carrying the resumable `foreach`/`lmap` iteration
    /// state. `tick` runs the loop driver instead of the bytecode dispatch when
    /// `each_loop` is set.
    pub(crate) fn new_each_loop(
        req: EachLoopReq,
        placeholder: crate::compiled::CompiledUnit,
        caller: Option<&Self>,
    ) -> Self {
        let body_line_base = caller
            .filter(|_| req.compiled)
            .map_or(0, Self::compiled_body_line_base);
        let mut f = Self::new(placeholder, false);
        f.location = ScriptFrame::Transparent;
        f.body_invocation = req.invocation;
        f.each_loop = Some(Box::new(EachLoopState {
            name: req.name,
            mode: req.mode,
            groups: req.groups,
            iterations: req.iterations,
            body: req.body,
            fatal_tail: req.fatal_tail,
            compiled: req.compiled,
            location: req.location,
            body_line_base,
            it: 0,
            collected: Vec::new(),
        }));
        f
    }

    /// A **try-phase** activation ([`Frame::try_ctx`]): runs `req.script` (the
    /// current phase's compiled script) as ordinary bytecode, tagged with the
    /// state `Vm::unwind` hands to `cmd_try::advance_try` on completion.
    pub(crate) fn new_try(req: crate::cmd_try::TryReq, initial_options: Value) -> Self {
        let mut f = Self::from_compiled_unit(req.script);
        f.last_options = initial_options;
        f.location = req.location;
        f.try_ctx = Some(Box::new(req.state));
        f
    }

    /// The body of a `dict with` or `dict update` ([`Frame::dict_body`]).
    fn new_dict_body(req: crate::cmd_dict::DictBodyReq, caller: Option<&Self>) -> Self {
        let mut f = Self::new_script(req.script, None);
        f.location = req.location;
        f.fatal_tail = req.fatal_tail;
        f.script_line_base = caller
            .filter(|_| req.write_back.compiled)
            .map_or(0, Self::compiled_body_line_base);
        f.dict_body = Some(Box::new(req.write_back));
        f
    }

    /// Push `v` onto this frame's operand stack. Used by a coroutine `resume` to
    /// deliver the resume value as the result of the `yield` that suspended here
    /// — exactly where the normal builtin-return path (`f.stack.push`) would have
    /// put the command's result, so the following instruction is oblivious.
    pub(crate) fn push_operand(&mut self, v: Value) {
        self.stack.push(v);
    }

    /// The innermost literal `eval` body at the faulting instruction. The VM
    /// can inline it while Tcl still compiles it as a separate unit.
    fn inlined_eval_region(&self) -> Option<&ErrorRegion> {
        let instruction = self.asm.instructions.get(self.pc.wrapping_sub(1))?;
        crate::cmd_frames::inlined_eval_region(&self.asm, instruction)
    }

    /// Whether the command that owns this activation still acts on its
    /// completion, before the command's leave traces run.
    fn has_completion_work(&self) -> bool {
        self.catch.is_some()
            || self.try_ctx.is_some()
            || self.package.is_some()
            || self.dict_body.is_some()
            || self.exit.is_some()
    }

    /// Whether an abnormal return remains in the caller's bytecode unit.
    fn shares_exception_unit(&self) -> bool {
        if let Some(ctx) = &self.catch {
            ctx.compiled && !ctx.evaluates_word
        } else if let Some(ctx) = &self.try_ctx {
            ctx.is_inlined()
        } else {
            self.part_of_procedure
        }
    }

    /// Whether the scripts this driver activation runs belong to the unit it
    /// does: a compiled loop's body, and the substitutions of a compiled word.
    fn hands_on_procedure_body(&self) -> bool {
        self.each_loop.is_some()
            || self
                .control
                .as_deref()
                .is_some_and(|(control, _)| matches!(control, crate::cmd_control::Control::Word(_)))
    }

    /// Take the innermost literal command token whose substitution region ends
    /// at the current continuation. Nested commands can share an activation,
    /// so match by continuation instead of assuming a single pending token.
    /// Run in `unit`, inherited from the invocation that runs this activation.
    /// A procedure body is always a unit of its own.
    fn inherit_release_unit(&mut self, unit: crate::release_units::InheritedUnit) {
        if !self.is_proc {
            self.release_units.inherit(unit);
        }
    }

    fn take_entered_command(&mut self) -> Option<EnteredCommand> {
        let index = self
            .entered_commands
            .iter()
            .rposition(|entered| entered.continuation == self.pc)?;
        Some(self.entered_commands.remove(index))
    }
}

/// Pair each `FOREACH_START` with its `FOREACH_STEP` by nesting order
/// (`foreach_start … body … foreach_step` nests like balanced brackets).
fn pair_foreach(asm: &FunctionAsm) -> HashMap<usize, usize> {
    let mut pairs = HashMap::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, instr) in asm.instructions.iter().enumerate() {
        match instr.op {
            Op::FOREACH_START => stack.push(i),
            Op::FOREACH_STEP => {
                if let Some(s) = stack.pop() {
                    pairs.insert(s, i);
                }
            }
            _ => {}
        }
    }
    pairs
}

/// What one instruction step does to the trampoline.
enum Tick {
    /// Stay in the current frame.
    Continue,
    /// The current frame finished — unwind with this completion.
    Return(Completion<Value>),
    /// Call a proc — push a new activation + call-frame.
    Call {
        proc: Rc<ProcDef>,
        /// The command spelling before namespace resolution.
        invoked: Value,
        argv: Vec<Value>,
    },
    /// Run a compiled script on the explicit stack — push a *transparent* script
    /// activation ([`Frame::new_script`]). Used by `EVAL_STK` (and the
    /// `eval`/`uplevel`/`apply` builtins routed through it) so a `yield` inside
    /// the body stays yieldable instead of re-entering the evaluator on the
    /// native stack. `label` is the `errorInfo` body-frame label (`None` for
    /// command subst); `cleanup_proc` is a command name to delete once the
    /// pushed frame completes (`apply`'s temporary lambda proc).
    PushScript {
        script: crate::compiled::CompiledUnit,
        label: Option<&'static str>,
        cleanup_proc: Option<String>,
        fatal_tail: Option<FatalTail>,
        namespace: ScriptNamespace,
    },
    /// Run a `catch` body on the explicit stack (yieldable) via a catch
    /// activation ([`Frame::new_catch`]); its completion is absorbed by the catch
    /// epilogue. Drained from `Vm.pending.catch`, mirroring `PushScript`.
    PushCatch(CatchReq),
    /// Run a `subst` on the explicit stack (yieldable) via a subst activation
    /// ([`Frame::new_subst`]); its `[…]` bodies run as child script frames and are
    /// folded back by subst rules. Drained from `Vm.pending.subst`.
    PushSubst {
        req: SubstReq,
        placeholder: crate::compiled::CompiledUnit,
    },
    /// Run a `foreach`/`lmap` runtime-fallback loop on the explicit stack
    /// (yieldable) via an each-loop activation ([`Frame::new_each_loop`]); each
    /// iteration's body runs as a child script frame and is folded back by
    /// `each_loop`'s collect/continue/break rules. Drained from
    /// `Vm.pending.each_loop`.
    PushEachLoop {
        req: EachLoopReq,
        placeholder: crate::compiled::CompiledUnit,
    },
    /// Run one phase (body/handler/`finally`) of a `try` on the explicit stack
    /// (yieldable) via a try-phase activation ([`Frame::new_try`]); its
    /// completion decides the next phase via `cmd_try::advance_try`. Drained
    /// from `Vm.pending.try_phase`.
    PushTry {
        req: crate::cmd_try::TryReq,
        initial_options: Value,
    },
    /// Run one discovery script of a `package require` on the explicit stack
    /// (yieldable) via a package activation ([`Vm::package_frame`]). Drained
    /// from `Vm.pending.package`.
    PushPackage(crate::cmd_package::PackageReq),
    /// Push the body of a `dict with` or `dict update`, drained from
    /// `Vm.pending.dict_body`.
    PushDictBody(crate::cmd_dict::DictBodyReq),
    /// Push an activation its command has already prepared, drained from
    /// `Vm.pending.activation`.
    PushActivation(Box<Frame>),
    /// `tailcall cmd ?arg …?` — the current proc finishes and `cmd args` runs in
    /// its place (in the caller's activation), its result becoming the proc's.
    /// `words` is `[cmd, arg, …]` (the `tailcall` prefix word already dropped).
    Tailcall(Vec<Value>),
    /// `yield`/`yieldto` — suspend the running coroutine, freezing the whole
    /// activation stack. Only reachable in [`DriveMode::CoroDriver`]; the driver
    /// returns [`RunExit::Yielded`] leaving `acts` intact (pc already past the
    /// suspend point).
    Suspend(YieldReq),
}

/// Namespace semantics for a transparent script activation.
///
/// Dynamic Tcl scripts inherit their caller's namespace. A stale compiled
/// command boundary is different: executable inlining may have copied that
/// command from another namespace, so its replay must temporarily restore the
/// compiler-recorded source-site namespace.
enum ScriptNamespace {
    Inherit,
    CommandBoundary(String),
    /// Run at the existing call-frame level `N` (`uplevel N`), in that
    /// frame's namespace, carrying the frames above it on the activation.
    CommandBody {
        target: Option<usize>,
        location: ScriptFrame,
    },
}

/// A coroutine suspend request, produced by the `yield`/`yieldto` builtins and
/// carried out of [`Vm::drive`](Vm) to the coroutine's `resume`.
pub(crate) enum YieldReq {
    /// `yield ?value?` — `value` is what the resumer receives.
    Yield(Value),
    /// `yieldto cmd ?arg …?` — the resume runs `cmd args` in the resumer's
    /// context (a tail-call-flavoured handoff).
    YieldTo(Vec<Value>),
}

/// How [`Vm::drive`](Vm) treats a [`Tick::Suspend`]: `Plain` is an ordinary
/// activation (a top-level yield is an error); `CoroDriver` is a coroutine's
/// `resume`, which suspends on yield.  Cross-interp evaluation no longer needs
/// a dedicated mode: an interpreter boundary is a plain native re-entry (the
/// engine swaps interp state — see [`crate::interp::Vm::in_interp`]), so a
/// cross-interp alias runs on whichever mode the current drive is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DriveMode {
    Plain,
    CoroDriver,
}

/// A command's errorInfo text and line, and the commands logged after it.
type LoggedCommand = (String, u32, Vec<(String, u32)>);

/// What an activation stands for beyond its own commands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivationRole {
    Plain,
    /// Runs an alias's target words, which C dispatches without a script: an
    /// error leaving them is logged at the alias's call site only.
    AliasTarget,
    /// Runs a scheduled `tailcall` in place of a completed procedure, so an
    /// error leaving it is logged at the procedure's own call site too.
    TailcallReplacement,
    /// The script `tclsh` runs, evaluated with no command active (C's
    /// `numLevels == 0`): a completion leaving it is settled as `TclEvalEx`
    /// settles one there. `direct` when its commands are evaluated directly,
    /// so every command but a statement's own is invoked from another.
    TopLevel {
        direct: bool,
    },
}

/// The common result of consuming one [`Tick`]. Activation-bearing ticks have
/// already installed their frame when `Resume` is returned; every other shape
/// stays explicit so both the ordinary drive and a nested tailcall use the same
/// exhaustive protocol.
enum TickAction {
    Resume,
    Complete(Completion<Value>),
    Tailcall(Vec<Value>),
    Suspend(YieldReq),
}

/// How a [`Vm::drive`](Vm) invocation ended: the activation stack emptied
/// (`Done`), or a coroutine suspended (`Yielded`, `acts` left frozen).
pub(crate) enum RunExit {
    Done(Completion<Value>),
    Yielded(YieldReq),
}

fn build_off2idx(asm: &FunctionAsm) -> HashMap<i32, usize> {
    asm.instructions
        .iter()
        .enumerate()
        .map(|(i, instr)| (instr.offset, i))
        .collect()
}

fn imm0(instr: &Instruction) -> i32 {
    match instr.operands.first() {
        Some(Operand::Imm(n)) => *n,
        _ => 0,
    }
}

fn imm_at(instr: &Instruction, idx: usize) -> i32 {
    match instr.operands.get(idx) {
        Some(Operand::Imm(n)) => *n,
        _ => 0,
    }
}

fn label0(instr: &Instruction) -> Option<&str> {
    match instr.operands.first() {
        Some(Operand::Label(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn pop(f: &mut Frame) -> Value {
    f.stack.pop().unwrap_or_else(Value::empty)
}

fn dict_from_pairs_with_hash_bucket_count(
    ps: &[(String, Value)],
    bucket_count: Option<usize>,
) -> Value {
    let mut v = Vec::with_capacity(ps.len());
    for (k, val) in ps {
        v.push((Value::string(k.as_str()), val.clone()));
    }
    Value::dict_with_hash_bucket_count(v, bucket_count)
}

/// Re-word a list-parse failure as the **dict** failure C reports, and attach
/// the matching `-errorcode`.
///
/// `SetDictFromAny` (tclDictObj.c) hands `FindElement` the type strings
/// `dict`/`DICTIONARY`, so the same malformed input that gives
/// `list element in braces followed by "c" instead of space` /
/// `TCL VALUE LIST JUNK` from `llength` gives the `dict …` /
/// `TCL VALUE DICTIONARY JUNK` pair from `dict size`. The shared codec speaks
/// list, so the noun is swapped back on the dict side.
///
/// `missing value to go with key` is already dict-specific, but C still tags it
/// `TCL VALUE DICTIONARY` where this VM left it `NONE`.
///
/// Messages that are not value-parse failures at all — `wrong # args:`, a
/// missing key — are returned untouched, so they keep the `errorCode` their own
/// rules give them.
pub(crate) fn dict_parse_err(message: &str) -> Completion<Value> {
    let worded = tcl_cmd_core::dict::worded_parse_error(message);
    let (msg, code) = if worded.starts_with("dict element in ") {
        (worded, "TCL VALUE DICTIONARY JUNK")
    } else if worded == "unmatched open brace in dict" {
        (
            "unmatched open brace in dict".to_owned(),
            "TCL VALUE DICTIONARY BRACE",
        )
    } else if worded == "unmatched open quote in dict" {
        (
            "unmatched open quote in dict".to_owned(),
            "TCL VALUE DICTIONARY QUOTE",
        )
    } else if worded == "missing value to go with key" {
        (worded, "TCL VALUE DICTIONARY")
    } else {
        return err(worded);
    };
    crate::command::err_with_code(msg, code)
}

/// The dict decode/rebuild helpers behind the `dict*` opcodes.
///
/// Every one of them starts from [`Vm::dict_pairs`], the VM's binding of the
/// shared [`ValueOps::dict_pairs`] owner — so the opcodes see the same
/// **canonical** pair list `dict size`, `dict get` via `dispatch_canon`, and
/// the WASM runtime see: first-occurrence position, **last value winning** on a
/// duplicate key (`SetDictFromAny`, tclDictObj.c(9.0.4):589, feeding
/// `Tcl_DictObjPut`'s hash overwrite). Decoding the list rep straight into
/// `chunks_exact(2)` pairs instead would leave both values of a duplicate key
/// in the list, so every `find` would read or rewrite the *first* one instead
/// of the canonical last.
/// The innermost activation that has code: a loop's or a control command's own
/// has none.
fn code_holder(acts: &[Frame]) -> Option<&Frame> {
    acts.iter()
        .rev()
        .find(|holder| !holder.asm.instructions.is_empty())
}

/// The list `current`, or an empty one, with `items` appended.
fn appended_list(current: Option<Value>, items: &[Value]) -> Result<Value, crate::error::TclError> {
    let mut list = match current {
        Some(current) => (*current.as_list()?).clone(),
        None => Vec::new(),
    };
    list.extend_from_slice(items);
    Ok(Value::list(list))
}

impl Vm {
    /// The dict's canonical ordered `(key-string, value)` pairs.
    ///
    /// A parse failure is reported as a **dict**, not a list: C's
    /// `SetDictFromAny` passes the type strings `dict`/`DICTIONARY` down to
    /// `FindElement`, so `dict size {a 1 {b}c d}` says `dict element in braces
    /// …` with `errorCode` `TCL VALUE DICTIONARY JUNK`. The shared codec is
    /// list-worded (it is the *list* element codec), so the noun is restored
    /// here — the one place every VM dict path decodes through, so the wording
    /// only needs to be right in one place.
    pub(crate) fn dict_pairs(
        &mut self,
        v: &Value,
    ) -> Result<Vec<(String, Value)>, Completion<Value>> {
        Ok(self
            .dict_value_pairs(v)?
            .into_iter()
            .map(|(k, val)| (k.to_str().to_string(), val))
            .collect())
    }

    fn dict_value_pairs(
        &mut self,
        value: &Value,
    ) -> Result<Vec<(Value, Value)>, Completion<Value>> {
        tcl_syntax::value::ValueOps::dict_pairs(self, value)
            .map_err(|error| dict_parse_err(&error.message()))
    }

    /// Set the nested `keys` path of dict `cur` to `value`, creating
    /// intermediate dicts as needed. Returns the new top-level dict value.
    fn dict_set_path(
        &mut self,
        cur: &Value,
        keys: &[Value],
        value: Value,
    ) -> Result<Value, Completion<Value>> {
        self.dict_set_path_cow(cur, keys, value, 2, false)
    }

    fn dict_set_path_cow(
        &mut self,
        cur: &Value,
        keys: &[Value],
        value: Value,
        owned_references: usize,
        parent_was_copied: bool,
    ) -> Result<Value, Completion<Value>> {
        let (bucket_count, copied) = cur
            .dict_mutation_hash_state(owned_references, parent_was_copied)
            .map_err(|e| dict_parse_err(&e.message))?;
        let mut ps = self.dict_pairs(cur)?;
        let k = keys[0].to_str().to_string();
        let newv = if keys.len() == 1 {
            value
        } else {
            let sub = ps
                .iter()
                .find(|(pk, _)| pk == &k)
                .map_or_else(Value::empty, |(_, v)| v.clone());
            // The parent representation, its decoded traversal snapshot and
            // `sub` are the immutable VM's three necessary handles here.
            self.dict_set_path_cow(&sub, &keys[1..], value, 3, copied)?
        };
        if let Some(slot) = ps.iter_mut().find(|(pk, _)| pk == &k) {
            slot.1 = newv;
        } else {
            ps.push((k, newv));
        }
        Ok(dict_from_pairs_with_hash_bucket_count(&ps, bucket_count))
    }

    /// Remove the nested `keys` path from dict `cur`. Returns the new top-level
    /// dict value; a missing intermediate key is `key "…" not known in
    /// dictionary`, as in C.
    fn dict_unset_path(&mut self, cur: &Value, keys: &[Value]) -> Result<Value, Completion<Value>> {
        self.dict_unset_path_cow(cur, keys, 2, false)
    }

    fn dict_unset_path_cow(
        &mut self,
        cur: &Value,
        keys: &[Value],
        owned_references: usize,
        parent_was_copied: bool,
    ) -> Result<Value, Completion<Value>> {
        let (bucket_count, copied) = cur
            .dict_mutation_hash_state(owned_references, parent_was_copied)
            .map_err(|e| dict_parse_err(&e.message))?;
        let mut ps = self.dict_pairs(cur)?;
        let k = keys[0].to_str().to_string();
        if keys.len() == 1 {
            ps.retain(|(pk, _)| pk != &k);
        } else if let Some(idx) = ps.iter().position(|(pk, _)| pk == &k) {
            let inner = ps[idx].1.clone();
            ps[idx].1 = self.dict_unset_path_cow(&inner, &keys[1..], 3, copied)?;
        } else {
            return Err(self.cmd_error(tcl_cmd_core::dict::key_not_known(&k)));
        }
        Ok(dict_from_pairs_with_hash_bucket_count(&ps, bucket_count))
    }

    /// Update the single-level `key` of dict `cur` via `f` (given the current
    /// value if present), returning the new top-level dict value. Shared by the
    /// `DICT_INCR_IMM` / `DICT_APPEND` / `DICT_LAPPEND` opcodes.
    fn dict_update_single(
        &mut self,
        cur: &Value,
        key: &str,
        f: impl FnOnce(Option<&Value>) -> Result<Value, Completion<Value>>,
    ) -> Result<Value, Completion<Value>> {
        let (bucket_count, _) = cur
            .dict_mutation_hash_state(2, false)
            .map_err(|e| dict_parse_err(&e.message))?;
        let mut ps = self.dict_pairs(cur)?;
        let newv = f(ps.iter().find(|(k, _)| k == key).map(|(_, v)| v))?;
        if let Some(slot) = ps.iter_mut().find(|(k, _)| k == key) {
            slot.1 = newv;
        } else {
            ps.push((key.to_string(), newv));
        }
        Ok(dict_from_pairs_with_hash_bucket_count(&ps, bucket_count))
    }
}

/// Whether `s` can be safely wrapped in `{…}`: braces are balanced (ignoring
/// `\{`/`\}`) and it does not end in an escaping backslash.
fn brace_safe(s: &str) -> bool {
    let b = s.as_bytes();
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' if i + 1 < b.len() => {
                i += 2;
                continue;
            }
            b'\\' => return false, // trailing lone backslash
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    depth == 0
}

/// Assemble alias-target words (`target prefix… args…`) into a script whose
/// re-parse dispatches them as one command — each word quoted for a *script*
/// context ([`quote_for_script`]) so compiled control commands (`try`, `if`,
/// …) and brace bodies survive.
pub(crate) fn alias_invoke_script(argv: &[Value]) -> String {
    argv.iter()
        .map(|v| quote_for_script(&v.to_str()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Quote a word for re-parsing in a *script* context: brace-wrap when safe
/// (preserving a `\<newline>` continuation for the target to collapse),
/// otherwise fall back to canonical list-element quoting.
fn quote_for_script(s: &str) -> String {
    if brace_safe(s) {
        format!("{{{s}}}")
    } else {
        tcl_syntax::list::list_element(s)
    }
}

fn ilen(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Resolve a bytecode-immediate index (`N`, or `end`-relative encoded relative
/// to `INDEX_END`) against a length.
///
/// `end-N` encodes as `INDEX_END - N` and `end+N` as `INDEX_END + N`
/// (`end_relative_imm`), so an end-relative index occupies a band *around*
/// `INDEX_END`, not just `<= INDEX_END`. Detecting only `<= INDEX_END` would
/// misread `end+N` as a huge negative plain index, so e.g. `lrange $l
/// end+1 0` and `lrange $l 0 end+1` would disagree with the uncompiled command
/// (lrange-5 battery). The band's half-width `INDEX_END_BAND` sits midway
/// between `INDEX_END` (`-2^30`) and 0: any plausible `end±N` lands inside it,
/// while no realistic literal plain index is that far negative.
fn imm_index(imm: i32, len: usize) -> isize {
    let n = isize::try_from(len).unwrap_or(isize::MAX);
    if imm <= INDEX_END + INDEX_END_BAND {
        (n - 1) + (imm as isize - INDEX_END as isize)
    } else {
        imm as isize
    }
}

/// Resolve a runtime index value, erroring on a non-integer spec (`bad index`)
/// — the validating form C's index-taking opcodes all use, since every one of
/// them routes through `TclGetIntForIndexM` and treats its failure as an error
/// (`INST_STR_INDEX`, `INST_STR_RANGE`, `INST_STR_REPLACE`, `INST_LREPLACE4`);
/// the non-validating `unwrap_or` forms it replaced turned a garbage index into
/// a plausible-looking value.
///
/// The word reads under `vm`'s release's number grammar and a bad one is the
/// command's own error, its code the release's.
fn checked_index_value(vm: &Vm, v: &Value, len: usize) -> Result<isize, Completion<Value>> {
    tcl_cmd_core::index::resolve_with(&v.to_str(), len, vm.runtime_version().number_syntax())
        .map(|index| {
            isize::try_from(index).unwrap_or(if index < 0 { isize::MIN } else { isize::MAX })
        })
        .map_err(|e| vm.cmd_error(e))
}

/// List element at signed index, or empty when out of range.
fn get_at(items: &[Value], i: isize) -> Value {
    usize::try_from(i)
        .ok()
        .and_then(|x| items.get(x))
        .cloned()
        .unwrap_or_else(Value::empty)
}

/// Sublist `[lo..=hi]` clamped to bounds; empty when the range is empty.
fn slice(items: &[Value], lo: isize, hi: isize) -> Value {
    let len = isize::try_from(items.len()).unwrap_or(isize::MAX);
    if hi < 0 || lo >= len {
        return Value::list(Vec::new());
    }
    let lo = usize::try_from(lo.max(0)).unwrap_or(0);
    let hi = usize::try_from(hi.min(len - 1)).unwrap_or(0);
    if lo > hi {
        return Value::list(Vec::new());
    }
    Value::list(items[lo..=hi].to_vec())
}

#[cfg(test)]
fn char_find(hay: &str, needle: &str, last: bool) -> i64 {
    tcl_cmd_core::string::search_text(
        &tcl_syntax::text::TclText::from(hay),
        &tcl_syntax::text::TclText::from(needle),
        None,
        tcl_dialect::StringCharacterModel::UnicodeScalars,
        last,
    )
}

fn label_to_idx(asm: &FunctionAsm, off2idx: &HashMap<i32, usize>, label: &str) -> Option<usize> {
    let off = *asm.labels.get(label)?;
    let off_i32 = i32::try_from(off).ok()?;
    Some(
        off2idx
            .get(&off_i32)
            .copied()
            .unwrap_or(asm.instructions.len()),
    )
}

/// Resolve a jump operand (`Operand::Label`) to a target instruction index.
fn jump_target(
    asm: &FunctionAsm,
    off2idx: &HashMap<i32, usize>,
    instr: &Instruction,
) -> Option<usize> {
    label_to_idx(asm, off2idx, label0(instr)?)
}

fn bin(f: &mut Frame, op: BinOp) -> Result<(), Completion<Value>> {
    let b = pop(f);
    let a = pop(f);
    match expr::arith(op, &a, &b) {
        Ok(v) => {
            f.stack.push(v);
            Ok(())
        }
        // Through `completion_from_tcl_error`, not `err`: C stamps an
        // `-errorcode` on the arithmetic failures (`ARITH DIVZERO`,
        // `ARITH DOMAIN`), and a bare `err` would drop it, leaving the
        // compiled `expr {…}` path reporting `NONE` where the dynamic
        // `expr $e` path reports the real code.
        Err(e) => {
            f.failed_operands = vec![a, b];
            Err(crate::command::completion_from_tcl_error(e))
        }
    }
}

fn cmp(f: &mut Frame, op: BinOp) -> Result<(), Completion<Value>> {
    let b = pop(f);
    let a = pop(f);
    match expr::compare(op, &a, &b) {
        Ok(t) => {
            f.stack.push(Value::bool(t));
            Ok(())
        }
        Err(e) => {
            f.failed_operands = vec![a, b];
            Err(crate::command::completion_from_tcl_error(e))
        }
    }
}

/// Eager (non-short-circuit) logical AND/OR: pop both operands, coerce each
/// to boolean, and push the boolean result.
///
/// Codegen never emits [`Op::LAND`]/[`Op::LOR`] directly — `&&`/`||` compile
/// to short-circuit jump sequences instead
/// (`tcl_compiler::codegen::expressions::emit_expr_binary`) — but the two
/// opcodes are still reachable through [`Op::from_binop`] (which maps
/// `BinOp::And`/`BinOp::Or` to them) and are part of the artifact's public
/// surface, so dispatch gives them real semantics rather than falling
/// through to an "opcode not implemented" error.
fn land_lor(f: &mut Frame, is_and: bool) -> Result<(), Completion<Value>> {
    let b = pop(f);
    let a = pop(f);
    let a_true = a.as_bool().map_err(boolean_operand_error)?;
    let b_true = b.as_bool().map_err(boolean_operand_error)?;
    f.stack.push(Value::bool(if is_and {
        a_true && b_true
    } else {
        a_true || b_true
    }));
    Ok(())
}

/// A boolean-coercion failure with the `-errorcode` C stamps: `TCL VALUE
/// DOUBLE NAN` for a NaN in a boolean context, `TCL VALUE NUMBER` for a value
/// that is neither a number nor a boolean word. Without this, both would
/// default to `NONE`.
fn boolean_operand_error(e: crate::TclError) -> Completion<Value> {
    let code = if e.message == tcl_syntax::expr::errors::NAN_MESSAGE {
        tcl_syntax::expr::errors::NAN_CODE
    } else {
        tcl_syntax::expr::errors::BOOLEAN_OPERAND_CODE
    };
    crate::command::err_with_code(e.message, code)
}

fn un(f: &mut Frame, op: UnaryOp) -> Result<(), Completion<Value>> {
    let v = pop(f);
    match expr::unary(op, &v) {
        Ok(r) => {
            f.stack.push(r);
            Ok(())
        }
        // Keeps C's `-errorcode` (`ARITH DOMAIN <description>` for an
        // operand-type error); a bare `err` would drop it.
        Err(e) => {
            f.failed_operands = vec![v];
            Err(crate::command::completion_from_tcl_error(e))
        }
    }
}

/// `op`'s name in the emulated release's instruction set.
const fn release_mnemonic(op: Op, wide: bool) -> &'static str {
    if wide {
        op.wide_mnemonic()
    } else {
        op.mnemonic()
    }
}

/// The `INNER` context of an `error` or `throw` C compiles to `returnImm`
/// (`TclCompileErrorCmd`, `TclCompileThrowCmd`): one whose command word is
/// literally the command, with the message and the options it builds.
fn compiled_error_context(words: &[Value], text: &str) -> Option<Value> {
    let head = words.first()?.to_str();
    if text.split_whitespace().next() != Some(&*head) {
        return None;
    }
    let (message, options) = match (&*head, words) {
        ("error", [_, message]) => (message, Vec::new()),
        ("error", [_, message, info]) => (message, vec![Value::string("-errorinfo"), info.clone()]),
        ("error", [_, message, info, code]) => (
            message,
            vec![
                Value::string("-errorinfo"),
                info.clone(),
                Value::string("-errorcode"),
                code.clone(),
            ],
        ),
        ("throw", [_, code, message]) => (message, vec![Value::string("-errorcode"), code.clone()]),
        _ => return None,
    };
    Some(Value::list(vec![
        Value::string("returnImm"),
        message.clone(),
        Value::list(options),
    ]))
}

/// How many stack operands C's `TclGetInnerContext` lists after an
/// instruction's name.
const fn inner_operand_count(op: Op) -> usize {
    match op {
        Op::STR_LEN
        | Op::LNOT
        | Op::NOT
        | Op::BITNOT
        | Op::UMINUS
        | Op::UPLUS
        | Op::TRY_CVT_TO_NUMERIC
        | Op::EXPAND_STKTOP
        | Op::EXPR_STK
        | Op::RETURN_STK => 1,
        Op::LIST_IN
        | Op::LIST_NOT_IN
        | Op::STR_EQ
        | Op::STR_NEQ
        | Op::STR_CMP
        | Op::STR_INDEX
        | Op::STR_MATCH
        | Op::REGEXP
        | Op::EQ
        | Op::NEQ
        | Op::LT
        | Op::GT
        | Op::LE
        | Op::GE
        | Op::MOD
        | Op::LSHIFT
        | Op::RSHIFT
        | Op::BITOR
        | Op::BITXOR
        | Op::BITAND
        | Op::EXPON
        | Op::ADD
        | Op::SUB
        | Op::DIV
        | Op::MULT
        | Op::SYNTAX
        | Op::RETURN_IMM => 2,
        _ => 0,
    }
}

/// Take the top `imm0(instr)` stack words, deepest first — the operand-counted
/// word list an invocation-shaped opcode (`tclooNext`/`tclooNextClass`) consumes.
/// `mnemonic` names the opcode in the underflow error.
fn take_words(
    f: &mut Frame,
    instr: &Instruction,
    mnemonic: &str,
) -> Result<Vec<Value>, Completion<Value>> {
    let count = usize::try_from(imm0(instr)).unwrap_or(0);
    if count == 0 || f.stack.len() < count {
        return Err(err(format!("{mnemonic}: stack underflow")));
    }
    Ok(f.stack.split_off(f.stack.len() - count))
}

/// An iRules-dialect binary operator (`IRULE_*`): the operands are on the stack
/// left-then-right, exactly as [`bin`]/[`cmp`] take them, and the semantics come
/// from the shared [`expr::irule_binary`].
fn irule(f: &mut Frame, op: BinOp) -> Result<(), Completion<Value>> {
    let b = pop(f);
    let a = pop(f);
    match expr::irule_binary(op, &a, &b) {
        Ok(v) => {
            f.stack.push(v);
            Ok(())
        }
        Err(e) => Err(err(e.message)),
    }
}

/// The instructions that run a command.
fn is_invoke_op(op: Op) -> bool {
    matches!(
        op,
        Op::INVOKE_STK1
            | Op::INVOKE_STK4
            | Op::INVOKE_EXPANDED
            | Op::INVOKE_REPLACE
            | Op::TCLOO_NEXT
            | Op::TCLOO_NEXT_CLASS
    )
}

/// Whether the command starting at instruction `start` is invoked by name (an
/// `INVOKE_*` of its own source span), so dispatch charges it to the
/// `commands` limit, rather than compiled inline.
fn command_is_dispatched(asm: &FunctionAsm, start: usize) -> bool {
    let Some(span) = asm
        .instructions
        .get(start)
        .and_then(|instr| instr.source_span)
    else {
        return true;
    };
    asm.instructions[start..]
        .iter()
        .take_while(|instr| {
            instr
                .source_span
                .is_none_or(|inner| span.start() <= inner.start() && inner.end() <= span.end())
        })
        .any(|instr| is_invoke_op(instr.op) && instr.source_span == Some(span))
}

/// The words an `INVOKE_REPLACE` call was written as, its subcommand spelt out
/// where the script abbreviated it.
fn invoke_replace_source(words: &[Value], implementation: &Value) -> Vec<String> {
    let mut source = crate::arity::texts(words);
    let implementation = implementation.to_str();
    if let Some(word) = source.last_mut()
        && let Some((_, member)) = implementation.rsplit_once("::")
        && member.starts_with(word.as_str())
    {
        member.clone_into(word);
    }
    source
}

impl Vm {
    /// Run a module: register its compiled procs, then run the top-level script.
    pub fn run_module(&mut self, module: &ModuleAsm) -> Completion<Value> {
        if let Err(error) = self.validate_module_profile(module) {
            return crate::command::completion_from_tcl_error(error);
        }
        let namespace = self.current_ns().to_owned();
        let namespace_mismatch = module.source_namespace != namespace;
        let replacement = if self.step_trace_active()
            || namespace_mismatch
            || !self.function_command_bindings_match(&module.top_level, module.manifest.as_deref())
        {
            if module.source.is_empty() {
                return err("stale bytecode module has no source for plain dispatch");
            }
            match self.compile_plain_module(ScriptCompileTarget {
                source: &module.source,
                namespace: &namespace,
                evaluation: CommandEvaluation::Compiled,
            }) {
                Ok(module) => Some(module),
                Err(error) => return crate::command::completion_from_tcl_error(error),
            }
        } else {
            None
        };
        self.claim_number_grammar();
        if let Some(module) = replacement.as_ref() {
            return self.run_current_module(module);
        }
        // `ModuleAsm` is a public embedder boundary. Its exact profile and
        // command bindings have been admitted above, but the VM cannot claim
        // that its current CompileService produced this assembly. Execute the
        // top level as supplied; mark reusable procedures foreign so their
        // source is lazily recompiled through the current service on entry.
        self.merge_foreign_procs(module);
        let unit = self
            .admitted_foreign_unit(
                Rc::new(module.top_level.clone()),
                module.source_namespace.clone(),
            )
            .with_manifest(module.manifest.clone());
        self.run_compiled_unit(unit)
    }

    /// Run a module just returned by this VM's current compile service.
    pub(crate) fn run_current_module(&mut self, module: &ModuleAsm) -> Completion<Value> {
        self.run_current_module_as(module, ActivationRole::Plain, None, ScriptFrame::Eval)
    }

    /// [`Self::run_current_module`], its activation standing for `role`; a
    /// script evaluated directly binds the values its words are, `words`
    /// ([`crate::compiled::LiteralValues::bind_words`]).
    pub(crate) fn run_current_module_as(
        &mut self,
        module: &ModuleAsm,
        role: ActivationRole,
        words: Option<Vec<Value>>,
        location: ScriptFrame,
    ) -> Completion<Value> {
        match self.module_activation(module, role, words, location) {
            Ok(activation) => self.run_activation(activation),
            Err(refused) => refused,
        }
    }

    /// The activation [`Self::run_current_module_as`] runs.
    pub(crate) fn module_activation(
        &mut self,
        module: &ModuleAsm,
        role: ActivationRole,
        words: Option<Vec<Value>>,
        location: ScriptFrame,
    ) -> Result<Frame, Completion<Value>> {
        self.validate_module_profile(module)
            .and_then(|()| Self::validate_module_namespace(module, self.current_ns()))
            .map_err(crate::command::completion_from_tcl_error)?;
        self.claim_number_grammar();
        self.merge_procs(module);
        let unit = self
            .compiled_unit(
                Rc::new(module.top_level.clone()),
                module.source_namespace.clone(),
            )
            .with_manifest(module.manifest.clone());
        if let Some(words) = words {
            unit.literal_values.bind_words(words);
        }
        if std::mem::take(&mut self.pending.record_history) {
            self.record_history(Rc::clone(&unit.literal_values));
        }
        let mut initial = Frame::new(unit, false);
        initial.role = role;
        initial.location = location;
        Ok(initial)
    }

    /// Leave `activation` for the command running now to push, its deferred
    /// parse error and the command's own `exit` settled when it completes.
    pub(crate) fn defer_activation(
        &mut self,
        mut activation: Frame,
        fatal_tail: Option<FatalTail>,
        exit: CommandExit,
    ) {
        activation.fatal_tail = fatal_tail;
        activation.exit = Some(Box::new(exit));
        self.pending.activation = Some(Box::new(activation));
    }

    /// Run one profile-less bytecode function to completion via the NRE
    /// trampoline.
    ///
    /// A bare [`FunctionAsm`] carries no dialect-profile identity, so this
    /// low-level assembler API is deliberately available only while the VM is
    /// using the permissive fallback profile. Named profiles must enter via
    /// [`run_module`](Self::run_module), whose [`ModuleAsm`] is validated, or
    /// via a VM-owned [`FunctionHandle`](crate::embed::FunctionHandle).
    ///
    /// Deep-copies `asm` into the `Rc` the activation needs. A fallback embedder
    /// invoking the same body repeatedly should hold a
    /// [`FunctionHandle`](crate::embed::FunctionHandle) and call
    /// [`Vm::invoke_function`] instead, which pays that copy once.
    pub fn run_function(&mut self, asm: &FunctionAsm) -> Completion<Value> {
        if !self.dialect_profile().is_fallback() {
            return err(format!(
                "profile-less bytecode cannot run under dialect profile {}",
                self.dialect_profile().name
            ));
        }
        let namespace = self.current_ns().to_owned();
        if self.step_trace_active()
            || !Self::function_resolution_namespace_matches(asm, &namespace)
            || !self.function_command_bindings_match(asm, None)
        {
            return err("stale profile-less bytecode has no source for plain dispatch");
        }
        let unit = self.admitted_foreign_unit(Rc::new(asm.clone()), namespace);
        self.run_compiled_unit(unit)
    }

    pub(crate) fn run_compiled_unit(
        &mut self,
        unit: crate::compiled::CompiledUnit,
    ) -> Completion<Value> {
        self.run_activation(Frame::new(unit, false))
    }

    /// Run one activation stack to completion (the ordinary, non-coroutine path).
    /// The initial frame's `is_proc` decides whether the outermost body is a proc
    /// call (so `unwind` pops a call-frame + namespace and absorbs `return`):
    /// `false` for a module top-level,
    /// `true` for [`invoke_command`](Self::invoke_command) running a proc body.
    pub(crate) fn run_activation(&mut self, mut initial: Frame) -> Completion<Value> {
        if let Some(unit) = self.pending.release_dispatch {
            initial.inherit_release_unit(unit);
        }
        let procedure_body = std::mem::take(&mut self.pending.procedure_body.dispatch);
        initial.part_of_procedure = procedure_body && !initial.is_proc;
        let mut acts: Vec<Frame> = vec![initial];
        let exit = self.drive(&mut acts, DriveMode::Plain);
        self.pending.procedure_body.dispatch = procedure_body;
        match exit {
            RunExit::Done(c) => c,
            // A `yield` reached at top level (outside a coroutine driver) is
            // rejected by the `yield` builtin before it sets `coro.pending`, so
            // `Plain` mode never observes a suspend.
            RunExit::Yielded(_) => unreachable!("Plain-mode drive cannot suspend"),
        }
    }

    /// Drive the NRE trampoline over `acts` until it empties (`RunExit::Done`) or,
    /// in [`DriveMode::CoroDriver`], a `yield`/`yieldto` suspends the coroutine
    /// (`RunExit::Yielded`, `acts` left frozen). Both `run_activation` and a
    /// coroutine's `resume` funnel through here so the trampoline logic
    /// (`enter_proc`/`unwind`/`run_tailcall`/inline-loop redirection) is shared.
    ///
    /// `activation_depth` counts nested `drive` invocations — the host re-entry
    /// counter `yield` consults to reject a suspend across a `catch`/`uplevel`/
    /// `eval`/OO-method boundary (`cannot yield: C stack busy`).
    fn drive(&mut self, acts: &mut Vec<Frame>, mode: DriveMode) -> RunExit {
        self.activation_depth += 1;
        self.pending.evaluation_depth += 1;
        let caller = self.command_frame.clone();
        let mut previous = caller.as_ref();
        for frame in acts.iter().filter_map(|act| act.command_location.as_ref()) {
            frame.attach(previous);
            previous = Some(frame);
        }
        let exit = self.drive_loop(acts, mode, caller.as_ref());
        if let Some(frame) = acts.iter().find_map(|act| act.command_location.as_ref()) {
            // On yield the suspended chain will be attached to its next caller.
            frame.attach(None);
        }
        self.command_frame = caller;
        self.pending.evaluation_depth -= 1;
        self.finish_cancellation();
        self.activation_depth -= 1;
        exit
    }

    /// Drive a coroutine's activation stack until it suspends (`yield`) or
    /// completes — the `resume` entry point (`cmd_coro`). Runs in
    /// [`DriveMode::CoroDriver`] so a `Tick::Suspend` freezes `acts` and returns
    /// `RunExit::Yielded` instead of erroring.
    pub(crate) fn drive_coro(&mut self, acts: &mut Vec<Frame>) -> RunExit {
        self.drive(acts, DriveMode::CoroDriver)
    }

    /// A **package** activation ([`Frame::package`]): the discovery script
    /// runs at level `#0`, as C's `TCL_EVAL_GLOBAL` evaluation does, with the
    /// caller's frames carried on the activation until it completes.
    fn package_frame(&mut self, req: crate::cmd_package::PackageReq) -> Frame {
        let mut frame = Frame::from_compiled_unit(req.script);
        frame.fatal_tail = req.fatal_tail;
        frame.package = Some(Box::new(req.state));
        frame.level_restore = Some(Box::new(self.enter_level(0)));
        frame
    }

    fn push_frame(&mut self, acts: &mut Vec<Frame>, mut frame: Frame) {
        frame.exec_leave.append(&mut self.pending_exec_leave);
        // The body of a command the release compiled into the issuing unit, or
        // one a driver activation running such a command runs.
        let inherited = self.pending.release_unit.take().or_else(|| {
            acts.last()
                .filter(|parent| parent.each_loop.is_some())
                .and_then(|parent| parent.release_units.inherited())
        });
        if let Some(mut unit) = inherited {
            // A `catch` activation runs the script body of a `catch` the
            // release compiled into the unit.
            unit.kind.in_catch_body |= frame.catch.is_some();
            frame.inherit_release_unit(unit);
        }
        let procedure_body = std::mem::take(&mut self.pending.procedure_body.deferred)
            || acts
                .last()
                .is_some_and(|parent| parent.hands_on_procedure_body() && parent.part_of_procedure);
        frame.part_of_procedure = procedure_body && !frame.is_proc;
        acts.push(frame);
    }

    /// [`Self::enter_proc`] for a [`Tick::Call`], with the error its dispatch
    /// left in `pending.call_error`.
    fn enter_called_proc(
        &mut self,
        proc: &Rc<ProcDef>,
        invoked: &Value,
        argv: &[Value],
    ) -> Result<(), Completion<Value>> {
        match self.pending.call_error.take() {
            Some(error) => Err(error),
            None => self.enter_proc(proc, invoked, argv),
        }
    }

    fn settle_pending_exec_leave(&mut self, completion: Completion<Value>) -> Completion<Value> {
        let mut contexts = std::mem::take(&mut self.pending_exec_leave);
        self.settle_exec_leaves(&mut contexts, completion)
    }

    fn settle_exec_leaves(
        &mut self,
        contexts: &mut Vec<ExecLeaveCtx>,
        mut completion: Completion<Value>,
    ) -> Completion<Value> {
        for ctx in contexts.drain(..).rev() {
            if let Some(replacement) = self.finish_exec_leave(&ctx, &completion) {
                completion = replacement;
            }
        }
        completion
    }

    /// [`Self::settle_exec_leaves`] as the activation `act` completes. A trace
    /// failure that is the command's is logged for it.
    fn settle_frame_exec_leaves(
        &mut self,
        act: &mut Frame,
        acts: &[Frame],
        mut completion: Completion<Value>,
    ) -> Completion<Value> {
        let mut failed = false;
        for ctx in std::mem::take(&mut act.exec_leave).iter().rev() {
            if let Some(replacement) = self.finish_exec_leave(ctx, &completion) {
                failed = replacement.code == Code::Error;
                completion = replacement;
            }
        }
        if failed
            && !self.error_logged()
            && let Some((text, line, enclosing)) = acts.last().and_then(Self::current_command_text)
        {
            let message = completion.result.to_str().to_string();
            let context = Value::string(text.as_str());
            self.log_command_with_enclosing(&text, context, &enclosing, &message, line);
        }
        completion
    }

    /// Consume every tick shape at the single activation-install boundary.
    /// Both the ordinary trampoline and a command dispatched by `tailcall` use
    /// this path, so a deferred builtin cannot silently look synchronous in one
    /// of them. Each pushed frame takes the trace context for the command that
    /// created it, and each placeholder unit was stamped when the tick was
    /// issued rather than reconstructed here from later VM state.
    fn install_tick(&mut self, acts: &mut Vec<Frame>, tick: Tick) -> TickAction {
        match tick {
            Tick::Continue => TickAction::Resume,
            Tick::Return(completion) => TickAction::Complete(completion),
            Tick::Call {
                proc,
                invoked,
                argv,
            } => match self.enter_called_proc(&proc, &invoked, &argv) {
                Ok(()) => {
                    let mut frame = Frame::new_procedure(&proc, None);
                    frame.handler_words = std::mem::take(&mut self.pending.handler_words);
                    self.push_frame(acts, frame);
                    TickAction::Resume
                }
                Err(completion) => {
                    self.pending.handler_words = 0;
                    TickAction::Complete(self.settle_pending_exec_leave(completion))
                }
            },
            Tick::PushScript {
                script,
                label,
                cleanup_proc,
                fatal_tail,
                namespace,
            } => {
                let mut frame = Frame::new_script(script, label);
                frame.script_line_base = std::mem::take(&mut self.pending.script_line_base);
                frame.cleanup_proc = cleanup_proc;
                frame.fatal_tail = fatal_tail;
                match namespace {
                    ScriptNamespace::Inherit => {
                        let parent = acts.last().expect("child script has a parent");
                        frame.location = match &parent.subst {
                            Some(subst) => subst.bracket_location(self.runtime_version()),
                            None => self.substitution_location(parent, frame.script_line_base),
                        };
                    }
                    ScriptNamespace::CommandBoundary(namespace) => {
                        match self.enter_replay_namespace(namespace) {
                            Ok(previous) => frame.replay_namespace_restore = previous,
                            Err(message) => {
                                if let Some(name) = frame.cleanup_proc.take() {
                                    self.take_command_unchecked(&name);
                                }
                                return TickAction::Complete(
                                    self.settle_pending_exec_leave(err(message)),
                                );
                            }
                        }
                    }
                    ScriptNamespace::CommandBody { target, location } => {
                        frame.location = location;
                        if let Some(target) = target {
                            frame.level_restore = Some(Box::new(self.enter_level(target)));
                        }
                    }
                }
                self.push_frame(acts, frame);
                TickAction::Resume
            }
            Tick::PushCatch(req) => {
                self.push_frame(acts, Frame::new_catch(req, acts.last()));
                TickAction::Resume
            }
            Tick::PushSubst { req, placeholder } => {
                self.push_frame(acts, Frame::new_subst(req, placeholder));
                TickAction::Resume
            }
            Tick::PushEachLoop { req, placeholder } => {
                let frame = Frame::new_each_loop(req, placeholder, acts.last());
                self.push_frame(acts, frame);
                TickAction::Resume
            }
            Tick::PushTry {
                req,
                initial_options,
            } => {
                self.push_frame(acts, Frame::new_try(req, initial_options));
                TickAction::Resume
            }
            Tick::PushPackage(req) => {
                let frame = self.package_frame(req);
                self.push_frame(acts, frame);
                TickAction::Resume
            }
            Tick::PushDictBody(req) => {
                let frame = Frame::new_dict_body(req, acts.last());
                self.push_frame(acts, frame);
                TickAction::Resume
            }
            Tick::PushActivation(frame) => self.install_activation(acts, *frame),
            Tick::Tailcall(words) => TickAction::Tailcall(words),
            Tick::Suspend(req) => TickAction::Suspend(req),
        }
    }

    fn install_activation(&mut self, acts: &mut Vec<Frame>, frame: Frame) -> TickAction {
        if frame.control.is_some()
            && acts.iter().filter(|act| act.control.is_some()).count() >= self.recursion_limit()
        {
            let refused = err("too many nested evaluations (infinite loop?)");
            return TickAction::Complete(self.settle_pending_exec_leave(refused));
        }
        self.push_frame(acts, frame);
        TickAction::Resume
    }

    fn substitution_location(&self, parent: &Frame, line_base: u32) -> ScriptFrame {
        let instruction = parent.asm.instructions.get(parent.pc.saturating_sub(1));
        if let Some(line) = instruction
            .map(|instruction| instruction.expression_line)
            .filter(|line| *line != 0)
        {
            return ScriptFrame::Expression(line);
        }
        let direct_subst = instruction.is_some_and(|instruction| {
            instruction.op == Op::EVAL_STK && instruction.evaluation == CommandEvaluation::Direct
        });
        let display_file = if direct_subst && self.direct_source_frame_active() {
            self.normalised_script_filename()
        } else {
            None
        };
        ScriptFrame::Substitution {
            first_line: Some(crate::cmd_frames::body_line(
                &parent.asm,
                line_base.saturating_add(1),
            )),
            display_file,
        }
    }

    fn select_command_frame(&mut self, acts: &mut [Frame], caller: Option<&Rc<CommandFrame>>) {
        let (top, parents) = acts
            .split_last_mut()
            .expect("activation stack is non-empty");
        let parent = parents
            .iter()
            .rev()
            .find_map(|frame| frame.command_location.as_ref())
            .or(caller);
        if top.command_location.is_none()
            && let Some(context) = top
                .location
                .context(self.current_frame_id(), parent.map(Rc::as_ref))
        {
            let frame = Rc::new(CommandFrame::new(
                Rc::clone(&top.asm),
                context,
                top.part_of_procedure,
            ));
            frame.attach(parent);
            top.command_location = Some(frame);
        }
        if let Some(frame) = &top.command_location {
            frame.set_pc(top.pc, || self.normalised_script_filename());
        }
        let active = top.command_location.as_ref().or(parent);
        if self.command_frame.as_ref().map(Rc::as_ptr) != active.map(Rc::as_ptr) {
            self.command_frame = active.cloned();
        }
    }

    fn drive_loop(
        &mut self,
        acts: &mut Vec<Frame>,
        mode: DriveMode,
        caller: Option<&Rc<CommandFrame>>,
    ) -> RunExit {
        loop {
            self.select_command_frame(acts, caller);
            // Catch's result and option stores finish before the command's
            // successful completion exposes any pending cancellation.
            let completing_catch = acts.last().and_then(Self::innermost_caught).is_some();
            if !completing_catch && let Some(completion) = self.poll_cancellation() {
                if let Some(done) = self.settle_completion(acts, completion) {
                    return RunExit::Done(done);
                }
                continue;
            }
            // Enforce `interp limit $i time` for unbounded bytecode loops: the
            // counter is Vm-scoped so it survives the short activations a
            // command-driven loop re-enters (see `limit_check_tick`).
            if let Some(c) = self
                .limit_check_tick()
                .or_else(|| self.charge_built_value(acts))
            {
                if let Some(done) = self.unwind(acts, c, false) {
                    return RunExit::Done(done);
                }
                continue;
            }
            match self.unwind_stale_compilation_frame(acts) {
                Ok(false) => {}
                Ok(true) => continue,
                Err(exit) => return exit,
            }
            let tick = {
                let top = acts.last_mut().expect("activation stack is non-empty");
                self.tick(top)
            };
            // A prepared activation has already entered its own namespace; the
            // frame below it is checked when that activation completes.
            if !matches!(tick, Tick::PushActivation(_)) {
                match self.unwind_stale_compilation_frame(acts) {
                    Ok(false) => {}
                    Ok(true) => continue,
                    Err(exit) => return exit,
                }
            }
            match self.install_tick(acts, tick) {
                TickAction::Resume => {}
                TickAction::Complete(completion) => {
                    if let Some(done) = self.settle_completion(acts, completion) {
                        return RunExit::Done(done);
                    }
                }
                TickAction::Tailcall(words) => {
                    if let Some(exit) = self.run_tailcall(acts, &words, mode) {
                        return exit;
                    }
                }
                TickAction::Suspend(req) => {
                    if let Some(exit) = self.handle_suspend(acts, mode, req) {
                        return exit;
                    }
                }
            }
        }
    }

    /// Charge the value the last tick left on top of the running activation's
    /// stack against the value-size limit: a command's result, or what an
    /// inline instruction built — a concatenation, an append, a list. Every
    /// value a body keeps passes through there, so none over the limit
    /// outlives the instruction that built it.
    fn charge_built_value(&mut self, acts: &[Frame]) -> Option<Completion<Value>> {
        let limit = self.value_size_limit_value()?;
        let built = acts.last()?.stack.last()?;
        (built.measured_bytes(limit) > limit)
            .then(|| self.exceed_limit_inner(crate::LimitKind::ValueSize))
    }

    fn handle_suspend(
        &mut self,
        acts: &mut Vec<Frame>,
        mode: DriveMode,
        req: YieldReq,
    ) -> Option<RunExit> {
        match mode {
            // A coroutine `yield`/`yieldto` freezes `acts` in place (pc already
            // past the suspend point) and hands the request out to its resume.
            DriveMode::CoroDriver => {
                if let Some(message) = self.activation_stack_stale_message(acts, self.current_ns())
                {
                    // A freshly compiled try handler/finally can sit above an
                    // activation made stale by the command that selected it.
                    // Never park that mixed stack.
                    return self
                        .settle_stale_activation(acts, message)
                        .map(RunExit::Done);
                }
                Some(RunExit::Yielded(req))
            }
            // Defensive: the `yield` builtin's boundary check rejects a
            // top-level suspend (`cannot yield: C stack busy`) before here.
            DriveMode::Plain => self
                .unwind(acts, err("cannot yield: C stack busy"), false)
                .map(RunExit::Done),
        }
    }

    /// Reject a frame whose profile or compile service changed while it was
    /// live. Stored activations can have a PC and operand stack in the middle
    /// of a lowered command, so they cannot be safely recompiled like an
    /// unentered proc.
    /// `Ok(true)` means unwinding consumed the stale frame and the caller must
    /// continue its drive loop; an empty stack is returned as a completed run.
    fn unwind_stale_compilation_frame(&mut self, acts: &mut Vec<Frame>) -> Result<bool, RunExit> {
        let current_profile = self.profile_generation();
        let current_compiler = self.compiler_generation();
        if let Some(frame) = acts.last_mut()
            && (frame.profile_generation != current_profile
                || frame.compiler_generation != current_compiler)
            && frame.each_loop.is_some()
        {
            // The foreach/lmap driver contains no bytecode or profile-sensitive
            // parser state: list grouping is invariant and variable writes use
            // the VM's live semantics. Its reusable compiled body owns the
            // originating profile separately, so it is safe to advance the
            // driver itself and let the next body activation enforce freshness.
            frame.profile_generation = current_profile;
            frame.compiler_generation = current_compiler;
        }
        let stale_message = self.top_activation_stale_message(acts);
        if let Some(message) = stale_message {
            // This is a command-like failure at the current instruction
            // boundary. Route it through the ordinary settlement seam so an
            // enclosing inline `catch` observes it before the activation is
            // unwound.
            return match self.settle_completion(acts, err(message)) {
                Some(done) => Err(RunExit::Done(done)),
                None => Ok(true),
            };
        }
        Ok(false)
    }

    /// Validate every frozen activation before a coroutine is resumed or
    /// parked. A current handler/finally frame must not hide a stale ancestor.
    pub(crate) fn activation_stack_stale_message(
        &self,
        acts: &[Frame],
        current_namespace: &str,
    ) -> Option<&'static str> {
        let current_profile = self.profile_generation();
        let current_compiler = self.compiler_generation();
        acts.iter()
            .find_map(|frame| frame.stale_compilation_message(current_profile, current_compiler))
            .or_else(|| {
                acts.last()
                    .and_then(|frame| frame.namespace_stale_message(current_namespace))
            })
    }

    /// The single activation-boundary freshness query. Scanner-only drivers
    /// declare their exemption in `Frame::stale_compilation_message`; every
    /// execution, unwind, resume, and suspension boundary consults this owner.
    fn top_activation_stale_message(&self, acts: &[Frame]) -> Option<&'static str> {
        let current_profile = self.profile_generation();
        let current_compiler = self.compiler_generation();
        let current_namespace = self.current_ns();
        acts.last().and_then(|frame| {
            frame
                .stale_compilation_message(current_profile, current_compiler)
                .or_else(|| frame.namespace_stale_message(current_namespace))
        })
    }

    fn settle_stale_activation(
        &mut self,
        acts: &mut Vec<Frame>,
        message: &'static str,
    ) -> Option<Completion<Value>> {
        self.settle_completion(acts, err(message))
    }

    /// Reject a frozen coroutine through the ordinary settlement/unwind path.
    /// Plain drive mode turns any attempted yield during cleanup into another
    /// unwinding error, so a stale continuation can never become suspended
    /// again.
    pub(crate) fn unwind_stale_coroutine(
        &mut self,
        acts: &mut Vec<Frame>,
        message: &'static str,
    ) -> RunExit {
        match self.settle_stale_activation(acts, message) {
            Some(done) => RunExit::Done(done),
            None => self.drive(acts, DriveMode::Plain),
        }
    }

    /// Raise `c` at a resumed coroutine's suspend point, as if its `yield`
    /// had completed with it (a failed `coroinject` command): the coroutine's
    /// own catch ranges see it, and it keeps running, or suspends again,
    /// from there.
    pub(crate) fn raise_in_coroutine(
        &mut self,
        acts: &mut Vec<Frame>,
        c: Completion<Value>,
    ) -> RunExit {
        match self.settle_completion(acts, c) {
            Some(done) => RunExit::Done(done),
            None => self.drive(acts, DriveMode::CoroDriver),
        }
    }

    /// Tear down a deleted coroutine's frozen continuation without running it
    /// (no `finally` runs, as in C). Its call frames are destroyed, firing
    /// their locals' `unset` traces (coroutine-4.3), and a `package require`
    /// parked inside it is retired so its circular-dependency marker does not
    /// outlive it.
    pub(crate) fn retire_parked_coroutine(
        &mut self,
        acts: &mut [Frame],
        parked: &mut crate::interp::ParkedFlow,
    ) {
        self.swap_flow(parked);
        for frame in acts.iter_mut().rev() {
            if let Some(shift) = frame.level_restore.take() {
                self.leave_level(*shift);
            }
            if let Some(state) = frame.package.take() {
                crate::cmd_package::abandon_require(self, &state);
            }
            match frame.exit.take().map(|exit| *exit) {
                Some(CommandExit::Method(exit)) => {
                    self.while_rewinding(|vm| {
                        let _ = exit.settle(vm, err("coroutine deleted"));
                    });
                }
                Some(CommandExit::Source(exit)) => exit.restore(self),
                _ => {}
            }
        }
        self.finish_coroutine_flow();
        self.swap_flow(parked);
    }

    /// A completion is about to cross from a child activation into its parent.
    /// A stale parent owns the boundary, so replace even an OK/return completion
    /// with its provenance error before catch or loop settlement sees it.
    fn validate_unwind_boundary(&self, acts: &[Frame], c: Completion<Value>) -> Completion<Value> {
        self.top_activation_stale_message(acts).map_or(c, err)
    }

    /// Settle a frame's exceptional completion (`Tick::Return`): a live catch
    /// range in the faulting frame absorbs it first (C's catchStack; it defers
    /// internally when an inline loop is nested inside the range); then a
    /// `break`/`continue` *returned by a command* (`if {…} $z`, `eval break`)
    /// inside an inline loop body jumps to the loop's exit/continue point
    /// rather than unwinding out of the function (the inline `JUMP` only
    /// covers a *literal* break/continue — this mirrors C Tcl's loop exception
    /// ranges); anything still unhandled unwinds. `Some(done)` ends the drive.
    fn settle_completion(
        &mut self,
        acts: &mut Vec<Frame>,
        c: Completion<Value>,
    ) -> Option<Completion<Value>> {
        let frame = acts.last_mut().expect("activation stack is non-empty");
        let inline_catch = frame
            .catch
            .as_ref()
            .is_some_and(|ctx| ctx.compiled && !ctx.evaluates_word);
        let inline_try = frame.try_ctx.as_ref().is_some_and(|ctx| ctx.is_inlined());
        let loop_cancellation = if matches!(c.code, Code::Break | Code::Continue)
            && (inline_catch || inline_try || frame.catch_ranges.iter().any(|r| !r.in_handler))
        {
            self.poll_cancellation()
        } else {
            None
        };
        let canceled_loop = loop_cancellation.is_some();
        let c = loop_cancellation.unwrap_or(c);
        self.log_failed_command(acts.last(), &c);
        let skip_handlers = canceled_loop
            || (matches!(c.code, Code::Error | Code::Return | Code::Other(_))
                && self.skip_canceled_exception_handler());
        let frame = acts.last_mut().expect("activation stack is non-empty");
        let c = match self.absorb_catch_range(frame, c, skip_handlers) {
            Ok(()) => return None,
            Err(c) => c,
        };
        if !skip_handlers
            && matches!(c.code, Code::Break | Code::Continue)
            && Self::catch_loop_completion(frame, c.code)
        {
            return None;
        }
        self.unwind(acts, c, skip_handlers)
    }

    /// Log the commands around the substitution `instruction` failed in. In a
    /// statement evaluated directly they are levels of their own, which log
    /// after the command inside it logged; 8.4's `Tcl_ExprObj` keeps the error
    /// logged past them.
    fn log_direct_substitution(
        &mut self,
        asm: &FunctionAsm,
        instruction: &Instruction,
        message: &str,
    ) {
        if instruction.error_info_enclosing().is_empty() && instruction.expression_line == 0 {
            return;
        }
        if self
            .runtime_version()
            .keeps_expression_substitution_errors_logged()
        {
            self.mark_error_logged_through_frames();
            return;
        }
        let (text, line, enclosing) = asm.error_info(instruction);
        self.clear_error_logged();
        self.log_command_with_enclosing(
            &text,
            Value::string(text.as_str()),
            &enclosing,
            message,
            line,
        );
    }

    /// Log an error completion against the command `frame` just dispatched
    /// (C's `TclLogCommandInfo`).
    fn log_failed_command(&mut self, frame: Option<&Frame>, c: &Completion<Value>) {
        let mut fold_failure = false;
        let wide = self.runtime_version().emits_wide_instructions_only();
        let frame = frame.filter(|frame| frame.role != ActivationRole::AliasTarget);
        // Words that a command left to be called have no instruction.
        if c.code == Code::Error
            && !self.error_logged()
            && let Some(frame) = frame
            && frame.role == ActivationRole::Plain
            && frame.asm.instructions.is_empty()
            && let Some((words, line)) = &frame.body_invocation
        {
            self.log_command_info(words, &c.result.to_str(), *line);
        }
        if c.code == Code::Error
            && let Some((text, line, context, enclosing)) = frame.and_then(|frame| {
                frame
                    .asm
                    .instructions
                    .get(frame.pc.saturating_sub(1))
                    .map(|instruction| {
                        if instruction.error_origin == tcl_bytecode::ErrorOrigin::ConstantFold {
                            fold_failure = true;
                        }
                        let (source_text, line, enclosing) = frame.asm.error_info(instruction);
                        let text = match instruction.error_stack_context.as_ref() {
                            Some(ErrorStackContext::CommandResult {
                                error_info_command, ..
                            }) => error_info_command.clone(),
                            None => source_text,
                        };
                        let context = Self::inner_context(
                            instruction,
                            &frame.failed_operands,
                            c,
                            &text,
                            wide,
                        );
                        (text, line, context, enclosing)
                    })
            })
        {
            let message = c.result.to_str().to_string();
            // C reports a constant subexpression's error as its compile-time
            // fold's failure, whose errorInfo already holds the message.
            if fold_failure {
                self.seed_error_info_if_unset(&message);
            }
            self.log_command_with_enclosing(&text, context, &enclosing, &message, line);
        }
    }

    /// How the release finds the array `base` of the element `instruction`
    /// names: by its slot where a script compiled in a procedure's frame names
    /// a compiled local of it.
    fn element_lookup(&self, instruction: &Instruction, base: &str) -> VarLookup {
        if instruction.evaluation == CommandEvaluation::Compiled {
            self.compiled_variable_lookup(base)
        } else {
            VarLookup::Name
        }
    }

    /// C's TIP 348 `INNER` context for `instruction` failing with `c`
    /// (`TclGetInnerContext`): its name and the stack operands it consumed,
    /// a constant fold's `syntax` failure, or the command's text where the
    /// release evaluates the command without compiling it.
    fn inner_context(
        instruction: &Instruction,
        operands: &[Value],
        c: &Completion<Value>,
        text: &str,
        wide: bool,
    ) -> Value {
        if instruction.evaluation == tcl_runtime_api::CommandEvaluation::Direct {
            return Value::string(text);
        }
        if instruction.error_origin == tcl_bytecode::ErrorOrigin::ConstantFold {
            let error_code = crate::command::opt_get(&c.options, "-errorcode")
                .unwrap_or_else(|| Value::string("NONE"));
            let options = Value::list(vec![
                Value::string("-code"),
                Value::int(1),
                Value::string("-level"),
                Value::int(0),
                Value::string("-errorcode"),
                error_code,
                Value::string("-errorinfo"),
                c.result.clone(),
                Value::string("-errorline"),
                Value::int(1),
            ]);
            return Value::list(vec![Value::string("syntax"), c.result.clone(), options]);
        }
        let mut words = vec![Value::string(release_mnemonic(instruction.op, wide))];
        let taken = inner_operand_count(instruction.op);
        if matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)
            || (taken > 0 && operands.len() == taken)
        {
            words.extend_from_slice(operands);
        }
        Value::list(words)
    }

    /// The TIP 348 `INNER` context of an invoke that failed with `words`: the
    /// instruction and its words, or the command's text where the release
    /// evaluates the command without compiling it.
    fn invoke_inner_context(
        instruction: &Instruction,
        words: Vec<Value>,
        text: &str,
        wide: bool,
    ) -> Value {
        if instruction.evaluation == tcl_runtime_api::CommandEvaluation::Direct {
            return Value::string(text);
        }
        if let Some(compiled) = compiled_error_context(&words, text) {
            return compiled;
        }
        let mut context = Vec::with_capacity(words.len() + 1);
        context.push(Value::string(release_mnemonic(instruction.op, wide)));
        context.extend(words);
        Value::list(context)
    }

    /// If the instruction that just produced a `break`/`continue` completion is
    /// inside an inline loop body (per `FunctionAsm::loop_targets`), redirect the
    /// frame's `pc` to the loop's break / continue target and return `true`;
    /// otherwise return `false` (the completion keeps unwinding). The stack is at
    /// a statement boundary here (the failing command consumed its args and
    /// pushed no result), matching what the loop-end / header expects.
    fn catch_loop_completion(f: &mut Frame, code: Code) -> bool {
        let idx = f.pc.saturating_sub(1);
        let Some(&(brk, cont)) = f.asm.loop_targets.get(&idx) else {
            return false;
        };
        let target = if code == Code::Break { brk } else { cont };
        let Some(off) = target else {
            return false; // no target (e.g. a for-step continue) → propagate
        };
        let Some(&tidx) = f.off2idx.get(&off) else {
            return false;
        };
        f.pc = tidx;
        true
    }

    /// As an error unwinds out of activation `act`, synthesise the `errorInfo`
    /// body frames for every inlined command body (`FunctionAsm::error_regions`)
    /// covering the failing instruction — the compiled analogue of C's
    /// per-command `CmdFrame`. Innermost region first (a deeper region has the
    /// larger start): each appends its `("LABEL" body line N)` frame — the
    /// failing command's line made body-relative — then its enclosing command's
    /// `invoked from within "…"` frame, whose line then drives the next-outer
    /// frame (an enclosing region, or this activation's proc frame).
    fn apply_error_regions(&mut self, act: &Frame) {
        let failing = act.asm.instructions.get(act.pc.saturating_sub(1));
        // Each appends its body frame then its enclosing command's `invoked from
        // within` frame, whose line drives the next-outer frame.
        for r in crate::cmd_frames::separate_evaluations(&act.asm, failing, act.part_of_procedure) {
            let body_line = self
                .error_line()
                .saturating_add(act.asm.body_base_line.max(1) - 1)
                .saturating_sub(r.line_base)
                .max(1);
            match &r.frame {
                ErrorRegionFrame::Body(label) => self.append_body_frame_line(label, body_line),
                ErrorRegionFrame::Line(text) => {
                    self.append_frame_text(&format!("{text} line {body_line}"));
                }
                ErrorRegionFrame::Fixed(text) => self.append_frame_text(text),
                ErrorRegionFrame::None => self.clear_error_logged(),
            }
            // C evaluates the body as a script of its own, so the enclosing
            // command is a logged command in the error stack too.
            self.log_command_info(&r.cmd_text, "", act.asm.body_line(r.cmd_line));
        }
    }

    /// Unwind one or more activations with completion `c`. Returns `Some` when
    /// the whole `run` is finished, `None` when a parent activation resumed.
    /// Offer an exceptional completion to `f`'s innermost live catch range
    /// (C's `TclGetExceptionRangeForPc(catchOnly)` at the faulting pc).
    /// `Ok(())` means the range absorbed it: the operand/foreach/expand stacks
    /// are trimmed to the range's depths, the digested completion is recorded
    /// for the epilogue's `PUSH_RESULT`/`PUSH_RETURN_CODE`/`PUSH_RETURN_OPTS`,
    /// and `pc` moves to the handler. `Err(c)` gives the completion back:
    /// no live range, an uncatchable `exit`, or a `break`/`continue` whose
    /// inline loop is nested *inside* the range (the loop's redirect wins, as
    /// C picks the smallest enclosing exception range).
    fn absorb_catch_range(
        &mut self,
        f: &mut Frame,
        c: Completion<Value>,
        skip_handlers: bool,
    ) -> Result<(), Completion<Value>> {
        if self.exit_pending() || self.cancellation_is_unwinding() {
            return Err(c);
        }
        // Innermost range not already in its handler (an exception inside a
        // handler belongs to the *enclosing* range, per C's pc containment).
        let eval = if skip_handlers {
            let Some(region) = f.inlined_eval_region() else {
                return Err(c);
            };
            Some(region)
        } else {
            None
        };
        let Some(pos) = f.catch_ranges.iter().rposition(|range| {
            !range.in_handler
                && eval.is_none_or(|region| {
                    f.asm.instructions[range.begin_idx]
                        .source_span
                        .is_some_and(|span| span.start() < region.start || span.end() > region.end)
                })
        }) else {
            return Err(c);
        };
        if matches!(c.code, Code::Break | Code::Continue) {
            // The faulting instruction sits in an inline loop body iff
            // `loop_targets` has it; the catch range is *inner* to that loop
            // iff its `BEGIN_CATCH4` sits in the same body (same target
            // pair). Otherwise the loop is the smaller range — defer to
            // `catch_loop_completion`.
            let fault = f.pc.wrapping_sub(1);
            if let Some(pair) = f.asm.loop_targets.get(&fault) {
                let begin = f.catch_ranges[pos].begin_idx;
                if f.asm.loop_targets.get(&begin) != Some(pair) {
                    return Err(c);
                }
            }
        }
        // Ranges nested above the firing one belong to abandoned constructs —
        // their `END_CATCH`s are skipped by the handler jump — so drop them;
        // the firing range itself stays (armed) for its own `END_CATCH`.
        f.catch_ranges.truncate(pos + 1);
        let range = f.catch_ranges.last_mut().expect("pos is in bounds");
        range.in_handler = true;
        let (target_idx, stack_len, foreach_len, expand_len) = (
            range.target_idx,
            range.stack_len,
            range.foreach_len,
            range.expand_len,
        );
        f.stack.truncate(stack_len);
        f.foreach_stack.truncate(foreach_len);
        f.expand_markers.truncate(expand_len);
        f.pc = target_idx;
        let options = self.digest_catch_options(&c);
        let caught = CaughtState {
            result: c.result,
            code: c.code,
            options,
        };
        if let Some(range) = f.catch_ranges.last_mut() {
            range.caught = Some(caught);
        }
        Ok(())
    }

    /// The completion absorbed by the innermost live catch range, which is the
    /// one whose epilogue is running (the reads precede the paired `END_CATCH`).
    /// `None` when no range fired — the fall-through path, an OK completion.
    fn innermost_caught(f: &Frame) -> Option<&CaughtState> {
        f.catch_ranges.last().and_then(|r| r.caught.as_ref())
    }

    /// Add the error frames owned by one completed activation before its proc
    /// boundary is unwound. Keeping this here gives compiled `eval`/`uplevel`
    /// bodies the same single error-context path as every other activation.
    fn apply_activation_error_context(&mut self, act: &Frame, acts: &[Frame], message: &str) {
        self.apply_error_regions(act);
        if act.role == ActivationRole::TailcallReplacement {
            self.clear_error_logged();
        } else if let Some(label) = act.body_label {
            self.append_body_frame(label);
        } else {
            if self.error_line_logged() && act.script_line_base > 0 {
                let base = code_holder(acts).map_or(act.script_line_base, |holder| {
                    holder.asm.body_line(act.script_line_base + 1) - 1
                });
                self.set_error_line(self.error_line() + base);
            }
            // A command substitution's script in a directly evaluated
            // statement is logged again by the commands enclosing it.
            if act.is_script
                && act.cleanup_proc.is_none()
                && act.dict_body.is_none()
                && let Some((_, _, enclosing)) = acts.last().and_then(Self::current_command_text)
            {
                self.log_enclosing_commands(&enclosing, "", message);
            }
            return;
        }
        if let Some((cmd, line)) = &act.body_invocation {
            self.log_command_info(cmd, message, *line);
            // The entered replacement and the original procedure call are
            // separate Tcl command frames, even though tailcall removed the
            // procedure activation between them.
            self.clear_error_logged();
        }
        if let Some((cmd, line, enclosing)) = acts.last().and_then(Self::current_command_text) {
            self.log_command_with_enclosing(
                &cmd,
                Value::string(cmd.as_str()),
                &enclosing,
                message,
                line,
            );
        }
    }

    /// The command `errorInfo` names for the instruction `frame` last ran,
    /// and the commands logged after it.
    fn current_command_text(frame: &Frame) -> Option<LoggedCommand> {
        frame
            .asm
            .instructions
            .get(frame.pc.saturating_sub(1))
            .map(|instruction| frame.asm.error_info(instruction))
    }

    /// Log an instruction's command and, when that logs it, the commands
    /// enclosing it ([`Self::log_enclosing_commands`]).
    fn log_command_with_enclosing(
        &mut self,
        text: &str,
        context: Value,
        enclosing: &[(String, u32)],
        message: &str,
        line: u32,
    ) {
        // An instruction outside any command (a condition word's runtime
        // substitution) names none: C never logs an empty command.
        if self.error_logged() || text.is_empty() {
            return;
        }
        self.log_command_info_with_context(text, context, message, line);
        self.log_enclosing_commands(enclosing, text, message);
    }

    /// A compiled `catch` evaluating its script word inside its catch range:
    /// C logs the `catch` command as an error leaves the script, before
    /// catching it.
    fn log_compiled_catch(&mut self, acts: &[Frame], c: &Completion<Value>) {
        if c.code == Code::Error
            && let Some((text, line, enclosing)) = acts.last().and_then(Self::current_command_text)
        {
            let message = c.result.to_str().to_string();
            self.clear_error_logged();
            self.log_command_with_enclosing(
                &text,
                Value::string(text.as_str()),
                &enclosing,
                &message,
                line,
            );
        }
    }

    /// Log the commands enclosing a directly evaluated substitution, as each
    /// of C's nested `TclEvalEx` calls logs its own as the error leaves it,
    /// after `logged`, the command just logged.
    fn log_enclosing_commands(&mut self, enclosing: &[(String, u32)], logged: &str, message: &str) {
        let mut previous = logged;
        for (text, line) in enclosing {
            if text != previous {
                self.clear_error_logged();
                self.log_command_info(text, message, *line);
            }
            previous = text;
        }
    }

    /// Settle the [`CommandExit`] of the procedure `act` that completed with
    /// `c`, or pass it to the command that replaces the procedure.
    fn leave_method(
        &mut self,
        act: &mut Frame,
        acts: &[Frame],
        replaced: bool,
        c: Completion<Value>,
    ) -> Completion<Value> {
        let Some(exit) = act.exit.take() else {
            return c;
        };
        if replaced {
            act.exit = exit.pass_on(self);
            return c;
        }
        let failed = c.code == Code::Error;
        let c = exit.settle(self, c);
        if !failed {
            self.log_failed_command(acts.last(), &c);
        }
        c
    }

    /// Hand `c` to the control command that evaluated the script it completes,
    /// or give it back where there is none.
    fn deliver_to_control(
        &mut self,
        acts: &mut [Frame],
        c: Completion<Value>,
    ) -> Option<Completion<Value>> {
        let Some(state) = acts.last_mut().and_then(|p| p.control.as_deref_mut()) else {
            return Some(c);
        };
        if c.code == Code::Error && !matches!(state.0, crate::cmd_control::Control::Word(_)) {
            self.clear_error_logged();
        }
        state.1 = Some(c);
        None
    }

    fn unwind(
        &mut self,
        acts: &mut Vec<Frame>,
        mut c: Completion<Value>,
        mut skip_handlers: bool,
    ) -> Option<Completion<Value>> {
        // Every direct exceptional hand-off must validate the activation that
        // is about to consume it before that activation is popped. Most ticks
        // are already checked by `drive_loop`, but a synchronous tailcall
        // target can change the compiler and return a non-OK completion from
        // inside `run_tailcall`. Letting that completion enter the pop loop
        // first would discard the stale parent before the ordinary child-to-
        // parent boundary check could see it.
        c = self.validate_unwind_boundary(acts, c);
        loop {
            let mut act = acts.pop().expect("unwinding a non-empty stack");
            // Ordinary cancellation abandons this whole bytecode unit, even
            // when the VM represents inline bodies as separate activations.
            skip_handlers =
                skip_handlers && act.shares_exception_unit() && act.inlined_eval_region().is_none();
            if skip_handlers {
                act.catch = None;
                act.try_ctx = None;
            }
            // The clean prefix of a partly-malformed body has now run: raise
            // the parse error C raises after it (#1603).  This happens *first*,
            // before any of the completion processing below, so the deferred
            // error is an error for all of it — error-context frames, the proc
            // boundary and leave traces each see code 1 rather than the
            // prefix's `ok`, and `-errorinfo` is built the same way it is for a
            // runtime error in the same position.  An earlier command's own
            // completion wins, exactly as in `catch`/`try`.
            if c.code == Code::Ok
                && let Some(tail) = act.fatal_tail.take()
            {
                self.pending.body_compile_failed = act.is_proc && tail.compile_info.is_some();
                c = self.raise_fatal_tail(tail);
            }
            // Back at the caller's level before its command is logged, so
            // TIP 348 records the redirect's `UP` once, for the commands that
            // ran at the target level.
            if let Some(shift) = act.level_restore.take() {
                self.leave_level(*shift);
            }
            // An error unwinding through an inlined command body (`eval {…}`)
            // adds the body frames the uncompiled command would, before this
            // activation's own proc frame (innermost first) — the compiled
            // analogue of C's `CmdFrame` trace.
            if c.code == Code::Error {
                let message = c.result.to_str().to_string();
                self.apply_activation_error_context(&act, acts, &message);
            }
            let mut scheduled_tailcall = None;
            if act.is_proc {
                scheduled_tailcall = self.unwind_proc_frame(&mut act, acts, &mut c);
                c = self.leave_method(&mut act, acts, scheduled_tailcall.is_some(), c);
            } else if let Some(previous) = act.replay_namespace_restore.take() {
                self.leave_replay_namespace(previous);
            }
            // `catch`, `try` and `package require` still have command-owned
            // completion work below: catch absorbs its body's completion, while
            // try and package require may advance through several phase
            // activations. Their execution-trace leave contexts therefore
            // settle only after that work is complete. Every other activation
            // settles here, preserving the established proc-boundary and
            // apply-cleanup ordering.
            let defer_exec_leave = act.has_completion_work();
            if !defer_exec_leave && !act.exec_leave.is_empty() {
                c = self.settle_frame_exec_leaves(&mut act, acts, c);
            }
            self.pending.leaving_error_info = crate::interp::LeavingErrorInfo::Current;
            // `apply`'s temporary lambda proc is torn down here, once its script
            // activation completes — on every completion code, matching a
            // nested-drive `cmd_apply`'s unconditional `vm.take_command` after
            // `eval_source` returns.
            if let Some(name) = act.cleanup_proc.take() {
                self.take_command_unchecked(&name);
            }
            // A `tailcall` an `uplevel`ed body scheduled on this procedure
            // runs in its place, its result delivered as the procedure's.
            if let Some((namespace, words)) = scheduled_tailcall {
                let mut replacement = self.scheduled_tailcall_frame(namespace, words);
                replacement.exit = act.exit.take();
                acts.push(replacement);
                return None;
            }
            // A `catch` activation absorbs the body's completion of *any* code:
            // its epilogue binds the result / options variables and yields the
            // status code as an integer, delivered to the parent as this `catch`
            // command's result (`exit` stays uncatchable — `finish_catch` passes
            // it straight through).
            if let Some(ctx) = act.catch.take() {
                c = self.settle_catch_body(acts, *ctx, c);
            }
            // A try or package phase pushes its next phase here, directly —
            // `act` itself is already gone, unlike `each_loop`'s
            // parent-stays-put pattern.
            match self.advance_phased_command(&mut act, acts, c) {
                std::ops::ControlFlow::Break(next) => {
                    acts.push(next);
                    return None;
                }
                std::ops::ControlFlow::Continue(done) => c = done,
            }
            // Settle a traced catch only after its body completion has been
            // absorbed into catch's successful integer result. A traced try
            // reaches here only for its final delivered phase; intermediate
            // phases transferred these contexts above. A leave-trace failure
            // now escapes the completed control command instead of being
            // caught or handled by that same command.
            if defer_exec_leave && !act.exec_leave.is_empty() {
                c = self.settle_frame_exec_leaves(&mut act, acts, c);
            }
            // Crossing an activation boundary is itself a provenance
            // consumption point. In particular, a freshly compiled computed-
            // head try handler/finally must not return through a proc made stale
            // by the try body. The replacement error then follows the parent's
            // ordinary catch-range and loop settlement below.
            c = self.validate_unwind_boundary(acts, c);
            // A subst activation's `[…]` child (`act`) just completed: fold its
            // result into the enclosing subst frame's scan by subst rules (see
            // [`Vm::fold_subst_bracket`]). `Resume` re-ticks the subst frame;
            // `Unwind` drops it and keeps unwinding (a `break`'s output / an error).
            if acts.last().is_some_and(|p| p.subst.is_some()) {
                let parent = acts.last_mut().expect("subst parent present");
                match Self::fold_subst_bracket(parent, c) {
                    SubstFold::Resume => return None,
                    SubstFold::Unwind(nc) => {
                        c = nc;
                        continue;
                    }
                }
            }
            // A control command takes every completion of its condition or
            // body. Leaving the script is a frame boundary for the trace.
            c = self.deliver_to_control(acts, c)?;
            // An `each_loop` (`foreach`/`lmap` runtime-fallback) activation's body
            // child (`act`) just completed: fold its result into the enclosing
            // loop's iteration state — this is what makes a
            // value-consumed `lmap`, e.g. `set r [lmap x {1 2} { yield $x }]`,
            // yieldable. `Resume` re-ticks the loop frame for the next iteration
            // (or its final result, once exhausted); `Unwind` drops it and keeps
            // unwinding (an error, or an uncaught `return`).
            if acts.last().is_some_and(|p| p.each_loop.is_some()) {
                let parent = acts.last_mut().expect("each_loop parent present");
                match self.fold_each_loop_body(parent, c) {
                    EachLoopFold::Resume => return None,
                    EachLoopFold::Unwind(nc) => {
                        c = nc;
                        continue;
                    }
                }
            }
            match acts.last_mut() {
                None if matches!(act.role, ActivationRole::TopLevel { .. }) && !c.code.is_ok() => {
                    return Some(self.settle_top_level_activation(&act, c));
                }
                None => return Some(c),
                Some(parent) => {
                    if c.code.is_ok() {
                        parent.last_options = c.options;
                        parent.stack.push(c.result);
                        return None;
                    }
                    match self.settle_parent_exception(parent, c, skip_handlers) {
                        Ok(()) => return None,
                        Err(back) => c = back,
                    }
                }
            }
        }
    }

    /// Give an exceptional command completion to the caller's catch range
    /// first, then to the enclosing loop for break or continue.
    fn settle_parent_exception(
        &mut self,
        parent: &mut Frame,
        c: Completion<Value>,
        skip_handlers: bool,
    ) -> Result<(), Completion<Value>> {
        let Err(c) = self.absorb_catch_range(parent, c, skip_handlers) else {
            return Ok(());
        };
        if !skip_handlers
            && !self.cancellation_is_unwinding()
            && matches!(c.code, Code::Break | Code::Continue)
            && Self::catch_loop_completion(parent, c.code)
        {
            return Ok(());
        }
        Err(c)
    }

    fn settle_catch_body(
        &mut self,
        acts: &[Frame],
        ctx: CatchCtx,
        mut c: Completion<Value>,
    ) -> Completion<Value> {
        if ctx.compiled && !c.code.is_ok() && self.cancellation_is_unwinding() {
            return c;
        }
        if c.code == Code::Ok
            && let Some(tail) = ctx.fatal_tail
        {
            c = self.raise_fatal_tail(tail);
        }
        if ctx.evaluates_word {
            self.log_compiled_catch(acts, &c);
        }
        self.finish_catch(c, ctx.resvar.as_ref(), ctx.optvar.as_ref())
    }

    /// A try-phase or package activation `act` just completed with `c`: break
    /// with the activation for the command's next phase (carrying its trace
    /// contexts), or continue with the whole command's completion, which then
    /// unwinds exactly as for any other completed activation. Any other
    /// activation's completion passes through.
    fn advance_phased_command(
        &mut self,
        act: &mut Frame,
        acts: &[Frame],
        mut c: Completion<Value>,
    ) -> std::ops::ControlFlow<Frame, Completion<Value>> {
        // `advance_try` decides whether another `try` phase (handler or
        // `finally`) follows.
        if let Some(mut ctx) = act.try_ctx.take() {
            if c.code == Code::Ok
                && let Some(tail) = ctx.fatal_tail.take()
            {
                c = self.raise_fatal_tail(tail);
            }
            match crate::cmd_try::advance_try(self, *ctx, c) {
                crate::cmd_try::TryOutcome::Push(req) => {
                    let mut next = Frame::new_try(*req, Value::empty());
                    next.exec_leave.append(&mut act.exec_leave);
                    return std::ops::ControlFlow::Break(next);
                }
                crate::cmd_try::TryOutcome::Deliver(fc) => c = fc,
            }
        }
        // A require runs its loader after its `package unknown` callback. A
        // failed require is the parent's failed command, which no inner frame
        // has logged.
        if let Some(state) = act.package.take() {
            match crate::cmd_package::finish_phase(self, *state, c) {
                crate::cmd_package::RequireStep::Run(req) => {
                    let mut next = self.package_frame(*req);
                    next.exec_leave.append(&mut act.exec_leave);
                    return std::ops::ControlFlow::Break(next);
                }
                crate::cmd_package::RequireStep::Done(done) => {
                    c = done;
                    self.log_failed_command(acts.last(), &c);
                }
            }
        }
        // An each-loop still in progress failed in its own work, not its body.
        if act.each_loop.is_some() {
            self.log_failed_command(acts.last(), &c);
        }
        if let Some(write_back) = act.dict_body.take() {
            c = write_back.settle(self, c);
            self.log_failed_command(acts.last(), &c);
        }
        if let Some(exit) = act.exit.take() {
            let substitution = matches!(*exit, CommandExit::Substitution(_));
            let located = matches!(*exit, CommandExit::Substitution(Some(_)));
            c = exit.settle(self, c);
            if located
                && c.code == Code::Error
                && let Some(holder) = code_holder(acts)
            {
                self.set_error_line(holder.asm.body_line(self.error_line()));
            }
            if substitution
                && c.code == Code::Error
                && let Some(frame) = acts.last()
                && let Some(instruction) = frame.asm.instructions.get(frame.pc.saturating_sub(1))
                && matches!(instruction.op, Op::PUSH1 | Op::PUSH4)
            {
                self.log_direct_substitution(&frame.asm, instruction, &c.result.to_str());
            }
            self.log_failed_command(acts.last(), &c);
        }
        std::ops::ControlFlow::Continue(c)
    }

    /// Unwind one proc activation `act`: on error add its `(procedure "name" line
    /// N)` errorInfo frame, pop the call-frame + namespace, apply
    /// `TclUpdateReturnInfo` (a proc boundary decrements a carried `-code`/`-level`
    /// return), and on error log the caller's `invoked from
    /// within "…"` frame. Mutates `c` in place. Split out of [`Vm::unwind`].
    fn unwind_proc_frame(
        &mut self,
        act: &mut Frame,
        acts: &[Frame],
        c: &mut Completion<Value>,
    ) -> Option<(String, Vec<Value>)> {
        let call_words = self.frame_argv(self.current_level()).unwrap_or_default();
        // C's `InterpProcNR2` proc epilogue (`tclProc.c:1864`): a proc body that
        // reaches its boundary with a bare `break`/`continue` — i.e. a
        // `break`/`continue` or `return -level 0 -code break` that produced
        // `TCL_BREAK`/`TCL_CONTINUE` directly, *not* a `return -code break` that
        // the level-decrement below turns into break — is transformed into the
        // error `invoked "break" outside of a loop` with errorcode
        // `TCL RESULT UNEXPECTED`.  Done before the `(procedure …)` frame is
        // appended so the error is logged with the proc's trace, exactly as C's
        // `errorProc` does after the transform.
        if matches!(c.code, Code::Break | Code::Continue) {
            let word = if c.code == Code::Break {
                "break"
            } else {
                "continue"
            };
            let carried = crate::command::carried_options(&c.options);
            let message = format!("invoked \"{word}\" outside of a loop");
            *c = if self.runtime_version().has_unexpected_result_error_codes() {
                crate::command::err_with_code(message, "TCL RESULT UNEXPECTED")
            } else {
                err(message)
            };
            // 8.5 resets the result, and its options with it.
            if self.runtime_version() >= tcl_dialect::TclVersion::V8_6 && !carried.is_empty() {
                let code = crate::command::opt_get(&c.options, "-errorcode")
                    .unwrap_or_else(|| Value::string("NONE"));
                c.options = crate::command::with_carried(
                    carried,
                    &crate::command::options_dict(Code::Error, 0, &[("-errorcode", code)]),
                );
            }
            self.seed_error_info(format!("invoked \"{word}\" outside of a loop"));
        }
        let mut lambda_call = None;
        if c.code == Code::Error
            && let Some(name) = self.current_proc_name()
        {
            let n = self.error_line().max(1);
            if std::mem::take(&mut self.pending.body_compile_failed) {
                // C names the procedure by the word that invoked it.
                let invoked = call_words
                    .first()
                    .map_or_else(|| name.clone(), |word| word.to_str().to_string());
                self.append_compile_body_frame(&invoked, n);
            } else {
                match self.current_lambda_term() {
                    Some((lambda, key)) => {
                        self.append_lambda_frame(&lambda.to_str(), n);
                        lambda_call = Some(key);
                    }
                    None if act.exit.is_some() => {
                        let text = crate::cmd_oo::method_frame_text(self);
                        self.append_frame_text(&format!("{text} line {n}"));
                    }
                    // C names the procedure by the word that invoked it.
                    None => match call_words.first() {
                        Some(invoked) => self.append_proc_frame(&invoked.to_str(), n),
                        None => self.append_proc_frame(&name, n),
                    },
                }
            }
        }
        let scheduled_tailcall = self.current_frame_tailcall().and_then(Option::take);
        if scheduled_tailcall.is_some() {
            self.retire_tailcall_command_frame(act);
        }
        self.pop_call_frame();
        self.pop_ns();
        if let Some(CommandExit::Method(exit)) = act.exit.as_deref_mut() {
            exit.leave_callee(self);
        }
        if c.code == Code::Return {
            self.update_return_info(c);
        }
        if c.code == Code::Error {
            let message = c.result.to_str().to_string();
            // A tailcall's replacement logs its own words first; an `apply`
            // lambda's are on its wrapper activation.
            let entered = act.body_invocation.as_ref().or_else(|| {
                lambda_call.as_ref()?;
                acts.iter()
                    .rev()
                    .take_while(|parent| parent.cleanup_proc.is_some())
                    .find_map(|parent| parent.body_invocation.as_ref())
            });
            if let Some((cmd, line)) = entered {
                self.log_command_info(cmd, &message, *line);
                self.clear_error_logged();
            }
            let invoked = call_words.get(act.handler_words..).unwrap_or(&call_words);
            self.log_procedure_invocation(acts, lambda_call.as_deref(), invoked, &message);
        }
        scheduled_tailcall.filter(|_| c.code == Code::Ok)
    }

    /// Settle a completion leaving a command run with no command active, as
    /// C's `TclEvalEx` does at `numLevels == 0`: a `return` is settled, any
    /// other code but `ok` or `error` becomes an error
    /// (`ProcessUnexpectedResult`), and an error not yet logged logs the
    /// command.
    fn settle_top_level_activation(
        &mut self,
        act: &Frame,
        mut c: Completion<Value>,
    ) -> Completion<Value> {
        // From 8.5 a `return` carrying `-errorinfo` logged its error as it
        // ran (`TclProcessReturn`), so the trace names no command here.
        let logged_by_return = c.code == Code::Return
            && self.runtime_version().has_return_options_dictionary()
            && crate::command::opt_get(&c.options, "-errorinfo").is_some();
        if c.code == Code::Return {
            self.update_return_info(&mut c);
        }
        if c.code == Code::Error && logged_by_return {
            self.mark_error_logged();
        }
        if !matches!(c.code, Code::Ok | Code::Error) {
            c = self.unexpected_result(c.code);
        }
        // A script evaluated directly names the outermost command it was
        // running, whichever command within it raised the code.
        let outermost = match act.role {
            ActivationRole::TopLevel { direct: true } => self
                .script_command()
                .map(|(text, line)| (text, line, Vec::new())),
            _ => None,
        };
        if c.code == Code::Error
            && !self.error_logged()
            && let Some((text, line, enclosing)) =
                outermost.or_else(|| Self::current_command_text(act))
        {
            let message = c.result.to_str().to_string();
            self.log_command_with_enclosing(
                &text,
                Value::string(text.as_str()),
                &enclosing,
                &message,
                line,
            );
        }
        c
    }

    /// The error C's `ProcessUnexpectedResult` makes of a completion code a
    /// context cannot take.
    pub(crate) fn unexpected_result(&mut self, code: Code) -> Completion<Value> {
        let message = tcl_cmd_core::error::unexpected_result_message(code.as_int());
        if self.runtime_version().has_unexpected_result_error_codes() {
            crate::command::err_with_code(
                message,
                &format!("TCL UNEXPECTED_RESULT_CODE {}", code.as_int()),
            )
        } else {
            err(message)
        }
    }

    /// C's `TclUpdateReturnInfo`, run where a `return` completion reaches a
    /// procedure boundary or the end of a sourced file.
    pub(crate) fn update_return_info(&mut self, c: &mut Completion<Value>) {
        // While the carried return level stays positive the TCL_RETURN keeps
        // unwinding one proc level at a time; when it reaches 0 the carried
        // `-code` takes effect. `Code::from_int` (never a 0..=4-only map):
        // `return -code N` for a non-standard N must surface `Code::Other(N)`,
        // not collapse to `Ok` (coroutine-2.4).
        let level = crate::command::opt_get(&c.options, "-level")
            .and_then(|v| v.as_int().ok())
            .unwrap_or(1);
        if level > 1 {
            c.options = crate::command::with_return_level(&c.options, level - 1);
        } else {
            let code = crate::command::opt_get(&c.options, "-code")
                .and_then(|v| v.as_int().ok())
                .and_then(|n| i32::try_from(n).ok())
                .map_or(Code::Ok, Code::from_int);
            // C's `TclUpdateReturnInfo` resets the carried options once
            // the level is spent: a `-code return` reaching its level is a
            // plain `return` (`-code 0 -level 1`) one level further out,
            // which the next procedure boundary absorbs.
            c.options = if code == Code::Return {
                crate::command::with_return_option(
                    &crate::command::with_return_level(&c.options, 1),
                    "-code",
                    Value::int(0),
                )
            } else {
                crate::command::with_return_level(&c.options, 0)
            };
            c.code = code;
            if code == Code::Error {
                // A carried `-errorinfo` suppresses the `return` command's
                // own frame, but the call site that receives the settled
                // error must still be appended.
                self.clear_error_logged();
            }
        }
    }

    /// Log the command that invoked a procedure an error unwound out of: the
    /// parent's command, or for an `apply` lambda (`lambda_key`, its internal
    /// procedure) the command that ran `apply`.
    fn log_procedure_invocation(
        &mut self,
        acts: &[Frame],
        lambda_key: Option<&str>,
        call_words: &[Value],
        message: &str,
    ) {
        self.note_leaving_error_info();
        // A lambda runs through `apply`'s internal call script, which is
        // transparent: the command C logs is the one that ran `apply`, or the
        // `apply` invocation itself when only an internal launcher (a
        // coroutine's) called the lambda's procedure by its private name.
        let invoker = if lambda_key.is_some() {
            acts.iter()
                .rev()
                .find(|parent| parent.cleanup_proc.is_none())
        } else {
            acts.last()
        };
        if invoker.is_some_and(|parent| parent.role == ActivationRole::AliasTarget) {
            return;
        }
        let (logged, enclosing) = match invoker.and_then(Self::current_command_text) {
            Some((text, line, enclosing)) => (Some((text, line)), enclosing),
            None => (None, Vec::new()),
        };
        let invocation = || Value::list(call_words.to_vec()).to_str().to_string();
        let fresh = !self.error_logged();
        let wide = self.runtime_version().emits_wide_instructions_only();
        match (logged, lambda_key) {
            (Some((cmd, line)), Some(key))
                if cmd
                    .split_whitespace()
                    .next()
                    .is_some_and(|head| head.trim_start_matches("::") == key) =>
            {
                self.log_command_info(&invocation(), message, line);
            }
            (Some((cmd, line)), _) => {
                let context = invoker
                    .and_then(|parent| parent.asm.instructions.get(parent.pc.saturating_sub(1)))
                    .filter(|instruction| {
                        matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)
                    })
                    .map_or_else(
                        || Value::string(cmd.as_str()),
                        |instruction| {
                            Self::invoke_inner_context(instruction, call_words.to_vec(), &cmd, wide)
                        },
                    );
                self.log_command_info_with_context(&cmd, context, message, line);
            }
            (None, Some(_)) => self.log_command_info(&invocation(), message, 0),
            (None, None) => {}
        }
        if fresh {
            self.log_enclosing_commands(&enclosing, "", message);
        }
    }

    /// Fold a subst `[…]` bracket body's completion into the parent subst frame's
    /// scan, per C's per-bracket `subst` rules (subst-8.x/10.x): `Ok`/`Return`/any
    /// other code appends the value and `continue` drops it (both `Resume` the
    /// scan — the caller re-ticks the subst frame); a `break` finalises the result
    /// with the output accumulated so far and an error propagates (both `Unwind`,
    /// dropping the subst frame). The scan state is cleared on `Unwind` so the
    /// dropped frame delivers its `ok`/error result normally.
    fn fold_subst_bracket(parent: &mut Frame, c: Completion<Value>) -> SubstFold {
        match c.code {
            Code::Ok | Code::Return | Code::Other(_) => {
                let value = c.result.to_text();
                parent
                    .subst
                    .as_mut()
                    .expect("subst state")
                    .out
                    .extend_from_slice(value.as_bytes());
                SubstFold::Resume
            }
            Code::Continue => SubstFold::Resume,
            Code::Break => {
                let out = std::mem::take(&mut parent.subst.as_mut().expect("subst state").out);
                parent.subst = None;
                SubstFold::Unwind(ok(Value::text(tcl_syntax::text::TclText::from_bytes(out))))
            }
            Code::Error => {
                parent.subst = None;
                SubstFold::Unwind(c)
            }
        }
    }

    /// Push a call-frame and bind `argv` to the proc's parameters.
    fn enter_proc(
        &mut self,
        proc: &ProcDef,
        invoked: &Value,
        argv: &[Value],
    ) -> Result<(), Completion<Value>> {
        // Recursion bound (catchable, not a host stack overflow). Checked before
        // the frame push, matching C's `interp recursionlimit`.
        if self.recursion_depth() >= self.recursion_limit() {
            return Err(err("too many nested evaluations (infinite loop?)"));
        }
        if let Some(error) = self.procedure_arity_error(proc, &invoked.to_str(), argv.len()) {
            return Err(error);
        }
        let call_argv = proc.call_identity.clone().unwrap_or_else(|| {
            let mut words = Vec::with_capacity(argv.len() + 1);
            words.push(invoked.clone());
            words.extend(argv.iter().cloned());
            words
        });
        self.push_call_frame(Some(proc.name.clone()), call_argv);
        self.set_frame_compiled_body(Rc::clone(&proc.body.asm));

        let mut i = 0;
        let n = proc.params.len();
        for (idx, p) in proc.params.iter().enumerate() {
            if proc.has_args && idx == n - 1 {
                let rest: Vec<Value> = argv.get(i..).unwrap_or(&[]).to_vec();
                self.set_local("args", Value::list(rest));
                i = argv.len();
            } else if i < argv.len() {
                self.set_local(&p.name, argv[i].clone());
                i += 1;
            } else if let Some(d) = &p.default {
                self.set_local(&p.name, d.clone());
            }
        }
        // The body resolves names in the proc's defining namespace — the exact
        // token it was bound in, not whatever currently answers to that name.
        // Pushed only on success; `unwind` pops it together with the call-frame.
        self.push_proc_ns(&proc.namespace, proc.ns_id);
        Ok(())
    }

    /// Unset the array element `name(key)`, honouring C's `TCL_LEAVE_ERR_MSG`
    /// (`complain`). Shared by `INST_UNSET_ARRAY` (array in an LVT slot,
    /// `tclExecute.c:3813-3864`) and `INST_UNSET_ARRAY_STK` (array name on the
    /// stack, `3866-3872`): the first reaches the message through
    /// `slowUnsetArray` → `TclLookupArrayElement(…, flags, "unset", …)` →
    /// `errorInUnset`, the second through `TclObjUnsetVar2(part1, part2, flags)`,
    /// and both land on the same `tclVar.c` three-way text — `NOSUCHELEMENT`
    /// (119-122: "no such element in array") / `NEEDARRAY` ("variable isn't
    /// array") / `NOSUCHVAR` ("no such variable"). With the flag clear neither
    /// form reports anything (C's early `NEXT_INST_F(6, 1, 0)` at 3843-3848).
    fn unset_array_elem_checked(
        &mut self,
        name: &str,
        key: &str,
        complain: bool,
        lookup: VarLookup,
    ) -> Result<(), Completion<Value>> {
        if self.stores_confined_value() {
            self.confine_unset(&format!("{name}({key})"), self.current_level())?;
        }
        let miss = complain.then(|| self.variable_error(VarOp::Unset, name, Some(key), lookup));
        let existed = self.array_unset_elem(name, key);
        if !existed && let Some(miss) = miss {
            return Err(crate::command::completion_from_cmd_error(miss));
        }
        Ok(())
    }

    /// C's compiled-local element access (`TclLookupArrayElement` with no
    /// array name) fails on a scalar before any value moves, and that failure
    /// names no variable.
    fn slot_element_lookup(
        &self,
        name: &str,
        key: &str,
        op: VarOp,
    ) -> Result<(), Completion<Value>> {
        if self.scalar_used_as_array(name) {
            return Err(crate::command::completion_from_cmd_error(
                CmdError::variable(op, name, Some(key), VarMiss::NotArray, VarLookup::Slot),
            ));
        }
        Ok(())
    }

    /// [`Self::slot_element_lookup`] for `incr`, which before 8.5 fails on an
    /// absent array too, with no word about reading the value.
    fn incr_element_lookup(&self, name: &str, key: &str) -> Result<(), Completion<Value>> {
        self.slot_element_lookup(name, key, VarOp::Read)?;
        if self.incr_creates_absent() || self.has_var(name) {
            return Ok(());
        }
        Err(crate::command::completion_from_cmd_error(
            CmdError::variable(
                VarOp::Read,
                name,
                Some(key),
                VarMiss::NoSuchVariable,
                VarLookup::Slot,
            ),
        ))
    }

    /// One scan step of a subst activation: append the next literal / `$…` run and
    /// either finish (`Return` with the accumulated output), pause for a top-level
    /// `[…]` (compile it and push a yieldable child script frame), or fail. The
    /// bracket's completion is folded back into the scan state by the subst rules
    /// in [`Vm::unwind`].
    fn tick_subst(&mut self, f: &mut Frame) -> Tick {
        let step = {
            let st = f.subst.as_mut().expect("subst frame carries scan state");
            crate::subst::subst_scan_step(self, st)
        };
        match step {
            crate::subst::SubstStep::Done(out) => Tick::Return(ok(Value::text(out))),
            crate::subst::SubstStep::Error(error) => Tick::Return(
                crate::command::completion_from_tcl_error(crate::error::TclError {
                    code: None,
                    ..error
                }),
            ),
            crate::subst::SubstStep::Bracket(inner) => match self.compile_script_cached(&inner) {
                Ok(script) => Tick::PushScript {
                    script,
                    label: None,
                    cleanup_proc: None,
                    fatal_tail: None,
                    namespace: ScriptNamespace::Inherit,
                },
                Err(e) => Tick::Return(err(e.message)),
            },
        }
    }

    /// One driver step of an each-loop activation: bind the next iteration's
    /// loop variables (Rust-side — the synchronous `each_loop` this replaces
    /// can't yield here either, since it's plain `Vm::set_var`) and push its
    /// body as a yieldable child script frame, or — once every iteration has
    /// run (or a `break` set `it` to `iterations` early, see
    /// [`Vm::fold_each_loop`]) — return the collected/empty result.
    fn tick_each_loop(&mut self, f: &mut Frame) -> Tick {
        let done = {
            let st = f.each_loop.as_ref().expect("each_loop frame carries state");
            st.it >= st.iterations
        };
        if done {
            let st = f.each_loop.take().expect("each_loop frame carries state");
            let options = f.last_options.clone();
            return Tick::Return(match st.mode {
                EachLoopMode::Plain => ok(Value::empty()),
                EachLoopMode::Map | EachLoopMode::Filter => {
                    Completion::new(Code::Ok, Value::list(st.collected), options)
                }
                EachLoopMode::DictFor => crate::cmd_dict::finish_for(),
                EachLoopMode::DictMap => crate::cmd_dict::finish_map(&st.collected, options),
            });
        }
        let (body, fatal_tail, line_base, namespace) = {
            let st = f.each_loop.as_mut().expect("each_loop frame carries state");
            for group in &st.groups {
                for (k, var) in group.vars.iter().enumerate() {
                    let val = group
                        .values
                        .get(st.it * group.vars.len() + k)
                        .cloned()
                        .unwrap_or_else(Value::empty);
                    if let Err(c) = self.set_var(var, val) {
                        let store = (st.name, k, var.as_str());
                        return Tick::Return(self.loop_store_failed(c, store, st.compiled));
                    }
                }
            }
            st.it += 1;
            let namespace = if st.compiled {
                ScriptNamespace::Inherit
            } else {
                ScriptNamespace::CommandBody {
                    target: None,
                    location: st.location.clone(),
                }
            };
            (
                st.body.clone(),
                st.fatal_tail.clone(),
                st.body_line_base,
                namespace,
            )
        };
        self.pending.script_line_base = line_base;
        Tick::PushScript {
            script: body,
            label: None,
            cleanup_proc: None,
            fatal_tail,
            namespace,
        }
    }

    /// Fold an each-loop body child's completion into the loop's iteration
    /// state, matching the synchronous engine this replaces exactly: `Ok`
    /// collects the result (`lmap`) and continues; `Continue` skips collection
    /// and continues; `Break` stops the loop (delivered as the final result on
    /// the next tick, since `it` is set to `iterations`); `Error` marks the
    /// `each_loop`'s body-frame label for activation unwind, which appends the
    /// body frame and logs the invoking command; `Return`/`Other` propagate
    /// immediately, uncollected, exactly as
    /// C Tcl's `EachloopCmd` passes a body `return` straight out of the loop.
    /// [`Self::fold_each_loop`], an error leaving a loop the release compiled
    /// logging nothing of the loop's own.
    fn fold_each_loop_body(&mut self, parent: &mut Frame, c: Completion<Value>) -> EachLoopFold {
        if c.code == Code::Error && parent.each_loop.as_ref().is_some_and(|st| st.compiled) {
            self.mark_error_logged();
        }
        self.fold_each_loop(parent, c)
    }

    fn fold_each_loop(&mut self, parent: &mut Frame, c: Completion<Value>) -> EachLoopFold {
        if matches!(c.code, Code::Error | Code::Return | Code::Other(_)) {
            let state = parent.each_loop.take().expect("each_loop state");
            if c.code == Code::Error && !state.compiled {
                parent.body_label = Some(state.name);
            }
            return EachLoopFold::Unwind(c);
        }
        let st = parent.each_loop.as_mut().expect("each_loop state");
        match c.code {
            Code::Ok => {
                match st.mode {
                    EachLoopMode::Plain | EachLoopMode::DictFor => {}
                    EachLoopMode::Map => st.collected.push(c.result),
                    EachLoopMode::DictMap => match self.read_variable(&st.groups[0].vars[0]) {
                        Ok(key) => st.collected.extend([key, c.result]),
                        Err(failure) => return EachLoopFold::Unwind(failure),
                    },
                    EachLoopMode::Filter => match c.result.as_bool() {
                        Ok(true) => {
                            let group = &st.groups[0];
                            let index = (st.it - 1) * group.vars.len();
                            let value = group
                                .values
                                .get(index)
                                .cloned()
                                .unwrap_or_else(Value::empty);
                            st.collected.push(value);
                        }
                        Ok(false) => {}
                        Err(e) => {
                            return EachLoopFold::Unwind(
                                crate::command::completion_from_tcl_error(e),
                            );
                        }
                    },
                }
                parent.last_options = c.options;
            }
            Code::Continue => parent.last_options = c.options,
            Code::Break => {
                st.it = st.iterations;
                // C's `DictMapNRCmd` drops what it collected before a
                // `break`; its compiled form keeps it.
                if st.mode == EachLoopMode::DictMap && !st.compiled {
                    st.collected.clear();
                }
                parent.last_options = Value::empty();
            }
            Code::Error | Code::Return | Code::Other(_) => unreachable!("handled above"),
        }
        EachLoopFold::Resume
    }

    /// Capture the callable token for a typed generic surrogate at its literal
    /// head push. This is deliberately before every argument substitution: a
    /// trace, rename, or replacement performed by an earlier word belongs to
    /// the next invocation, not the command Tcl has already entered.
    fn capture_entered_command(
        &mut self,
        f: &mut Frame,
        asm: &FunctionAsm,
        instr: &Instruction,
        resume: usize,
    ) -> Result<(), Completion<Value>> {
        let Some(entered) = instr.entered_command.as_ref() else {
            return Ok(());
        };
        if !self.command_binding_matches(&entered.binding) {
            return Ok(());
        }
        let name = &entered.binding.name;
        let Some((key, command)) =
            self.lookup_command_in_namespace(&entered.binding.resolution_namespace, name)
        else {
            return Ok(());
        };
        let sidecar_key = CommandSidecarKey::visible(key);
        // A command-specific execution trace makes C Tcl compile this
        // invocation generically (`CMD_HAS_EXEC_TRACES`). Trace presence is
        // sampled at command entry: later add/remove/rename operations inside
        // the arguments cannot retroactively change which form was entered.
        if self.command_has_execution_trace(&sidecar_key) {
            return Ok(());
        }
        let Some(continuation) = label_to_idx(asm, &f.off2idx, &entered.end) else {
            return Err(err("entered command has no valid continuation"));
        };
        let sidecar = self.active_sidecar(sidecar_key);
        f.entered_commands.push(EnteredCommand {
            resume,
            continuation,
            name: name.clone(),
            command,
            sidecar,
        });
        Ok(())
    }

    /// Whether the release keeps running `instr`'s command as `f` compiled it
    /// across the command-table change that outdated `f`'s bindings, where
    /// this VM would otherwise evaluate the command afresh: the release
    /// compiled every command the command's specialised instructions rely on
    /// into a unit `f` entered before the change ([`crate::release_units`]).
    fn release_keeps_running(&self, f: &Frame, asm: &FunctionAsm, instr: &Instruction) -> bool {
        !self.runtime_version().revalidates_running_bytecode()
            && instr.evaluation == CommandEvaluation::Compiled
            && !self.step_trace_active()
            && f.release_units.current(instr).is_some_and(|unit| {
                !unit.entry.stale && instr.release_hold.is_some_and(|hold| hold.binds(unit.kind))
            })
            && self.function_inlined_facts_hold(asm, f.manifest.as_deref())
    }

    /// The command an invocation of `words` the release compiled into `f`'s
    /// running unit runs, where a command-table change since the unit was
    /// entered removed the builtin the release compiled it as.
    fn release_compiled_command(
        &self,
        f: &Frame,
        instr: &Instruction,
        words: &[Value],
    ) -> Option<EnteredCommand> {
        let unit = f.release_units.current(instr)?;
        if !instr.release_binding?.binds(unit.kind) {
            return None;
        }
        let entry = unit.entry;
        if entry.epoch == self.trace_deopt_epoch() {
            return None;
        }
        let name = words.first()?.to_str().to_string();
        let builtin = self.builtin_at_unit_entry(&name, entry.epoch)?;
        Some(EnteredCommand {
            resume: f.pc,
            continuation: f.pc,
            name,
            command: Command::Builtin(builtin),
            sidecar: CommandSidecarHandle::detached(),
        })
    }

    /// Count the command starting at the frame's instruction when it was
    /// compiled inline, as C does at `INST_START_CMD`. Dispatch counts one it
    /// invokes. Only a script's `interp limit` needs the count, to bound a loop
    /// of compiled commands that never dispatches: an embedder's limit is on
    /// dispatched commands ([`Vm::set_command_limit`]).
    fn charge_inline_command(&mut self, f: &Frame) -> Option<Completion<Value>> {
        let armed = self.script_limits_commands();
        if !armed
            || !f.asm.instructions[f.pc].source_command_boundary.is_start()
            || command_is_dispatched(&f.asm, f.pc)
        {
            return None;
        }
        self.charge_command()
    }

    /// Execute a single instruction of the top activation.
    #[allow(clippy::too_many_lines)] // One match over every opcode; the VM's central dispatch is clearer whole.
    fn tick(&mut self, f: &mut Frame) -> Tick {
        // Only the activation the previous invocation deferred inherits its
        // unit; it was installed before this tick.
        self.pending.release_unit = None;
        self.pending.procedure_body.deferred = false;
        // A subst activation is scanner-driven, not bytecode-driven: run the next
        // scan step (native literal/`$` runs, pausing at each top-level `[…]`)
        // instead of the instruction dispatch below.
        if f.subst.is_some() {
            return self.tick_subst(f);
        }
        // An each-loop activation (`foreach`/`lmap` runtime fallback) is
        // likewise driver-stepped, not bytecode-driven.
        if f.each_loop.is_some() {
            return self.tick_each_loop(f);
        }
        if f.control.is_some() {
            return self.tick_control(f);
        }
        if let Some((namespace, words)) = f.deferred_tailcall.take() {
            return self.tick_deferred_tailcall(f, &namespace, &words);
        }
        // A control transfer may skip an entered command's invoke (an error,
        // catch jump, or stale-command replay). Drop only entries whose
        // continuation has been reached; enclosing nested commands have later
        // continuations and remain live.
        f.entered_commands
            .retain(|entered| entered.continuation > f.pc);
        let asm = Rc::clone(&f.asm);
        if f.pc >= asm.instructions.len() {
            return Tick::Return(Completion::new(
                Code::Ok,
                f.stack
                    .last()
                    .cloned()
                    .unwrap_or_else(|| f.last_result.clone()),
                f.last_options.clone(),
            ));
        }
        let instr = &asm.instructions[f.pc];
        // Only the script `tclsh` was given names its command at level 0; a
        // script a command of it evaluates directly (8.4's `source`) does not.
        if instr.script_command
            && !f.is_script
            && f.role == (ActivationRole::TopLevel { direct: true })
        {
            self.enter_script_command(&asm, f.pc);
        }
        if !self.runtime_version().revalidates_running_bytecode() && f.release_units.enters(instr) {
            let stale = !self.function_command_bindings_match(&asm, f.manifest.as_deref());
            f.release_units.enter(
                instr,
                crate::release_units::UnitEntry {
                    epoch: self.trace_deopt_epoch(),
                    stale,
                },
            );
        }
        // Tcl resets the interpreter result at the start of every source
        // command. `last_result` is this VM's result owner; releasing it here
        // prevents the previous command from looking like a Tcl-level alias to
        // copy-on-write operations in the next command.
        if instr.source_command_boundary.is_start() {
            f.last_result = Value::empty();
        }
        if instr.op != Op::START_CMD
            && instr.source_command_boundary.is_start()
            && !f
                .entered_commands
                .iter()
                .any(|entered| entered.resume <= f.pc && f.pc < entered.continuation)
            && f.command_epoch != self.trace_deopt_epoch()
        {
            if self.function_command_bindings_match(&asm, f.manifest.as_deref())
                && !self.step_trace_active()
            {
                f.command_epoch = self.trace_deopt_epoch();
            } else if !self.release_keeps_running(f, &asm, instr) {
                let child = match self.compile_plain_function_cached(ScriptCompileTarget {
                    source: &instr.source_cmd_text,
                    namespace: &instr.source_command_namespace,
                    evaluation: instr.evaluation,
                }) {
                    Ok(asm) => asm,
                    Err(error) => {
                        return Tick::Return(crate::command::completion_from_tcl_error(error));
                    }
                };
                let mut after = f.pc + 1;
                while after < asm.instructions.len() {
                    let candidate = &asm.instructions[after];
                    let spans = instr.source_span.zip(candidate.source_span);
                    if candidate.source_command_boundary.is_start() {
                        // A command substitution has its own executable source
                        // boundary inside the enclosing command. Replaying the
                        // enclosing command already executes that substitution,
                        // so resuming at the nested boundary would execute the
                        // outer command repeatedly and eventually consume a
                        // half-rebuilt operand stack. The compiler's exact spans
                        // give the nesting relation without naming either
                        // command; the first non-contained boundary is this
                        // command's continuation.
                        let nested = spans.is_some_and(|(outer, inner)| {
                            outer.start() <= inner.start() && inner.end() <= outer.end()
                        });
                        if !nested {
                            break;
                        }
                    }
                    // Control flow such as an inline loop test has a source
                    // span but no replayable command. Keep it as a continuation
                    // when it follows the owning command's result discard.
                    let preceding = &asm.instructions[after - 1];
                    if preceding.op == Op::POP
                        && preceding.source_span == instr.source_span
                        && candidate.source_cmd_text.is_empty()
                        && spans.is_some_and(|(command, control)| {
                            command.end() <= control.start() || control.end() <= command.start()
                        })
                    {
                        break;
                    }
                    after += 1;
                }
                // Resume on this command's trailing POP so the transparent
                // child's result becomes the parent's ordinary last result.
                f.pc = if after > f.pc + 1 && asm.instructions[after - 1].op == Op::POP {
                    after - 1
                } else {
                    after
                };
                return Tick::PushScript {
                    script: self.compiled_unit(child, instr.source_command_namespace.clone()),
                    label: None,
                    cleanup_proc: None,
                    fatal_tail: None,
                    namespace: ScriptNamespace::CommandBoundary(
                        instr.source_command_namespace.clone(),
                    ),
                };
            }
        }
        if let Err(completion) =
            self.capture_entered_command(f, &asm, instr, f.pc.saturating_add(1))
        {
            return Tick::Return(completion);
        }
        if instr
            .completion_option_scope
            .is_some_and(tcl_runtime_api::completion_options::ActivationOptionScope::begins_fresh)
        {
            f.last_options = Value::empty();
        }
        if let Some(exceeded) = self.charge_inline_command(f) {
            return Tick::Return(exceeded);
        }
        f.pc += 1;
        // Line-watch seam: keep the embedder's cell on the dispatching
        // instruction's source line (see `Vm::set_line_watch`).
        self.note_line(instr.source_line);
        // Step-debugger seam: fire once per source command, before it runs.
        #[allow(clippy::redundant_closure_for_method_calls)] // Span isn't named in this crate.
        let span_start = instr.source_span.map(|s| s.start());
        if self.debug_step(instr.source_line, span_start, &instr.source_cmd_text) {
            return Tick::Return(Completion::new(
                Code::Error,
                Value::string("debug: terminated"),
                Value::empty(),
            ));
        }
        let lits = asm.literals.entries();
        let lvt = asm.lvt.entries();

        // Unwrap a fallible step, unwinding the instruction on an error. The
        // value form lets a store arm push what the variable reads back.
        macro_rules! try_op {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(c) => return Tick::Return(c),
                }
            };
        }

        // Like `try_op!`, but logs this instruction's command-source frame to
        // `errorInfo` before unwinding — for compiled command-boundary ops
        // (`set`/`incr` → STORE_*/INCR_*) so a failing compiled command
        // contributes its `while executing`/`invoked from within "<cmd>"`
        // frame just as the INVOKE path and reference Tcl's bytecode engine do
        // (set-2.4: a write-trace rejection's `errorInfo` must reach the
        // triggering `set x 1`).
        macro_rules! try_cmd {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(c) => {
                        // C logs only an error; a `TCL_RETURN` carrying `-code error` is
                        // raised at the procedure boundary, which logs the call instead.
                        if c.code == Code::Error && f.role != ActivationRole::AliasTarget {
                            let (cmd_text, line, enclosing) = f.asm.error_info(instr);
                            let msg = c.result.to_str().to_string();
                            self.log_command_with_enclosing(
                                &cmd_text,
                                Value::string(cmd_text.as_str()),
                                &enclosing,
                                &msg,
                                line,
                            );
                        }
                        return Tick::Return(c);
                    }
                }
            };
        }

        let lvt_name = |slot: i32| -> String {
            lvt.get(usize::try_from(slot).unwrap_or(usize::MAX))
                .cloned()
                .unwrap_or_default()
        };

        match instr.op {
            // Stack.
            Op::PUSH1 | Op::PUSH4 => {
                let index = usize::try_from(imm0(instr)).unwrap_or(usize::MAX);
                let raw = lits.get(index).map_or("", String::as_str);
                if instr.literal_rep == tcl_bytecode::LiteralRep::BackslashWord {
                    let bytes = tcl_syntax::backslash::decode_value_bytes(
                        raw.as_bytes(),
                        self.escape_syntax(),
                    );
                    f.stack
                        .push(Value::text(tcl_syntax::text::TclText::from_bytes(bytes)));
                    return Tick::Continue;
                }
                if instr.literal_rep == tcl_bytecode::LiteralRep::Integer {
                    let values = &f.literal_values.integers;
                    let value = crate::compiled::LiteralValues::get_or(values, index, || {
                        raw.parse().map_or_else(|_| Value::string(raw), Value::int)
                    });
                    f.stack.push(value);
                    return Tick::Continue;
                }
                let verbatim = instr.literal_rep == tcl_bytecode::LiteralRep::Verbatim;
                // A compiled command pushes the one object its literal is,
                // which a later push of the same text, here or in another
                // unit, finds as this one left it; a command evaluated
                // directly makes its words afresh.
                let literal = (instr.evaluation == tcl_runtime_api::CommandEvaluation::Compiled)
                    .then(|| crate::subst::literal_word_value(raw, verbatim))
                    .flatten();
                // A verbatim (braced / constant) literal suppresses all word
                // substitution — it is pushed exactly as the codegen interned
                // it (the codegen sets this flag for braced words / `proc`
                // bodies / constant assignments).
                let bound = (instr.literal_rep != tcl_bytecode::LiteralRep::List)
                    .then(|| f.literal_values.word(raw, verbatim))
                    .flatten();
                if let Some(value) = bound {
                    f.stack.push(value);
                } else if instr.literal_rep == tcl_bytecode::LiteralRep::List {
                    let value = if literal.is_some() {
                        crate::compiled::LiteralValues::get_or(
                            &f.literal_values.lists,
                            index,
                            || Value::list_literal(raw),
                        )
                    } else {
                        Value::list_literal(raw)
                    };
                    f.stack.push(value);
                } else if let Some(text) = literal {
                    let literals = &mut self.literals;
                    let value = crate::compiled::LiteralValues::get_or(
                        &f.literal_values.strings,
                        index,
                        || literals.literal(text),
                    );
                    f.stack.push(value);
                } else if verbatim {
                    f.stack.push(Value::string(raw));
                } else {
                    let word_line = Some(instr.nested_script_line).filter(|line| *line != 0);
                    // A substitution in a compiled word is compiled with it.
                    let procedure_body = instr.evaluation == CommandEvaluation::Compiled
                        && (f.is_proc || f.part_of_procedure);
                    if instr.evaluation == CommandEvaluation::Compiled
                        && let Some(script) = crate::subst::lone_command(raw, self)
                    {
                        let started = self.enter_command_substitution(script, word_line);
                        return match self.pending.activation.take() {
                            Some(frame) => {
                                self.pending.procedure_body.deferred = procedure_body;
                                Tick::PushActivation(frame)
                            }
                            None => Tick::Return(started),
                        };
                    }
                    if instr.evaluation == CommandEvaluation::Compiled
                        && crate::cmd_coro::in_coroutine(self)
                        && let Some(word) = crate::subst::Word::new(raw, self, word_line)
                    {
                        let word = crate::cmd_control::Control::Word(word);
                        self.pending.procedure_body.deferred = procedure_body;
                        return Tick::PushActivation(Box::new(self.control_frame(word)));
                    }
                    match crate::subst::subst_word(
                        raw,
                        self,
                        instr.evaluation,
                        word_line,
                        procedure_body,
                    ) {
                        Ok(v) => f.stack.push(v),
                        // A `break`/`continue`/`return` carried out of a `[…]`
                        // substitution propagates with its own code (an enclosing
                        // loop's exception range / a proc boundary handles it).
                        Err(e) => {
                            let code = e.code.unwrap_or(Code::Error);
                            if instr.evaluation == CommandEvaluation::Compiled
                                && word_line.is_some()
                                && self.error_logged()
                            {
                                self.set_error_line(f.asm.body_line(self.error_line()));
                            }
                            if code == Code::Error {
                                self.log_direct_substitution(&f.asm, instr, &e.message);
                            }
                            return Tick::Return(crate::command::completion_from_tcl_error(e));
                        }
                    }
                }
            }
            Op::POP => {
                if let Some(v) = f.stack.pop() {
                    f.last_result = v;
                }
            }
            Op::DUP => {
                if let Some(v) = f.stack.last().cloned() {
                    f.stack.push(v);
                }
            }
            Op::OVER => {
                let n = usize::try_from(imm0(instr)).unwrap_or(0);
                if let Some(i) = f.stack.len().checked_sub(n + 1) {
                    let v = f.stack[i].clone();
                    f.stack.push(v);
                }
            }
            Op::STR_CONCAT1 => {
                let n = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < n {
                    return Tick::Return(err("strcat: stack underflow"));
                }
                let parts = f.stack.split_off(f.stack.len() - n);
                let release = self.runtime_version();
                f.stack.push(Value::concatenate(&parts, release));
            }
            Op::START_CMD => {
                let current_epoch = self.trace_deopt_epoch();
                // Compiler-only markers have no exact owning Tcl command and
                // therefore are not safe acknowledgement/replay points. Leave
                // the frame stale until a real source boundary is reached.
                if f.command_epoch != current_epoch && !instr.source_cmd_text.is_empty() {
                    if self.function_command_bindings_match(&asm, f.manifest.as_deref())
                        && !self.step_trace_active()
                    {
                        f.command_epoch = current_epoch;
                    } else if !self.release_keeps_running(f, &asm, instr) {
                        let Some(target) =
                            label0(instr).and_then(|label| label_to_idx(&asm, &f.off2idx, label))
                        else {
                            return Tick::Return(err(
                                "stale startCommand has no valid continuation",
                            ));
                        };
                        let child = match self.compile_plain_function_cached(ScriptCompileTarget {
                            source: &instr.source_cmd_text,
                            namespace: &instr.source_command_namespace,
                            evaluation: instr.evaluation,
                        }) {
                            Ok(asm) => asm,
                            Err(error) => {
                                return Tick::Return(crate::command::completion_from_tcl_error(
                                    error,
                                ));
                            }
                        };
                        // The transparent child produces this command's result
                        // on the parent stack; resume at the original
                        // startCommand continuation, skipping stale opcodes.
                        f.pc = target;
                        return Tick::PushScript {
                            script: self
                                .compiled_unit(child, instr.source_command_namespace.clone()),
                            label: None,
                            cleanup_proc: None,
                            fatal_tail: None,
                            namespace: ScriptNamespace::CommandBoundary(
                                instr.source_command_namespace.clone(),
                            ),
                        };
                    }
                }
            }
            Op::NOP => {}

            // A `BEGIN_CATCH4` carrying an out-of-band handler label opens a
            // live catch range (C `INST_BEGIN_CATCH4` pushing the catchStack);
            // without one it is a *decorative* range — C-faithful reference
            // bytecode whose construct the VM protects via its activation
            // stack instead (`dict for`/`dict map`/`try` epilogues) — and
            // stays inert. The 4-byte operand keeps C's meaning (range index)
            // and is not consulted.
            Op::BEGIN_CATCH4 => {
                if let Some(idx) = instr
                    .catch_target
                    .as_deref()
                    .and_then(|label| label_to_idx(&asm, &f.off2idx, label))
                {
                    f.catch_ranges.push(CatchRange {
                        target_idx: idx,
                        stack_len: f.stack.len(),
                        foreach_len: f.foreach_stack.len(),
                        expand_len: f.expand_markers.len(),
                        begin_idx: f.pc - 1,
                        in_handler: false,
                        caught: None,
                    });
                }
            }
            // `END_CATCH` closes the innermost range. A decorative
            // `BEGIN_CATCH4` pushed nothing, so its paired `END_CATCH` finds
            // the stack empty and stays a no-op.
            Op::END_CATCH => {
                if f.catch_ranges.pop().is_some() {
                    // The protected completion's options have already been read
                    // by PUSH_RETURN_OPTS. A live END_CATCH completes `catch`
                    // itself, whose successful integer result has ordinary
                    // options. Decorative try/dict cleanup ranges preserve the
                    // completion they are forwarding.
                    f.last_options = Value::empty();
                }
            }

            // Variables (stack form, by name)
            // The `*ScalarStk` opcodes share their C `TEBCresume` case with the
            // general `*Stk` form (the compiler emits them when the name is known
            // to carry no `(index)` part), so they are the same arm here.
            Op::LOAD_STK | Op::LOAD_SCALAR_STK => {
                let name = pop(f).to_str();
                match try_op!(self.read_var_traced_or_miss(&name)) {
                    Ok(v) => f.stack.push(v),
                    Err(miss) => {
                        return Tick::Return(self.traced_read_miss(&name, miss, VarLookup::Name));
                    }
                }
            }
            Op::STORE_STK | Op::STORE_SCALAR_STK => {
                let value = pop(f);
                let name = pop(f).to_str();
                let stored = try_cmd!(self.store_var_result(&name, value));
                f.stack.push(stored);
            }
            Op::INCR_STK_IMM | Op::INCR_SCALAR_STK_IMM => {
                let name = pop(f).to_str();
                try_op!(self.incr_var(f, &name, &Value::int(i64::from(imm0(instr))), instr));
            }
            Op::INCR_STK | Op::INCR_SCALAR_STK => {
                let amount = pop(f);
                let name = pop(f).to_str();
                try_op!(self.incr_var(f, &name, &amount, instr));
            }

            // Variables (LVT form, proc bodies)
            Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4 => {
                let name = lvt_name(imm0(instr));
                let v = match try_op!(self.read_var_traced_or_miss(&name)) {
                    Ok(v) => v,
                    Err(miss) => {
                        let miss =
                            miss.unwrap_or_else(|| self.variable_miss(VarOp::Read, &name, None));
                        let error =
                            CmdError::variable(VarOp::Read, &name, None, miss, VarLookup::Slot);
                        return Tick::Return(crate::command::completion_from_cmd_error(error));
                    }
                };
                f.stack.push(v);
            }
            Op::STORE_SCALAR1 | Op::STORE_SCALAR4 => {
                let name = lvt_name(imm0(instr));
                let value = pop(f);
                let stored = try_op!(self.store_var_result(&name, value));
                f.stack.push(stored);
            }
            Op::INCR_SCALAR1 => {
                let name = lvt_name(imm0(instr));
                let amount = pop(f);
                try_op!(self.incr_var(f, &name, &amount, instr));
            }
            Op::INCR_SCALAR1_IMM => {
                let name = lvt_name(imm0(instr));
                try_op!(self.incr_var(f, &name, &Value::int(i64::from(imm_at(instr, 1))), instr));
            }
            Op::INCR_ARRAY_STK_IMM => {
                // Stack: [name, key]; operand is the immediate increment.
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let amount = Value::int(i64::from(imm0(instr)));
                try_op!(self.incr_var(f, &format!("{name}({key})"), &amount, instr));
            }
            Op::INCR_ARRAY_STK => {
                // Stack: [name, key, amount].
                let amount = pop(f);
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                try_op!(self.incr_var(f, &format!("{name}({key})"), &amount, instr));
            }
            Op::INCR_ARRAY1 => {
                // Operand is the array's slot; stack: [key, amount].
                let name = lvt_name(imm0(instr));
                let amount = pop(f);
                let key = pop(f).to_str();
                // 8.4 refuses the increment before it looks for the element.
                let refused =
                    self.runtime_version().incr_reads_increment_first() && amount.as_int().is_err();
                if !refused {
                    try_op!(self.incr_element_lookup(&name, &key));
                }
                try_op!(self.incr_var(f, &format!("{name}({key})"), &amount, instr));
            }
            Op::INCR_ARRAY1_IMM => {
                // Operands [slot, increment]; the element key is on the stack.
                let name = lvt_name(imm0(instr));
                let key = pop(f).to_str();
                try_op!(self.incr_element_lookup(&name, &key));
                let amount = Value::int(i64::from(imm_at(instr, 1)));
                try_op!(self.incr_var(f, &format!("{name}({key})"), &amount, instr));
            }
            Op::EXIST_SCALAR => {
                // The slot name may be an `arr(key)` element reference baked
                // into the LVT (the codegen names the slot `a(x)`), so resolve
                // it element-aware.
                let name = lvt_name(imm0(instr));
                // `info exists` fires read traces (a trace may create the
                // variable); a trace error does not abort the existence check.
                f.stack.push(Value::bool(self.exists_var_traced(&name)));
            }
            Op::EXIST_STK => {
                let name = pop(f).to_str();
                f.stack.push(Value::bool(self.exists_var_traced(&name)));
            }
            // The array-element existence tests fire the element's read traces
            // first (C `INST_EXIST_ARRAY`: a trace may create it) and never
            // error, exactly like their scalar siblings above.
            Op::EXIST_ARRAY => {
                let name = lvt_name(imm0(instr));
                let key = pop(f).to_str();
                let full = format!("{name}({key})");
                f.stack.push(Value::bool(self.exists_var_traced(&full)));
            }
            Op::EXIST_ARRAY_STK => {
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let full = format!("{name}({key})");
                f.stack.push(Value::bool(self.exists_var_traced(&full)));
            }

            // Arrays.
            Op::LOAD_ARRAY_STK => {
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let v = match try_op!(self.read_elem_traced_or_miss(&name, &key)) {
                    Ok(v) => v,
                    Err(miss) => {
                        let miss = miss
                            .unwrap_or_else(|| self.variable_miss(VarOp::Read, &name, Some(&key)));
                        let error = CmdError::variable(
                            VarOp::Read,
                            &name,
                            Some(&key),
                            miss,
                            self.element_lookup(instr, &name),
                        );
                        return Tick::Return(crate::command::completion_from_cmd_error(error));
                    }
                };
                f.stack.push(v);
            }
            Op::STORE_ARRAY_STK => {
                let value = pop(f);
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let stored = try_op!(self.store_elem_result(&name, &key, value));
                f.stack.push(stored);
            }
            Op::LOAD_ARRAY1 | Op::LOAD_ARRAY4 => {
                let name = lvt_name(imm0(instr));
                let key = pop(f).to_str();
                let v = match try_op!(self.read_elem_traced_or_miss(&name, &key)) {
                    Ok(v) => v,
                    Err(miss) => {
                        let miss = miss
                            .unwrap_or_else(|| self.variable_miss(VarOp::Read, &name, Some(&key)));
                        let error = CmdError::variable(
                            VarOp::Read,
                            &name,
                            Some(&key),
                            miss,
                            VarLookup::Slot,
                        );
                        return Tick::Return(crate::command::completion_from_cmd_error(error));
                    }
                };
                f.stack.push(v);
            }
            Op::STORE_ARRAY1 | Op::STORE_ARRAY4 => {
                let name = lvt_name(imm0(instr));
                let value = pop(f);
                let key = pop(f).to_str();
                try_op!(self.slot_element_lookup(&name, &key, VarOp::Set));
                let stored = try_op!(self.store_elem_result(&name, &key, value));
                f.stack.push(stored);
            }
            Op::ARRAY_EXISTS_IMM => {
                let name = lvt_name(imm0(instr));
                let completion = self.with_array_trace_target(&name, |vm, target| {
                    ok(Value::bool(
                        tcl_runtime_api::VarStore::array_keys_at(vm, target).is_some(),
                    ))
                });
                if let Err(completion) = Self::deliver_sync(f, completion) {
                    return Tick::Return(completion);
                }
            }
            Op::ARRAY_EXISTS_STK => {
                // The stack form resolves an arbitrary (possibly qualified) name,
                // so it honours the namespace-variable fallback `array_is` skips.
                let name = pop(f).to_str();
                let completion = self.with_array_trace_target(&name, |vm, target| {
                    ok(Value::bool(
                        tcl_runtime_api::VarStore::array_keys_at(vm, target).is_some(),
                    ))
                });
                if let Err(completion) = Self::deliver_sync(f, completion) {
                    return Tick::Return(completion);
                }
            }
            // `array set`'s materialising half (C `INST_ARRAY_MAKE_*`): make the
            // variable an empty array when undefined, no-op when it already is
            // one, and error on a scalar or an array element.
            Op::ARRAY_MAKE_IMM => {
                let name = lvt_name(imm0(instr));
                try_op!(self.confine_store(&name, self.current_level()));
                try_op!(self.ensure_array(&name));
            }
            Op::ARRAY_MAKE_STK => {
                let name = pop(f).to_str();
                // The element-reference test comes from the one owner rather
                // than a local re-spelling of its predicate.
                if tcl_syntax::naming::split_element_ref(&name).is_some() {
                    return Tick::Return(crate::command::completion_from_cmd_error(
                        CmdError::variable(
                            VarOp::Set,
                            &name,
                            None,
                            VarMiss::NotArray,
                            VarLookup::Name,
                        ),
                    ));
                }
                try_op!(self.confine_store(&name, self.current_level()));
                try_op!(self.ensure_array(&name));
            }

            // Lists (inline opcodes)
            Op::LIST => {
                let n = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < n {
                    return Tick::Return(err("list: stack underflow"));
                }
                let items = f.stack.split_off(f.stack.len() - n);
                f.stack.push(Value::list(items));
            }
            Op::LIST_LENGTH => {
                let l = pop(f);
                match l.as_list() {
                    Ok(items) => f.stack.push(Value::int(ilen(items.len()))),
                    Err(e) => return Tick::Return(err(e.message)),
                }
            }
            // `[lindex $list $i]` — C `INST_LIST_INDEX` (`tclExecute.c:4696-4768`).
            // The integer fast path is only a fast path: when the index object
            // does not parse as one, C falls through to
            // `TclLindexList(interp, valuePtr, value2Ptr)` (line 4754), which
            // treats the index word as an index *list* — so a list-valued index
            // drills nested sublists (`lindex {{a b} {c d}} {1 0}` → `c`), an
            // empty index list is the whole list, and a spec that is neither
            // (`foo`) is `bad index "foo": …` (`objResultPtr == NULL` →
            // `goto gotError`, 4758-4761). That is exactly the runtime `lindex`
            // command's core, so both paths single-source it.
            Op::LIST_INDEX => {
                let idx = pop(f);
                let l = pop(f);
                match tcl_cmd_core::list::lindex(self, &l, std::slice::from_ref(&idx)) {
                    Ok(v) => f.stack.push(v),
                    Err(e) => return Tick::Return(self.cmd_error(e)),
                }
            }
            Op::LIST_INDEX_IMM => {
                let l = pop(f);
                let items = match l.as_list() {
                    Ok(i) => i,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let i = imm_index(imm0(instr), items.len());
                f.stack.push(get_at(&items, i));
            }
            Op::LIST_RANGE_IMM => {
                let l = pop(f);
                let items = match l.as_list() {
                    Ok(i) => i,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let lo = imm_index(imm0(instr), items.len()).max(0);
                let hi = imm_index(imm_at(instr, 1), items.len());
                f.stack.push(slice(&items, lo, hi));
            }
            Op::LIST_IN | Op::LIST_NOT_IN => {
                let list = pop(f);
                let needle = pop(f);
                let items = match list.as_list() {
                    Ok(i) => i,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let n = needle.to_str();
                let found = items.iter().any(|v| *v.to_str() == *n);
                let r = if instr.op == Op::LIST_IN {
                    found
                } else {
                    !found
                };
                f.stack.push(Value::bool(r));
            }
            Op::UNSET_STK => {
                // operand = flags; a non-zero flag means "complain" (error when
                // the variable is absent). The name (possibly `a(k)`) is on TOS.
                let complain = imm0(instr) != 0;
                let name = pop(f).to_str();
                try_op!(self.unset_one(&name, complain));
            }
            Op::UNSET_SCALAR => {
                // Operands [flags, slot]; flags bit 0 ⇒ complain when absent.
                let complain = imm0(instr) != 0;
                let name = lvt_name(imm_at(instr, 1));
                try_op!(self.unset_one(&name, complain));
            }
            Op::UNSET_ARRAY => {
                // Operands [flags, slot]; the element key is on TOS. C
                // `INST_UNSET_ARRAY` reads the flags operand
                // (`flags = TclGetUInt1AtPtr(pc + 1) ? TCL_LEAVE_ERR_MSG : 0`,
                // `tclExecute.c:3814`) and, when it is set and the element is
                // absent, deliberately falls to `slowUnsetArray` (3837-3839,
                // 3851-3862) so the miss is reported. Ignoring the operand made
                // `unset B(nope)` silently succeed while `UNSET_SCALAR`/
                // `UNSET_STK` complained.
                let complain = imm0(instr) != 0;
                let name = lvt_name(imm_at(instr, 1));
                let key = pop(f).to_str();
                try_op!(self.unset_array_elem_checked(&name, &key, complain, VarLookup::Slot));
            }
            Op::UNSET_ARRAY_STK => {
                // Operand = flags (non-zero ⇒ C's `TCL_LEAVE_ERR_MSG`: complain
                // when the element is absent); the key is on TOS over the array
                // name, matching C's `part2Ptr = OBJ_AT_TOS` /
                // `part1Ptr = OBJ_UNDER_TOS` (`tclExecute.c:3866-3872`).
                let complain = imm0(instr) != 0;
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let lookup = self.element_lookup(instr, &name);
                try_op!(self.unset_array_elem_checked(&name, &key, complain, lookup));
            }

            // Append / lappend (LVT scalar + array forms)
            Op::APPEND_SCALAR1 | Op::APPEND_SCALAR4 => {
                let name = lvt_name(imm0(instr));
                let v = pop(f);
                let cur = self.get_var(&name);
                let nv = tcl_cmd_core::var::append_bytes(self, cur, std::slice::from_ref(&v));
                let stored = try_op!(self.store_var_result(&name, nv));
                f.stack.push(stored);
            }
            Op::APPEND_ARRAY1 | Op::APPEND_ARRAY4 => {
                let name = lvt_name(imm0(instr));
                let v = pop(f);
                let key = pop(f).to_str();
                try_op!(self.slot_element_lookup(&name, &key, VarOp::Set));
                let cur = self.get_array_elem(&name, &key);
                let nv = tcl_cmd_core::var::append_bytes(self, cur, std::slice::from_ref(&v));
                let stored = try_op!(self.store_elem_result(&name, &key, nv));
                f.stack.push(stored);
            }
            Op::LAPPEND_SCALAR1 | Op::LAPPEND_SCALAR4 => {
                let name = lvt_name(imm0(instr));
                let v = pop(f);
                let stored = if let Some(stored) =
                    self.extend_held_list(&name, None, std::slice::from_ref(&v))
                {
                    stored
                } else {
                    let cur = self.get_var(&name);
                    let nv = match appended_list(cur, std::slice::from_ref(&v)) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_op!(self.store_var_result(&name, nv))
                };
                f.stack.push(stored);
            }
            Op::LAPPEND_ARRAY1 | Op::LAPPEND_ARRAY4 => {
                let name = lvt_name(imm0(instr));
                let v = pop(f);
                let key = pop(f).to_str();
                try_op!(self.slot_element_lookup(&name, &key, VarOp::Set));
                let stored = if let Some(stored) =
                    self.extend_held_list(&name, Some(&key), std::slice::from_ref(&v))
                {
                    stored
                } else {
                    let cur = self.get_array_elem(&name, &key);
                    let nv = match appended_list(cur, std::slice::from_ref(&v)) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_op!(self.store_elem_result(&name, &key, nv))
                };
                f.stack.push(stored);
            }
            Op::LAPPEND_LIST => {
                // Append each element of the popped list to the scalar var's list.
                // The `lappendList` opcodes fetch through `TclPtrGetVarIdx`
                // (`tclExecute.c` 9.0.4:3391), so unlike their single-value
                // siblings they fire the read trace first.
                let name = lvt_name(imm0(instr));
                let add = pop(f);
                let add_items = match add.as_list() {
                    Ok(l) => l,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let stored = if let Some(stored) = self.extend_held_list(&name, None, &add_items) {
                    stored
                } else {
                    let cur = self.read_for_update(&name);
                    let nv = match appended_list(cur, &add_items) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_op!(self.store_var_result(&name, nv))
                };
                f.stack.push(stored);
            }

            // Append / lappend (stack form, by name)
            // `set_var`/`get_var` resolve an `a(k)` name to the element, exactly
            // as C's `TclObjLookupVarEx(part1, NULL)` parses the name.
            Op::APPEND_STK => {
                let v = pop(f);
                let name = pop(f).to_str();
                let cur = self.get_var(&name);
                let nv = tcl_cmd_core::var::append_bytes(self, cur, std::slice::from_ref(&v));
                let stored = try_cmd!(self.store_var_result(&name, nv));
                f.stack.push(stored);
            }
            Op::LAPPEND_STK => {
                let v = pop(f);
                let name = pop(f).to_str();
                let stored = if let Some(stored) =
                    self.extend_held_list(&name, None, std::slice::from_ref(&v))
                {
                    stored
                } else {
                    let cur = self.get_var(&name);
                    let nv = match appended_list(cur, std::slice::from_ref(&v)) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_cmd!(self.store_var_result(&name, nv))
                };
                f.stack.push(stored);
            }
            Op::APPEND_ARRAY_STK => {
                let v = pop(f);
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let cur = self.get_array_elem(&name, &key);
                let nv = tcl_cmd_core::var::append_bytes(self, cur, std::slice::from_ref(&v));
                let stored = try_op!(self.store_elem_result(&name, &key, nv));
                f.stack.push(stored);
            }
            Op::LAPPEND_ARRAY_STK => {
                let v = pop(f);
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let stored = if let Some(stored) =
                    self.extend_held_list(&name, Some(&key), std::slice::from_ref(&v))
                {
                    stored
                } else {
                    let cur = self.get_array_elem(&name, &key);
                    let nv = match appended_list(cur, std::slice::from_ref(&v)) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_op!(self.store_elem_result(&name, &key, nv))
                };
                f.stack.push(stored);
            }
            // The `lappendList*` family appends *each* element of the popped list
            // (`lappend v {*}$list`); an unparsable list errors before any write.
            Op::LAPPEND_LIST_STK => {
                let add = pop(f);
                let name = pop(f).to_str();
                let add_items = match add.as_list() {
                    Ok(l) => l,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let stored = if let Some(stored) = self.extend_held_list(&name, None, &add_items) {
                    stored
                } else {
                    let cur = self.read_for_update(&name);
                    let nv = match appended_list(cur, &add_items) {
                        Ok(list) => list,
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    try_cmd!(self.store_var_result(&name, nv))
                };
                f.stack.push(stored);
            }
            Op::LAPPEND_LIST_ARRAY => {
                let name = lvt_name(imm0(instr));
                let add = pop(f);
                let key = pop(f).to_str();
                let add_items = match add.as_list() {
                    Ok(l) => l,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let stored =
                    if let Some(stored) = self.extend_held_list(&name, Some(&key), &add_items) {
                        stored
                    } else {
                        let cur = self.read_elem_for_update(&name, &key);
                        let nv = match appended_list(cur, &add_items) {
                            Ok(list) => list,
                            Err(e) => return Tick::Return(err(e.message)),
                        };
                        try_op!(self.store_elem_result(&name, &key, nv))
                    };
                f.stack.push(stored);
            }
            Op::LAPPEND_LIST_ARRAY_STK => {
                let add = pop(f);
                let key = pop(f).to_str();
                let name = pop(f).to_str();
                let add_items = match add.as_list() {
                    Ok(l) => l,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let stored =
                    if let Some(stored) = self.extend_held_list(&name, Some(&key), &add_items) {
                        stored
                    } else {
                        let cur = self.read_elem_for_update(&name, &key);
                        let nv = match appended_list(cur, &add_items) {
                            Ok(list) => list,
                            Err(e) => return Tick::Return(err(e.message)),
                        };
                        try_op!(self.store_elem_result(&name, &key, nv))
                    };
                f.stack.push(stored);
            }

            // Const (TIP 677)
            // `constImm`/`constStk` reuse the `const` command's core so the
            // silent re-`const` no-op and the three error messages
            // (`can't make constant "n": …`) stay in one place.
            Op::CONST_IMM => {
                let name = lvt_name(imm0(instr));
                let value = pop(f);
                let c = crate::command::cmd_const(self, &[Value::string(name), value]);
                if !c.code.is_ok() {
                    return Tick::Return(c);
                }
            }
            Op::CONST_STK => {
                let value = pop(f);
                let name = pop(f);
                let c = crate::command::cmd_const(self, &[name, value]);
                if !c.code.is_ok() {
                    return Tick::Return(c);
                }
            }

            // -- global / upvar links. The namespace ("::") or level reference
            // is left on the stack for the next link op to reuse; a trailing
            // `pop` discards it (matching C Tcl's nsupvar/upvar codegen). --
            Op::NSUPVAR => {
                let local = lvt_name(imm0(instr));
                let var = pop(f).to_str();
                let ns = f.stack.last().map_or_default(|v| v.to_str().to_string());
                let target = if ns == "::" || ns.is_empty() {
                    var.to_string()
                } else {
                    format!("{}::{}", ns.trim_end_matches("::"), var)
                };
                // The namespace word has already resolved `target` to the
                // global storage key. Preserve that constructed identity while
                // sharing the alias guard/install path with generic `upvar`.
                if let Err(error) = self.link_upvar_key(0, &target, &local) {
                    return Tick::Return(crate::command::upvar_link_error(error, &var, &local));
                }
            }
            Op::UPVAR => {
                let local = lvt_name(imm0(instr));
                let other = pop(f).to_str();
                // The level word under the name, resolved as `INST_UPVAR`'s
                // `TclObjGetFrame` does; a word that is no level is bad here.
                let level = f
                    .stack
                    .last()
                    .cloned()
                    .unwrap_or_else(|| Value::string("1"));
                let current = self.current_level();
                let Ok(tcl_cmd_core::frame::FrameLevel::Named(target_level)) =
                    tcl_cmd_core::frame::frame_level(self, Some(&level), current)
                else {
                    return Tick::Return(
                        self.cmd_error(tcl_cmd_core::frame::bad_level(&level.to_str())),
                    );
                };
                if let Err(error) = self.link_upvar(target_level, &other, &local) {
                    return Tick::Return(crate::command::upvar_link_error(error, &other, &local));
                }
            }
            // `variable` (C `INST_VARIABLE`): link the local slot to the
            // namespace variable named by the popped name. The link machinery is
            // the `variable` command's (`cmd_variable`) and resolves the exact
            // namespace token once.
            Op::VARIABLE => {
                let local = lvt_name(imm0(instr));
                let var = pop(f).to_str();
                if let Err(error) = self.link_namespace_variable(&local, &var) {
                    return Tick::Return(crate::command::upvar_link_error(error, &var, &local));
                }
            }

            // Concat (stack form): Tcl-concat the top N values.
            Op::CONCAT_STK => {
                let n = usize::try_from(imm0(instr)).unwrap_or(0);
                let take = f.stack.len().saturating_sub(n);
                let vals: Vec<Value> = f.stack.split_off(take);
                // Backslash-aware trim per element (C `Tcl_ConcatObj`), shared
                // with the `concat` builtin so `concat "a\ " b` keeps the
                // escaped trailing space.
                let joined = vals
                    .iter()
                    .map(Value::to_str)
                    .filter_map(|s| {
                        let t = tcl_cmd_core::list::trim_concat_element(&s);
                        (!t.is_empty()).then(|| t.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                f.stack.push(Value::string(joined));
            }
            Op::LIST_CONCAT => {
                let b = pop(f);
                let a = pop(f);
                match (a.as_list(), b.as_list()) {
                    (Ok(ai), Ok(bi)) => {
                        let mut v = (*ai).clone();
                        v.extend(bi.iter().cloned());
                        f.stack.push(Value::list(v));
                    }
                    (Err(e), _) | (_, Err(e)) => return Tick::Return(err(e.message)),
                }
            }
            // Inline `lreplace`/`linsert` (C Tcl `INST_LREPLACE4`). Operands:
            // [argc, mode] where mode 1 = lreplace, 2 = linsert. Stack holds
            // `argc` values in push order: list, index arg(s), then elements.
            Op::LREPLACE4 => {
                let argc = usize::try_from(imm0(instr)).unwrap_or(0);
                let mode = imm_at(instr, 1);
                let take = f.stack.len().saturating_sub(argc);
                let vals: Vec<Value> = f.stack.split_off(take);
                let result = match vals.split_first() {
                    None => Vec::new(),
                    Some((list_v, _)) => {
                        let items = match list_v.as_list() {
                            Ok(l) => (*l).clone(),
                            Err(e) => return Tick::Return(err(e.message)),
                        };
                        let n = items.len();
                        let nlen = isize::try_from(n).unwrap_or(isize::MAX);
                        if mode == 1 {
                            // lreplace: list first last ?elem ...?
                            let first = match vals.get(1) {
                                Some(v) => match checked_index_value(self, v, n) {
                                    Ok(i) => {
                                        // The command's own release refusal
                                        // (8.4 and 8.5), so the inline form
                                        // raises where `lreplace` does.
                                        if let Some(refusal) =
                                            tcl_cmd_core::list::lreplace_first_refusal(
                                                &v.to_str(),
                                                i64::try_from(i).unwrap_or(i64::MAX),
                                                n,
                                                self.runtime_version(),
                                            )
                                        {
                                            return Tick::Return(self.cmd_error(refusal));
                                        }
                                        i.max(0)
                                    }
                                    Err(c) => return Tick::Return(c),
                                },
                                None => 0,
                            };
                            let last = match vals.get(2) {
                                Some(v) => match checked_index_value(self, v, n) {
                                    Ok(i) => i,
                                    Err(c) => return Tick::Return(c),
                                },
                                None => -1,
                            };
                            let new_elems = vals.get(3..).unwrap_or(&[]);
                            let fu = usize::try_from(first).unwrap_or(0).min(n);
                            let mut r = items[..fu].to_vec();
                            r.extend_from_slice(new_elems);
                            if last >= first {
                                let last = last.min(nlen - 1);
                                let lu = usize::try_from(last + 1).unwrap_or(n).min(n);
                                r.extend_from_slice(&items[lu..]);
                            } else {
                                r.extend_from_slice(&items[fu..]);
                            }
                            r
                        } else {
                            // linsert: list index ?elem ...? ("end" → after last).
                            let idx = match vals.get(1) {
                                Some(v) => match checked_index_value(self, v, n + 1) {
                                    Ok(i) => i,
                                    Err(c) => return Tick::Return(c),
                                },
                                None => 0,
                            };
                            let idx = usize::try_from(idx.max(0)).unwrap_or(0).min(n);
                            let new_elems = vals.get(2..).unwrap_or(&[]);
                            let mut r = items[..idx].to_vec();
                            r.extend_from_slice(new_elems);
                            r.extend_from_slice(&items[idx..]);
                            r
                        }
                    }
                };
                f.stack.push(Value::list(result));
            }

            // -- foreach (C Tcl INST_FOREACH_*): aux var groups on the
            //    instruction; foreach_start jumps to step; step binds the loop
            //    vars and jumps back to the body, or falls through to end. --
            Op::FOREACH_START => {
                let policy = if instr.foreach_collect {
                    tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_FORWARDED
                } else {
                    tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_SETTLED
                };
                if policy.begins_fresh() {
                    f.last_options = Value::empty();
                }
                let start_idx = f.pc - 1;
                let body_idx = f.pc;
                let groups = instr.foreach_vars.clone().unwrap_or_default();
                let n = groups.len();
                if f.stack.len() < n {
                    return Tick::Return(err("foreach: stack underflow"));
                }
                let raw = f.stack.split_off(f.stack.len() - n);
                let mut value_lists = Vec::with_capacity(n);
                let mut iter_max = 0;
                for (gi, lv) in raw.iter().enumerate() {
                    let items = match lv.as_list() {
                        Ok(x) => (*x).clone(),
                        Err(e) => return Tick::Return(err(e.message)),
                    };
                    let nv = groups[gi].len().max(1);
                    iter_max = iter_max.max(items.len().div_ceil(nv));
                    value_lists.push(items);
                }
                f.foreach_stack.push(ForeachState {
                    var_groups: groups,
                    lists: value_lists,
                    iter_num: 0,
                    iter_max,
                    body_idx,
                    collect: instr.foreach_collect,
                    accum: Vec::new(),
                });
                if let Some(&step) = f.foreach_pairs.get(&start_idx) {
                    f.pc = step;
                }
            }
            Op::FOREACH_STEP => {
                let collect = f.foreach_stack.last().is_some_and(|loop_| loop_.collect);
                let (binds, body, more) = {
                    match f.foreach_stack.last_mut() {
                        None => (Vec::new(), 0usize, false),
                        Some(st) if st.iter_num >= st.iter_max => (Vec::new(), 0, false),
                        Some(st) => {
                            let it = st.iter_num;
                            let mut binds: Vec<(String, Value)> = Vec::new();
                            for (gi, group) in st.var_groups.iter().enumerate() {
                                let nv = group.len();
                                for (j, var) in group.iter().enumerate() {
                                    let v = st.lists[gi]
                                        .get(it * nv + j)
                                        .cloned()
                                        .unwrap_or_else(Value::empty);
                                    binds.push((var.clone(), v));
                                }
                            }
                            st.iter_num += 1;
                            (binds, st.body_idx, true)
                        }
                    }
                };
                if more {
                    f.last_options = Value::empty();
                    for (name, v) in binds {
                        let stored = self.set_var(&name, v).map_err(|failed| {
                            // The releases compile the loop in a procedure
                            // only, over local scalars only.
                            let compiled = self.in_proc_frame()
                                && !name.contains("::")
                                && !name.ends_with(')');
                            let command = if collect { "lmap" } else { "foreach" };
                            self.loop_store_failed(failed, (command, 0, &name), compiled)
                        });
                        try_op!(stored);
                    }
                    f.pc = body;
                }
            }
            Op::LMAP_COLLECT => {
                // Append this fall-through iteration's result to the collecting
                // loop's accumulator. A `break`/`continue` redirect jumps past this
                // opcode (to `FOREACH_END` / `FOREACH_STEP`), so a skipped iteration
                // contributes nothing — matching C `lmap`.
                let v = pop(f);
                if let Some(st) = f.foreach_stack.last_mut() {
                    st.accum.push(v);
                }
            }
            Op::FOREACH_END => {
                let st = f.foreach_stack.pop();
                // A collecting loop (`lmap`) yields `list(accum)`; a plain
                // `foreach` yields nothing (its `""` result is pushed by the
                // loop-end block).
                if let Some(st) = st {
                    if st.collect {
                        f.stack.push(Value::list(st.accum));
                    } else {
                        f.last_options = Value::empty();
                    }
                }
            }

            // Compiled `dict for` / `dict map` iteration primitives. `dictFirst
            // <slot>` pops the dict (TOS), records an iterator in `<slot>`, and
            // pushes `value, key, done` (done on top). `dictNext <slot>`
            // advances and pushes the next `value, key, done`. `done` is the
            // "exhausted" flag the compiled loop tests with `jumpTrue`
            // (dictFirst: skip an empty dict) / `jumpFalse` (dictNext: loop
            // while more). On exhaustion the pushed key/value are empty
            // placeholders the loop epilogue pops.
            Op::DICT_FIRST => {
                let slot = imm0(instr);
                let dict = pop(f);
                let ps = match self.dict_pairs(&dict) {
                    Ok(p) => p
                        .into_iter()
                        .map(|(k, v)| (Value::string(k), v))
                        .collect::<Vec<(Value, Value)>>(),
                    Err(c) => return Tick::Return(c),
                };
                let (k, v) = ps
                    .first()
                    .cloned()
                    .unwrap_or_else(|| (Value::empty(), Value::empty()));
                let done = ps.is_empty();
                // An empty dict skips straight to the loop exit (`jumpTrue`), so
                // `dictNext` never runs to reclaim the slot — don't store state
                // for it. Drop any stale iterator left in the slot.
                if done {
                    f.dict_iters.remove(&slot);
                } else {
                    f.dict_iters
                        .insert(slot, DictIterState { pairs: ps, pos: 0 });
                }
                f.stack.push(v);
                f.stack.push(k);
                f.stack.push(Value::bool(done));
            }
            Op::DICT_NEXT => {
                let slot = imm0(instr);
                let (k, v, done) = match f.dict_iters.get_mut(&slot) {
                    Some(st) => {
                        st.pos += 1;
                        match st.pairs.get(st.pos) {
                            Some((k, v)) => (k.clone(), v.clone(), false),
                            None => (Value::empty(), Value::empty(), true),
                        }
                    }
                    None => (Value::empty(), Value::empty(), true),
                };
                // The loop exits once exhausted, so free the (key, value) vector
                // now rather than retaining it until the frame returns.
                if done {
                    f.dict_iters.remove(&slot);
                }
                f.stack.push(v);
                f.stack.push(k);
                f.stack.push(Value::bool(done));
            }
            Op::DICT_UPDATE_START => {
                // Prologue of compiled `dict update`: read the dict var and copy
                // each keyed value into the matching target local (unsetting it
                // when the key is absent). The key list stays on the stack for
                // the paired `dictUpdateEnd`.
                let dict_name = lvt_name(imm0(instr));
                let vars = instr.dict_vars.clone().unwrap_or_default();
                let keys: Vec<String> = match f.stack.last() {
                    Some(v) => match v.as_list() {
                        Ok(l) => l.iter().map(|e| e.to_str().to_string()).collect(),
                        Err(e) => return Tick::Return(err(e.message)),
                    },
                    None => return Tick::Return(err("dictUpdateStart: stack underflow")),
                };
                let Some(dict) = self.get_var(&dict_name) else {
                    let miss = self.variable_error(VarOp::Read, &dict_name, None, VarLookup::Slot);
                    return Tick::Return(crate::command::completion_from_cmd_error(miss));
                };
                let ps = match self.dict_pairs(&dict) {
                    Ok(p) => p,
                    Err(c) => return Tick::Return(c),
                };
                for (i, key) in keys.iter().enumerate() {
                    let Some(var) = vars.get(i) else { break };
                    match ps.iter().find(|(k, _)| k == key) {
                        Some((_, val)) => try_op!(self.set_var(var, val.clone())),
                        // A missing variable is no error here; a confined
                        // removal is.
                        None => try_op!(self.unset_one(var, false)),
                    }
                }
            }
            Op::DICT_UPDATE_END => {
                // Epilogue of compiled `dict update`: pop the key list and write
                // each target local back into the dict var under its key (or
                // remove the key when the local was unset).
                let dict_name = lvt_name(imm0(instr));
                let vars = instr.dict_vars.clone().unwrap_or_default();
                let keys: Vec<String> = match pop(f).as_list() {
                    Ok(l) => l.iter().map(|e| e.to_str().to_string()).collect(),
                    Err(e) => return Tick::Return(err(e.message)),
                };
                let bindings: Vec<_> = keys.into_iter().zip(vars).collect();
                try_op!(crate::cmd_dict::write_back(
                    self,
                    &dict_name,
                    &[],
                    &bindings,
                    None
                ));
            }
            Op::DICT_EXPAND => {
                // Prologue of compiled `dict with`: expand every key of the dict
                // (top-of-stack path selects a sub-dict; the inline form always
                // passes an empty path = the whole dict) into a same-named local,
                // pushing the snapshot dict as the recombine state.
                let _path = pop(f);
                let dict = pop(f);
                let ps = match self.dict_pairs(&dict) {
                    Ok(p) => p,
                    Err(c) => return Tick::Return(c),
                };
                for (k, v) in &ps {
                    try_op!(self.set_var(k, v.clone()));
                }
                f.stack.push(dict);
            }
            Op::DICT_RECOMBINE_IMM | Op::DICT_RECOMBINE_STK => {
                // Epilogue of compiled `dict with`: write each snapshot key's
                // local back into the dict var (removing keys whose local was
                // unset). The `Stk` form takes the variable name from the stack,
                // deepest of `varName path state` (C `INST_DICT_RECOMBINE_STK`
                // pops the state first, then reads `OBJ_UNDER_TOS`/`OBJ_AT_TOS`).
                let state = pop(f);
                let _path = pop(f);
                let dict_name = if instr.op == Op::DICT_RECOMBINE_STK {
                    pop(f).to_str().to_string()
                } else {
                    lvt_name(imm0(instr))
                };
                let bindings: Vec<_> = match self.dict_pairs(&state) {
                    Ok(p) => p.into_iter().map(|(k, _)| (k.clone(), k)).collect(),
                    Err(c) => return Tick::Return(c),
                };
                try_op!(crate::cmd_dict::write_back(
                    self,
                    &dict_name,
                    &[],
                    &bindings,
                    Some(&state),
                ));
            }

            // Dict validation: consumes the (dup'd) TOS, validates even length.
            Op::VERIFY_DICT => {
                // C's `Tcl_DictObjSize`: the value (the literal `dup` shares
                // with the stored result) becomes a dict, not a list.
                if let Err(e) = pop(f).dict_pairs() {
                    return Tick::Return(err(e.message));
                }
            }

            // Arithmetic / bitwise / shift.
            Op::ADD => try_op!(bin(f, BinOp::Add)),
            Op::SUB => try_op!(bin(f, BinOp::Sub)),
            Op::MULT => try_op!(bin(f, BinOp::Mul)),
            Op::DIV => try_op!(bin(f, BinOp::Div)),
            Op::MOD => try_op!(bin(f, BinOp::Mod)),
            Op::EXPON => try_op!(bin(f, BinOp::Pow)),
            Op::LSHIFT => try_op!(bin(f, BinOp::LShift)),
            Op::RSHIFT => try_op!(bin(f, BinOp::RShift)),
            Op::BITAND => try_op!(bin(f, BinOp::BitAnd)),
            Op::BITOR => try_op!(bin(f, BinOp::BitOr)),
            Op::BITXOR => try_op!(bin(f, BinOp::BitXor)),
            Op::LAND => try_op!(land_lor(f, true)),
            Op::LOR => try_op!(land_lor(f, false)),

            // Comparisons.
            Op::EQ => try_op!(cmp(f, BinOp::Eq)),
            Op::NEQ => try_op!(cmp(f, BinOp::Ne)),
            Op::LT => try_op!(cmp(f, BinOp::Lt)),
            Op::GT => try_op!(cmp(f, BinOp::Gt)),
            Op::LE => try_op!(cmp(f, BinOp::Le)),
            Op::GE => try_op!(cmp(f, BinOp::Ge)),
            Op::STR_EQ => try_op!(cmp(f, BinOp::StrEq)),
            Op::STR_NEQ => try_op!(cmp(f, BinOp::StrNe)),
            Op::STR_LT => try_op!(cmp(f, BinOp::StrLt)),
            Op::STR_GT => try_op!(cmp(f, BinOp::StrGt)),
            Op::STR_LE => try_op!(cmp(f, BinOp::StrLe)),
            Op::STR_GE => try_op!(cmp(f, BinOp::StrGe)),
            Op::STR_CMP => {
                let b = pop(f);
                let a = pop(f);
                let ord = tcl_cmd_core::string::compare_text(
                    &a.to_text(),
                    &b.to_text(),
                    self.runtime_version().string_character_model(),
                    false,
                    None,
                );
                f.stack.push(Value::int(match ord {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                }));
            }

            // iRules dialect operators.
            // The F5 word operators (`contains`/`starts_with`/`ends_with`/
            // `equals`/`matches`/`matches_glob`/`matches_regex`/`and`/`or`/
            // `not`), which
            // `Op::from_binop`/`from_unaryop` emit for an iRules expression.
            // They have no C Tcl counterpart; the semantics live in `expr` next
            // to the standard operators, and reuse the same glob matcher, ARE
            // engine and string comparison the equivalent commands do. Operands
            // arrive left-then-right (subject below, needle/pattern on top).
            Op::IRULE_CONTAINS => try_op!(irule(f, BinOp::Contains)),
            Op::IRULE_STARTS_WITH => try_op!(irule(f, BinOp::StartsWith)),
            Op::IRULE_ENDS_WITH => try_op!(irule(f, BinOp::EndsWith)),
            Op::IRULE_EQUALS => try_op!(irule(f, BinOp::StrEquals)),
            Op::IRULE_MATCHES_GLOB => try_op!(irule(f, BinOp::MatchesGlob)),
            Op::IRULE_MATCHES_REGEX => try_op!(irule(f, BinOp::MatchesRegex)),
            Op::IRULE_MATCHES => try_op!(irule(f, BinOp::Matches)),
            Op::IRULE_WORD_AND => try_op!(irule(f, BinOp::WordAnd)),
            Op::IRULE_WORD_OR => try_op!(irule(f, BinOp::WordOr)),
            Op::IRULE_WORD_NOT => try_op!(un(f, UnaryOp::WordNot)),

            // String ops (inline; char-based, mirroring the reference VM)
            Op::STR_LEN => {
                let text = pop(f).to_char_text();
                f.stack.push(Value::int(ilen(
                    text.char_len(self.runtime_version().string_character_model()),
                )));
            }
            // C `INST_STR_INDEX` (`tclExecute.c:5336-5380`): the index goes
            // through `TclGetIntForIndexM` and a *syntactically* bad spec is
            // `goto gotError` (`bad index "foo": …`) — only the separate
            // `index < 0 || index >= slength` test yields the empty string. The
            // old `resolve_index(...).and_then(...)` chain collapsed both into
            // the empty string, so a garbage index looked like a miss.
            Op::STR_INDEX => {
                let idx = pop(f);
                let string = pop(f);
                let model = self.runtime_version().string_character_model();
                let text = string.to_char_text();
                let i = match checked_index_value(self, &idx, text.char_len(model)) {
                    Ok(i) => i,
                    Err(c) => {
                        f.failed_operands = vec![string, idx];
                        return Tick::Return(c);
                    }
                };
                f.stack.push(
                    usize::try_from(i)
                        .ok()
                        .and_then(|i| text.unit_at(model, i))
                        .map_or_else(Value::empty, |point| {
                            Value::text(tcl_syntax::text::TclText::from_codepoints([point]))
                        }),
                );
            }
            // C `INST_STR_RANGE` (`tclExecute.c:5382-5406`): *both* indices go
            // through `TclGetIntForIndexM` and either failure is `goto gotError`
            // (lines 5388-5397); the surviving out-of-range handling is
            // `Tcl_GetRange`'s clamp plus the `toIdx == TCL_INDEX_NONE` → empty
            // short-circuit, which `char_range` already models. Defaulting a bad
            // `first` to 0 and a bad `last` to -1 turned a typo into a
            // plausible-looking substring.
            Op::STR_RANGE => {
                let to = pop(f);
                let from = pop(f);
                let model = self.runtime_version().string_character_model();
                let source = pop(f);
                let text = source.to_char_text();
                let len = text.char_len(model);
                let lo = match checked_index_value(self, &from, len) {
                    Ok(i) => i,
                    Err(c) => return Tick::Return(c),
                };
                let hi = match checked_index_value(self, &to, len) {
                    Ok(i) => i,
                    Err(c) => return Tick::Return(c),
                };
                f.stack.push(tcl_cmd_core::string::range_value(
                    self, &source, &text, lo as i64, hi as i64,
                ));
            }
            Op::STR_RANGE_IMM => {
                let model = self.runtime_version().string_character_model();
                let source = pop(f);
                let text = source.to_char_text();
                let len = text.char_len(model);
                let lo = imm_index(imm0(instr), len);
                let hi = imm_index(imm_at(instr, 1), len);
                f.stack.push(tcl_cmd_core::string::range_value(
                    self, &source, &text, lo as i64, hi as i64,
                ));
            }
            Op::STR_FIND | Op::STR_RFIND => {
                let hay = pop(f);
                let needle = pop(f);
                let last = instr.op == Op::STR_RFIND;
                f.stack
                    .push(tcl_cmd_core::string::find(self, &needle, &hay, last));
            }
            // `INST_STR_MATCH` reads both by character units only where
            // either is already a string, converting the other; otherwise
            // `Tcl_StringCaseMatch` reads the UTF-8.
            Op::STR_MATCH => {
                let (s, pat) = (pop(f), pop(f));
                let string_typed = s.is_string_typed() || pat.is_string_typed();
                let (s, pat) = if string_typed {
                    (s.to_char_str(), pat.to_char_str())
                } else {
                    (s.to_str(), pat.to_str())
                };
                let read = if string_typed {
                    tcl_syntax::glob::string_case_match_in
                } else {
                    tcl_syntax::glob::utf_case_match_in
                };
                let model = self.runtime_version().string_character_model();
                f.stack
                    .push(Value::bool(read(&pat, &s, imm0(instr) != 0, model)));
            }
            // C `INST_STR_UPPER`/`INST_STR_LOWER`/`INST_STR_TITLE`
            // (`tclExecute.c:5284-5334`) call `Tcl_UtfToUpper`/`ToLower`/`ToTitle`,
            // as `string toupper`/`tolower`/`totitle` do.
            Op::STR_UPPER | Op::STR_LOWER | Op::STR_TITLE => {
                let mode = match instr.op {
                    Op::STR_UPPER => CaseMode::Upper,
                    Op::STR_LOWER => CaseMode::Lower,
                    _ => CaseMode::Title,
                };
                let model = self.runtime_version().string_character_model();
                let text = pop(f).to_text();
                f.stack.push(Value::text(tcl_cmd_core::string::convert_text(
                    &text, model, mode,
                )));
            }
            Op::STR_REVERSE => {
                let s = pop(f);
                f.stack.push(tcl_cmd_core::string::reverse(self, &s));
            }
            // `strmap` is the one-pair, always-case-sensitive `string map` C
            // compiles a two-element literal charMap to (`INST_STR_MAP`). The
            // stack is `from to string` — the subject on top — and the mapping
            // itself is the `string map` command's (`cmd_string::map_apply`).
            Op::STR_MAP => {
                let s = pop(f).to_char_str();
                let to = pop(f).to_str().to_string();
                let from = pop(f).to_str().to_string();
                let limit = self.value_size_limit_value();
                let Some(out) = crate::cmd_string::map_apply(&[(from, to)], &s, false, limit)
                else {
                    return Tick::Return(self.exceed_limit_inner(crate::LimitKind::ValueSize));
                };
                let out = tcl_syntax::text::TclText::utf8(out);
                f.stack.push(Value::characters(out));
            }
            // `string repeat`'s core, which reads the count as the release
            // does and charges the value-size limit before it allocates: this
            // opcode can ask for gigabytes while the `commands` and `time`
            // budgets are still nearly full.
            Op::STR_REPEAT => {
                let count = pop(f);
                let s = pop(f);
                let release = self.runtime_version();
                match tcl_cmd_core::string::repeat_in(self, &s, &count, release) {
                    Ok(value) => f.stack.push(value),
                    Err(error) => return Tick::Return(self.cmd_error(error)),
                }
            }
            // `INST_STR_TRIM` and its one-sided forms leave the value itself
            // where nothing is trimmed.
            Op::STR_TRIM | Op::STR_TRIM_LEFT | Op::STR_TRIM_RIGHT => {
                let chars = pop(f).to_str();
                let value = pop(f);
                let s = value.to_str();
                let set: Vec<char> = chars.chars().collect();
                let pred = |c: char| set.contains(&c);
                let out = match instr.op {
                    Op::STR_TRIM => s.trim_matches(pred),
                    Op::STR_TRIM_LEFT => s.trim_start_matches(pred),
                    _ => s.trim_end_matches(pred),
                };
                if out.len() == s.len() {
                    f.stack.push(value);
                } else {
                    f.stack.push(Value::string(out));
                }
            }

            // Numeric/boolean coercion checks (expr result validation)
            Op::TRY_CVT_TO_NUMERIC => {
                // Canonical normalisation (C Tcl `INST_TRY_CVT_TO_NUMERIC`): a
                // numeric result's string rep is regenerated from the number
                // (`expr {1e3}` → `1000.0`, not `1e3`), a non-numeric value
                // (`expr {1 ? "big" : "x"}`) passes through, and a bare `NaN` is
                // the domain error.
                let v = pop(f);
                match crate::expr::cvt_to_numeric(v.clone()) {
                    Ok(nv) => f.stack.push(nv),
                    Err(e) => {
                        f.failed_operands = vec![v];
                        return Tick::Return(err(e.message));
                    }
                }
            }
            // C `INST_TRY_CVT_TO_BOOLEAN` (`tclExecute.c:6404-6414`; table
            // `tclCompile.c:616` — `{"tryCvtToBoolean", 1, +1, 0, …}`, "Try
            // converting stktop to boolean if possible. **No errors.** Stack:
            // … value => … value isStrictBool"): the value is *left in place*
            // and a 0/1 "is a valid boolean" flag is pushed on top, and the
            // instruction never raises. Popping/re-pushing the value (and
            // erroring on a non-boolean) desynchronised the operand stack from
            // our own `string is boolean` codegen
            // (`tcl-compiler/src/codegen/cmd_subst.rs`), which emits C's
            // `tryCvtToBoolean; jumpTrue L; push ""; streq; jump end; L: pop;
            // push "1"` sequence and so needs both the flag and the value.
            // The flag is C's *strict* test — `TclSetBooleanFromAny` /
            // `ParseBoolean` (`tclObj.c:2100-2280`), hence the table's
            // `isStrictBool` — which accepts only `0`, `1` and the unique
            // case-insensitive prefixes of `yes`/`no`/`true`/`false`/`on`/`off`,
            // *not* `Value::as_bool`'s `Tcl_GetBooleanFromObj` leniency (any
            // non-zero number). So `string is boolean 2` is 0 while `if {2}`
            // still runs, and the opcode agrees with the `string is boolean`
            // command (`tcl_cmd_core::string_is`, same acceptor).
            Op::TRY_CVT_TO_BOOLEAN => {
                let is_bool = f.stack.last().is_some_and(|v| {
                    tcl_syntax::boolean::parse_boolean_strict(&v.to_str()).is_some()
                });
                f.stack.push(Value::bool(is_bool));
            }

            // Unary.
            Op::UMINUS => try_op!(un(f, UnaryOp::Neg)),
            Op::UPLUS => try_op!(un(f, UnaryOp::Pos)),
            Op::BITNOT => try_op!(un(f, UnaryOp::BitNot)),
            Op::NOT | Op::LNOT => try_op!(un(f, UnaryOp::Not)),

            // Control flow.
            Op::JUMP1 | Op::JUMP4 => {
                if let Some(idx) = jump_target(&asm, &f.off2idx, instr) {
                    f.pc = idx;
                }
            }
            Op::JUMP_TRUE1 | Op::JUMP_TRUE4 => {
                let c = pop(f);
                match c.as_bool() {
                    Ok(true) => {
                        if let Some(idx) = jump_target(&asm, &f.off2idx, instr) {
                            f.pc = idx;
                        }
                    }
                    Ok(false) => {}
                    Err(e) => return Tick::Return(boolean_operand_error(e)),
                }
            }
            Op::JUMP_FALSE1 | Op::JUMP_FALSE4 => {
                let c = pop(f);
                match c.as_bool() {
                    Ok(false) => {
                        if let Some(idx) = jump_target(&asm, &f.off2idx, instr) {
                            f.pc = idx;
                        }
                    }
                    Ok(true) => {}
                    Err(e) => return Tick::Return(boolean_operand_error(e)),
                }
            }
            Op::JUMP_TABLE => {
                let key = pop(f).to_str();
                if let Some(jt) = &instr.jump_table
                    && let Some(label) = jt.get(&*key)
                    && let Some(idx) = label_to_idx(&asm, &f.off2idx, label)
                {
                    f.pc = idx;
                }
            }

            // Break / continue.
            Op::BREAK => {
                return Tick::Return(Completion::new(Code::Break, Value::empty(), Value::empty()));
            }
            Op::CONTINUE => {
                return Tick::Return(Completion::new(
                    Code::Continue,
                    Value::empty(),
                    Value::empty(),
                ));
            }

            // Return.
            // `SYNTAX` shares `RETURN_IMM`'s arm in C too (`tclExecute.c:2287`
            // falls through the two labels): both carry `(code, level)`
            // immediates and read `OBJ_AT_TOS` as the return-options dict,
            // `OBJ_UNDER_TOS` as the result — `CompileReturnInternal` pushes the
            // options *last*. The inline `if {…}`/`expr` codegen emits `syntax`
            // to raise a compile-time expression error at runtime.
            //
            // `TclProcessReturn` (`tclResult.c:777-785`) decides the completion:
            // `level != 0` raises TCL_RETURN carrying `-code`/`-level` for the
            // proc-boundary countdown, while `level == 0` makes the completion
            // *be* `code` — so `(0, 0)` is not a return at all, it falls through
            // to the next instruction with the result left on the stack
            // (`INST_RETURN_IMM`'s `NEXT_INST_F(9, 1, 0)` pops only the dict).
            //
            // The immediates are the authoritative merged `-code`/`-level`:
            // `TclMergeReturnOptions` consumes both keys out of the literal
            // dict, which is why they ride the operands. Appending them after
            // `-options` lets them win, exactly as C's out-params do.
            Op::RETURN_IMM | Op::SYNTAX => {
                // C's compiler guarantees both stack slots. Ours only pushes the
                // options literal outside a proc — inside one the plain return is
                // expected to fold to `done` — so an unfolded proc-body
                // `returnImm` arrives with the result alone; treat that as empty
                // options rather than eating whatever sits underneath.
                let (result, options) = if f.stack.len() >= 2 {
                    let opts = pop(f);
                    let res = pop(f);
                    (res, opts)
                } else {
                    (pop(f), Value::empty())
                };
                f.failed_operands = vec![result.clone(), options.clone()];
                let c = crate::command::cmd_return(
                    self,
                    &[
                        Value::string("-options"),
                        options,
                        Value::string("-code"),
                        Value::int(i64::from(imm0(instr))),
                        Value::string("-level"),
                        Value::int(i64::from(imm_at(instr, 1))),
                        result,
                    ],
                );
                if let Err(c) = Self::deliver_sync(f, c) {
                    return Tick::Return(c);
                }
            }
            // `returnStk` is C-ordered — result on top, the return-options dict
            // under it — and applies the dict exactly as `return -options $opts
            // $result` would: `-code`/`-level` drive the completion (level 0 ⇒
            // the code takes effect immediately, level > 0 ⇒ `TCL_RETURN`
            // counted down at proc boundaries), and a malformed dict overrides
            // the result with its own error (C `INST_RETURN_STK` →
            // `Tcl_SetReturnOptions`). An outcome of TCL_OK (`-level 0 -code
            // ok`) pushes the result and *continues* — C only routes non-OK
            // codes to `processExceptionReturn`.
            Op::RETURN_STK => {
                let result = pop(f);
                let opts = pop(f);
                let c =
                    crate::command::cmd_return(self, &[Value::string("-options"), opts, result]);
                if let Err(c) = Self::deliver_sync(f, c) {
                    return Tick::Return(c);
                }
            }

            // Command dispatch / expr.
            Op::INVOKE_STK1 | Op::INVOKE_STK4 => {
                let argc = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < argc || argc == 0 {
                    return Tick::Return(err("invoke: stack underflow"));
                }
                let words = f.stack.split_off(f.stack.len() - argc);
                let in_procedure_body = f.is_proc || f.part_of_procedure;
                let release_compiled = instr.release_compiled.filter(|compiled| {
                    (in_procedure_body || !compiled.in_procedure_only)
                        && self.frame_compiled_locals_named(compiled.frame_local_words, &words)
                });
                if let Some(word) = release_compiled
                    .and_then(|compiled| compiled.script_word)
                    .and_then(|index| words.get(usize::from(index)))
                {
                    word.compile_as_script();
                }
                let entered = f
                    .take_entered_command()
                    .or_else(|| self.release_compiled_command(f, instr, &words));
                self.pending.release_compiled = release_compiled;
                // Evaluated directly, every command but the statement's own is
                // invoked from within another (C's nested `TclEvalEx`).
                self.pending.top_level_command = match f.role {
                    ActivationRole::TopLevel { direct: false } => true,
                    ActivationRole::TopLevel { direct: true } => {
                        instr.evaluation == tcl_runtime_api::CommandEvaluation::Direct
                            && instr.source_cmd_text.split_whitespace().next()
                                == Some(&*words[0].to_str())
                    }
                    _ => false,
                };
                let unit = f.release_units.current(instr).filter(|unit| {
                    instr
                        .release_binding
                        .is_some_and(|binding| binding.binds(unit.kind))
                });
                let procedure_body = in_procedure_body && release_compiled.is_some();
                let outer_body =
                    std::mem::replace(&mut self.pending.procedure_body.dispatch, procedure_body);
                self.pending.dispatched_words = DispatchedWords::Source;
                let dispatched = self.dispatch_words_in_unit(f, &words, entered.as_ref(), unit);
                self.pending.procedure_body.dispatch = outer_body;
                if matches!(dispatched, Ok(Some(_))) {
                    self.pending.procedure_body.deferred = procedure_body;
                }
                self.pending.release_compiled = None;
                self.pending.top_level_command = false;
                match dispatched {
                    Ok(Some(call)) => {
                        // A command finishing in an activation of its own
                        // fails after this invoke: keep its words for `INNER`.
                        if !matches!(call, Tick::Call { .. }) {
                            f.failed_operands = words;
                        }
                        return call;
                    }
                    Ok(None) => {}
                    Err(c) => {
                        // C logs only an error; a `TCL_RETURN` carrying `-code error` is
                        // raised at the procedure boundary, which logs the call instead.
                        if c.code == Code::Error && f.role != ActivationRole::AliasTarget {
                            let (cmd_text, line, enclosing) = f.asm.error_info(instr);
                            let msg = c.result.to_str().to_string();
                            self.log_command_with_enclosing(
                                &cmd_text,
                                Self::invoke_inner_context(
                                    instr,
                                    words,
                                    &cmd_text,
                                    self.runtime_version().emits_wide_instructions_only(),
                                ),
                                &enclosing,
                                &msg,
                                line,
                            );
                        }
                        return Tick::Return(c);
                    }
                }
            }

            // {*} argument expansion.
            // `EXPAND_START` records the current stack depth: every word pushed
            // after it belongs to the command being built. `EXPAND_STKTOP`
            // expands the top word (a list) in place. `INVOKE_EXPANDED` recovers
            // the post-expansion argument count from the marker and invokes.
            Op::EXPAND_START => {
                f.expand_markers.push(f.stack.len());
            }
            Op::EXPAND_STKTOP => {
                let Some(list_v) = f.stack.pop() else {
                    return Tick::Return(err("expand: stack underflow"));
                };
                match list_v.as_list() {
                    Ok(items) => f.stack.extend(items.iter().cloned()),
                    Err(e) => {
                        return Tick::Return(crate::command::completion_from_tcl_error(e));
                    }
                }
            }
            // `expandDrop` abandons the innermost expansion: pop its marker and
            // truncate the stack back to the depth `EXPAND_START` recorded (C
            // `INST_EXPAND_DROP` pops `CURR_DEPTH - marker` operands).
            Op::EXPAND_DROP => {
                if let Some(marker) = f.expand_markers.pop()
                    && marker <= f.stack.len()
                {
                    f.stack.truncate(marker);
                }
            }
            Op::INVOKE_EXPANDED => {
                let marker = f.expand_markers.pop().unwrap_or(f.stack.len());
                if f.stack.len() < marker {
                    return Tick::Return(err("invoke: stack underflow"));
                }
                let words = f.stack.split_off(marker);
                if words.is_empty() {
                    if let Err(c) = Self::deliver_sync(f, ok(Value::empty())) {
                        return Tick::Return(c);
                    }
                } else {
                    let entered = f.take_entered_command();
                    self.pending.release_compiled = None;
                    self.pending.dispatched_words = DispatchedWords::Source;
                    match self.dispatch_words_in_unit(f, &words, entered.as_ref(), None) {
                        Ok(Some(call)) => return call,
                        Ok(None) => {}
                        Err(c) => {
                            // C logs only an error; a `TCL_RETURN` carrying `-code error` is
                            // raised at the procedure boundary, which logs the call instead.
                            if c.code == Code::Error {
                                let (cmd_text, line, enclosing) = f.asm.error_info(instr);
                                let msg = c.result.to_str().to_string();
                                self.log_command_with_enclosing(
                                    &cmd_text,
                                    Self::invoke_inner_context(
                                        instr,
                                        words,
                                        &cmd_text,
                                        self.runtime_version().emits_wide_instructions_only(),
                                    ),
                                    &enclosing,
                                    &msg,
                                    line,
                                );
                            }
                            return Tick::Return(c);
                        }
                    }
                }
            }
            // Ensemble-rewrite invoke (C Tcl `INST_INVOKE_REPLACE`): operands are
            // `(objc, opnd)` — `objc` words sit on the stack with the resolved
            // implementation word on top. The first `opnd` original words (e.g.
            // `string equal`) are replaced by the popped implementation
            // (`::tcl::string::equal`); the effective command is
            // `impl + words[opnd..]`. Keep the replaced words available for a
            // native implementation's arity error (C's `TclInitRewriteEnsemble`).
            Op::INVOKE_REPLACE => {
                let objc = usize::try_from(imm0(instr)).unwrap_or(0);
                let opnd = usize::try_from(imm_at(instr, 1)).unwrap_or(0);
                let repl = pop(f);
                if f.stack.len() < objc {
                    return Tick::Return(err("invokeReplace: stack underflow"));
                }
                let words = f.stack.split_off(f.stack.len() - objc);
                // The entered outer ensemble protects this specialised range
                // from replay after argument-time mutation, but it is not the
                // command this opcode invokes. Tcl resolves the rewritten
                // implementation word after substitution, so an argument may
                // replace `::tcl::string::equal` for this very invocation.
                let _entered_range = f.take_entered_command();
                let mut rewritten = Vec::with_capacity(objc.saturating_sub(opnd) + 1);
                rewritten.push(repl);
                let removed = opnd.min(words.len());
                rewritten.extend_from_slice(&words[removed..]);
                self.pending.release_compiled = None;
                let rewrite = Rewrite {
                    source: invoke_replace_source(&words[..removed], &rewritten[0]),
                    inserted: 1,
                };
                let outer = std::mem::take(&mut self.pending.release_dispatch);
                let outcome = self.dispatch_rewritten(f, &rewritten, None, vec![rewrite]);
                self.pending.release_dispatch = outer;
                if matches!(outcome, Ok(Some(_))) {
                    self.pending.release_unit = None;
                }
                match outcome {
                    Ok(Some(call)) => return call,
                    Ok(None) => {}
                    Err(c) => {
                        // C logs only an error; a `TCL_RETURN` carrying `-code error` is
                        // raised at the procedure boundary, which logs the call instead.
                        if c.code == Code::Error && f.role != ActivationRole::AliasTarget {
                            let (cmd_text, line, enclosing) = f.asm.error_info(instr);
                            let msg = c.result.to_str().to_string();
                            self.log_command_with_enclosing(
                                &cmd_text,
                                Self::invoke_inner_context(
                                    instr,
                                    rewritten,
                                    &cmd_text,
                                    self.runtime_version().emits_wide_instructions_only(),
                                ),
                                &enclosing,
                                &msg,
                                line,
                            );
                        }
                        return Tick::Return(c);
                    }
                }
            }
            Op::EXPR_STK => {
                let s = pop(f).to_str();
                if let Some(expression) = self.expression_activation(&s) {
                    return Tick::PushActivation(expression);
                }
                match self.eval_expr(&s) {
                    Ok(v) => f.stack.push(v),
                    // Through `completion_from_tcl_error`, not `err`: a syntax
                    // error in the expression carries a `TCL PARSE EXPR …`
                    // `-errorcode` that a bare message would drop.
                    Err(e) => {
                        return Tick::Return(crate::command::completion_from_tcl_error(e));
                    }
                }
            }

            // Dicts (LVT form, proc bodies)
            // `dict set var k1 ?k2 …? value` — operands [Imm(N), Imm(slot)];
            // stack holds the N keys then the value. Writes the variable and
            // leaves the new dict on the stack (the codegen POPs it).
            Op::DICT_SET => {
                let nkeys = usize::try_from(imm0(instr)).unwrap_or(0);
                let name = lvt_name(imm_at(instr, 1));
                let value = pop(f);
                if f.stack.len() < nkeys || nkeys == 0 {
                    return Tick::Return(err("dictSet: stack underflow"));
                }
                let keys = f.stack.split_off(f.stack.len() - nkeys);
                let cur = self.get_var(&name).unwrap_or_else(Value::empty);
                match self.dict_set_path(&cur, &keys, value) {
                    Ok(result) => {
                        try_op!(self.set_var(&name, result.clone()));
                        f.stack.push(result);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            // `dict unset var k1 ?k2 …?` — operands [Imm(N), Imm(slot)]; stack
            // holds the N keys.
            Op::DICT_UNSET => {
                let nkeys = usize::try_from(imm0(instr)).unwrap_or(0);
                let name = lvt_name(imm_at(instr, 1));
                if f.stack.len() < nkeys || nkeys == 0 {
                    return Tick::Return(err("dictUnset: stack underflow"));
                }
                let keys = f.stack.split_off(f.stack.len() - nkeys);
                let cur = self.get_var(&name).unwrap_or_else(Value::empty);
                match self.dict_unset_path(&cur, &keys) {
                    Ok(result) => {
                        try_op!(self.set_var(&name, result.clone()));
                        f.stack.push(result);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            // `dict incr var key ?amount?` — operands [Imm(amount), Imm(slot)];
            // stack holds the key.
            Op::DICT_INCR_IMM => {
                let amount = i64::from(imm0(instr));
                let name = lvt_name(imm_at(instr, 1));
                let key = pop(f).to_str().to_string();
                let cur = self.get_var(&name).unwrap_or_else(Value::empty);
                let inc = Value::int(amount);
                let updated = self.dict_update_single(&cur, &key, |old| {
                    // The same tower addition `incr` uses (`value_ops::int_add`):
                    // a sum past `i64` promotes to `i128` and past that to an
                    // arbitrary-precision bignum rather than erroring, matching
                    // tclsh.
                    crate::cmd_dict::dict_incr(old, &inc)
                });
                match updated {
                    Ok(result) => {
                        try_op!(self.set_var(&name, result.clone()));
                        f.stack.push(result);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            // `dict append var key value` — operand [Imm(slot)]; stack holds the
            // key then the value.
            Op::DICT_APPEND => {
                let name = lvt_name(imm0(instr));
                let value = pop(f);
                let key = pop(f).to_str().to_string();
                let cur = self.get_var(&name).unwrap_or_else(Value::empty);
                let updated = self.dict_update_single(&cur, &key, |old| {
                    let mut s = old.map_or_default(|v| v.to_str().to_string());
                    s.push_str(&value.to_str());
                    Ok(Value::string(s))
                });
                match updated {
                    Ok(result) => {
                        try_op!(self.set_var(&name, result.clone()));
                        f.stack.push(result);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            // `dict lappend var key value` — operand [Imm(slot)]; stack holds the
            // key then the value.
            Op::DICT_LAPPEND => {
                let name = lvt_name(imm0(instr));
                let value = pop(f);
                let key = pop(f).to_str().to_string();
                let cur = self.get_var(&name).unwrap_or_else(Value::empty);
                let updated = self.dict_update_single(&cur, &key, |old| {
                    let mut items = match old {
                        Some(v) => (*v.as_list().map_err(|e| err(e.message))?).clone(),
                        None => Vec::new(),
                    };
                    items.push(value.clone());
                    Ok(Value::list(items))
                });
                match updated {
                    Ok(result) => {
                        try_op!(self.set_var(&name, result.clone()));
                        f.stack.push(result);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            // `dict get $d k1 ?k2 …?` — operand [Imm(N)]; stack holds the dict
            // then the N keys. Leaves the looked-up value on the stack.
            Op::DICT_GET => {
                let nkeys = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < nkeys + 1 {
                    return Tick::Return(err("dictGet: stack underflow"));
                }
                let keys = f.stack.split_off(f.stack.len() - nkeys);
                let mut cur = pop(f);
                for k in &keys {
                    let ps = match self.dict_value_pairs(&cur) {
                        Ok(p) => p,
                        Err(c) => return Tick::Return(c),
                    };
                    let ks = k.to_text();
                    match ps.iter().find(|(pk, _)| pk.to_text() == ks) {
                        Some((_, v)) => cur = v.clone(),
                        None => {
                            return Tick::Return(
                                self.cmd_error(tcl_cmd_core::dict::key_not_known(&ks.to_unicode())),
                            );
                        }
                    }
                }
                f.stack.push(cur);
            }
            // `dict getdef $d k1 ?k2 …? default` — operand [Imm(N)]; stack holds
            // the dict, the N keys, then the default (C `INST_DICT_GET_DEF`). A
            // key missing at any depth yields the default; a *malformed* dict
            // still errors (C walks the path with `DICT_PATH_EXISTS`, which
            // distinguishes "absent" from "not a dictionary").
            Op::DICT_GET_DEF => {
                let nkeys = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < nkeys + 2 {
                    return Tick::Return(err("dictGetDef: stack underflow"));
                }
                let default = pop(f);
                let keys = f.stack.split_off(f.stack.len() - nkeys);
                let mut cur = pop(f);
                let mut found = true;
                for k in &keys {
                    let ps = match self.dict_value_pairs(&cur) {
                        Ok(p) => p,
                        Err(c) => return Tick::Return(c),
                    };
                    let ks = k.to_text();
                    if let Some((_, v)) = ps.iter().find(|(pk, _)| pk.to_text() == ks) {
                        cur = v.clone();
                    } else {
                        found = false;
                        break;
                    }
                }
                f.stack.push(if found { cur } else { default });
            }
            // `dict exists $d k1 ?k2 …?` — operand [Imm(N)]; stack holds the dict
            // then the N keys. Leaves a boolean on the stack.
            Op::DICT_EXISTS => {
                let nkeys = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < nkeys + 1 {
                    return Tick::Return(err("dictExists: stack underflow"));
                }
                let keys = f.stack.split_off(f.stack.len() - nkeys);
                let mut cur = pop(f);
                let mut found = true;
                for k in &keys {
                    let Ok(ps) = self.dict_value_pairs(&cur) else {
                        found = false;
                        break;
                    };
                    let ks = k.to_text();
                    if let Some((_, v)) = ps.iter().find(|(pk, _)| pk.to_text() == ks) {
                        cur = v.clone();
                    } else {
                        found = false;
                        break;
                    }
                }
                f.stack.push(Value::bool(found));
            }

            // Reverse the top `N` stack elements in place (C Tcl `INST_REVERSE`;
            // operand = N). Used to reorder operands an inline emitter pushed in
            // the convenient order.
            Op::REVERSE => {
                let n = usize::try_from(imm0(instr)).unwrap_or(0);
                let len = f.stack.len();
                if n > len {
                    return Tick::Return(err("reverse: stack underflow"));
                }
                f.stack[len - n..].reverse();
            }
            // `[lindex $list i1 i2 …]` with ≥ 2 indices — C
            // `INST_LIST_INDEX_MULTI` (`tclExecute.c:4833-4858`); operand =
            // list + index count. The list is deepest, then the indices. C
            // hands the whole run to `TclLindexFlat`, where each index is *one*
            // spec (never re-split as an index list), an out-of-range index
            // yields the empty string, and a malformed one returns `NULL` →
            // `goto gotError` (`bad index "foo": …`).
            Op::LINDEX_MULTI => {
                let opnd = usize::try_from(imm0(instr)).unwrap_or(0);
                if opnd == 0 || f.stack.len() < opnd {
                    return Tick::Return(err("lindexMulti: stack underflow"));
                }
                let items = f.stack.split_off(f.stack.len() - opnd);
                let Some((list, idxs)) = items.split_first() else {
                    return Tick::Return(err("lindexMulti: stack underflow"));
                };
                match tcl_cmd_core::list::lindex_flat(self, list, idxs) {
                    Ok(v) => f.stack.push(v),
                    Err(e) => return Tick::Return(self.cmd_error(e)),
                }
            }
            // `string replace $s $first $last $new` — C Tcl `INST_STR_REPLACE`.
            // Stack holds the string, the first index, the last index, then the
            // replacement (top). Character-indexed, `end`/`end±N` aware.
            Op::STR_REPLACE => {
                let newstr = pop(f);
                let last = pop(f);
                let first = pop(f);
                let value = pop(f);
                let release = self.runtime_version();
                match tcl_cmd_core::string::replace_compiled(
                    self,
                    &[value, first, last, newstr],
                    release,
                ) {
                    Ok(value) => f.stack.push(value),
                    Err(error) => return Tick::Return(self.cmd_error(error)),
                }
            }
            // `lset var ?index? value` (single index, or a `{i j …}` index
            // list) — C Tcl `INST_LSET_LIST`. Stack holds the index list, the
            // new value, then the list (top); leaves the rebuilt list.
            Op::LSET_LIST => {
                let list = pop(f);
                let value = pop(f);
                let index_list = pop(f);
                let release = self.runtime_version();
                match tcl_cmd_core::list::lset(
                    self,
                    &list,
                    std::slice::from_ref(&index_list),
                    value,
                    release,
                ) {
                    Ok(r) => f.stack.push(r),
                    Err(e) => return Tick::Return(self.cmd_error(e)),
                }
            }
            // `lset var i1 i2 ?…? value` (≥ 2 flat indices) — C Tcl
            // `INST_LSET_FLAT`; operand = index-count + 2. Stack holds the
            // indices (deepest first), the value, then the list (top).
            Op::LSET_FLAT => {
                let num_indices = usize::try_from(imm0(instr) - 2).unwrap_or(0);
                let list = pop(f);
                let value = pop(f);
                if f.stack.len() < num_indices {
                    return Tick::Return(err("lsetFlat: stack underflow"));
                }
                let path = f.stack.split_off(f.stack.len() - num_indices);
                let release = self.runtime_version();
                match tcl_cmd_core::list::lset(self, &list, &path, value, release) {
                    Ok(r) => f.stack.push(r),
                    Err(e) => return Tick::Return(self.cmd_error(e)),
                }
            }
            // `[regexp $pat $str]` in value position — operand [Imm(cflags)];
            // stack holds the pattern then the string (string on top, matching
            // C Tcl's `INST_REGEXP`: valuePtr = OBJ_AT_TOS, value2Ptr =
            // OBJ_UNDER_TOS). `cflags` carries the regexp compile flags; only the
            // `TCL_REG_NOCASE` bit (010 octal = 8) is meaningful here, since the
            // codegen routes `-nocase` glob-equivalents through `STR_MATCH` and
            // emits `TCL_REG_ADVANCED` (3) for the plain form. Leaves the match
            // boolean on the stack.
            Op::REGEXP => {
                const TCL_REG_NOCASE: i32 = 0o10;
                let nocase = imm0(instr) & TCL_REG_NOCASE != 0;
                let s = pop(f).to_char_str();
                let pat = pop(f).to_pattern_str();
                let version = self.runtime_version();
                match crate::cmd_regexp::regexp_matches(&pat, &s, nocase, version) {
                    Ok(m) => f.stack.push(Value::bool(m)),
                    // The command's error, `TclRegError`'s code included.
                    Err(detail) => {
                        return Tick::Return(crate::cmd_regexp::regex_err(
                            &tcl_cmd_core::regex::compile_error(version, detail.as_bytes()),
                        ));
                    }
                }
            }
            // `[string is CLASS $str]` per-character class test — operand
            // [Imm(class-id)]; pops the string, pushes a boolean. Mirrors C Tcl's
            // `INST_STR_CLASS`: the empty string matches, otherwise every
            // character must satisfy the class comparator, reading the value by
            // the release's indexed units.
            Op::STR_CLASS => {
                let class_id = u8::try_from(imm0(instr)).unwrap_or(u8::MAX);
                let Some(class) = tcl_bytecode::str_class_name(class_id) else {
                    return Tick::Return(err(format!("strclass: bad class id {class_id}")));
                };
                let s = pop(f).to_char_str();
                let member = tcl_cmd_core::string_is::compiled_class_member(
                    class,
                    &s,
                    self.runtime_version(),
                );
                f.stack.push(Value::bool(member));
            }
            // `numericType` — pops a value, pushes its numeric-tower code (C Tcl
            // `INST_NUM_TYPE` / `GetNumberFromObj`): 0 = not a number,
            // `TCL_NUMBER_INT` = 2, `TCL_NUMBER_BIG` = 3, `TCL_NUMBER_DOUBLE` = 4,
            // `TCL_NUMBER_NAN` = 5. The `string is integer/double` inline forms
            // test this against `<= 3` (integer) or `!= 0` (double/any numeric).
            // 8.6 splits its integers by width instead: 1 for a C `int`, 2 for
            // a wide integer and 3 past that, and tests `string is integer`
            // against `== 1`.
            Op::NUMERIC_TYPE => {
                use tcl_syntax::number::{Number, parse_whole};
                let v = pop(f);
                let text = v.to_str();
                let release = self.runtime_version();
                let code = match parse_whole(&text) {
                    Some(Number::Int(_) | Number::Big { .. })
                        if release.numeric_type_tells_c_int() =>
                    {
                        if tcl_cmd_core::index::reads_as_c_int(&text, release) {
                            1
                        } else if tcl_cmd_core::index::reads_as_wide(&text, release) {
                            2
                        } else {
                            3
                        }
                    }
                    Some(Number::Int(_)) => 2,
                    Some(Number::Big { .. }) => 3,
                    Some(Number::Double(_)) => 4,
                    Some(Number::Nan { .. }) => 5,
                    None => 0,
                };
                f.stack.push(Value::int(code));
            }

            // `tailcall cmd ?arg …?` — operand = word count including the
            // `"tailcall"` prefix word the codegen pushes first. Drop that prefix
            // and hand `[cmd, arg, …]` to the trampoline, which runs it in the
            // caller's activation once this proc unwinds (C Tcl `INST_TAILCALL`).
            Op::TAILCALL => {
                let count = usize::try_from(imm0(instr)).unwrap_or(0);
                if f.stack.len() < count || count == 0 {
                    return Tick::Return(err("tailcall: stack underflow"));
                }
                let mut words = f.stack.split_off(f.stack.len() - count);
                // Drop the leading `"tailcall"` word (the current namespace
                // from 9.1, which the tailcall resolves in regardless).
                words.remove(0);
                return Tick::Tailcall(words);
            }

            // Termination.
            Op::DONE => {
                return Tick::Return(Completion::new(
                    Code::Ok,
                    f.stack
                        .last()
                        .cloned()
                        .unwrap_or_else(|| f.last_result.clone()),
                    f.last_options.clone(),
                ));
            }

            // The compiled catch epilogue's reads (C `INST_PUSH_RESULT`/
            // `INST_PUSH_RETURN_CODE`/`INST_PUSH_RETURN_OPTS`): after a range
            // absorbed a completion they report *it*; on the fall-through (no
            // catch fired) path they report the current result / an ok options
            // dict, as C's untouched interp state would.
            Op::PUSH_RESULT => {
                let v = Self::innermost_caught(f)
                    .map_or_else(|| f.last_result.clone(), |c| c.result.clone());
                f.stack.push(v);
            }
            Op::PUSH_RETURN_CODE => {
                let code = Self::innermost_caught(f).map_or(0, |c| c.code.as_int());
                f.stack.push(Value::int(code));
            }
            Op::PUSH_RETURN_OPTS => {
                let opts = Self::innermost_caught(f).map_or_else(
                    || {
                        crate::command::completion_options(&Completion::new(
                            Code::Ok,
                            f.last_result.clone(),
                            f.last_options.clone(),
                        ))
                    },
                    |c| c.options.clone(),
                );
                f.stack.push(opts);
            }
            // Pop a (non-ok) return code and branch into the 5-slot `jump1`
            // table the compiler lays out right after this instruction: target
            // byte = `2*code − 1` past the opcode, error (1) first; anything
            // outside `error..continue` lands on the fifth slot (C
            // `INST_RETURN_CODE_BRANCH`, which panics on TCL_OK / non-integers
            // — the VM errors instead of aborting).
            Op::RETURN_CODE_BRANCH => {
                let Ok(code) = pop(f).as_int() else {
                    return Tick::Return(err("returnCodeBranch: TOS not a return code"));
                };
                if code == 0 {
                    return Tick::Return(err("returnCodeBranch: TOS is TCL_OK"));
                }
                let code = if (1..=4).contains(&code) { code } else { 5 };
                let target_off = instr.offset + 2 * i32::try_from(code).unwrap_or(5) - 1;
                match f.off2idx.get(&target_off) {
                    Some(&idx) => f.pc = idx,
                    None => {
                        return Tick::Return(err("returnCodeBranch: no jump table"));
                    }
                }
            }
            // Evaluate a popped script string and push its result — value-position
            // multi-command substitution `[a; b]`. A non-OK
            // completion unwinds like any other command error.
            Op::EVAL_STK => {
                // Run the script on the *explicit* stack (a transparent script
                // frame) rather than a nested drive, so a `yield` inside it stays
                // yieldable. Its result/`break`/`continue`/error
                // is delivered to this frame by `unwind` exactly as the old inline
                // push/`Tick::Return` did.
                let script = pop(f).to_str().to_string();
                // A command substitution's script: `errorLine` counts from the
                // line before the one its `[` is on.
                let line_base = instr.nested_script_line.saturating_sub(1);
                match self.compile_script_cached(&script) {
                    Ok(script) => {
                        self.pending.script_line_base = line_base;
                        return Tick::PushScript {
                            script,
                            label: None,
                            cleanup_proc: None,
                            fatal_tail: None,
                            namespace: ScriptNamespace::Inherit,
                        };
                    }
                    Err(e) => return Tick::Return(err(e.message)),
                }
            }

            // Introspection (C Tcl's "general introspector" instructions)
            // Each routes through the same core its command form uses, so the
            // compiled and dispatched paths cannot drift.
            Op::CURRENT_NAMESPACE => {
                f.stack.push(tcl_cmd_core::namespace::current(self));
            }
            Op::INFO_LEVEL_NUM => {
                match tcl_cmd_core::info::level(self, None, self.runtime_version()) {
                    Ok(v) => f.stack.push(v),
                    Err(e) => return Tick::Return(err(e.message())),
                }
            }
            Op::INFO_LEVEL_ARGS => {
                let n = pop(f);
                match tcl_cmd_core::info::level(self, Some(&n), self.runtime_version()) {
                    Ok(v) => f.stack.push(v),
                    Err(e) => return Tick::Return(err(e.message())),
                }
            }
            // `resolveCmd` never errors — an unresolved name pushes the empty
            // string (C `INST_RESOLVE_COMMAND`); `originCmd` follows the import
            // chain and errors when the name resolves to nothing.
            Op::RESOLVE_CMD => {
                let name = pop(f).to_str();
                let fqn = if self.lookup_command(&name).is_some() {
                    self.resolve_command_fqn(self.current_ns(), &name)
                        .map_or_else(Value::empty, |key| Value::string(format!("::{key}")))
                } else {
                    Value::empty()
                };
                f.stack.push(fqn);
            }
            Op::ORIGIN_CMD => {
                let name = pop(f).to_str();
                match self.resolve_command_fqn(self.current_ns(), &name) {
                    Some(key) if self.lookup_command(&name).is_some() => {
                        let origin = self.command_origin_key(&key);
                        f.stack.push(Value::string(format!("::{origin}")));
                    }
                    _ => {
                        return Tick::Return(command_lookup_error(&name));
                    }
                }
            }
            // `clockRead <which>` reads the same host clock `clock clicks` /
            // `clock seconds` do (`cmd_clock`), so the opcode and the command
            // agree. C: 0 = clicks (wide clicks — microseconds here, as
            // `clock clicks` returns), 1 = µs, 2 = ms, 3 = s.
            Op::CLOCK_READ => {
                let clock = self.host_rc();
                let clock = clock.clock();
                let wide = match imm0(instr) {
                    2 => i64::try_from(clock.now_millis()).unwrap_or(i64::MAX),
                    3 => clock.now_secs(),
                    // 0 (clicks) and 1 (microseconds) read the same counter.
                    _ => i64::try_from(clock.now_micros()).unwrap_or(i64::MAX),
                };
                f.stack.push(Value::int(wide));
            }

            // -- coroutines (C `INST_YIELD` / `INST_YIELD_TO_INVOKE` /
            // `INST_COROUTINE_NAME`) --
            // The compiled `yield`/`yieldto` record their suspend request through
            // the very core the builtins use (`cmd_coro::request_*`, boundary
            // checks included) and then drain it into the `Tick::Suspend` the
            // builtin path gets from `dispatch_words`. C pops the yielded value
            // and pushes the resume value in its place (`pc++; cleanup = 1;
            // TEBC_YIELD()`), which is exactly what popping here plus `resume`'s
            // delivered-value push does.
            Op::YIELD => {
                let value = pop(f);
                if let Err(c) = crate::cmd_coro::request_yield(self, value) {
                    return Tick::Return(c);
                }
                if let Some(req) = self.coro.pending.take() {
                    return Tick::Suspend(req);
                }
            }
            // TOS is the command list to run in the resuming context; `resume`
            // runs it there and its result lands where the list was.
            Op::YIELD_TO_INVOKE => {
                let words = match pop(f).as_list() {
                    Ok(w) => w,
                    Err(e) => return Tick::Return(err(e.message)),
                };
                if let Err(c) = crate::cmd_coro::request_yieldto(self, &words) {
                    return Tick::Return(c);
                }
                if let Some(req) = self.coro.pending.take() {
                    return Tick::Suspend(req);
                }
            }
            Op::CORO_NAME => {
                f.stack.push(crate::cmd_coro::current_coroutine(self));
            }

            // TclOO (C's "start of TclOO support instructions" block)
            // Each routes through the core its command form uses: `self object`,
            // `info object class`/`namespace`/`isa object`, `next`, `nextto`. The
            // context checks are the opcodes' own, since C's compiled forms report
            // "X may only be called from inside a method" where the command forms
            // report an unresolvable command name.
            Op::TCLOO_SELF => match crate::cmd_oo::current_object_name(self) {
                Some(name) => f.stack.push(name),
                None => {
                    return Tick::Return(crate::cmd_oo::context_required("self"));
                }
            },
            Op::TCLOO_IS_OBJECT => {
                let name = pop(f);
                f.stack
                    .push(Value::bool(crate::cmd_oo::is_object(self, &name)));
            }
            Op::TCLOO_CLASS => {
                let name = pop(f);
                match crate::cmd_oo::object_key(self, &name) {
                    Ok(key) => {
                        let v = crate::cmd_oo::object_class_name(self, key);
                        f.stack.push(v);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            Op::TCLOO_NS => {
                let name = pop(f);
                match crate::cmd_oo::object_key(self, &name) {
                    Ok(key) => {
                        let v = crate::cmd_oo::object_namespace_name(self, key);
                        f.stack.push(v);
                    }
                    Err(c) => return Tick::Return(c),
                }
            }
            Op::TCLOO_NEXT | Op::TCLOO_NEXT_CLASS => {
                let nextto = instr.op == Op::TCLOO_NEXT_CLASS;
                if let Some(tick) = try_op!(self.tcloo_next(f, instr, nextto)) {
                    return tick;
                }
            }
        }

        Tick::Continue
    }

    /// The `tclooNext` / `tclooNextClass` opcodes (`nextto` when `nextto` is set).
    ///
    /// The operand counts *all* the words C pushed, the first being the
    /// `next`/`nextto` command word itself (C's `skip`), so the arguments are
    /// `words[1..]` — which for `nextto` still starts with the class, exactly what
    /// its core expects. The method-context check is the opcode's own: C's
    /// compiled forms report "`next` may only be called from inside a method"
    /// where the command forms report an unresolvable command name.
    fn tcloo_next(
        &mut self,
        f: &mut Frame,
        instr: &Instruction,
        nextto: bool,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let (mnemonic, verb) = if nextto {
            ("tclooNextClass", "nextto")
        } else {
            ("tclooNext", "next")
        };
        let words = take_words(f, instr, mnemonic)?;
        if !crate::cmd_oo::in_method(self) {
            return Err(crate::cmd_oo::context_required(verb));
        }
        let args = &words[1..];
        let res = if nextto {
            crate::cmd_oo::cmd_nextto(self, args)
        } else {
            crate::cmd_oo::cmd_next(self, args)
        };
        self.settle_native_dispatch(f, res)
    }

    /// Dispatch a fully-assembled command word list. Returns `Some(Tick::Call)`
    /// for a proc (the trampoline performs the activation), `None` when a builtin
    /// ran and pushed its result, or `Err` to unwind on a non-`OK` completion or
    /// an unknown command.
    fn dispatch_words(
        &mut self,
        f: &mut Frame,
        words: &[Value],
    ) -> Result<Option<Tick>, Completion<Value>> {
        self.dispatch_words_in_unit(f, words, None, None)
    }

    /// [`Self::dispatch_words_with_entered`] for an invocation the release
    /// compiled into `unit`, which the activations the command runs its body
    /// in inherit.
    fn dispatch_words_in_unit(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        entered: Option<&EnteredCommand>,
        unit: Option<crate::release_units::InheritedUnit>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let outer = std::mem::replace(&mut self.pending.release_dispatch, unit);
        let dispatched = self.dispatch_words_with_entered(f, words, entered);
        self.pending.release_dispatch = outer;
        if matches!(dispatched, Ok(Some(_))) {
            self.pending.release_unit = unit;
        }
        dispatched
    }

    /// Dispatch with an optional command token captured at the command-head
    /// push. Arguments are the already-substituted values; the captured token
    /// changes only command selection and never replays them.
    fn dispatch_words_with_entered(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        entered: Option<&EnteredCommand>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let dispatched_words = std::mem::take(&mut self.pending.dispatched_words);
        // Every dispatched command is charged against the `commands` limit
        // before anything runs, so an armed budget bounds the work exactly.
        if let Some(stopped) = self
            .charge_command()
            .or_else(|| self.rewinding_stops(&words[0].to_str(), &words[1..]))
        {
            self.rewrites.clear();
            return Err(stopped);
        }
        // M16.3 fast path: nothing registered that could fire — dispatch
        // untraced (the common case pays one empty check).  Being inside a
        // trace callback is *not* a reason to skip: only the step machinery is
        // gated then, inside `exec_traces_can_fire`.
        if !self.exec_traces_can_fire() {
            return self.dispatch_words_inner(f, words, None, entered);
        }
        let source = (dispatched_words == DispatchedWords::Source)
            .then(|| Self::current_command_text(f))
            .flatten()
            .map(|(text, ..)| text)
            .filter(|text| !text.is_empty());
        self.dispatch_words_traced(f, words, entered, source)
    }

    /// Resolve the trace owner and take the own-trace snapshot for one invoke.
    /// A retained specialised entry had no execution trace at command entry, so
    /// traces added by its arguments are deliberately absent from the snapshot.
    fn dispatch_trace_owner(
        &mut self,
        name: &str,
        entered: Option<&EnteredCommand>,
    ) -> (CommandSidecarHandle, Vec<Rc<CmdTraceEntry>>) {
        let sidecar = entered.map_or_else(
            || {
                let key = self
                    .resolve_command_fqn(self.current_ns(), name)
                    .unwrap_or_default();
                let key = self.renamed_command_key(CommandSidecarKey::visible(key));
                self.active_sidecar(key)
            },
            |entered| entered.sidecar.clone(),
        );
        let own = if entered.is_some() {
            Vec::new()
        } else {
            sidecar
                .key()
                .and_then(|key| self.exec_traces.get(&key).cloned())
                .unwrap_or_default()
        };
        (sidecar, own)
    }

    /// Validate the command owner and snapshot the step-capable traces which
    /// own its body immediately after all `enter` callbacks have completed and
    /// immediately before dispatch.
    ///
    /// C Tcl lets an `enter` callback add a `leave`/step trace for this same
    /// invocation. Step scopes are fixed at this point; leave traces are looked
    /// up live at settlement, but only when this validated owner already had an
    /// execution trace at entry. Generic dispatch also re-resolves the invoked
    /// spelling after the callbacks: if a callback renamed, deleted, or
    /// replaced the entry-time owner, its traces do not own the different
    /// command selected by that re-resolution. An already-resolved invocation
    /// passes no name and continues to own its captured command through
    /// relocation.
    fn post_enter_trace_snapshot(
        &self,
        generic_name: Option<&str>,
        sidecar: &CommandSidecarHandle,
        entered: bool,
    ) -> Option<Vec<Rc<CmdTraceEntry>>> {
        // A specialised entered token had no execution trace before argument
        // substitution. A trace added by an argument belongs only to a later
        // invocation, even though this helper runs immediately before dispatch.
        if entered {
            return None;
        }
        let owner = sidecar.key()?;
        if let Some(name) = generic_name {
            let resolved = self
                .resolve_command_fqn(self.current_ns(), name)
                .map(CommandSidecarKey::visible)
                .map(|key| self.renamed_command_key(key));
            if resolved.as_ref() != Some(&owner) {
                return None;
            }
        }
        Some(self.exec_traces.get(&owner).cloned().unwrap_or_default())
    }

    /// Install the step scopes from the post-enter body-owner snapshot.
    fn push_exec_step_scopes(
        &mut self,
        sidecar: &CommandSidecarHandle,
        own: &[Rc<CmdTraceEntry>],
    ) -> usize {
        let mut pushed = 0usize;
        for entry in own.iter().rev() {
            if !sidecar.is_attached() {
                break;
            }
            if !self.exec_trace_entry_live(sidecar, entry) {
                continue;
            }
            // A recursive call finds the trace stepping already.
            let stepping = self
                .exec_step_scopes
                .iter()
                .any(|scope| Rc::ptr_eq(&scope.entry, entry));
            if !stepping && (entry.has_op("enterstep") || entry.has_op("leavestep")) {
                if self.exec_step_scopes.is_empty() {
                    self.bump_trace_deopt_epoch();
                }
                self.exec_step_scopes.push(ExecStepScope {
                    entry: Rc::clone(entry),
                    key: sidecar.clone(),
                });
                pushed += 1;
            }
        }
        pushed
    }

    /// Whether the `enterstep`/`leavestep` machinery may fire right now. This
    /// is C's one read of `INTERP_TRACE_IN_PROGRESS` — `TclCheckInterpTraces`
    /// (`tclTrace.c` 9.0.4:1426) returns immediately while an execution
    /// callback is running, so the callback's own commands are never
    /// step-observed. Scopes are still *pushed* while one runs, as C still
    /// installs its interp trace; only the firing is gated.
    pub(crate) fn step_scopes_can_fire(&self) -> bool {
        !self.exec_step_scopes.is_empty() && !self.trace_in_progress.get()
    }

    /// The step scopes to fire for this command — empty while an execution
    /// callback is running (see [`Self::step_scopes_can_fire`]).
    fn step_scopes_to_fire(&self) -> Vec<ExecStepScope> {
        if self.step_scopes_can_fire() {
            self.exec_step_scopes.clone()
        } else {
            Vec::new()
        }
    }

    /// Whether this dispatch needs the traced path at all. Being inside a trace
    /// callback is *not* a reason to skip it: C's `TclCheckExecutionTraces`
    /// (:1301) never consults the flag, so a command a callback dispatches
    /// still fires its own `enter`/`leave` traces — only the step machinery is
    /// gated. Re-entering the *same* trace is bounded per trace instead, by
    /// `CmdTraceEntry::firing` in [`Vm::run_cmd_trace_callback`].
    fn exec_traces_can_fire(&self) -> bool {
        !self.exec_traces.is_empty() || self.step_scopes_can_fire()
    }

    /// Fire `enterstep` for every active step scope.
    fn fire_enter_steps(
        &mut self,
        cmd_string: &str,
        source: &str,
    ) -> Result<(), Completion<Value>> {
        for scope in self.step_scopes_to_fire() {
            if scope.active_for("enterstep") && self.exec_trace_entry_live(&scope.key, &scope.entry)
            {
                self.fire_enter(&scope.entry, "enterstep", cmd_string, source)?;
            }
        }
        Ok(())
    }

    /// Fire the command's own `enter` traces, newest first.
    fn fire_enter_traces(
        &mut self,
        sidecar: &CommandSidecarHandle,
        own: &[Rc<CmdTraceEntry>],
        cmd_string: &str,
        source: &str,
    ) -> Result<(), Completion<Value>> {
        for entry in own.iter().rev() {
            if !sidecar.is_attached() {
                break;
            }
            if entry.has_op("enter") && self.exec_trace_entry_live(sidecar, entry) {
                self.fire_enter(entry, "enter", cmd_string, source)?;
            }
        }
        Ok(())
    }

    /// Run one callback before a command, which a failure keeps from running.
    /// The callback's own commands make C forget which words the command
    /// stands for (`TclResetRewriteEnsemble`).
    fn fire_enter(
        &mut self,
        entry: &CmdTraceEntry,
        op: &str,
        cmd_string: &str,
        source: &str,
    ) -> Result<(), Completion<Value>> {
        if entry.firing() {
            return Ok(());
        }
        self.rewrites.clear();
        let c = self.run_cmd_trace_callback(entry, &[Value::string(cmd_string), Value::string(op)]);
        if c.code.is_ok() {
            return Ok(());
        }
        Err(self.exec_trace_failed("enter", source, false, c))
    }

    /// The traced dispatch path (M16.3): fire `enterstep` for every active
    /// step scope and `enter` for the command's own execution traces (a trace
    /// error aborts the command with that error — tclsh-pinned), push the
    /// command's own step scopes, dispatch, then settle the leave side — for
    /// synchronous completions here, for deferred bodies when their frame
    /// unwinds (the context rides on the frame via `pending_exec_leave`).
    fn dispatch_words_traced(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        entered: Option<&EnteredCommand>,
        source: Option<String>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let name = words[0].to_str();
        // C looks for the handler of an unknown command before any trace.
        if entered.is_none() && self.lookup_command(&name).is_none() {
            return self.dispatch_words_inner(f, words, None, None);
        }
        // The complete current command, list-merged (tclsh-pinned shape:
        // `p one {t w o}`).
        let cmd_string = Value::list(words.to_vec()).to_str().to_string();
        let source = source.unwrap_or_else(|| cmd_string.clone());
        self.fire_enter_steps(&cmd_string, &source)?;
        // A retained entry represents a command that was specialised while it
        // had no execution trace. A trace installed by one of its argument
        // substitutions applies only to later invocations in C Tcl; consulting
        // the live table here would make it fire retroactively. When a trace
        // already existed at command entry no token was retained, so ordinary
        // live lookup remains correct for that generic invocation. The owner
        // resolver also follows an open rename window to the command's moved
        // trace list while leaving `cmd_string` in the caller's spelling.
        let (sidecar, own_at_entry) = self.dispatch_trace_owner(&name, entered);
        self.fire_enter_traces(&sidecar, &own_at_entry, &cmd_string, &source)?;
        let post_enter = self.post_enter_trace_snapshot(Some(&name), &sidecar, entered.is_some());
        let leave_owner =
            (!own_at_entry.is_empty() && post_enter.is_some()).then(|| sidecar.clone());
        let pushed =
            self.push_exec_step_scopes(&sidecar, post_enter.as_deref().unwrap_or_default());
        let ctx = ExecLeaveCtx {
            cmd_string,
            source,
            leave_owner,
            step_scopes: pushed,
        };
        match self.dispatch_words_inner(f, words, Some(&sidecar), entered) {
            Ok(Some(tick)) => {
                match &tick {
                    // The body runs on a pushed frame: the context rides
                    // along and settles when that frame completes.
                    Tick::Call { .. }
                    | Tick::PushScript { .. }
                    | Tick::PushCatch(_)
                    | Tick::PushSubst { .. }
                    | Tick::PushEachLoop { .. }
                    | Tick::PushTry { .. }
                    | Tick::PushPackage(_)
                    | Tick::PushDictBody(_)
                    | Tick::PushActivation(_) => {
                        // An alias or ensemble adds its own around its
                        // target's, which settles first.
                        self.pending_exec_leave.insert(0, ctx);
                    }
                    // Control shapes with no owning frame (a traced `yield` /
                    // `tailcall` builtin itself): settle with an empty ok —
                    // their real result forms elsewhere.
                    Tick::Continue | Tick::Return(_) | Tick::Tailcall(_) | Tick::Suspend(_) => {
                        let _ = self.finish_exec_leave(&ctx, &ok(Value::empty()));
                    }
                }
                Ok(Some(tick))
            }
            Ok(None) => {
                // Synchronous completion: the result is on top of `f`'s stack.
                let result = f.stack.last().cloned().unwrap_or_else(Value::empty);
                match self.finish_exec_leave(&ctx, &ok(result)) {
                    None => Ok(None),
                    Some(replacement) => {
                        // A leave-trace error replaces the command's result
                        // (tclsh-pinned: LEAVEFAIL).
                        f.stack.pop();
                        Err(replacement)
                    }
                }
            }
            Err(c) => match self.finish_exec_leave(&ctx, &c) {
                None => Err(c),
                Some(replacement) => Err(replacement),
            },
        }
    }

    /// An execution trace called before (`enter`) or after (`leave`) the
    /// command `source` spells completed with `c`. From 8.6 C names a failed
    /// one in a frame of its own and the command is not logged again; before,
    /// the failure is the command's, which logs it as any other. 8.4 then
    /// drops the trace's own frames and `errorCode`, unless the command had failed already.
    fn exec_trace_failed(
        &mut self,
        op: &str,
        source: &str,
        command_failed: bool,
        mut c: Completion<Value>,
    ) -> Completion<Value> {
        if c.code != Code::Error {
            return c;
        }
        let version = self.runtime_version();
        if version.has_execution_trace_error_frames() {
            const LIMIT: usize = 55;
            let mut end = source.len().min(LIMIT);
            while !source.is_char_boundary(end) {
                end -= 1;
            }
            let marker = if end < source.len() { "..." } else { "" };
            let message = c.result.to_str().to_string();
            self.seed_error_info_frame(
                &message,
                &format!("\n    ({op} trace on \"{}{marker}\")", &source[..end]),
            );
            self.mark_error_logged();
            return c;
        }
        self.clear_error_logged();
        if !command_failed && !version.has_return_options_dictionary() {
            self.drop_error_info();
            c.options = crate::command::options_dict(Code::Error, 0, &[]);
        }
        c
    }

    /// Settle the leave side of one traced dispatch: pop the step scopes it
    /// pushed, fire its own `leave` traces, then the still-active outer
    /// scopes' `leavestep` — each as `callback cmd-string code result op`
    /// (tclsh-pinned shapes).  Returns `Some(error)` when a trace errored —
    /// the error REPLACES the command's completion (tclsh-pinned) — else
    /// `None`.
    pub(crate) fn finish_exec_leave(
        &mut self,
        ctx: &ExecLeaveCtx,
        c: &Completion<Value>,
    ) -> Option<Completion<Value>> {
        for _ in 0..ctx.step_scopes {
            self.exec_step_scopes.pop();
        }
        if ctx.step_scopes > 0 && self.exec_step_scopes.is_empty() {
            self.bump_trace_deopt_epoch();
        }
        if self.exec_traces.is_empty() && self.exec_step_scopes.is_empty() {
            return None;
        }
        self.publish_unwinding_error(c);
        let args = |result: Value, op: &str| {
            [
                Value::string(ctx.cmd_string.clone()),
                Value::string(c.code.as_int().to_string()),
                result,
                Value::string(op),
            ]
        };
        let keep_result = self.runtime_version().leave_traces_keep_command_result();
        // The list is intentionally live: when this owner already had a trace
        // at entry, a leave trace added by an enter callback or by the command
        // body joins the current invocation. Removal, deletion and relocation
        // are observed through the sidecar at settlement.
        let mut trace_result = c.result.clone();
        if let Some(owner) = &ctx.leave_owner
            && let Some(key) = owner.key()
            && let Some(entries) = self.exec_traces.get(&key).cloned()
        {
            for entry in entries {
                if !owner.is_attached() {
                    break;
                }
                if !self.exec_trace_entry_live(owner, &entry) {
                    continue;
                }
                if entry.has_op("leave") {
                    let r =
                        self.run_cmd_trace_callback(&entry, &args(trace_result.clone(), "leave"));
                    if !r.code.is_ok() {
                        let r =
                            self.exec_trace_failed("leave", &ctx.source, c.code == Code::Error, r);
                        return Some(r);
                    }
                    if !keep_result {
                        trace_result = r.result;
                    }
                }
            }
        }
        // The interpreter-wide trace walk starts with the command's result.
        trace_result = c.result.clone();
        let mut leaving = self.step_scopes_to_fire();
        leaving.reverse();
        for scope in leaving {
            if scope.active_for("leavestep") && self.exec_trace_entry_live(&scope.key, &scope.entry)
            {
                let r = self
                    .run_cmd_trace_callback(&scope.entry, &args(trace_result.clone(), "leavestep"));
                if !r.code.is_ok() {
                    let r = self.exec_trace_failed("leave", &ctx.source, c.code == Code::Error, r);
                    return Some(r);
                }
                if !keep_result {
                    trace_result = r.result;
                }
            }
        }
        None
    }

    /// A cloned trace snapshot may outlive an earlier callback removing its
    /// registration.  Rc pointer identity distinguishes duplicate callbacks;
    /// a later addition is absent from the snapshot and therefore excluded.
    fn exec_trace_entry_live(
        &self,
        handle: &CommandSidecarHandle,
        entry: &Rc<CmdTraceEntry>,
    ) -> bool {
        handle.key().is_some_and(|key| {
            self.exec_traces
                .get(&key)
                .is_some_and(|entries| entries.iter().any(|live| Rc::ptr_eq(live, entry)))
        })
    }

    /// Deliver a synchronously-completed dispatch into `f`: an ok result is
    /// pushed onto the operand stack, a non-ok completion unwinds.
    fn deliver_sync(
        f: &mut Frame,
        res: Completion<Value>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        if res.code.is_ok() {
            if !res.options.to_str().is_empty() {
                f.last_options = res.options;
            }
            f.stack.push(res.result);
            Ok(None)
        } else {
            Err(res)
        }
    }

    /// Build the generation-bearing empty unit used by scanner activations at
    /// the moment their native command hands control to the trampoline.
    fn current_placeholder_unit(&self) -> crate::compiled::CompiledUnit {
        self.compiled_unit(
            Rc::new(FunctionAsm::default()),
            self.current_ns().to_owned(),
        )
    }

    /// Settle a synchronously-run native command (a [`BuiltinFn`] or an
    /// embedder's [`NativeCommand`](crate::command::NativeCommand)): drain any
    /// body it deferred to the explicit stack, else deliver its completion.
    fn settle_native_dispatch(
        &mut self,
        f: &mut Frame,
        res: Completion<Value>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        // A `yield`/`yieldto` sets `coro.pending` (after its own boundary
        // check); convert it into a suspend `Tick` that freezes the whole
        // activation stack. The builtin's placeholder result is dropped —
        // the resume value replaces it on the operand stack.
        if let Some(req) = self.coro.pending.take() {
            return Ok(Some(Tick::Suspend(req)));
        }
        // An `eval`/`uplevel`/`apply`-style builtin defers its body to the
        // explicit stack (yieldable): drain it into a `PushScript`, whose
        // frame result replaces this builtin's placeholder (as for yield).
        if let Some(req) = self.pending.eval.take() {
            return Ok(Some(Tick::PushScript {
                script: req.script,
                label: req.label,
                cleanup_proc: req.cleanup_proc,
                fatal_tail: req.fatal_tail,
                namespace: ScriptNamespace::CommandBody {
                    target: req.level,
                    location: req.location,
                },
            }));
        }
        // A `catch` defers its body the same way, but into a catch frame
        // whose completion the epilogue absorbs (see `Frame::catch`).
        if let Some(req) = self.pending.catch.take() {
            return Ok(Some(Tick::PushCatch(req)));
        }
        // A `subst` defers to a scanner-driven subst frame, whose `[…]`
        // bodies run yieldably as child frames (see `Frame::subst`).
        if let Some(req) = self.pending.subst.take() {
            return Ok(Some(Tick::PushSubst {
                req,
                placeholder: self.current_placeholder_unit(),
            }));
        }
        // A `foreach`/`lmap` runtime-fallback loop defers to a
        // scanner-driven each-loop frame, whose iterations run yieldably
        // as child frames (see `Frame::each_loop`).
        if let Some(req) = self.pending.each_loop.take() {
            return Ok(Some(Tick::PushEachLoop {
                req,
                placeholder: self.current_placeholder_unit(),
            }));
        }
        // A `try` defers its body (and, from `advance_try`, each
        // subsequent phase) to a try-phase frame (see `Frame::try_ctx`).
        if let Some(req) = self.pending.try_phase.take() {
            return Ok(Some(Tick::PushTry {
                req,
                initial_options: f.last_options.clone(),
            }));
        }
        // A `package require` defers each discovery script to a package
        // frame (see `Frame::package`).
        if let Some(req) = self.pending.package.take() {
            return Ok(Some(Tick::PushPackage(req)));
        }
        if let Some(req) = self.pending.dict_body.take() {
            return Ok(Some(Tick::PushDictBody(req)));
        }
        if let Some(frame) = self.pending.activation.take() {
            return Ok(Some(Tick::PushActivation(frame)));
        }
        Self::deliver_sync(f, res)
    }

    /// How the script `f` runs wrote `name`, the command that answered `res`.
    /// Only an argument-count error asks.
    fn compiled_call(f: &Frame, name: &str, res: &Completion<Value>) -> CompiledCall {
        let instruction = f.asm.instructions.get(f.pc.saturating_sub(1));
        let compiled = res.code == Code::Error
            && res.result.to_str().starts_with("wrong # args")
            && instruction.is_some_and(|at| at.evaluation == CommandEvaluation::Compiled)
            && Self::current_command_text(f).is_some_and(|(text, ..)| {
                text.split_ascii_whitespace()
                    .next()
                    .is_some_and(|word| word.trim_matches(['{', '}', '"']) == name)
            });
        if !compiled {
            CompiledCall::No
        } else if f.is_proc || f.part_of_procedure {
            CompiledCall::InProcedure
        } else {
            CompiledCall::InScript
        }
    }

    /// The untraced dispatch body — see [`Self::dispatch_words`].
    fn dispatch_words_inner(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        sidecar_handle: Option<&CommandSidecarHandle>,
        entered: Option<&EnteredCommand>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let rewrites = std::mem::take(&mut self.rewrites);
        let name = entered.map_or_else(
            || words[0].to_str().to_string(),
            |entered| entered.name.clone(),
        );
        let command = entered
            .map(|entered| entered.command.clone())
            .or_else(|| self.lookup_command(&name));
        let dispatched = match command {
            Some(Command::Alias(target)) => {
                return self.dispatch_alias(f, &target, words, rewrites);
            }
            Some(Command::Builtin(_))
                if let Some(ensemble) = self.dispatched_ensemble(&name, &words[1..]) =>
            {
                return self.dispatch_ensemble_words(f, &name, &ensemble, words, rewrites);
            }
            Some(Command::Ensemble(ensemble)) => {
                return self.dispatch_ensemble_words(f, &name, &ensemble, words, rewrites);
            }
            command => self.dispatch_target(f, words, &name, command, sidecar_handle, entered),
        };
        self.rewritten_dispatch(rewrites, dispatched)
    }

    /// Dispatch the member command of an ensemble invoked as `words`.
    fn dispatch_ensemble_words(
        &mut self,
        f: &mut Frame,
        name: &str,
        ensemble: &crate::cmd_ensemble::Token,
        words: &[Value],
        mut rewrites: Vec<Rewrite>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let call = match self.resolve_ensemble(name, ensemble, &words[1..]) {
            Ok(call) => call,
            Err(c) => return Err(self.rewritten_answer(rewrites, c)),
        };
        if call.missing.is_some() {
            let res = self.run_ensemble_call(call, rewrites);
            return Self::deliver_sync(f, res);
        }
        rewrites.push(call.rewrite);
        self.dispatch_rewritten(f, &call.words, None, rewrites)
    }

    /// Dispatch a command that is neither an alias nor an ensemble.
    fn dispatch_target(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        name: &str,
        command: Option<Command>,
        sidecar_handle: Option<&CommandSidecarHandle>,
        entered: Option<&EnteredCommand>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        match command {
            Some(Command::Proc(p)) => {
                let p = if let Some(entered) = entered {
                    let sidecar = entered.sidecar.key();
                    if sidecar.is_some() {
                        self.ensure_proc_ready_in(p, sidecar.as_ref(), Some(&entered.sidecar))
                    } else {
                        // The entered token can outlive deletion, but publishing
                        // its refreshed body by ProcDef::name would resurrect it
                        // or overwrite a replacement created during substitution.
                        self.ensure_proc_traced(p)
                    }
                } else {
                    let sidecar = self
                        .resolve_command_fqn(self.current_ns(), name)
                        .map(CommandSidecarKey::visible);
                    // A traced dispatch re-resolves after its callbacks. Keep the
                    // handle only when it still identifies that resolved binding;
                    // a callback may have renamed or replaced the original key.
                    let sidecar_handle =
                        sidecar_handle.filter(|handle| handle.key().as_ref() == sidecar.as_ref());
                    self.ensure_proc_ready_in(p, sidecar.as_ref(), sidecar_handle)
                }
                .map_err(crate::command::completion_from_tcl_error)?;
                Ok(Some(Tick::Call {
                    proc: p,
                    invoked: words[0].clone(),
                    argv: words[1..].to_vec(),
                }))
            }
            Some(Command::Builtin(bf)) => {
                self.set_invoked_name(name);
                let res = bf(self, &words[1..]);
                let compiled = Self::compiled_call(f, name, &res);
                let res = self.builtin_answer(name, &words[1..], compiled, res);
                self.settle_native_dispatch(f, res)
            }
            Some(Command::Native(cmd)) => {
                self.set_invoked_name(name);
                let res = cmd.invoke(self, &words[1..]);
                let compiled = Self::compiled_call(f, name, &res);
                let res = self.builtin_answer(name, &words[1..], compiled, res);
                self.settle_native_dispatch(f, res)
            }
            Some(Command::CrossAlias {
                target: target_interp,
                words: target,
            }) => {
                // Cross-interp alias: the target runs in a DIFFERENT interp
                // (parent, child, or sibling).  The engine switches to that
                // interp on the shared native stack (C's
                // `Tcl_EvalObjv(targetInterp, …)`) and runs `target… args…`
                // there at its global frame/namespace, then switches back with
                // the completion — errors propagate catchably.  This works
                // whether this interp is at top level or re-entered deeper on
                // the stack: there is no shared C stack to be busy.
                let mut argv: Vec<Value> = (*target).clone();
                argv.extend_from_slice(&words[1..]);
                let res = self.invoke_cross_alias_words(target_interp, name, target.len(), &argv);
                Self::deliver_sync(f, res)
            }
            Some(Command::ChildInterp(child)) => {
                let res = self.dispatch_child(name, child, &words[1..]);
                Self::deliver_sync(f, res)
            }
            Some(Command::Object(key)) => {
                let res = crate::cmd_oo::oo_dispatch(self, key, name, &words[1..]);
                self.settle_native_dispatch(f, res)
            }
            Some(Command::Alias(_) | Command::Ensemble(_)) => {
                unreachable!("`dispatch_words_inner` dispatches these")
            }
            // Resolution miss fallback chain: a `namespace unknown` handler
            // (current namespace's own, else the global namespace's — TIP
            // 181, not inherited, tclsh-pinned) takes the miss first,
            // invoked as `handler… name arg…` and guarded against a handler
            // whose own head is unresolvable; else Tcl's global `::unknown`
            // proc as `::unknown name arg…` (the basis for auto-loading,
            // ensembles, and the iRule command mocks); else a hard error.
            None => {
                let (dispatched, added) = if let Some(handler) = self.ns_unknown_handler() {
                    let Some(head) = handler.first() else {
                        return Err(command_lookup_error(name));
                    };
                    if self.lookup_command(&head.to_str()).is_none() {
                        return Err(command_lookup_error(name));
                    }
                    let added = handler.len();
                    let mut handler_words = handler;
                    handler_words.extend_from_slice(words);
                    let dispatched =
                        self.with_ns_unknown_guard(|vm| vm.dispatch_words(f, &handler_words));
                    (dispatched, added)
                } else if self.lookup_command("::unknown").is_some() {
                    let mut unknown_words = Vec::with_capacity(words.len() + 1);
                    unknown_words.push(Value::string("::unknown"));
                    unknown_words.extend_from_slice(words);
                    (self.dispatch_words(f, &unknown_words), 1)
                } else {
                    return Err(command_lookup_error(name));
                };
                if matches!(dispatched, Ok(Some(Tick::Call { .. }))) {
                    self.pending.handler_words = added;
                }
                dispatched
            }
        }
    }

    /// Dispatch `words`, whose first words stand for those of an invocation as
    /// `rewrites` tell (C's `TclInitRewriteEnsemble`), which an argument-count
    /// error then names.
    fn dispatch_rewritten(
        &mut self,
        f: &mut Frame,
        words: &[Value],
        entered: Option<&EnteredCommand>,
        rewrites: Vec<Rewrite>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        self.rewrites = rewrites;
        self.dispatch_words_with_entered(f, words, entered)
    }

    /// Name the words of the invocation that `rewrites` tell of in what its
    /// command's dispatch answered. A procedure is entered after the dispatch,
    /// so the error of its call is left for that.
    fn rewritten_dispatch(
        &mut self,
        rewrites: Vec<Rewrite>,
        mut dispatched: Result<Option<Tick>, Completion<Value>>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        if rewrites.is_empty() {
            return dispatched;
        }
        if let Ok(Some(Tick::PushActivation(activation))) = &mut dispatched
            && let Some(exit) = activation.method_exit()
        {
            for rewrite in rewrites.into_iter().rev() {
                exit.redirect(rewrite);
            }
            return dispatched;
        }
        if let Ok(Some(Tick::Call {
            proc,
            invoked,
            argv,
        })) = &dispatched
        {
            let error = self
                .pending
                .call_error
                .take()
                .or_else(|| self.procedure_arity_error(proc, &invoked.to_str(), argv.len()));
            self.pending.call_error = error.map(|error| self.rewritten_answer(rewrites, error));
            return dispatched;
        }
        dispatched.map_err(|error| self.rewritten_answer(rewrites, error))
    }

    /// Dispatch the target of a same-interpreter alias invoked as `words`.
    /// The target's command is looked up in the global namespace and runs in
    /// the caller's namespace and frame (C's `AliasNRCmd`).
    fn dispatch_alias(
        &mut self,
        f: &mut Frame,
        target: &[Value],
        words: &[Value],
        mut rewrites: Vec<Rewrite>,
    ) -> Result<Option<Tick>, Completion<Value>> {
        let mut full = target.to_vec();
        full.extend_from_slice(&words[1..]);
        let entered = self.tailcall_entered("", &full[0]);
        if entered.is_none() && !self.qualify_alias_target(&mut full[0]) {
            let res = self.invoke_alias(&words[0].to_str(), target, &words[1..], rewrites);
            return Self::deliver_sync(f, res);
        }
        // The alias starts a fresh option scope, which the target replaces.
        f.last_options = crate::command::options_dict(Code::Ok, 0, &[]);
        if self.runtime_version().alias_usage_names_alias() {
            rewrites.push(Rewrite::of_alias(&words[0].to_str(), target.len()));
        }
        self.dispatch_rewritten(f, &full, entered.as_ref(), rewrites)
    }

    /// Make `head` name from the current namespace the command it names in
    /// the global one, or report that there is none.
    pub(crate) fn qualify_alias_target(&self, head: &mut Value) -> bool {
        let name = head.to_str().to_string();
        let Some(key) = self.resolve_command_fqn("", &name) else {
            return false;
        };
        if self
            .resolve_command_fqn(self.current_ns(), &name)
            .is_none_or(|here| here != key)
        {
            *head = Value::string(format!("::{name}"));
        }
        true
    }

    /// Dispatch a fully-resolved command by `name` + `argv` to a completion —
    /// the `Commands::dispatch` engine. Unlike [`dispatch_words`](Self::dispatch_words)
    /// (bytecode-frame-coupled: it pushes the result onto `f.stack` and defers a
    /// proc call to the trampoline as a `Tick::Call`), this is self-contained and
    /// usable outside the bytecode loop: a builtin runs inline, a proc body runs
    /// to completion in a nested `is_proc` activation (so its call-frame and
    /// `return` are handled), and an alias re-evaluates its target prefix.
    pub fn invoke_command(&mut self, name: &str, argv: &[Value]) -> Completion<Value> {
        if let Some(completion) = self
            .poll_cancellation()
            .or_else(|| self.charge_command())
            .or_else(|| self.rewinding_stops(name, argv))
        {
            self.rewrites.clear();
            return completion;
        }
        // M16.3: mirror `dispatch_words`' trace wrapper on this native path —
        // enter/enterstep before, leave/leavestep after (synchronously: the
        // completion is known when the inner call returns).
        if !self.exec_traces_can_fire() || self.lookup_command(name).is_none() {
            return self.invoke_command_inner(name, argv, None);
        }
        let key = self
            .resolve_command_fqn(self.current_ns(), name)
            .unwrap_or_default();
        let mut words = Vec::with_capacity(argv.len() + 1);
        words.push(Value::string(name));
        words.extend_from_slice(argv);
        let cmd_string = Value::list(words).to_str().to_string();
        let source = cmd_string.clone();
        if let Err(c) = self.fire_enter_steps(&cmd_string, &source) {
            return c;
        }
        // Inside a rename's callbacks the vacating name still resolves, but the
        // one command's trace list has already moved to the destination key —
        // so look the traces up there, as C reaches them through the shared
        // `Command` from either hash entry. Only the *key* is canonicalised:
        // the callback's own words stay the spelling the caller invoked
        // (`cmd_string` above).
        let key = self.renamed_command_key(CommandSidecarKey::visible(key));
        let sidecar = self.active_sidecar(key.clone());
        let own_at_entry = self.exec_traces.get(&key).cloned().unwrap_or_default();
        if let Err(c) = self.fire_enter_traces(&sidecar, &own_at_entry, &cmd_string, &source) {
            return c;
        }
        let post_enter = self.post_enter_trace_snapshot(Some(name), &sidecar, false);
        let leave_owner =
            (!own_at_entry.is_empty() && post_enter.is_some()).then(|| sidecar.clone());
        let pushed =
            self.push_exec_step_scopes(&sidecar, post_enter.as_deref().unwrap_or_default());
        let ctx = ExecLeaveCtx {
            cmd_string,
            source,
            leave_owner,
            step_scopes: pushed,
        };
        let c = self.invoke_command_inner(name, argv, Some(&sidecar));
        match self.finish_exec_leave(&ctx, &c) {
            Some(replacement) => replacement,
            None => c,
        }
    }

    /// Invoke an already-resolved command without consulting the visible
    /// command table.  Hidden-command dispatch uses this to keep a hidden
    /// binding private while preserving its display spelling and trace key.
    pub(crate) fn invoke_resolved_command(
        &mut self,
        display_name: &str,
        trace_key: CommandSidecarKey,
        command: Command,
        argv: &[Value],
    ) -> Completion<Value> {
        if let Some(stopped) = self
            .charge_command()
            .or_else(|| self.rewinding_stops(display_name, argv))
        {
            return stopped;
        }
        if !self.exec_traces_can_fire() {
            return self.invoke_resolved_command_inner(
                display_name,
                command,
                argv,
                Some(trace_key),
                None,
            );
        }
        let mut words = Vec::with_capacity(argv.len() + 1);
        words.push(Value::string(display_name));
        words.extend_from_slice(argv);
        let cmd_string = Value::list(words).to_str().to_string();
        let source = cmd_string.clone();
        // As in `dispatch_words_traced`: a rename window moved the trace list
        // to the destination key, and both names reach it.
        let trace_key = self.renamed_command_key(trace_key);
        if let Err(c) = self.fire_enter_steps(&cmd_string, &source) {
            return c;
        }
        let sidecar = self.active_sidecar(trace_key.clone());
        let own_at_entry = self
            .exec_traces
            .get(&trace_key)
            .cloned()
            .unwrap_or_default();
        if let Err(c) = self.fire_enter_traces(&sidecar, &own_at_entry, &cmd_string, &source) {
            return c;
        }
        let post_enter = self.post_enter_trace_snapshot(None, &sidecar, false);
        let leave_owner =
            (!own_at_entry.is_empty() && post_enter.is_some()).then(|| sidecar.clone());
        let pushed =
            self.push_exec_step_scopes(&sidecar, post_enter.as_deref().unwrap_or_default());
        let ctx = ExecLeaveCtx {
            cmd_string,
            source,
            leave_owner,
            step_scopes: pushed,
        };
        let Some(live_key) = sidecar.key() else {
            return err("attempt to invoke a deleted command");
        };
        let c = self.invoke_resolved_command_inner(
            display_name,
            command,
            argv,
            Some(live_key),
            Some(&sidecar),
        );
        match self.finish_exec_leave(&ctx, &c) {
            Some(replacement) => replacement,
            None => c,
        }
    }

    /// Settle a synchronously-run native command on the native re-entry path
    /// ([`Self::invoke_command`]): a deferred body runs via a nested drive,
    /// else the completion is the command's own. The
    /// [`dispatch_words`](Self::dispatch_words) twin is
    /// [`settle_native_dispatch`](Self::settle_native_dispatch); the two differ
    /// only in having a trampoline to push onto.
    pub(crate) fn settle_native_invoke(&mut self, res: Completion<Value>) -> Completion<Value> {
        // An `eval`/`uplevel`/`apply`-style builtin deferred its body to
        // the pending eval request. This call site is on the native Rust stack (no
        // trampoline to push onto), so run the body via a nested drive —
        // a `yield` inside cannot cross it, exactly like every other
        // `invoke_command` re-entry.
        if let Some(req) = self.pending.eval.take() {
            // Carry the deferred parse error on the frame rather than patching
            // the completion this returns: the unwind applies it before the
            // activation's error-context and leave-trace processing, and a
            // nested drive must not get a different lifecycle from the
            // trampoline's `PushScript`.
            let mut frame = Frame::new_script(req.script, req.label);
            frame.location = req.location;
            frame.fatal_tail = req.fatal_tail;
            if let Some(target) = req.level {
                frame.level_restore = Some(Box::new(self.enter_level(target)));
            }
            let comp = self.run_activation(frame);
            if let Some(name) = req.cleanup_proc {
                self.take_command_unchecked(&name);
            }
            return comp;
        }
        // A `catch` deferred its body: run it via a nested drive (a `yield`
        // inside cannot cross this native re-entry), then absorb its
        // completion with the catch epilogue.
        if let Some(req) = self.pending.catch.take() {
            let mut body = Frame::new_script(req.script, None);
            body.location = req.location;
            let mut comp = self.run_activation(body);
            if comp.code == Code::Ok
                && let Some(tail) = req.fatal_tail
            {
                comp = self.raise_fatal_tail(tail);
            }
            return self.finish_catch(comp, req.resvar.as_ref(), req.optvar.as_ref());
        }
        // A `subst` deferred: run the scanner-driven subst frame via a
        // nested drive (its `[…]` bodies can't yield across this native
        // re-entry), returning its accumulated result.
        if let Some(req) = self.pending.subst.take() {
            let placeholder = self.current_placeholder_unit();
            return self.run_activation(Frame::new_subst(req, placeholder));
        }
        // A `foreach`/`lmap` runtime-fallback loop deferred: run the
        // scanner-driven each-loop frame via a nested drive (a `yield` in
        // its body can't cross this native re-entry either).
        if let Some(req) = self.pending.each_loop.take() {
            let placeholder = self.current_placeholder_unit();
            return self.run_activation(Frame::new_each_loop(req, placeholder, None));
        }
        // A `try` deferred its body: run it (and, via `Vm::unwind`'s own
        // `try_ctx` handling, every subsequent phase `advance_try`
        // decides on) via a nested drive — a `yield` anywhere in it
        // can't cross this native re-entry either. `unwind` pushes each
        // next phase onto the same nested `acts`, so one
        // `run_activation` call carries the whole construct through to
        // its final completion.
        if let Some(req) = self.pending.try_phase.take() {
            return self.run_activation(Frame::new_try(req, Value::empty()));
        }
        // A `package require` deferred its discovery script: as for `try`,
        // one nested drive carries every following script to the require's
        // completion.
        if let Some(req) = self.pending.package.take() {
            let frame = self.package_frame(req);
            return self.run_activation(frame);
        }
        if let Some(req) = self.pending.dict_body.take() {
            return self.run_activation(Frame::new_dict_body(req, None));
        }
        if let Some(frame) = self.pending.activation.take() {
            if !matches!(frame.exit.as_deref(), Some(CommandExit::Method(_))) {
                return self.run_activation(*frame);
            }
            if let Err(refused) = self.enter_oo_dispatch() {
                return self.abandon_activation(*frame, refused);
            }
            let comp = self.run_activation(*frame);
            self.exit_oo_dispatch();
            return comp;
        }
        res
    }

    /// The untraced invoke body — see [`Self::invoke_command`].
    fn invoke_command_inner(
        &mut self,
        name: &str,
        argv: &[Value],
        sidecar_handle: Option<&CommandSidecarHandle>,
    ) -> Completion<Value> {
        if let Some(command) = self.lookup_command(name) {
            let sidecar = self
                .resolve_command_fqn(self.current_ns(), name)
                .map(CommandSidecarKey::visible);
            let sidecar_handle =
                sidecar_handle.filter(|handle| handle.key().as_ref() == sidecar.as_ref());
            return self.invoke_resolved_command_inner(
                name,
                command,
                argv,
                sidecar,
                sidecar_handle,
            );
        }
        let rewrites = std::mem::take(&mut self.rewrites);
        let completion = self.invoke_unknown(name, argv);
        self.rewritten_answer(rewrites, completion)
    }

    /// Offer the command `name`, which there is not, to the handlers of
    /// unknown commands.
    fn invoke_unknown(&mut self, name: &str, argv: &[Value]) -> Completion<Value> {
        if let Some(handler) = self.ns_unknown_handler() {
            let mut handler_words = handler;
            handler_words.push(Value::string(name));
            handler_words.extend_from_slice(argv);
            let head = handler_words[0].to_str();
            if self.lookup_command(&head).is_none() {
                return command_lookup_error(name);
            }
            self.with_ns_unknown_guard(|vm| vm.invoke_command(&head, &handler_words[1..]))
        } else if self.lookup_command("::unknown").is_some() {
            let mut full = Vec::with_capacity(argv.len() + 1);
            full.push(Value::string(name));
            full.extend_from_slice(argv);
            self.invoke_command("::unknown", &full)
        } else {
            command_lookup_error(name)
        }
    }

    fn invoke_resolved_command_inner(
        &mut self,
        name: &str,
        command: Command,
        argv: &[Value],
        sidecar: Option<CommandSidecarKey>,
        sidecar_handle: Option<&CommandSidecarHandle>,
    ) -> Completion<Value> {
        let rewrites = std::mem::take(&mut self.rewrites);
        let completion = match command {
            Command::Alias(target) => return self.invoke_alias(name, &target, argv, rewrites),
            Command::Builtin(_) if let Some(ensemble) = self.dispatched_ensemble(name, argv) => {
                return self.dispatch_ensemble(name, &ensemble, argv, rewrites);
            }
            Command::Ensemble(ensemble) => {
                return self.dispatch_ensemble(name, &ensemble, argv, rewrites);
            }
            Command::Builtin(bf) => {
                self.set_invoked_name(name);
                let saved = std::mem::replace(&mut self.invoked_sidecar, sidecar);
                let res = bf(self, argv);
                self.invoked_sidecar = saved;
                let res = self.builtin_answer(name, argv, CompiledCall::No, res);
                self.settle_native_invoke(res)
            }
            Command::Native(cmd) => {
                self.set_invoked_name(name);
                let saved = std::mem::replace(&mut self.invoked_sidecar, sidecar);
                let res = cmd.invoke(self, argv);
                self.invoked_sidecar = saved;
                let res = self.builtin_answer(name, argv, CompiledCall::No, res);
                self.settle_native_invoke(res)
            }
            Command::Proc(p) => {
                let p = match self.ensure_proc_ready_in(p, sidecar.as_ref(), sidecar_handle) {
                    Ok(proc) => proc,
                    Err(error) => return crate::command::completion_from_tcl_error(error),
                };
                match self.enter_proc(&p, &Value::string(name), argv) {
                    Ok(()) => self.run_activation(Frame::new_procedure(&p, None)),
                    Err(c) => c,
                }
            }
            // Cross-interp alias: switch to the target interp and run the words
            // there.  Identical to the bytecode path — a cross-interp alias
            // works from a native re-entry (coroutine resume, `lsort
            // -command`, `invoke_command`), unlike C Tcl's shared C stack,
            // where the same re-entry raises `cannot invoke parent-interp
            // alias: C stack busy`.
            Command::CrossAlias {
                target: target_interp,
                words: target,
            } => {
                let mut full: Vec<Value> = (*target).clone();
                full.extend_from_slice(argv);
                self.invoke_cross_alias_words(target_interp, name, target.len(), &full)
            }
            Command::ChildInterp(child) => self.dispatch_child(name, child, argv),
            Command::Object(key) => {
                let res = crate::cmd_oo::oo_dispatch(self, key, name, argv);
                self.settle_native_invoke(res)
            }
        };
        self.rewritten_answer(rewrites, completion)
    }

    /// Step an `if`, `while` or `for` run as a command until it pushes a
    /// condition or a body, or completes.
    fn tick_control(&mut self, f: &mut Frame) -> Tick {
        let (control, completed) = f.control.as_deref_mut().expect("control state");
        let mut step = match completed.take() {
            Some(c) => control.resume(self, c),
            None => control.start(self),
        };
        loop {
            let completed = match step {
                ControlStep::Done(c) => {
                    f.control = None;
                    return Tick::Return(c);
                }
                ControlStep::Body(body, location) => {
                    let evaluation = self.script_evaluation(std::slice::from_ref(&body));
                    match self.body_activation(&body.to_str(), evaluation, location) {
                        Ok(activation) => return Tick::PushActivation(activation),
                        Err(c) => {
                            self.clear_error_logged();
                            c
                        }
                    }
                }
                ControlStep::Substitute(script, line) => {
                    let started = self.enter_command_substitution(&script, line);
                    match self.pending.activation.take() {
                        Some(activation) => return Tick::PushActivation(activation),
                        None => started,
                    }
                }
                ControlStep::Test(condition) => {
                    let text = condition.to_str();
                    self.set_error_line(1);
                    if let Some(expression) = self.expression_activation(&text) {
                        return Tick::PushActivation(expression);
                    }
                    self.eval_expr(&text)
                        .map_or_else(crate::command::completion_from_tcl_error, ok)
                }
            };
            let (control, _) = f.control.as_deref_mut().expect("control state");
            step = control.resume(self, completed);
        }
    }

    /// Leave a control command for the command running now to push.
    pub(crate) fn defer_control(&mut self, control: crate::cmd_control::Control) {
        let activation = self.control_frame(control);
        self.defer_activation(activation, None, CommandExit::Command);
    }

    fn control_frame(&self, control: crate::cmd_control::Control) -> Frame {
        let mut activation = Frame::new_script(self.current_placeholder_unit(), None);
        activation.location = ScriptFrame::Transparent;
        activation.control = Some(Box::new((control, None)));
        activation
    }

    /// The activation of an expression whose command substitutions may
    /// suspend: inside a coroutine, one that has any. Its instructions name no
    /// command, as the command that evaluates it is the one logged.
    pub(crate) fn expression_activation(&mut self, text: &str) -> Option<Box<Frame>> {
        if !crate::cmd_coro::in_coroutine(self)
            || !text.contains('[')
            || !self.expression_is_valid(text)
        {
            return None;
        }
        let braced = format!("{{{text}}}");
        tcl_syntax::word_rules::whole_braced_word(&braced)?;
        let mut unit = self.compile_script_cached(&format!("expr {braced}")).ok()?;
        let mut asm = (*unit.asm).clone();
        for instruction in &mut asm.instructions {
            instruction.source_cmd_text.clear();
            instruction.error_info_command = None;
        }
        unit.asm = Rc::new(asm);
        let mut activation = Frame::new_script(unit, None);
        activation.location = ScriptFrame::Transparent;
        activation.exit = Some(Box::new(CommandExit::Expression));
        Some(Box::new(activation))
    }

    /// Prepare a `TclOO` method body's activation: enter its procedure frame,
    /// link the object's instance variables into it and push the method's
    /// context. The command that called the method pushes the activation
    /// ([`Tick::PushActivation`]); its [`CommandExit`] pops the context.
    ///
    /// `link_vars` are `(local, storage-fqn)` pairs: each links a method-local
    /// name to the object namespace's variable of that FQN. The `frame` carries
    /// the resolved method chain that `self`/`my`/
    /// `next` consult while the body runs.
    pub(crate) fn oo_enter_method(
        &mut self,
        proc: &ProcDef,
        argv: &[Value],
        link_vars: &[(String, String)],
        mut frame: crate::cmd_oo::OoFrame,
    ) -> Completion<Value> {
        let simple = crate::interp::key_holder_and_tail_unrooted(&proc.name).1;
        if let Err(c) = self.enter_proc(proc, &Value::string(simple), argv) {
            return c;
        }
        for (local, storage) in link_vars {
            // Whether this body compiled a local slot for the name decides only
            // how `info consts` enumerates the projection (#2173); the link
            // itself is the same either way.
            let compiled_slot = proc.body.asm.lvt.is_source_local(local);
            if let Err(error) = self.add_tcloo_instance_link(local, 0, storage, compiled_slot) {
                self.pop_call_frame();
                self.pop_ns();
                return crate::command::upvar_link_error(error, storage, local);
            }
        }
        let owner = frame.command_frame_owner();
        frame.frame_id = self.current_frame_id();
        self.oo.call_stack.push(frame);
        let mut activation = Frame::new_procedure(proc, Some(owner));
        activation.exit = Some(Box::new(CommandExit::Method(
            crate::cmd_oo::MethodExit::default(),
        )));
        self.pending.activation = Some(Box::new(activation));
        ok(Value::empty())
    }

    /// Prepare the activation that calls a forwarded method's target: `words`
    /// in the object's namespace, which the caller has entered with the
    /// method's context.
    pub(crate) fn oo_enter_forward(&mut self, words: Vec<Value>) {
        let namespace = self.current_ns().to_owned();
        let mut activation = self.scheduled_tailcall_frame(namespace, words);
        activation.role = ActivationRole::Plain;
        activation.body_invocation = None;
        activation.exit = Some(Box::new(CommandExit::Method(
            crate::cmd_oo::MethodExit::forward(),
        )));
        self.pending.activation = Some(Box::new(activation));
    }

    /// Leave `words` for the command running now to push as a call of its own,
    /// which is logged for an error.
    pub(crate) fn defer_words(&mut self, words: Vec<Value>) {
        let namespace = self.current_ns().to_owned();
        let mut activation = self.scheduled_tailcall_frame(namespace, words);
        activation.role = ActivationRole::Plain;
        self.defer_activation(activation, None, CommandExit::Words);
    }

    /// The method call just prepared, whose completion its caller still has
    /// work for.
    pub(crate) fn pending_method_exit(&mut self) -> Option<&mut crate::cmd_oo::MethodExit> {
        self.pending.activation.as_mut()?.method_exit()
    }

    /// Settle a prepared activation that is not going to run with `c`.
    fn abandon_activation(
        &mut self,
        mut frame: Frame,
        mut c: Completion<Value>,
    ) -> Completion<Value> {
        if frame.is_proc {
            self.pop_call_frame();
            self.pop_ns();
        }
        if let Some(exit) = frame.exit.take() {
            c = exit.settle(self, c);
        }
        c
    }

    /// Run `replacement` in the place of a method that completed with `c`.
    fn replace_method(
        &mut self,
        acts: &mut Vec<Frame>,
        mut replacement: Frame,
        c: Completion<Value>,
    ) -> Option<RunExit> {
        let runs = c.code.is_ok()
            && replacement
                .deferred_tailcall
                .as_ref()
                .is_some_and(|(_, words)| !words.is_empty());
        if !runs {
            replacement.deferred_tailcall = None;
        }
        acts.push(replacement);
        if runs {
            return None;
        }
        self.unwind(acts, c, false).map(RunExit::Done)
    }

    /// Run a `tailcall` in the place of the proc that issued it. The proc's
    /// activation (and its call-frame + namespace) is popped — it is in tail
    /// position, so it is finished — and `words` (`[cmd, arg, …]`) is dispatched
    /// in the *caller's* activation. An `eval`/`uplevel` frame or the internal
    /// script wrapper around an `apply` lambda between the opcode and that proc
    /// is transparent: its command leaves with `RETURN`, then the enclosing proc
    /// is replaced (Tcl's tailcall-13.2 shape).
    /// Mirrors C Tcl's deferred-tailcall NR callback.
    fn run_tailcall(
        &mut self,
        acts: &mut Vec<Frame>,
        words: &[Value],
        mode: DriveMode,
    ) -> Option<RunExit> {
        let Some(proc_index) = acts.iter().rposition(|frame| frame.is_proc) else {
            // A native command evaluates the script; its procedure, if any,
            // runs further out.
            return self.schedule_frame_tailcall(acts, words);
        };
        // C stores every tailcall on the current frame and returns
        // `TCL_RETURN` (`TclNRTailcallObjCmd`). Running it at once is the same
        // only while nothing between the opcode and its procedure would see
        // that `TCL_RETURN`: a `catch`, `try`, substitution or a body
        // `uplevel` redirected elsewhere takes the scheduling path instead.
        if acts[proc_index + 1..].iter().any(|frame| {
            frame.level_restore.is_some()
                || !frame.is_script
                || (frame.body_label.is_none() && frame.cleanup_proc.is_none())
        }) {
            return self.schedule_frame_tailcall(acts, words);
        }
        let namespace = self.current_ns().to_owned();

        // These transparent wrappers introduce no Tcl call frame. Their
        // activation still owns the deferred command's leave trace, which sees
        // the `RETURN` completion produced by the inner tailcall before the
        // enclosing proc itself leaves. An apply wrapper also owns its temporary
        // command, removed below when its lambda has tailcalled through it.
        while acts.len() > proc_index + 1 {
            let mut frame = self.pop_tailcall_activation(acts);
            if let Some(previous) = frame.replay_namespace_restore.take() {
                self.leave_replay_namespace(previous);
            }
            let completion = self.settle_exec_leaves(
                &mut frame.exec_leave,
                Completion::new(Code::Return, Value::empty(), Value::empty()),
            );
            if let Some(name) = frame.cleanup_proc.take() {
                self.take_command_unchecked(&name);
            }
            if completion.code != Code::Return {
                return self.unwind(acts, completion, false).map(RunExit::Done);
            }
        }

        // The issuing proc is already complete before its replacement starts:
        // C fires its leave trace with OK/empty before the target's enter trace.
        // A leave failure prevents target dispatch altogether.
        let mut issuer = self.pop_tailcall_activation(acts);
        self.pop_call_frame();
        self.pop_ns();
        let exit = issuer.exit.take().and_then(|exit| exit.pass_on(self));
        let issuer_completion = self.settle_exec_leaves(&mut issuer.exec_leave, ok(Value::empty()));
        if exit.is_some() {
            let mut replacement = self.scheduled_tailcall_frame(namespace, words.to_vec());
            replacement.exit = exit;
            return self.replace_method(acts, replacement, issuer_completion);
        }
        if words.is_empty() || !issuer_completion.code.is_ok() {
            return self.finish_without_replacement(acts, issuer_completion);
        }
        let name = words[0].to_str().to_string();
        // The issuing proc was the outermost activation: run the tailcall to
        // completion and let it be the overall result.
        if acts.is_empty() {
            return Some(RunExit::Done(self.invoke_command(&name, &words[1..])));
        }
        let invocation = Value::list(words.to_vec()).to_str().to_string();
        let target = self.tailcall_entered(&namespace, &words[0]);
        let dispatched = {
            let parent = acts.last_mut().expect("tailcall parent present");
            if parent.role == ActivationRole::TailcallReplacement {
                // The procedure ran as a scheduled tailcall: its own
                // replacement replaces that command too.
                parent.body_invocation = Some((invocation.clone(), 1));
            }
            self.dispatch_words_with_entered(parent, words, target.as_ref())
        };
        let replaces_parent = acts
            .last()
            .is_some_and(|parent| parent.role == ActivationRole::TailcallReplacement);
        let depth = acts.len();
        match dispatched {
            Ok(Some(mut tick)) => {
                if let Tick::PushEachLoop { req, .. } = &mut tick
                    && !replaces_parent
                {
                    req.invocation = Some((invocation.clone(), 1));
                }
                match self.install_tick(acts, tick) {
                    TickAction::Resume => {
                        // The replacement is a command frame of its own: C
                        // logs its words before the removed procedure's call.
                        if !replaces_parent
                            && acts.len() > depth
                            && let Some(target) = acts.last_mut()
                            && (target.is_proc || target.cleanup_proc.is_some())
                        {
                            target.body_invocation = Some((invocation, 1));
                        }
                        None
                    }
                    TickAction::Complete(completion) => {
                        self.settle_completion(acts, completion).map(RunExit::Done)
                    }
                    TickAction::Tailcall(next) => self.run_tailcall(acts, &next, mode),
                    TickAction::Suspend(req) => self.handle_suspend(acts, mode, req),
                }
            }
            Ok(None) => None,
            Err(completion) => {
                if completion.code == Code::Error {
                    self.log_tailcall_failure(acts, &invocation, words, &completion);
                }
                self.unwind(acts, completion, false).map(RunExit::Done)
            }
        }
    }

    /// Deliver the completion of a procedure whose `tailcall` runs nothing: it
    /// named no command, or the procedure's leave trace failed.
    fn finish_without_replacement(
        &mut self,
        acts: &mut Vec<Frame>,
        c: Completion<Value>,
    ) -> Option<RunExit> {
        let Some(parent) = acts.last_mut() else {
            return Some(RunExit::Done(c));
        };
        if !c.code.is_ok() {
            return self.unwind(acts, c, false).map(RunExit::Done);
        }
        parent.last_options = c.options;
        parent.stack.push(c.result);
        None
    }

    fn pop_tailcall_activation(&mut self, acts: &mut Vec<Frame>) -> Frame {
        let frame = acts.pop().expect("tailcall activation present");
        self.retire_tailcall_command_frame(&frame);
        frame
    }

    fn retire_tailcall_command_frame(&mut self, frame: &Frame) {
        if let Some(location) = &frame.command_location {
            self.command_frame = location.physical_caller();
        }
    }

    /// Log a tailcalled command that failed as it was dispatched: its words,
    /// then the call of the procedure it replaced, which a scheduled
    /// replacement activation logs as it unwinds.
    fn log_tailcall_failure(
        &mut self,
        acts: &mut [Frame],
        invocation: &str,
        words: &[Value],
        completion: &Completion<Value>,
    ) {
        let message = completion.result.to_str().to_string();
        self.log_command_info_with_context(invocation, Value::list(words.to_vec()), &message, 1);
        let Some(parent) = acts.last_mut() else {
            return;
        };
        if parent.role == ActivationRole::TailcallReplacement {
            parent.body_invocation = None;
            return;
        }
        if let Some((text, line, enclosing)) = Self::current_command_text(parent) {
            self.clear_error_logged();
            self.log_command_with_enclosing(
                &text,
                Value::string(text.as_str()),
                &enclosing,
                &message,
                line,
            );
        }
    }

    /// A `tailcall` reached through a body `uplevel` redirected to another
    /// level names the procedure at *that* level, as C's
    /// `TclNRTailcallObjCmd` stores it on `varFramePtr`: the command is
    /// scheduled on the target frame, run in that procedure's place once it
    /// completes `ok`, and the `tailcall` itself returns like `return`, so the
    /// procedures in between return empty.
    fn schedule_frame_tailcall(
        &mut self,
        acts: &mut Vec<Frame>,
        words: &[Value],
    ) -> Option<RunExit> {
        let c = if self.current_frame_is_proc() {
            let namespace = self.current_ns().to_owned();
            if let Some(slot) = self.current_frame_tailcall() {
                *slot = (!words.is_empty()).then(|| (namespace, words.to_vec()));
            }
            Completion::new(Code::Return, Value::empty(), Value::empty())
        } else {
            err("tailcall can only be called from a proc, lambda or method")
        };
        self.settle_completion(acts, c).map(RunExit::Done)
    }

    /// The activation that runs a scheduled `tailcall` in place of its
    /// completed procedure, at the caller's level: it has no instructions of
    /// its own, so it completes with the command's result.
    fn scheduled_tailcall_frame(&self, namespace: String, words: Vec<Value>) -> Frame {
        let invocation = Value::list(words.clone()).to_str().to_string();
        let unit = self.compiled_unit(Rc::new(FunctionAsm::default()), self.current_ns());
        let mut frame = Frame::new_script(unit, None);
        frame.role = ActivationRole::TailcallReplacement;
        frame.location = ScriptFrame::Transparent;
        frame.body_invocation = Some((invocation, 1));
        frame.deferred_tailcall = Some((namespace, words));
        frame
    }

    /// Dispatch a scheduled `tailcall`'s words in its replacement activation.
    fn tick_deferred_tailcall(&mut self, f: &mut Frame, namespace: &str, words: &[Value]) -> Tick {
        let target = self.tailcall_entered(namespace, &words[0]);
        match self.dispatch_words_with_entered(f, words, target.as_ref()) {
            Ok(Some(tick)) => tick,
            Ok(None) => Tick::Return(Completion::new(
                Code::Ok,
                f.stack
                    .last()
                    .cloned()
                    .unwrap_or_else(|| f.last_result.clone()),
                f.last_options.clone(),
            )),
            Err(c) => {
                if c.code == Code::Error
                    && let Some((invocation, line)) = f.body_invocation.take()
                {
                    let message = c.result.to_str().to_string();
                    self.log_command_info_with_context(
                        &invocation,
                        Value::list(words.to_vec()),
                        &message,
                        line,
                    );
                }
                Tick::Return(c)
            }
        }
    }

    /// The command a `tailcall`'s head names, looked up from the namespace it
    /// was issued in as C's `TclNRTailcallEval` sets `lookupNsPtr`; the words
    /// themselves stay as written.
    /// A traced command is dispatched by name so its traces fire; it resolves
    /// from the caller's namespace, the same command in the common case.
    fn tailcall_entered(&mut self, namespace: &str, head: &Value) -> Option<EnteredCommand> {
        let name = head.to_str().to_string();
        let (key, command) = self.lookup_command_in_namespace(namespace, &name)?;
        let sidecar_key = CommandSidecarKey::visible(key);
        if self.command_has_execution_trace(&sidecar_key) {
            return None;
        }
        let sidecar = self.active_sidecar(sidecar_key);
        Some(EnteredCommand {
            resume: 0,
            continuation: 0,
            name,
            command,
            sidecar,
        })
    }

    /// Increment opcodes share [`incr_by`](Self::incr_by) with the command,
    /// preserving the local scalar immediate instruction's arithmetic path.
    fn incr_var(
        &mut self,
        f: &mut Frame,
        name: &str,
        amount: &Value,
        instr: &Instruction,
    ) -> Result<(), Completion<Value>> {
        if self.is_constant(name) {
            return Err(crate::command::completion_from_cmd_error(
                CmdError::variable(VarOp::Incr, name, None, VarMiss::Constant, VarLookup::Name),
            ));
        }
        let dispatch = IncrDispatch::of_opcode(instr.op, instr.evaluation);
        let stored = self.incr_by(name, amount, dispatch)?;
        f.stack.push(stored);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{brace_safe, char_find, imm_index, quote_for_script};
    use crate::interp::Vm;
    use crate::value::Value;
    use tcl_bytecode::INDEX_END;

    /// A dict `Value`'s top-level `(key, value-string)` pairs, mirroring the
    /// production `dict_pairs` decode.
    fn top_pairs(v: &Value) -> Vec<(String, String)> {
        v.as_list()
            .expect("dict value is a valid list")
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0].to_str().to_string(), c[1].to_str().to_string()))
            .collect()
    }

    #[test]
    fn brace_safe_tracks_balance_and_escapes() {
        // No braces / balanced braces are safe to `{…}`-wrap.
        assert!(brace_safe("hello"));
        assert!(brace_safe(""));
        assert!(brace_safe("a {b} c"));
        // Unbalanced in either direction is unsafe.
        assert!(!brace_safe("a {b"));
        assert!(!brace_safe("a }b"));
        // Escaped braces don't count toward depth, so this stays balanced.
        assert!(brace_safe(r"a \{ b"));
        assert!(brace_safe(r"a\{b"));
        // A trailing lone backslash would escape the wrapping `}` — unsafe.
        assert!(!brace_safe("trailing\\"));
    }

    #[test]
    fn quote_for_script_wraps_when_safe_and_falls_back_otherwise() {
        // Brace-safe words are wrapped verbatim.
        assert_eq!(quote_for_script("hello"), "{hello}");
        assert_eq!(quote_for_script("a b c"), "{a b c}");
        assert_eq!(quote_for_script(""), "{}");
        // An unbalanced word cannot be naively brace-wrapped; it must fall back
        // to canonical list-element quoting (delegated to `tcl_syntax::list`).
        let unsafe_word = "a{b";
        assert_ne!(quote_for_script(unsafe_word), format!("{{{unsafe_word}}}"));
    }

    #[test]
    fn imm_index_decodes_literal_and_end_relative() {
        // A plain non-negative immediate is the literal index.
        assert_eq!(imm_index(3, 10), 3);
        assert_eq!(imm_index(0, 10), 0);
        // `INDEX_END` is `end`; `INDEX_END - k` is `end-k`.
        assert_eq!(imm_index(INDEX_END, 10), 9);
        assert_eq!(imm_index(INDEX_END - 1, 10), 8);
        // `end` of an empty list is -1 (one before the first slot).
        assert_eq!(imm_index(INDEX_END, 0), -1);
    }

    #[test]
    fn char_find_returns_character_indices_not_byte_offsets() {
        // ASCII: first vs last occurrence, and a miss.
        assert_eq!(char_find("hello", "l", false), 2);
        assert_eq!(char_find("hello", "l", true), 3);
        assert_eq!(char_find("hello", "z", false), -1);
        // Multi-byte: `é` is two UTF-8 bytes, but the result is a *character*
        // index — `string first`/`last` operate on characters, not bytes.
        assert_eq!(char_find("héllo", "é", false), 1);
        assert_eq!(char_find("héllo", "llo", false), 2);
        assert_eq!(char_find("héllo", "l", true), 3);
        // An empty needle is a *miss*, not a match at 0 / at the end: C's
        // `TclStringFirst`/`TclStringLast` special-case `ln == 0` and leave the
        // result at -1 ("We don't find empty substrings.  Bizarre!",
        // `tclStringObj.c:3853-3858`, `:3948-3956`), where Rust's
        // `str::find`/`rfind` would answer 0 and 5.
        assert_eq!(char_find("hello", "", false), -1);
        assert_eq!(char_find("hello", "", true), -1);
        assert_eq!(char_find("", "", false), -1);
    }

    #[test]
    fn dict_set_path_creates_updates_and_autovivifies() {
        let mut vm = Vm::new();
        let s = Value::string;
        // `dict set {} a 1` → {a 1}.
        let d = vm
            .dict_set_path(&Value::list(vec![]), &[s("a")], s("1"))
            .unwrap();
        assert_eq!(top_pairs(&d), [("a".into(), "1".into())]);

        // Updating an existing key keeps its position (order-preserving).
        let base = Value::list(vec![s("a"), s("1"), s("b"), s("2")]);
        let updated = vm.dict_set_path(&base, &[s("a")], s("9")).unwrap();
        assert_eq!(
            top_pairs(&updated),
            [("a".into(), "9".into()), ("b".into(), "2".into())]
        );

        // A new key appends at the end.
        let appended = vm.dict_set_path(&base, &[s("c")], s("3")).unwrap();
        assert_eq!(
            top_pairs(&appended),
            [
                ("a".into(), "1".into()),
                ("b".into(), "2".into()),
                ("c".into(), "3".into())
            ]
        );

        // A multi-key path auto-vivifies intermediate dicts: the inner dict's
        // list string-rep is "b 1".
        let nested = vm
            .dict_set_path(&Value::list(vec![]), &[s("a"), s("b")], s("1"))
            .unwrap();
        assert_eq!(top_pairs(&nested), [("a".into(), "b 1".into())]);
    }

    #[test]
    fn dict_unset_path_removes_and_is_a_noop_when_absent() {
        let mut vm = Vm::new();
        let s = Value::string;
        let base = Value::list(vec![s("a"), s("1"), s("b"), s("2")]);

        // Removing a present key drops just that pair.
        let removed = vm.dict_unset_path(&base, &[s("a")]).unwrap();
        assert_eq!(top_pairs(&removed), [("b".into(), "2".into())]);

        // Removing an absent key leaves the dict unchanged (matching Tcl).
        let untouched = vm.dict_unset_path(&base, &[s("z")]).unwrap();
        assert_eq!(
            top_pairs(&untouched),
            [("a".into(), "1".into()), ("b".into(), "2".into())]
        );

        // A nested unset rewrites only the inner dict: {a {b 1 c 2}} → {a {c 2}}.
        let inner = Value::list(vec![s("b"), s("1"), s("c"), s("2")]);
        let outer = Value::list(vec![s("a"), inner]);
        let nested = vm.dict_unset_path(&outer, &[s("a"), s("b")]).unwrap();
        assert_eq!(top_pairs(&nested), [("a".into(), "c 2".into())]);
    }

    /// The shared `lset` core backs the compiled `INST_LSET_LIST`/`INST_LSET_FLAT`
    /// opcodes; a naive implementation recursing once per index in `lset`'s
    /// (possibly nested) index path has no depth cap, so a flat index path is
    /// trivially inflated via `lset listVar {*}[lrepeat 100000 0] v`,
    /// overflowing the native stack (SIGABRT) between depth 1800 and 2000 on
    /// a 2 MiB thread (`cargo test`'s per-test default). The iterative
    /// implementation has no such cap; this test checks exact correctness at
    /// depth 2000, comfortably past that crash range — descending back down
    /// the same index path lands on the value that was set, not merely
    /// survival.
    ///
    /// Deliberately NOT 50,000+: constructing (and, at the end of this
    /// test, dropping) a `Value::list` chain nested that deep is its own,
    /// unrelated native-stack risk — `Value` has no custom `Drop` impl, so
    /// the compiler-generated recursive drop glue walks the same chain
    /// (empirically, SIGABRT between depth 3500 and 4000 on a 2 MiB thread
    /// for construction+drop alone, independent of any operation performed
    /// on the value). That is a separate, genuinely unbounded-depth concern
    /// in `Value`'s representation itself, not in the core's iterative
    /// logic, and this test does not cover it.
    #[test]
    fn deeply_nested_lset_survives_and_is_correct() {
        const DEPTH: usize = 2_000;
        let mut v = Value::string("orig");
        for _ in 0..DEPTH {
            v = Value::list(vec![v]);
        }
        let path: Vec<Value> = (0..DEPTH).map(|_| Value::int(0)).collect();
        let mut vm = Vm::new();
        let result = tcl_cmd_core::list::lset(
            &mut vm,
            &v,
            &path,
            Value::string("new"),
            tcl_dialect::TclVersion::V9_0,
        )
        .expect("the lset core survives");
        let mut cur = result;
        for _ in 0..DEPTH {
            let items = cur.as_list().expect("valid list at every level");
            assert_eq!(items.len(), 1);
            cur = items[0].clone();
        }
        assert_eq!(&*cur.to_str(), "new");
    }

    /// A moderately nested `lset` index path (well within realistic use) is
    /// byte-for-byte unaffected by the iterative rewrite.
    #[test]
    fn moderately_nested_lset_matches_previous_behavior() {
        let n = Value::int;
        let mut vm = Vm::new();
        let mut lset = |list: &Value, path: &[Value], value: Value| {
            tcl_cmd_core::list::lset(&mut vm, list, path, value, tcl_dialect::TclVersion::V9_0)
        };
        // Set an existing element two levels deep.
        let list = Value::list(vec![
            Value::list(vec![n(1), n(2)]),
            Value::list(vec![n(3), n(4)]),
        ]);
        let updated = lset(&list, &[n(1), n(0)], n(99)).unwrap();
        assert_eq!(&*updated.to_str(), "{1 2} {99 4}");

        // An empty path replaces the whole value (`lset x {} v` == `set x v`).
        let replaced = lset(&list, &[], Value::string("whole")).unwrap();
        assert_eq!(&*replaced.to_str(), "whole");

        // `idx == len` appends a fresh slot.
        let flat = Value::list(vec![n(1), n(2)]);
        let appended = lset(&flat, &[n(2)], n(3)).unwrap();
        assert_eq!(&*appended.to_str(), "1 2 3");

        // Out-of-range and non-numeric indices still error.
        assert!(lset(&flat, &[n(5)], n(0)).is_err());
        assert!(lset(&flat, &[Value::string("bogus")], n(0)).is_err());
    }
}
