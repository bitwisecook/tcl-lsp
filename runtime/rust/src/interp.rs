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

//! The interpreter: `Tcl_Interp` + the eval loop + command dispatch.
//!
//! Builds on the value model, parse/subst, and the frame/var
//! store. This is the **interpreter-fallback** path — the AOT compiler
//! is the primary route (north star); this runs what isn't (yet) AOT-compiled
//! and what genuinely needs runtime interpretation (`eval $dynamic`, etc.).
//!
//! Closes the **command** half of the substitution engine's seam: a `[cmd]`
//! substitution recursively evaluates its inner script through this loop.
//!
//! ## Why no deferred-free queue
//!
//! A drain-queue design defers frees to
//! survive an aliasing hazard: releasing a command's argv after dispatch could
//! free the result if it aliased an argv element. We avoid the queue (and match
//! `tclObj.c`'s immediate `TclFreeObj`) because [`set_result`] **retains** the
//! result into the interp's result slot — so the slot holds an independent +1,
//! and releasing argv can never free a still-referenced result. Immediate free
//! + retain-into-result is the whole discipline.

use core::ffi::{c_int, c_void};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use tcl_cmd_core::interp::{child_error_needs_frame, CHILD_BODY};
use tcl_cmd_core::interp_limit::{self, InterpLimits, LimitChange, LimitType, LimitView};
use tcl_cmd_core::{VarLookup, VarMiss, VarOp};
use tcl_core_types::{OoId, RecursionLimit};
use tcl_registry::usage::ArityError;
use tcl_runtime_api::codegen_abi::NATIVE_PROC_STATUS_DECLINED;
use tcl_runtime_api::error_stack::{validate_error_stack, ErrorStack};
use tcl_runtime_api::guard::{
    GuardDomain, GuardDomains, GuardError, GuardIdentity, GuardManager, GuardToken, NamespaceEvent,
};
use tcl_runtime_api::{CommandEvaluation, RegisteredBacking};
use tcl_syntax::folded_lines::FoldedLines;

use crate::arity::{Rewrite, UsageWords};
use crate::builtins;
use crate::cmd_trace::VarTraceAction;
use crate::frame::{FrameStack, Link, VarError, VarHome};
use crate::namespace::{CommandBinding, Namespaces, NsId, RenameOutcome, GLOBAL};
use crate::obj::{self, Owned, TclObj};
use crate::origin::{FoldedLiterals, ScriptOrigin, ScriptPlace};
use crate::parse::{self, WordBody, WordPart};
use crate::vars::LinkConflict;

/// Tcl completion codes (`tcl.h` `TCL_OK`..`TCL_CONTINUE`, plus arbitrary
/// user codes from `return -code N` / `try on N`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Ok,
    Error,
    Return,
    Break,
    Continue,
    /// A non-standard completion code (any `int` other than 0..4), produced by
    /// `return -code N`. It propagates like an exception until a `catch`/`try`
    /// reports it; it is never `0..=4` (those canonicalise to the named variants
    /// via [`Code::from_int`]).
    Other(i32),
}

impl Code {
    /// The Tcl integer completion code (`TCL_OK`=0 … `TCL_CONTINUE`=4, or the
    /// raw value for [`Code::Other`]) — what `catch` returns and `return -code` /
    /// the `-code` options-dict entry use.
    #[must_use]
    pub(crate) fn as_int(self) -> i64 {
        match self {
            Code::Ok => 0,
            Code::Error => 1,
            Code::Return => 2,
            Code::Break => 3,
            Code::Continue => 4,
            Code::Other(n) => i64::from(n),
        }
    }

    /// Map an integer completion code to a [`Code`]: `0..=4` to the named
    /// variants, anything else to [`Code::Other`] (`TclProcessReturn` /
    /// `TclGetCompletionCodeFromObj`).
    #[must_use]
    pub(crate) fn from_int(n: i32) -> Code {
        match n {
            0 => Code::Ok,
            1 => Code::Error,
            2 => Code::Return,
            3 => Code::Break,
            4 => Code::Continue,
            other => Code::Other(other),
        }
    }
}

/// Parse a completion-code integer the way `TclGetIntFromObj` does: the emulated
/// release's integer grammar (an optional sign, the radix prefixes that release
/// has, and octal-by-leading-zero up to 8.6), accepting the full signed **and**
/// unsigned 32-bit range (`-2147483648 ..= 4294967295`) and reducing it to an
/// `int` (so `0xFFFFFFFF` → `-1`, `2147483648` → `-2147483648`), matching C.
/// Shared by `return -code` and `try on`.
///
/// The grammar comes from the one number facility
/// ([`tcl_syntax::number::parse_whole_with`]) under `TCL_PARSE_INTEGER_ONLY`, so
/// this cannot drift from what `expr`/`incr`/`format` accept: `return -code 0d5`
/// is an error before 9.0, `0o17` before 8.5, and `-code 010` is 8 up to 8.6 but
/// 10 from 9.0. A magnitude beyond a wide (a `Big`), a float, or a NaN is not an
/// `int` — `Tcl_GetIntFromObj` rejects all three.
#[must_use]
pub(crate) fn parse_completion_int(b: &[u8]) -> Option<i32> {
    use tcl_syntax::number::{Number, ParseFlags};

    let s = core::str::from_utf8(b).ok()?.trim();
    let flags = ParseFlags {
        integer_only: true,
        ..ParseFlags::default()
    };
    // The facility consumes the sign itself, so hand it the signed text whole —
    // stripping one here and letting it read another would accept `--5`.
    let value = match tcl_syntax::number::parse_whole_with(s, flags)? {
        // Parsed wide so `i32::MIN` and the unsigned half are both reachable;
        // the range check below is what makes this an `int`.
        Number::Int(v) => v,
        Number::Big { .. } | Number::Double(_) | Number::Nan { .. } => return None,
    };
    if value < i64::from(i32::MIN) || value > i64::from(u32::MAX) {
        return None;
    }
    Some(value as i32)
}

/// A built-in command handler. Receives the full argv (`argv[0]` is the command
/// name, like Tcl's `objv`); sets the result via [`Interp::set_result`] /
/// [`Interp::set_result_bytes`] and returns a [`Code`].
pub type BuiltinFn = fn(&mut Interp, &[*mut TclObj]) -> Code;

/// The kind of body-frame a proc-style caller appends to the error trace when
/// its body throws (`MakeProcError` / `MakeLambdaError`, `tclProc.c`). Both
/// truncate the name to 60 bytes (`...` on overflow) and cite the body-relative
/// `error_line` left by the innermost logged command.
pub(crate) enum ProcFrame<'a> {
    /// `(procedure "NAME" line N)` — a named `proc`. `NAME` is the invoked name.
    Proc(&'a [u8]),
    /// `(lambda term "LAMBDA" line N)` — an `apply` lambda. `LAMBDA` is the whole
    /// lambda-expression string (`{params body ?ns?}`, i.e. `argv[1]`).
    Lambda(&'a [u8]),
    /// A TclOO method body (`CommonMethErrorHandler`, `tclOOMethod.c`):
    /// `(KIND "OWNER" method "NAME" line N)`, or `(KIND "OWNER" constructor|
    /// destructor line N)`. `kind` is `object`/`class` per the declaring entity,
    /// `owner` is that entity's name, and `what` selects the method/ctor/dtor.
    Method {
        kind: &'a [u8],
        owner: &'a [u8],
        declarer: OoId,
        what: MethodFrameWhat<'a>,
    },
}

/// What a TclOO method-body error frame names: a method (`method "NAME"`) or a
/// constructor/destructor (a bare keyword).
pub(crate) enum MethodFrameWhat<'a> {
    Named(&'a [u8]),
    Constructor,
    Destructor,
}

/// What a proc/lambda call contributes to the diagnostic stacks: the errorInfo
/// frame (PC-4) plus the `info frame` proc FQN and defining-source (PC-5).
pub(crate) struct CallMeta<'a> {
    /// The errorInfo `(procedure/lambda ...)` frame.
    pub err: ProcFrame<'a>,
    /// The proc's [`ProcDef::identity`] — resolves the `info frame` `proc` key
    /// (`None` for a lambda or method).
    pub identity: Option<&'a Rc<()>>,
    /// Where the body is written. One a file holds makes its `info frame`
    /// `type source` with that `file`.
    pub origin: ScriptOrigin,
    /// `(local, target)` instance-variable links to pre-install into the call
    /// frame: the method's declared variables, where `target` is the namespace
    /// storage name (== `local` for public vars, a mangled name for TIP 500
    /// private vars). Empty for procs/lambdas.
    pub link_vars: &'a [(Vec<u8>, Vec<u8>)],
    /// Return a body-level `break`/`continue` as the raw `Code` instead of the
    /// `invoked "break" outside of a loop` error. Set for TIP 558 property
    /// accessor methods, whose `configure` caller maps the loop codes to its
    /// own diagnostics.
    pub keep_loop_codes: bool,
    /// The command prefix to use in a `wrong # args` message instead of
    /// `usage_called` (which still names the `info level` words). For a TclOO
    /// method this is the invoking `obj method` (or a forward's rewritten
    /// original invocation); `None` keeps `usage_called`.
    pub usage_prefix: Option<Vec<u8>>,
    /// The exact words to record for `info level N` of this frame, when they
    /// differ from the default `usage_called` + supplied args. Set for a TclOO
    /// constructor (the `create`/`new` invocation, e.g. `oo::object create foo`)
    /// so `info level 0` reflects the instantiation, not `<constructor>`.
    pub level_words: Option<Vec<Owned>>,
    /// How `usage_called`/`usage_prefix` divides into words in a `wrong # args`
    /// message.
    pub usage_words: UsageWords,
    /// The compiled body to run instead of the source one, from
    /// [`ProcDef::native`]. `None` for `apply` and every TclOO method: only a
    /// `proc` definition can carry a compiled body.
    pub native: Option<NativeProcEntry>,
}

/// Where `info frame` places the commands an expression runs.
#[cfg(have_tommath)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpressionPlace {
    /// In the command that holds the expression, compiled with it.
    Inline,
    /// A level below that command, as code of its own.
    Own,
    /// As code of its own in place of that command, whose compiled form 8.5
    /// keeps no frame for.
    Replacing,
}

/// Where `info frame` places the commands of a substituted string.
pub(crate) enum SubstPlace {
    /// In the enclosing frame, their lines counted from its own.
    Enclosing,
    /// In the enclosing frame, the string being written there.
    Inline(ScriptOrigin),
    /// A level down, as code of its own.
    Own,
}

/// Why a string was not substituted.
enum SubstStop {
    /// A substitution completed with this code.
    Code(Code),
    /// The string does not parse here.
    Fault(&'static str),
    /// An array index in the string does not parse.
    IndexFault(&'static str),
}

impl From<Code> for SubstStop {
    fn from(code: Code) -> Self {
        Self::Code(code)
    }
}

/// One entry of the source-location stack (`cmdFramePtr`; PC-5) — the runtime
/// state `info frame` reports. One is pushed per script-evaluation level Tcl
/// tracks: the top-level script, a proc call, an `eval`/`uplevel` body, and a
/// `source`d file — but **not** a `[cmd]` substitution or an inline
/// `if`/`while`/`for`/`foreach` body (those run in the enclosing frame). The
/// `cmd`/`line` are updated to the currently-executing command of the
/// frame-owning script as the eval loop steps through it.
#[derive(Clone)]
struct CmdFrame {
    /// The frame's location `type` (`eval`/`proc`/`source`). Explicit rather than
    /// derived: an `uplevel` body is `type eval` yet still names the invoking
    /// proc, and an `eval` body inherits the enclosing kind.
    kind: FrameKind,
    /// The file this script came from (`source`d / a proc defined in one) — the
    /// `file` key (present for `source` frames).
    file: Option<Rc<[u8]>>,
    /// The definition this frame runs in (a proc call; `eval`/`uplevel` bodies
    /// inherit the enclosing proc) — the `proc` key names the command that now
    /// holds it. `None` at the global level.
    proc: Option<Rc<()>>,
    /// The proc (call) level this frame runs in; the `level` key is the distance
    /// from the current level (`current_level - this`).
    level: usize,
    /// Omit the `level` key — C drops it when the frame's CallFrame is not on the
    /// current var-scope chain, which is the `uplevel` case (its body runs in a
    /// redirected scope).
    omit_level: bool,
    /// The **stack index** (identity, not logical level) of the CallFrame this
    /// cmd-frame runs in — C's `framePtr->framePtr`. `level` alone can't identify
    /// the frame (an `uplevel`-invoked proc shares its caller's level), so the
    /// `info frame` `level` reachability test (TclInfoFrame) walks the caller
    /// chain by this index. `0` is the global frame.
    frame_index: usize,
    /// Where the script is, whose `line_base` is added to a body-relative line
    /// to get the reported `line`. `0` for top-level / `eval` / eval-defined
    /// procs (body-relative, matching tclsh); for a proc defined in a
    /// `source`d file it is the file line where the body began minus one, so
    /// its commands report file-absolute lines. An inline body
    /// (`if`/`while`/`catch`) temporarily re-points this at the sub-body's own
    /// place while it runs (`eval_shared_located_body`).
    place: ScriptPlace,
    /// The `line_base` of the **enclosing `codePtr->source`** — the proc/lambda/
    /// eval body this frame's commands ultimately belong to — captured at frame
    /// creation and *not* moved by the inline-body `line_base` shifts above. The
    /// body-relative `errorLine` for `MakeProcError` is `line_base + <raw line> -
    /// proc_line_base` (C computes `errorLine` against `codePtr->source`, which an
    /// inline `catch`/`if` body shares with its proc).
    proc_line_base: u32,
    /// The currently-executing command at this level (the `cmd` key) and its
    /// source line, which with the lines folded ahead of it is the reported one
    /// (the `line` key).
    cmd: Vec<u8>,
    line: u32,
    line_folds: u32,
    /// Whether that command is in a substitution.
    substituted: bool,
    /// TclOO method context for `info frame`: `(method-name, declarer-kind,
    /// declarer)` where kind is `class`/`object`. Present for a method
    /// body, where C reports `method`/`class`|`object` instead of `proc`.
    /// Lifecycle methods use their display names, `<constructor>` and `<destructor>`.
    oo: Option<(Vec<u8>, Vec<u8>, OoId)>,
    /// The lambda expression for an `apply` body's `info frame` (`lambda <expr>`
    /// in place of `proc`, C's `TclInfoFrame`). `None` for a normal proc/method.
    lambda: Option<Vec<u8>>,
}

/// A TIP 280 literal-argument location (C's `lineLABCPtr` entry).
struct ArgLoc {
    obj: *mut TclObj,
    origin: ScriptOrigin,
    /// The original argument vector's end also identifies slices passed on to
    /// definition subcommands.
    argv_end: *const *mut TclObj,
    index: usize,
    /// How many command frames were active at the call.
    depth: usize,
    /// Compiled code holds the word.
    compiled: bool,
}

/// Where the words of a command are written.
struct CommandWords<'src> {
    src: &'src [u8],
    /// The command's own place, its folds those of the script `src`.
    place: ScriptPlace,
    start: usize,
    file: Option<Rc<[u8]>>,
    in_procedure: bool,
    rule: tcl_dialect::BraceBackslashNewline,
    /// Whether the lines its literals fold stay with their values.
    notes_folds: bool,
}

impl CommandWords<'_> {
    /// The place of `word`, `written` so up to the next one.
    fn word(&self, word: &parse::Word, written: &[u8]) -> ScriptPlace {
        let at = word.start.min(self.src.len());
        let mut place = self.place.clone();
        place.line_base += count_newlines(&self.src[self.start..at]);
        let braced = word.kind == parse::WordKind::Braced && !word.expand;
        let folds = place.folds.take();
        if let Some(folds) = &folds {
            place.folded += (folds.before(at) - folds.before(self.start)) as u32;
        }
        if braced && (folds.is_some() || written.contains(&b'\\')) {
            let end = written.iter().rposition(|&byte| byte == b'}').unwrap_or(0);
            place.folds =
                FoldedLines::of_braced_word(written.get(1..end).unwrap_or(b""), self.rule)
                    .or_else(|| folds?.within(at + 1..at + end));
        }
        place
    }
}

/// A script on its way into an interpreter.
pub(crate) struct ChildScript {
    text: Vec<u8>,
    /// Where it is written, if that is known.
    origin: Option<ScriptOrigin>,
    evaluation: CommandEvaluation,
}

/// One variable-trace callback collected during namespace teardown: the
/// variable's reported name (including any `(element)`), the trace's command
/// prefix, and whether it was registered through the deprecated 8.x
/// `trace variable` form — which decides the op word its callback receives,
/// here exactly as on the explicit-unset path.
type VarTeardownCallback = (Vec<u8>, Vec<u8>, VarTraceAction, bool);

/// The outcome of an ensemble `-unknown` handler (`EnsembleUnknownCallback`).
enum EnsembleUnknown {
    /// A non-empty result: the replacement command prefix to dispatch.
    Prefix(Vec<Vec<u8>>),
    /// An empty result: the handler defined the subcommand — reparse the call.
    Reparse,
    /// The handler errored (or returned a bad code); `Code` carries the failure.
    Failed(Code),
}

/// A `CmdFrame`'s location type (`info frame`'s `type` key).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    /// Top level / an `eval` or `uplevel` body (`type eval`).
    Eval,
    /// A proc body (`type proc`).
    Proc,
    /// A `source`d file, or a proc defined in one (`type source`).
    Source,
}

impl FrameKind {
    fn as_bytes(self) -> &'static [u8] {
        match self {
            FrameKind::Eval => b"eval",
            FrameKind::Proc => b"proc",
            FrameKind::Source => b"source",
        }
    }
}

impl CmdFrame {
    /// The top-level script frame (`type eval`, global level).
    fn root() -> Self {
        CmdFrame {
            kind: FrameKind::Eval,
            file: None,
            proc: None,
            level: 0,
            omit_level: false,
            frame_index: 0,
            place: ScriptPlace::default(),
            proc_line_base: 0,
            cmd: Vec::new(),
            line: 1,
            line_folds: 0,
            substituted: false,
            oo: None,
            lambda: None,
        }
    }

    /// Move the frame to the script at `origin`.
    fn at(mut self, origin: ScriptOrigin) -> Self {
        self.kind = match (&origin.file, origin.in_procedure) {
            (Some(_), _) => FrameKind::Source,
            (None, true) => FrameKind::Proc,
            (None, false) => FrameKind::Eval,
        };
        self.file = origin.file;
        self.proc_line_base = origin.place.line_base;
        self.place = origin.place;
        self
    }

    /// Point the frame at a script of its own at `place`, as its commands run.
    fn enter(&mut self, place: ScriptPlace) -> SavedCommand {
        SavedCommand {
            place: std::mem::replace(&mut self.place, place),
            cmd: std::mem::take(&mut self.cmd),
            line: self.line,
            line_folds: self.line_folds,
        }
    }

    fn leave(&mut self, saved: SavedCommand) {
        self.place = saved.place;
        self.cmd = saved.cmd;
        self.line = saved.line;
        self.line_folds = saved.line_folds;
    }
}

/// The command of a frame that a nested script shares.
struct SavedCommand {
    place: ScriptPlace,
    cmd: Vec<u8>,
    line: u32,
    line_folds: u32,
}

/// The 1-based source line of byte `offset` in `src` — `1 + count('\n' in
/// src[0..offset])`, C's exact `TclLogCommandInfo` loop (encoding-agnostic).
fn line_of(src: &[u8], offset: usize) -> u32 {
    1 + src[..offset.min(src.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count() as u32
}

/// [`line_of`] for the commands of one script, read in source order: each
/// call counts only from the previous offset.
struct LineCursor<'s> {
    src: &'s [u8],
    offset: usize,
    line: u32,
}

impl<'s> LineCursor<'s> {
    fn new(src: &'s [u8]) -> Self {
        Self {
            src,
            offset: 0,
            line: 1,
        }
    }

    fn line_at(&mut self, offset: usize) -> u32 {
        self.line = match self.src.get(self.offset..offset) {
            Some(passed) => self.line + line_of(passed, passed.len()) - 1,
            None => line_of(self.src, offset),
        };
        self.offset = offset.min(self.src.len());
        self.line
    }
}

/// `(compiling body of proc "NAME", line N)`: the frame `TclProcCompileProc`
/// adds where a body fails to compile, the name cut at 50 bytes.
fn compiling_body_frame(name: &[u8], line: u32) -> Vec<u8> {
    let mut cut = name.len().min(50);
    while cut < name.len() && cut > 0 && name[cut] & 0xC0 == 0x80 {
        cut -= 1;
    }
    let mut frame = b"\n    (compiling body of proc \"".to_vec();
    frame.extend_from_slice(&name[..cut]);
    if cut < name.len() {
        frame.extend_from_slice(b"...");
    }
    frame.extend_from_slice(format!("\", line {line})").as_bytes());
    frame
}

/// Count the newlines in `s` (the line delta between two source offsets).
fn count_newlines(s: &[u8]) -> u32 {
    s.iter().filter(|&&b| b == b'\n').count() as u32
}

/// For each element of the list literal `src`, its `(newlines-before-the-element,
/// is-literal)` — the offset-aware complement to `split_list`, used to line-track
/// `{*}`-expanded literal elements (C's `TclListLines`). Returns `None` for a
/// non-UTF-8 / malformed list (the caller then falls back to body-relative).
fn scan_list_offsets(src: &[u8]) -> Option<Vec<(u32, bool)>> {
    let s = core::str::from_utf8(src).ok()?;
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        match tcl_syntax::list::find_element(s, pos) {
            Ok(Some(e)) => {
                out.push((count_newlines(&src[..e.value.start]), e.literal));
                pos = e.next;
            }
            Ok(None) => break,
            Err(_) => return None,
        }
    }
    Some(out)
}

/// The error stack-trace accumulator — the runtime's analogue of `iPtr`'s
/// `errorInfo`/`errorCode`/`errorLine`/`ERR_ALREADY_LOGGED` (PC-4). The trace is
/// built **incrementally as the error unwinds** (`TclLogCommandInfo` +
/// `MakeProcError`, `proc-call-and-stack-traces.md` §1.5), not at the throw, and
/// published to the `::errorInfo`/`::errorCode` globals when the error is caught
/// or reaches the outermost eval.
#[derive(Default, Clone)]
pub(crate) struct ExceptionState {
    /// The accumulating `errorInfo`. `None` until the first frame is appended
    /// (C's `errorInfo == NULL`) — which selects `while executing` over `invoked
    /// from within` and seeds the buffer from the result message.
    info: Option<Vec<u8>>,
    /// `::errorCode` (empty ⇒ the `NONE` default is applied when published,
    /// unless [`code_explicit`](Self::code_explicit) is set).
    code: Vec<u8>,
    /// Whether `code` was set by an explicit `-errorcode` (e.g. `error m i {}`):
    /// an explicit empty code reads back empty, not the `NONE` default
    /// (error-4.5). Absent on every implicit error, so the default applies.
    code_explicit: bool,
    /// `ERR_ALREADY_LOGGED`: the current command has already been logged deeper
    /// in the same script, so its enclosing command must not re-log it.
    already_logged: bool,
    /// Logged past every frame up to a procedure's, as an error leaving a
    /// command substitution in an expression 8.4 evaluates as it runs is.
    logged_through_frames: bool,
    /// The argument-count error this is, until a command logs it, so that the
    /// commands the call went through can word it for their caller.
    arity: Option<Box<ArityError>>,
}

impl ExceptionState {
    /// Let the command around a frame boundary log itself.
    fn pass_frame(&mut self) {
        self.already_logged = self.logged_through_frames;
    }

    /// Let the call of the procedure the error left log itself.
    fn pass_procedure(&mut self) {
        self.logged_through_frames = false;
        self.already_logged = false;
    }
}

struct TraceCompletionState {
    exception: ExceptionState,
    error_stack: ErrorStack<Vec<u8>>,
    error_line: u32,
    return_code: Code,
    return_level: usize,
    return_options: Vec<(Vec<u8>, Vec<u8>)>,
}

/// How one variable access presents itself to the trace machinery — see
/// [`Interp::trace_access`], which is the only place these four are decided.
struct TraceAccess {
    /// `name1` handed to the callback: the access spelling C passes through as
    /// `part1`, with the array-element split C's `TclCallVarTraces` applies.
    reported: Vec<u8>,
    /// The element registered traces are matched against — the spelling's, or
    /// the one a link resolved to.
    match_elem: Option<Vec<u8>>,
    /// `name2` handed to the callback (C's `part2` at the point of the call).
    report_elem: Option<Vec<u8>>,
    /// The element the *access spelling* named, which is what an aborting
    /// trace's `(<type> trace on "…")` errorInfo frame reports: C snapshots
    /// `element = part2` before recovering one from a linked `Var`.
    spelling_elem: Option<Vec<u8>>,
    /// The element an alias reaches, where errors name it beside the alias.
    linked_key: Option<Vec<u8>>,
    /// Whether the containing array's whole-array traces take part.
    whole_array: bool,
}

/// A captured slice of [`ExceptionState`] — the `errorInfo`/`errorCode`
/// accumulation — moved between flows by [`Interp::snapshot_error`] /
/// [`Interp::restore_error`] (see `coroprobe`).
#[derive(Default)]
pub(crate) struct ErrorSnapshot {
    info: Option<Vec<u8>>,
    code: Vec<u8>,
    code_explicit: bool,
    stack: ErrorStack<Vec<u8>>,
}

pub(crate) struct ErrorResultSnapshot {
    result: Vec<u8>,
    exception: ExceptionState,
    during: Option<Vec<u8>>,
}

/// The error one interpreter hands to another. See [`Interp::adopt_error`].
pub(crate) struct ErrorTransfer {
    error: ErrorResultSnapshot,
    line: u32,
    stack: Vec<Vec<u8>>,
}

/// A coroutine's saved execution context: the per-flow interpreter state that
/// is swapped in while the coroutine runs and swapped back out when it yields
/// (`cmd_coro` / [`Interp::swap_coro_ctx`]). Shared definitions (namespaces,
/// commands, classes, channels) are *not* here — coroutines share them.
pub(crate) struct CoroContext {
    frames: FrameStack,
    cmd_frames: Vec<CmdFrame>,
    current_ns: NsId,
    recursion_depth: usize,
    return_code: Code,
    return_level: usize,
    return_options: Vec<(Vec<u8>, Vec<u8>)>,
    array_operation_targets: Vec<ArrayOperationTarget>,
    active_var_trace_scopes: Vec<crate::cmd_trace::VarTraceScope>,
    exc: ExceptionState,
    error_stack: ErrorStack<Vec<u8>>,
    error_line: u32,
    arg_locs: Vec<ArgLoc>,
    evaluation: CommandEvaluation,
    proc_body: bool,
    compiled_literals: Vec<(usize, usize)>,
    eval_depth: u32,
    oo: crate::cmd_oo::OoExec,
}

impl CoroContext {
    /// A fresh context for a new coroutine: an empty call/`info frame` stack
    /// running in `ns` (the namespace `coroutine` was invoked from, so the body
    /// resolves commands there), with default return/error/OO state.
    pub(crate) fn fresh(ns: NsId) -> CoroContext {
        CoroContext {
            frames: FrameStack::new(),
            cmd_frames: Vec::new(),
            current_ns: ns,
            recursion_depth: 0,
            return_code: Code::Ok,
            return_level: 1,
            return_options: Vec::new(),
            array_operation_targets: Vec::new(),
            active_var_trace_scopes: Vec::new(),
            exc: ExceptionState::default(),
            error_stack: ErrorStack::default(),
            error_line: 1,
            arg_locs: Vec::new(),
            evaluation: CommandEvaluation::Direct,
            proc_body: false,
            compiled_literals: Vec::new(),
            // The coroutine command itself is an evaluation: an error leaving
            // its body has not reached the top level.
            eval_depth: 1,
            oo: crate::cmd_oo::OoExec::default(),
        }
    }

    /// A throwaway context used only as a temporary placeholder while the real
    /// one is swapped (immediately overwritten).
    fn placeholder() -> CoroContext {
        CoroContext::fresh(GLOBAL)
    }
}

/// A registered command. [`Command::ObjCmd`] holds an extension's
/// `Tcl_ObjCmdProc` (on `wasm32`, an index into the shared function table); see
/// `docs/design/runtime/c-extension-abi.md` §4.5.
///
/// `Clone` but not `Copy`: the dispatch lookup clones the small handle out of the
/// command table (a fn-pointer copy for `Builtin`; the target name + frozen
/// prefix for `Alias`). Cloning detaches the handle from the table so dispatch
/// can mutate the interp (and the table) without holding a borrow.
/// Stable identity of one imported-command binding. Deletion candidates retain
/// this identity across trace callbacks so a callback may replace/recreate the
/// binding without the old deletion subsequently removing the new command.
#[derive(Default)]
pub struct ImportToken;

/// Why a hidden-table move did or did not happen. The variants are in C's
/// own check order, which is observable when more than one applies —
/// `finish_command_visibility` is the only thing that words them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandVisibilityOutcome {
    Moved,
    /// The source did not resolve (hide) or is not in the hidden table
    /// (expose).
    Missing,
    /// The source resolved outside the global namespace (hide only).
    NonGlobal,
    /// The destination is already taken.
    Collision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandVisibilityOp {
    Hide,
    Expose,
}

/// `Tcl_ObjCmdProc`: the C procedure an extension registers for a command
/// (`tcl.h`). Called with the `clientData` it registered, the interpreter, and
/// the call's words; answers a completion code and leaves the result in the
/// interpreter. On `wasm32` a function pointer is an index into the shared
/// `__indirect_function_table`, so an extension module that grew that table and
/// stored its procedure there registers a procedure this type calls
/// (`c-extension-abi.md` §4.5).
pub type TclObjCmdProc =
    unsafe extern "C" fn(*mut c_void, *mut Interp, c_int, *const *mut TclObj) -> c_int;

/// `Tcl_CmdDeleteProc`: run with the `clientData` when the command is deleted.
pub type TclCmdDeleteProc = unsafe extern "C" fn(*mut c_void);

/// An extension's command: the procedure, its `clientData` and its delete
/// procedure, registered through `Tcl_CreateObjCommand`.
///
/// The delete procedure runs when the last handle to the command goes: at the
/// deletion, a replacement or a `rename` to the empty name when the command is
/// idle, and once the call that is running it returns when it is not — which
/// keeps the `clientData` live for as long as the command's own procedure
/// executes, where C Tcl runs the procedure at the deletion itself. The table,
/// a displaced binding and an interpreter's teardown are all just drops of the
/// handle.
pub struct ObjCommand {
    proc_: TclObjCmdProc,
    client_data: *mut c_void,
    delete_proc: Option<TclCmdDeleteProc>,
}

impl ObjCommand {
    /// A command over `proc_`; `delete_proc` is called with `client_data` once,
    /// when the command's last handle drops.
    #[must_use]
    pub fn new(
        proc_: TclObjCmdProc,
        client_data: *mut c_void,
        delete_proc: Option<TclCmdDeleteProc>,
    ) -> Self {
        Self {
            proc_,
            client_data,
            delete_proc,
        }
    }
}

impl Drop for ObjCommand {
    fn drop(&mut self) {
        if let Some(delete_proc) = self.delete_proc {
            // SAFETY: the extension registered this procedure for this client
            // data; the handle is dropped once, so it is called once.
            unsafe { delete_proc(self.client_data) };
        }
    }
}

#[derive(Clone)]
pub enum Command {
    /// A native Rust handler.
    Builtin(BuiltinFn),
    /// An extension's command, registered through `Tcl_CreateObjCommand`: a
    /// C procedure called with the call's words as `objv`. Behind an `Rc` so
    /// the dispatch-time clone is a count, and so the delete procedure runs
    /// exactly once however the binding goes (see [`ObjCommand`]).
    ObjCmd(Rc<ObjCommand>),
    /// An `interp alias`: dispatch re-resolves `target` **by name, anchored at
    /// the global namespace, on every call** (so it lazily observes the target's
    /// *deletion* but does NOT follow its *rename* — the stored name simply stops
    /// resolving), then prepends the frozen `prefix` words to the caller's args.
    /// See `docs/design/runtime/rename-alias.md` §4.
    Alias {
        target: Vec<u8>,
        prefix: Vec<Vec<u8>>,
        /// Per-instance identity — see [`Command::is_same_binding`].
        identity: Rc<()>,
    },
    /// A `namespace import` redirect. The source generation is the retained
    /// command-token identity; `source` is its mutable Tcl-facing projection
    /// and the deliberate fallback after command replacement adopts a fresh
    /// generation. Together they let every import follow rename/hide/expose
    /// without switching to a replacement installed at the vacated spelling.
    /// Ensemble imports additionally retain the ensemble's configuration token.
    Imported {
        source: Vec<u8>,
        source_generation: u64,
        ensemble: Option<Rc<crate::ensemble::EnsembleToken>>,
        identity: Rc<ImportToken>,
    },
    /// A `namespace ensemble`: dispatch maps `argv[1]` (a subcommand) to a target
    /// command prefix (`-map`, else `<ns>::<sub>`) and forwards `argv[2..]` — the
    /// generalised `dict for`→`::tcl::dict::for` redirect. See [`crate::ensemble`].
    Ensemble(Rc<crate::ensemble::EnsembleToken>),
    /// A user procedure (`proc`). Dispatch pushes a call frame, binds the args to
    /// the params (defaults + an `args` catch-all), runs the body in the proc's
    /// defining namespace, and maps a body-level `return` to `Ok`. Behind an `Rc`
    /// so the dispatch-time clone of the command handle is O(1), not a body copy.
    Proc(Rc<ProcDef>),
    /// A child interpreter, addressable as a command (`$child eval …`). The
    /// `Vec<u8>` is the child's name; dispatch routes the subcommand to the child
    /// `Interp` stored in [`Interp::children`].
    ChildInterp(Vec<u8>),
    /// A TclOO object or class, addressable as a command (`$obj method …`,
    /// `Class new`). The opaque token remains stable across rename and same-name
    /// recreation; Tcl-facing names are projections owned by `OoState`.
    OoObject(tcl_core_types::OoId),
    /// The private per-object `my` dispatcher, carrying the same stable owner
    /// identity as the object command rather than rediscovering it by name.
    OoMy(tcl_core_types::OoId),
    /// The private per-object `myclass` dispatcher.
    OoMyClass(tcl_core_types::OoId),
    /// An alias whose command runs in another interpreter: `target` (+
    /// `prefix` + the call args) in `interp`.
    InterpAlias {
        interp: AliasInterp,
        target: Vec<u8>,
        prefix: Vec<Vec<u8>>,
        /// Per-instance identity — see [`Command::is_same_binding`].
        identity: Rc<()>,
    },
}

/// Which command token owned by one TclOO identity a binding exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OoCommandRole {
    Object,
    My,
    MyClass,
}

const OO_COMMAND_RETIREMENT_ORDER: [OoCommandRole; 3] = [
    OoCommandRole::Object,
    OoCommandRole::MyClass,
    OoCommandRole::My,
];
const OO_PRIVATE_COMMAND_ROLES: [OoCommandRole; 2] = [OoCommandRole::MyClass, OoCommandRole::My];

impl Command {
    /// Stable TclOO identity and role carried by this command, if any.
    pub(crate) fn oo_binding(&self) -> Option<(OoId, OoCommandRole)> {
        match self {
            Self::OoObject(id) => Some((*id, OoCommandRole::Object)),
            Self::OoMy(id) => Some((*id, OoCommandRole::My)),
            Self::OoMyClass(id) => Some((*id, OoCommandRole::MyClass)),
            _ => None,
        }
    }

    /// The object lifecycle token this command owns. Private dispatchers carry
    /// the same identity but their replacement does not destroy the object.
    pub(crate) fn oo_object(&self) -> Option<OoId> {
        match self {
            Self::OoObject(id) => Some(*id),
            _ => None,
        }
    }

    /// Whether `self` and `other` are the **same** command binding rather than
    /// two bindings that happen to look alike.
    ///
    /// C answers this with the `Command *` token, and a command-delete trace is
    /// exactly where the difference shows: a callback that re-creates the
    /// command it is being told about (`proc foo {} …`) leaves a *different*
    /// command at the same name, and C's deletion — which owns a captured token
    /// whose hash entry the new command has taken over — must leave it alone.
    /// Every shape that owns an `Rc` compares by pointer for that reason; the
    /// rest carry their whole identity in their fields.
    pub(crate) fn is_same_binding(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Builtin(a), Self::Builtin(b)) => std::ptr::fn_addr_eq(*a, *b),
            (Self::ObjCmd(a), Self::ObjCmd(b)) => Rc::ptr_eq(a, b),
            (Self::Proc(a), Self::Proc(b)) => Rc::ptr_eq(a, b),
            (Self::Ensemble(a), Self::Ensemble(b)) => Rc::ptr_eq(a, b),
            (Self::Imported { identity: a, .. }, Self::Imported { identity: b, .. }) => {
                Rc::ptr_eq(a, b)
            }
            // Aliases carry a token like every other `Rc`-owning shape: a
            // delete trace that recreates `foo` as an *identical* alias
            // leaves a different command at the name, and C's deletion must
            // leave it alone. Structural equality said "same binding" and
            // deleted the new one.
            (Self::Alias { identity: a, .. }, Self::Alias { identity: b, .. })
            | (Self::InterpAlias { identity: a, .. }, Self::InterpAlias { identity: b, .. }) => {
                Rc::ptr_eq(a, b)
            }
            (Self::ChildInterp(a), Self::ChildInterp(b)) => a == b,
            (Self::OoObject(a), Self::OoObject(b))
            | (Self::OoMy(a), Self::OoMy(b))
            | (Self::OoMyClass(a), Self::OoMyClass(b)) => a == b,
            _ => false,
        }
    }
}

/// Result of resolving a retained command generation. A surface-gated token
/// is distinct from an absent token: imports may follow the Tcl by-name
/// replacement fallback only after their exact source generation has retired.
enum CommandGenerationLookup {
    Missing,
    Unavailable,
    Found { fqn: Vec<u8>, command: Command },
}

thread_local! {
    /// Depth of active cross-interp (`InterpAlias`) calls. The Safe Base requires
    /// genuine re-entrant recursion across the parent/child boundary (a child's
    /// aliased `source` calls back into the parent, which calls `interp
    /// invokehidden $child …` back into the *same* child while its outer eval is
    /// still on the stack — exactly as C's nested `Tcl_Eval` does). The recursion
    /// is sound by construction: each interp is an `Rc<InterpState>` reached
    /// through a cloned handle, and its state is per-field interior-mutable, so a
    /// re-entry shares the state via `Rc` + `RefCell` rather than aliasing a
    /// `&mut`. This counter only **bounds** the nesting to cap native-stack growth
    /// (each cross-interp hop adds real frames).
    static CROSS_INTERP_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };

    /// Active `interp eval`s. See [`yield_is_barred`].
    static YIELD_BARRIERS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };

    /// Depth of active alias redirects (`Command::Alias`). An alias whose target
    /// resolves to another alias trampolines through `dispatch_alias` → `invoke`
    /// → `dispatch_alias` in native frames, so an alias *cycle* would exhaust the
    /// native stack (a WASM trap) rather than raise a Tcl error. The definition
    /// gate (`Namespaces::alias_chain_loops`, C's `TclPreventAliasLoop`)
    /// refuses every cycle at `interp alias` / `rename` time, so this counter is
    /// defence in depth: it bounds the nesting so a cycle arriving by some other
    /// route still surfaces as a catchable error.
    static ALIAS_DISPATCH_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Maximum nested alias-redirect depth — the native-stack bound on
/// alias-of-alias chains, matching [`NATIVE_EVAL_DEPTH_LIMIT`]'s budget. Real
/// chains are a hop or two; only a cycle the definition gate somehow missed
/// gets anywhere near it.
const MAX_ALIAS_DISPATCH_DEPTH: u32 = 128;

/// Maximum nested cross-interp call depth (the native-stack bound for the
/// re-entrant parent⇄child recursion the Safe Base needs). Generous enough for
/// safe-base setup (a handful of hops) while still catching runaway recursion.
const MAX_CROSS_INTERP_DEPTH: u32 = 80;

/// Whether an `interp eval` or a cross-interpreter alias is active in this
/// flow. C runs both on its own stack, which a coroutine cannot yield across.
pub(crate) fn yield_is_barred() -> bool {
    YIELD_BARRIERS.with(std::cell::Cell::get) + CROSS_INTERP_DEPTH.with(std::cell::Cell::get) > 0
}

/// One formal parameter of a [`ProcDef`]: a name and an optional default value.
#[derive(Clone)]
pub struct Param {
    pub name: Vec<u8>,
    pub default: Option<Vec<u8>>,
}

/// A compiled `proc` definition: its parameters, body script, and the namespace
/// it was defined in (which becomes the current namespace while it runs).
#[derive(Clone)]
pub struct ProcDef {
    pub params: Vec<Param>,
    pub body: Vec<u8>,
    pub ns: NsId,
    /// Shared by every relocated copy of one definition, so a running body can
    /// be matched to the command that now holds it.
    pub identity: Rc<()>,
    /// Where the body is written. One defined in a `source`d file makes its
    /// body frame `type source` with that `file` and its lines (`info frame`);
    /// any other counts its own.
    pub(crate) origin: ScriptOrigin,
    /// The compiled body, when a generated module supplied one
    /// (`tcl_codegen_proc_define_native`). `None` — the only value the `proc`
    /// command ever produces — means the source `body` is the only body.
    ///
    /// It lives *on the definition*, not in a side table, so every existing
    /// lifecycle rule already covers it: redefining the proc builds a fresh
    /// `ProcDef` with `native: None` and the new source body runs interpreted;
    /// `rename` clones the definition and carries the entry with it;
    /// `rename p ""` / `namespace delete` drop it with the definition. Nothing
    /// has to remember to invalidate anything.
    pub native: Option<NativeProcEntry>,
}

/// Whether a command trace hangs off the token being deleted. Generations are
/// interpreter-unique and travel with the token through rename, hide, and
/// expose, so equality is the complete ownership test. `None` remains only as
/// a conservative fallback for an unbound internal caller.
fn cmd_trace_owned_by(token: Option<u64>, dying: Option<u64>) -> bool {
    match (token, dying) {
        (Some(token), Some(dying)) => token == dying,
        (None, None) => true,
        _ => false,
    }
}

/// The entry point of a natively lowered proc body — a wasm32 function-table
/// index on the emitted side, an ordinary function pointer here.
///
/// `argv`/`argc` are the bound call arguments. Bodies do not read them today
/// (they read their formals as named cells, which `run_proc` has already
/// bound); they are a reserved seam for a future native formal binder that
/// would read them directly. `out` is
/// caller-provided, zeroed completion storage — the same [`TclCompletionAbi`]
/// layout `tcl_invoke_argv` writes in the other direction.
///
/// # The frame contract, which only this comment can settle
///
/// A native proc entry pushes **neither** an activation **nor** a Tcl call
/// frame. [`Interp::run_proc`] has already pushed the variable frame in the
/// proc's own namespace, recorded `info level`'s words and bound the formals
/// by name, and [`Interp::run_native_body`] holds the compiled activation and
/// the `CmdFrame` for the body. This is *not* the shape a native-tier function
/// has when it is emitted as a stand-alone module function: that shape opens
/// with `tcl_codegen_activation_enter` + `tcl_codegen_frame_push`
/// (`pushes_frame = !top_level`), and reusing it here would push a second,
/// nameless frame at the caller's namespace — `namespace current`, `upvar 1`
/// and `info level` would all be off by one level. The emitter must therefore
/// give a proc entry its own prologue-free shape; it may not reuse the
/// module-function one.
///
/// Result: [`NATIVE_PROC_STATUS_RAN`] after writing `out` with one owned
/// reference on each non-null pointer, or [`NATIVE_PROC_STATUS_DECLINED`]
/// **before any observable effect**, leaving `out` untouched.
///
/// # Safety
/// The implementation must respect the whole contract above: `argv[..argc]`
/// are borrowed live objects it must not release, and on `RAN` it transfers
/// one owned reference on `out.result` and `out.options` to the runtime.
pub type NativeProcEntry = unsafe extern "C" fn(
    argv: *const *mut TclObj,
    argc: i32,
    out: *mut crate::codegen_abi::TclCompletionAbi,
) -> i32;

/// A `Tcl_Interp` handle. Cheap to clone (an `Rc` bump); all clones share one
/// [`InterpState`].
///
/// **Re-entrant cross-interp recursion** — the Safe Base's child→parent→child
/// `source`/`invokehidden` cycle, i.e. C's nested `Tcl_Eval` — works by *cloning
/// the handle* of the interp to re-enter and calling through that clone. The
/// shared state is reached via the `Rc` (a shared `&InterpState`) plus per-field
/// interior mutability, so there is never an aliased `&mut`, and a borrow
/// discipline slip is a clean panic rather than UB. Single-threaded throughout:
/// `Rc` + `RefCell`/`Cell`, no locks.
#[derive(Clone)]
pub struct Interp(Rc<InterpState>);

/// The interpreter a cross-interpreter alias runs its target in.
#[derive(Clone)]
pub struct AliasInterp(Weak<InterpState>);

#[derive(Clone)]
pub(crate) struct EventOwner(Weak<InterpState>);

impl PartialEq for EventOwner {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl EventOwner {
    fn is_live(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|interp| !interp.pending_delete.get())
    }
}

#[derive(Clone, Copy)]
enum ScriptSource<'a> {
    Bytes(&'a [u8]),
    Utf8(&'a str),
}

impl<'a> ScriptSource<'a> {
    fn as_bytes(self) -> &'a [u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::Utf8(text) => text.as_bytes(),
        }
    }

    fn parse(self, config: tcl_lexer::LexerConfig) -> Vec<parse::Command<'a>> {
        match self {
            Self::Bytes(bytes) => parse::parse_script_with_config(bytes, config),
            Self::Utf8(text) => parse::parse_utf8_script_with_config(text, config),
        }
    }
}

impl core::ops::Deref for Interp {
    type Target = InterpState;
    fn deref(&self) -> &InterpState {
        &self.0
    }
}

/// The shared, interior-mutable state behind an [`Interp`] handle. Owns the frame
/// stack, the command table, and the current result object (a `+1` it holds;
/// never null after `new`).
///
/// Each field is borrowed only for the span of a single operation — **never
/// across a sub-eval** — so re-entrancy (proc recursion, cross-interp calls)
/// re-borrows freshly instead of aliasing. The command resolver returns *cloned*
/// `Command` handles precisely so dispatch holds no table borrow.
/// The command-identity arena backing `Namespaces::find_command` /
/// `Commands::dispatch_id`: a bijection between an exact `(FQN, generation)`
/// token and a dense raw `CommandId`. Retained and recreated namespaces may
/// expose the same FQN simultaneously, so the display name alone is not an id.
#[derive(Default)]
struct CmdArena {
    ids: std::collections::HashMap<(Vec<u8>, u64), u32>,
    commands: Vec<(Vec<u8>, u64)>,
}

#[derive(Clone, Debug)]
struct ArrayOperationTarget {
    target: crate::vars::ArrayCellTarget,
}

pub struct InterpState {
    pub(crate) frames: RefCell<FrameStack>,
    /// The command-table-as-core-service: the namespace tree + the one
    /// `resolve(currentNs, name)` resolver.
    namespaces: RefCell<Namespaces>,
    /// Exact array bindings retained by nested `array` operations. The public
    /// runtime contract carries only the opaque `VarId`; this stack keeps the
    /// standalone table owner and slot private while callbacks re-enter Tcl.
    /// It is swapped with [`CoroContext::array_operation_targets`] so a yield
    /// cannot make one flow pop and release another flow's target.
    array_operation_targets: RefCell<Vec<ArrayOperationTarget>>,
    /// What `::tcl::unsupported::clock::configure` set.
    pub(crate) clock_settings: RefCell<tcl_cmd_core::clock::Settings>,
    /// Variable cells whose trace callbacks are active in the current flow.
    /// This must move with coroutine execution context: a suspended callback
    /// cannot suppress or unbalance another coroutine's trace walk.
    active_var_trace_scopes: RefCell<Vec<crate::cmd_trace::VarTraceScope>>,
    /// Runtime-issued speculative guards and explicitly attested builtin IDs.
    guards: RefCell<GuardManager>,
    /// The stable semantic identities attested for each command token, by the
    /// token's generation. A generation follows its command through rename and
    /// hide, and a replacement or deletion leaves the old entry unreachable, so
    /// an attestation lasts exactly as long as the command it describes.
    /// Ordinary registration attests nothing.
    guarded_commands:
        RefCell<std::collections::BTreeMap<u64, std::collections::BTreeSet<GuardIdentity>>>,
    /// Registry identity of each engine-installed builtin command generation.
    /// A command keeps this key across rename and hide, so imports of a moved
    /// token continue to apply the final builtin's dialect availability rather
    /// than treating its new display spelling as an unrelated extension.
    registry_builtin_names: RefCell<std::collections::HashMap<u64, Vec<u8>>>,
    /// The generations of the builtins registered only to refuse a call with a
    /// "not supported" error ([`Interp::register_unsupported`]), which the
    /// backing report tells apart from a handler.
    unsupported_builtins: RefCell<std::collections::HashSet<u64>>,
    /// The current namespace for command resolution (the eval context; a proc
    /// runs in its *defining* namespace — wired with procs). Global at top level.
    current_ns: Cell<NsId>,
    /// Active proc-call nesting depth — C Tcl's `interp recursionlimit`. Bounds
    /// recursion so an infinite proc loop raises a catchable error instead of
    /// overflowing the (wasm) stack.
    recursion_depth: Cell<usize>,
    /// Per-interp recursion bound (`interp recursionlimit`), default
    /// [`RECURSION_LIMIT`]. Each child carries its own, so raising a child's
    /// limit does not affect the parent.
    recursion_limit: Cell<usize>,
    cancellation: RefCell<tcl_cmd_core::interp::Cancellation>,
    /// The frame whose inline exception range consumes an ordinary cancellation.
    cancellation_handler_frame: Cell<Option<usize>>,
    /// Whether a command of a shipped ensemble's namespace has been created,
    /// moved or deleted since this interpreter was made.
    members_changed: Rc<Cell<bool>>,
    /// The rewrites, outermost first, that made the command to dispatch next.
    pub(crate) rewrites: RefCell<Vec<Rewrite>>,
    /// A nested compiled range bypassed its handler and is returning through
    /// the same bytecode unit, even if it consumed the ordinary cancel flag.
    skip_inline_handlers: Cell<bool>,
    /// The package database (`package provide`/`require`/`ifneeded`/`unknown`).
    pub(crate) packages: RefCell<crate::cmd_package::PackageState>,
    /// The retained filename object returned by `info script`.
    script_filename: RefCell<Option<Owned>>,
    /// Open channels (`open`/`read`/`gets`/`puts`/`close`).
    pub(crate) channels: RefCell<crate::cmd_chan::ChannelTable>,
    /// Pending `return -code`/`-level` state (`TclUpdateReturnInfo`): the code to
    /// complete with once `-level` boundaries are unwound.
    return_code: Cell<Code>,
    return_level: Cell<usize>,
    /// Non-control pairs carried by the current `return` completion. Byte
    /// storage is sufficient at this portable boundary and preserves arbitrary
    /// pre-TIP/custom option spellings for `catch`, `try`, and host adapters.
    return_options: RefCell<Vec<(Vec<u8>, Vec<u8>)>>,
    /// Variable-trace registry (`trace add|remove|info variable`).
    pub(crate) traces: RefCell<crate::cmd_trace::TraceTable>,
    /// The error stack-trace accumulator (PC-4).
    exc: RefCell<ExceptionState>,
    /// How many errors the C API has stated ([`Interp::c_api_error`],
    /// `Tcl_SetObjErrorCode`, a refused `Tcl_PkgProvideEx`), so a C command that
    /// returns `TCL_ERROR` without stating one is told apart from one that did
    /// ([`Interp::invoke_obj_cmd`]).
    c_api_errors: Cell<u64>,
    /// `iPtr->errorLine`: the 1-based source line of the innermost command
    /// logged into the error trace, within its own script. Unlike the
    /// accumulating [`ExceptionState`], this is **persistent** interp state — it
    /// is written only by [`log_command_info`](Self::log_command_info) (C's
    /// `TclLogCommandInfo`), survives `catch` and the start of a fresh error
    /// (`error msg info` / `throw` do not touch it, matching `ERR_ALREADY_LOGGED`
    /// suppressing the log), and is read by `MakeProcError`'s `line N`.
    error_line: Cell<u32>,
    /// Child interpreters (`interp create`), each a shared [`Interp`] handle keyed
    /// by name. The name is also a command in this interp
    /// (`Command::ChildInterp`).
    children: RefCell<tcl_cmd_core::interp::ChildTable<Interp>>,
    /// Counter for auto-generated child names (`interp0`, `interp1`, …).
    interp_counter: Cell<usize>,
    /// The library directory `init.tcl` was sourced from, which every trusted
    /// child initialises itself from too.
    initialised_library: RefCell<Option<String>>,
    /// Hidden commands (`interp hide`): removed from the command table but
    /// invocable via `interp invokehidden`. A safe interp hides the dangerous
    /// commands here.
    hidden: RefCell<std::collections::BTreeMap<Vec<u8>, CommandBinding>>,
    /// The creating interpreter, used by cross-interpreter aliases and event
    /// callbacks. A weak handle avoids a cycle with its child table.
    ///
    /// [`eval_in_child`]: Interp::eval_in_child
    /// [`with_child`]: Interp::with_child
    parent: RefCell<Weak<InterpState>>,
    /// Whether this interp is safe (`interp create -safe` / `interp issafe`).
    is_safe: Cell<bool>,
    /// How many of *this* interp's evals are currently on the stack (as a child:
    /// [`eval_in_child`]/[`with_child`] bump it). A child may be deleted *during*
    /// its own eval — e.g. its aliased `exit` calls `interp delete` on itself —
    /// so a non-zero count means teardown must be deferred (`pending_delete`)
    /// until the last eval unwinds, or a re-entry still on the stack would see a
    /// half-torn-down interp.
    ///
    /// [`eval_in_child`]: Interp::eval_in_child
    /// [`with_child`]: Interp::with_child
    eval_active: Cell<usize>,
    /// Set when a delete was requested while [`eval_active`](Self::eval_active)
    /// was non-zero; the actual removal from the parent's table is deferred until
    /// the last eval unwinds (C's deferred `Tcl_DeleteInterp`).
    pending_delete: Cell<bool>,
    /// The capability host — the platform seam every file/`env`/`clock`/
    /// subprocess facility is reached through (instead of direct `std::fs`/
    /// `std::env`/`std::time`). A [`NativeHost`](tcl_host_native::NativeHost)
    /// with the full capability set on native builds; a restricted
    /// `WasiHost`/`BrowserHost` on the WASM targets (where `host.process()` /
    /// `host.sockets()` report absence rather than panicking). `RefCell` so a
    /// test (or a future safe-interp) can swap in a sandboxed host via
    /// [`set_host`](Interp::set_host); the `Rc` makes [`host`](Interp::host)
    /// hand out an independent handle, sidestepping the borrow conflict when a
    /// command needs both `&mut self` (its `ValueOps`) and the host at once.
    host: RefCell<Rc<dyn tcl_platform::Host>>,
    /// TclOO object system state (classes, objects, the method-call stack).
    pub(crate) oo: RefCell<crate::cmd_oo::OoState>,
    /// The source-location stack (`cmdFramePtr`; PC-5) — what `info frame` reads.
    cmd_frames: RefCell<Vec<CmdFrame>>,
    /// TIP 280 literal-argument locations (C's `lineLABCPtr`). Sourced
    /// literals can supply file and line to `eval` and `uplevel`. A
    /// procedure with no source file still records the lines of literal
    /// inline control bodies. Entries live for the dispatch of their command.
    arg_locs: RefCell<Vec<ArgLoc>>,
    folded_literals: FoldedLiterals,
    /// How the emulated release evaluates the commands of the script now
    /// running: compiled, as it does a body, an `eval` or `uplevel` script, a
    /// `source`d file or stdin, or directly, as the script file `tclsh` is
    /// given. A canonical-list script is one command dispatched directly.
    evaluation: Cell<CommandEvaluation>,
    /// The evaluation the next script loop takes, where its entry names one;
    /// a loop that owns a new frame otherwise compiles, and one that shares
    /// its caller's (a command substitution) takes the caller's.
    next_evaluation: Cell<Option<CommandEvaluation>>,
    /// Values the running commands stored and their write traces replaced.
    replaced_values: RefCell<Vec<obj::Owned>>,
    /// `(argv, index)` of each literal word of every compiled command
    /// dispatching whose command word is literal, the words the release's
    /// compiler sees as it compiles the command (`compiled_words`).
    /// Pushed before the command dispatches and truncated after, as
    /// `arg_locs`, so the argv each names stays live.
    compiled_literals: RefCell<Vec<(usize, usize)>>,
    /// Argument vector invoked through an execution trace.
    traced_argv: Cell<Option<usize>>,
    /// The argument vector the current command's own source words were
    /// substituted into, until its dispatch returns.
    source_argv: Cell<Option<usize>>,
    /// The command that replaces the procedure that has just returned.
    ready_tailcall: RefCell<Option<crate::frame::TailCall>>,
    /// Whether the commands now running are compiled as part of a procedure
    /// body, whose compile creates the locals it names (C's
    /// `envPtr->procPtr`): a body and the literal scripts and command
    /// substitutions compiled with it, not an `eval` or `uplevel` script.
    proc_body: Cell<bool>,
    /// Whether the next script loop that owns a frame runs a procedure body.
    next_proc_body: Cell<bool>,
    /// Whether the next script loop that owns a frame runs the script file
    /// `tclsh` was given, whose commands run with no command active.
    next_top_level_file: Cell<bool>,
    /// Whether the release compiles the control command whose body
    /// [`Interp::eval_control_body`] runs next, where its caller says.
    compiled_control_body: Cell<Option<bool>>,
    /// See [`Interp::error_is_body_fault`].
    error_is_body_fault: Cell<bool>,
    /// Set while a `continue` completes that no loop of its script takes
    /// (`TclVersion::for_step_continues_outer_loop`).
    pub(crate) continue_leaves_script: Cell<bool>,
    /// `eval_str` nesting depth. The outermost eval (depth returning to 0)
    /// publishes the accumulated error trace to the `::errorInfo`/`::errorCode`
    /// globals; nested evals (proc bodies, `[cmd]` subst, control bodies) just
    /// accumulate.
    eval_depth: Cell<u32>,
    /// The variable-trace generation: bumped every time the set of variable
    /// traces changes, through the one `GuardDomain::VariableTrace`
    /// invalidation chokepoint every add / remove / frame teardown / unset
    /// already goes through. It is what makes the per-cell trace bit
    /// (`frame::Cell::traced`) safe to cache — a stale entry is recomputed, not
    /// trusted. Starts at `1` so `0` can be the never-computed sentinel.
    var_trace_epoch: Cell<u64>,
    /// Count of commands dispatched (`info cmdcount`).
    cmd_count: Cell<u64>,
    /// Count of proc bodies run through a native entry
    /// ([`NativeProcEntry`]) rather than the source body.
    ///
    /// A test boundary, like the codegen ABI's outstanding-call-frame ledger:
    /// the two paths produce identical Tcl results by construction, so without
    /// a counter no test can tell which one ran, and a binding regression
    /// would pass every behavioural assertion silently.
    native_proc_dispatches: Cell<u64>,
    /// The code an `exit` requested, if any. `exit` does **not** terminate the
    /// host process (that would kill the embedding LSP/analysis server); it
    /// records the code here, unwinds uncatchably (`catch` re-propagates while it
    /// is set), and the embedder consumes it via [`Interp::take_exit`].
    exit_code: Cell<Option<i32>>,
    /// The `interp bgerror` handler command prefix (a Tcl list). Empty means the
    /// default. A background error (e.g. a destructor failing during implicit
    /// teardown) is reported to it: `{*}$handler $message $options`.
    bgerror: RefCell<Vec<u8>>,
    /// Queued background errors `(message, options)`, drained by `update` (Tcl
    /// defers them to the event loop rather than firing at the error site).
    bg_queue: RefCell<tcl_cmd_core::event::BackgroundErrors<(Vec<u8>, Vec<u8>)>>,
    /// Pending timer and idle callbacks for the interpreter tree.
    events: Rc<RefCell<crate::cmd_event::EventQueue>>,
    /// Live coroutines (`coroutine`/`yield`), keyed by command name. Each holds
    /// the coroutine's saved execution context (swapped in/out on resume/yield)
    /// and the handoff channels to its worker thread (`cmd_coro`).
    coros: RefCell<std::collections::BTreeMap<Vec<u8>, crate::cmd_coro::CoroEntry>>,
    /// The `expr rand()`/`srand()` PRNG seed (C's `iPtr->randSeed`); `None`
    /// until first seeded (lazily from a nondeterministic source on first
    /// `rand()`, or explicitly by `srand()`). Kept in `[1, 2^31-2]`.
    #[cfg(have_tommath)]
    rand_seed: Cell<Option<i64>>,
    /// The TIP 348 error stack (`info errorstack` / the options-dict
    /// `-errorstack`): a flat list of element *values* built bottom-up as an
    /// error unwinds — `INNER <ctx>` for the innermost command, `CALL <info
    /// level 0>` per proc frame, `UP <delta>` per `uplevel` boundary. Rendered to
    /// a Tcl list on demand.
    error_stack: RefCell<ErrorStack<Vec<u8>>>,
    /// The `try` exception-chaining link (TIP 329 `-during`): when a `try`
    /// handler or `finally` script throws, the options dict of the *prior*
    /// exception it superseded is stashed here so the next error-options build
    /// ([`completion_options`](crate::cmd_error::completion_options)) splices it
    /// in as `-during`. Holds an
    /// owning reference (released when overwritten, cleared, or the interp drops).
    /// Cleared when an error is published/caught ([`publish_error`](Self::publish_error)),
    /// since the chain is then consumed.
    during: Cell<Option<*mut TclObj>>,
    result: Cell<*mut TclObj>,
    /// Exact command token ⇆ dense raw `CommandId` arena for
    /// `Namespaces::find_command` and `Commands::dispatch_id`.
    cmd_arena: RefCell<CmdArena>,
    /// `interp limit` configuration.
    limits: RefCell<LimitSet>,
    /// The limits an embedder hosting this interpreter as an engine sets on one
    /// evaluation, and where the running one stands ([`crate::budget`]).
    pub(crate) budget: RefCell<crate::budget::Budget>,
    /// Whether every store must land in the running procedure's own frame
    /// ([`Interp::confine_stores`]).
    stores_confined: Cell<bool>,
    /// `interp debug -frame` — the TIP 280 frame-debug switch. A one-way latch
    /// (once on, stays on), seeded from `env(TCL_INTERP_DEBUG_FRAME)` at create.
    debug_frame: Cell<bool>,
    /// The Tcl release this interpreter emulates — the single value every
    /// release-dependent semantic derives from (see
    /// [`Interp::set_runtime_version`]).  Per-interp, so a child
    /// (`interp create`) or safe interpreter can emulate a different release
    /// from its parent, exactly as each owns its own global namespace.
    runtime_version: Cell<tcl_dialect::TclVersion>,
    /// The precision `Tcl_PrintDouble` prints at, which `tcl_precision` sets
    /// through 8.6. C keeps it in thread data, so a child interpreter shares
    /// its parent's.
    precision: RefCell<Rc<Cell<u8>>>,
    /// The dialect profile this interpreter validates its builtin command
    /// surface against and derives its lexing grammar from. Defaults to the
    /// permissive fallback profile, which hides nothing and lexes with the
    /// modern grammar; [`Interp::set_runtime_version`] pins the matching
    /// plain-Tcl profile.
    dialect_profile: Cell<&'static tcl_dialect::DialectProfile>,
    /// The availability registry for `dialect_profile` — its environment's
    /// registry generation, resolved once at pin time through the ingress
    /// seam ([`crate::environment::store_for_profile`]; the generation
    /// cache guards itself with a lock, and this is consulted on every
    /// command dispatch). `None` for the permissive fallback profile,
    /// which gates nothing.
    profile_registry: Cell<Option<&'static tcl_registry::CommandRegistry>>,
    /// The availability mask `dialect_profile`'s environment answers the
    /// builtin-surface gate under — its **document authoring mask**
    /// ([`crate::environment::surface_point`]), resolved at pin time for the
    /// same reason `profile_registry` is: the generation lookup takes a
    /// lock and this is read on every command dispatch, where the retired
    /// `profile.availability_mask` was a field read. Equal to that mask for
    /// every profile an ingress can produce, pinned by the seam's own
    /// sweep.
    dialect_point: Cell<Option<tcl_dialect::model::SurfaceQuery<'static>>>,
    /// The world this interpreter is pinned to ([`Interp::pin_context`]), the
    /// registry generation it holds, and the identity those state — what the
    /// runtime reports of itself to a host comparing a module's manifest
    /// (`tcl_runtime_identity`). It holds no pack facts.
    pin: RefCell<tcl_registry::model::PinnedContext>,
    /// The `Command::OoObject` entries the engine installs on the registry's
    /// behalf (the TclOO roots `::oo::object`, `::oo::class`,
    /// `::oo::configurable`, `::oo::abstract`, `::oo::singleton`) rather than
    /// a script creating them. They carry the registry's release gate the way
    /// a builtin does; every other object command is user-created and
    /// release-invariant. Filled at bootstrap (`cmd_oo::install`), read by
    /// [`Interp::resolve_dispatchable`].
    registry_object_roots: RefCell<std::collections::HashMap<OoId, Vec<u8>>>,
    /// TclOO owners whose visible, retained, and hidden commands are currently
    /// being retired. Delete traces are re-entrant, so the stable owner guards
    /// the one retirement transaction instead of any mutable spelling.
    retiring_oo_commands: RefCell<std::collections::HashSet<OoId>>,
}

/// One interpreter's `interp limit` settings.
type LimitSet = InterpLimits<EventOwner, Owned>;

/// The proc-call recursion bound (C Tcl's default `interp recursionlimit`).
const RECURSION_LIMIT: usize = 1000;

/// A native-stack safety net over **every** script-body evaluation —
/// control-flow bodies (`if`/`while`/`for`/`foreach`/…), proc bodies,
/// `eval`/`uplevel`/`source`, and command substitution — checked against
/// [`Interp::eval_depth`] in [`Interp::eval_script_mode`], independently of
/// [`RECURSION_LIMIT`]/[`Interp::recursion_limit`].
///
/// This is a genuinely different concern from `recursion_limit`:
/// `recursion_limit` is the user-configurable, Tcl-visible `interp
/// recursionlimit` budget (bounding *proc-call* nesting only, matching C
/// Tcl's `iPtr->numLevels`), whereas this crate's interpreter is a
/// tree-walking evaluator — unlike C Tcl's bytecode-compiled control
/// structures (which execute via a flat instruction loop, no per-nesting-
/// level native recursion), *every* nested body here costs one more group
/// of native Rust stack frames (`eval_command` → command dispatch →
/// `eval_control_body`/`run_proc` → `eval_framed`/`eval_shared_located_body`
/// → `eval_script_mode`, recursively). C Tcl has no equivalent native-stack
/// hazard for compiled control flow, so there is no directly-analogous
/// upstream constant to match here.
///
/// Empirically measured on this crate's native (non-WASM) build, run on a
/// plain 2 MiB thread stack (`cargo test`'s per-test default — the same
/// class of ambient stack budget the analyser also runs under): unguarded
/// nested `foreach` bodies overflow the stack (SIGABRT)
/// between depth 200 and 250, and — more surprisingly — plain unbounded
/// recursive *proc calls* overflow **before ever reaching the existing
/// `RECURSION_LIMIT` of 1000**, meaning that pre-existing, purely
/// Tcl-semantic cap was never actually a safe backstop against a native
/// crash on an ordinary thread stack, let alone the smaller stack a WASM
/// host may give this module (this crate is `#[cfg(not(target_arch =
/// "wasm32"))]`-agnostic and, per this crate's `Cargo.toml`, "eventually
/// builds for wasm32 as a cdylib" — a WASM host's stack budget is entirely
/// outside this crate's control, unlike a native embedding where a caller
/// can choose to run `eval_str` on a generously-sized thread the way
/// `tcl-lsp-server`/`tcl-debugger`/etc. do).
///
/// 128 is deliberately conservative — comfortably under half the measured
/// 2 MiB-stack crash threshold, so it holds real margin even against a
/// meaningfully smaller WASM stack, while still being far more headroom
/// than realistic (even generated/templated) Tcl needs: legitimate scripts
/// essentially never combine proc-call depth, control-flow nesting, and
/// command-substitution nesting to a combined total anywhere near 128.
/// Tripping it raises the same catchable `"too many nested evaluations
/// (infinite loop?)"` error `RECURSION_LIMIT` uses — the failure mode is
/// conceptually identical (too much nesting), just caught earlier for
/// native-safety reasons independent of the user-configurable budget.
const NATIVE_EVAL_DEPTH_LIMIT: RecursionLimit = RecursionLimit(128);

/// Build a Tcl dict (flat key/value list) object from `pairs`, releasing the
/// builder's references once the list has taken its own.
fn dict_obj(pairs: &[(&[u8], Vec<u8>)]) -> *mut TclObj {
    let mut elems: Vec<*mut TclObj> = Vec::with_capacity(pairs.len() * 2);
    for (k, v) in pairs {
        elems.push(obj::new_string_bytes(k));
        elems.push(obj::new_string_bytes(v));
    }
    let list = crate::list::new_list_obj(&elems);
    for e in elems {
        drop_fresh(e);
    }
    list
}

/// `interp debug`'s one option word (`debugTypes[]`, `tclInterp.c`): C resolves
/// it with `Tcl_GetIndexFromObj(…, "debug option", 0)`, so `-f`/`-fr`
/// abbreviate and a miss is `bad debug option "…": must be -frame` — a
/// one-entry table is never `ambiguous`, not even for the empty word. Shared
/// with the bytecode VM through the one `tcl-cmd-core::prefix` matcher.
const DEBUG_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("debug option", &[b"-frame"]);

/// Validate an `interp debug` option through the shared owner.
fn check_debug_opt(opt: *mut TclObj) -> Result<(), tcl_cmd_core::CmdError> {
    DEBUG_OPTIONS.index_of_cmd(&obj_bytes(opt)).map(|_| ())
}

/// The release a fresh [`Interp`] emulates until an embedder pins another with
/// [`Interp::set_runtime_version`] — the same default as `tcl_vm::Vm` and as
/// `tcl_syntax::number`'s ambient grammar, so an interpreter nobody configures
/// reads numerals exactly as the release it reports.
const DEFAULT_RUNTIME_VERSION: tcl_dialect::TclVersion = tcl_dialect::TclVersion::V9_0;

/// Install `version`'s build-time facts as this thread's ambient ones: the C
/// regex engine's implicit compile flags (see
/// [`crate::regex_capi::set_runtime_release`]), and the numeric-literal
/// grammar, so every numeral this runtime reads (`expr`, `format`, `dict`, `incr`, the
/// bignum tower — all of which parse through `tcl_syntax::number::parse_whole`
/// with `ParseFlags::default()`) follows the emulated release: `0755` is 493
/// under 8.4/8.6 and 755 under 9.0, `0b`/`0o` exist from 8.5, and `0d` plus `_`
/// digit separators from 9.0. The release itself goes with it, for the facts
/// the grammar alone does not settle: a running 8.4 reads an integer past the
/// wide range modulo 2^64, and 8.4 and 8.5 spell `INT64_MIN` `-8`.
///
/// C settles this at build time (`#define`/`#undef KILL_OCTAL` in
/// `tclStrToD.c`), so it is a property of the runtime rather than of each
/// conversion — hence ambient state rather than an argument threaded through
/// every `Tcl_GetIntFromObj`-shaped call. Called from [`Interp::new`] and
/// [`Interp::set_runtime_version`], i.e. everywhere a release is established.
fn install_ambient_release(version: tcl_dialect::TclVersion) {
    tcl_syntax::number::set_runtime_release(version);
    crate::regex_capi::set_runtime_release(version);
}

fn default_host() -> Rc<dyn tcl_platform::Host> {
    #[cfg(not(target_arch = "wasm32"))]
    let host = Rc::new(tcl_host_native::NativeHost::new()) as Rc<dyn tcl_platform::Host>;
    #[cfg(all(target_arch = "wasm32", target_os = "wasi"))]
    let host = Rc::new(crate::host_wasm::WasiHost::new()) as Rc<dyn tcl_platform::Host>;
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    let host = Rc::new(crate::host_wasm::BrowserHost::new()) as Rc<dyn tcl_platform::Host>;
    host
}

impl Interp {
    /// Create an interp: global frame, the built-in command set, an empty
    /// result, and the predefined variables that C installs in
    /// `Tcl_CreateInterp`.
    pub fn new() -> Interp {
        Self::with_host(default_host())
    }

    /// Create an interpreter whose first bootstrap reads from `host`.
    ///
    /// Restricted and synthetic embedders should prefer this constructor so
    /// no process-host values are ever installed, even transiently.
    pub fn with_host(host: Rc<dyn tcl_platform::Host>) -> Interp {
        Self::with_host_and_events(
            host,
            Rc::new(RefCell::new(crate::cmd_event::EventQueue::new(0))),
        )
    }

    fn with_host_and_events(
        host: Rc<dyn tcl_platform::Host>,
        events: Rc<RefCell<crate::cmd_event::EventQueue>>,
    ) -> Interp {
        let result = obj::new_obj();
        let system_encoding =
            tcl_cmd_core::encoding::initial_system_encoding(DEFAULT_RUNTIME_VERSION, &*host);
        // SAFETY: `result` is freshly created; the interp takes the owning ref.
        unsafe { obj::incr_ref_count(result) };
        let mut guards = GuardManager::default();
        // Object dispatch still has mutation sites spread through the TclOO
        // engine. Fail closed until those sites have one mutation owner. The
        // interpreter-policy surface is centralised on
        // `invalidate_interpreter_policy` below and can issue live guards.
        guards.poison(GuardDomain::ObjectDispatch);
        let mut interp = Interp(Rc::new(InterpState {
            frames: RefCell::new(FrameStack::new()),
            namespaces: RefCell::new(Namespaces::new()),
            array_operation_targets: RefCell::new(Vec::new()),
            clock_settings: RefCell::default(),
            active_var_trace_scopes: RefCell::new(Vec::new()),
            guards: RefCell::new(guards),
            guarded_commands: RefCell::new(std::collections::BTreeMap::new()),
            registry_builtin_names: RefCell::new(std::collections::HashMap::new()),
            unsupported_builtins: RefCell::new(std::collections::HashSet::new()),
            current_ns: Cell::new(GLOBAL),
            recursion_depth: Cell::new(0),
            recursion_limit: Cell::new(RECURSION_LIMIT),
            cancellation: RefCell::default(),
            cancellation_handler_frame: Cell::new(None),
            members_changed: Rc::default(),
            rewrites: RefCell::default(),
            skip_inline_handlers: Cell::new(false),
            packages: RefCell::new(crate::cmd_package::PackageState::with_core(
                DEFAULT_RUNTIME_VERSION,
            )),
            script_filename: RefCell::new(None),
            channels: RefCell::new(crate::cmd_chan::ChannelTable::new(
                DEFAULT_RUNTIME_VERSION,
                system_encoding,
            )),
            return_code: Cell::new(Code::Ok),
            return_level: Cell::new(1),
            return_options: RefCell::new(Vec::new()),
            traces: RefCell::new(crate::cmd_trace::TraceTable::default()),
            exc: RefCell::new(ExceptionState::default()),
            c_api_errors: Cell::new(0),
            error_line: Cell::new(1),
            children: RefCell::new(tcl_cmd_core::interp::ChildTable::default()),
            interp_counter: Cell::new(0),
            initialised_library: RefCell::new(None),
            hidden: RefCell::new(std::collections::BTreeMap::new()),
            parent: RefCell::new(Weak::new()),
            is_safe: Cell::new(false),
            eval_active: Cell::new(0),
            pending_delete: Cell::new(false),
            host: RefCell::new(host),
            oo: RefCell::new(crate::cmd_oo::OoState::default()),
            cmd_frames: RefCell::new(Vec::new()),
            arg_locs: RefCell::new(Vec::new()),
            folded_literals: FoldedLiterals::default(),
            evaluation: Cell::new(CommandEvaluation::Direct),
            next_evaluation: Cell::new(None),
            replaced_values: RefCell::default(),
            compiled_literals: RefCell::new(Vec::new()),
            traced_argv: Cell::new(None),
            source_argv: Cell::new(None),
            ready_tailcall: RefCell::new(None),
            proc_body: Cell::new(false),
            next_proc_body: Cell::new(false),
            next_top_level_file: Cell::new(false),
            compiled_control_body: Cell::new(None),
            error_is_body_fault: Cell::new(false),
            continue_leaves_script: Cell::new(false),
            eval_depth: Cell::new(0),
            var_trace_epoch: Cell::new(1),
            cmd_count: Cell::new(0),
            native_proc_dispatches: Cell::new(0),
            exit_code: Cell::new(None),
            bgerror: RefCell::new(Vec::new()),
            bg_queue: RefCell::default(),
            events,
            coros: RefCell::new(std::collections::BTreeMap::new()),
            #[cfg(have_tommath)]
            rand_seed: Cell::new(None),
            error_stack: RefCell::new(ErrorStack::default()),
            during: Cell::new(None),
            result: Cell::new(result),
            cmd_arena: RefCell::new(CmdArena::default()),
            limits: RefCell::new(LimitSet::default()),
            budget: RefCell::new(crate::budget::Budget::default()),
            stores_confined: Cell::new(false),
            debug_frame: Cell::new(false),
            runtime_version: Cell::new(DEFAULT_RUNTIME_VERSION),
            precision: RefCell::new(Rc::new(Cell::new(
                DEFAULT_RUNTIME_VERSION.number_syntax().default_precision(),
            ))),
            // The "no dialect pinned" ingress: the lenient environment,
            // whose unit profile is the permissive fallback that hides
            // nothing. `set_dialect_profile` replaces all three together.
            dialect_profile: Cell::new(crate::environment::profile_for_dialect("")),
            profile_registry: Cell::new(None),
            dialect_point: Cell::new(Some(crate::environment::surface_point(
                crate::environment::profile_for_dialect(""),
            ))),
            pin: RefCell::new(tcl_registry::model::PinnedContext::for_profile(
                crate::environment::profile_for_dialect(""),
            )),
            registry_object_roots: RefCell::new(std::collections::HashMap::new()),
            retiring_oo_commands: RefCell::new(std::collections::HashSet::new()),
        }));
        // The numeric grammar is thread-ambient and may have been left on
        // another release by an interpreter built earlier on this thread, so a
        // fresh interp installs its own rather than inheriting whatever is
        // there (`set_runtime_version` re-installs when an embedder repins).
        install_ambient_release(DEFAULT_RUNTIME_VERSION);
        builtins::install(&mut interp);
        // C sets `tcl_version`/`tcl_patchLevel` in `Tcl_CreateInterp`
        // (9.0.4 `generic/tclBasic.c:1346-1347`), **not** in `Tcl_Init` — so
        // they exist in an interpreter that never sources `init.tcl`.
        // Mirroring that placement is what lets `info patchlevel` answer
        // without `--init`. `set_startup_globals` installs that pair together
        // with the rest of Tcl_CreateInterp's predefined surface.
        interp.set_startup_globals();
        interp
    }

    // capability host

    /// The capability host (filesystem/`env`/`clock`/subprocess seam). Returns an
    /// independent `Rc` handle, not a borrow, so a command can hold the host
    /// while still taking `&mut self` for its `ValueOps` (e.g. the `exec`
    /// adapter, which needs both at once).
    #[must_use]
    pub(crate) fn host(&self) -> Rc<dyn tcl_platform::Host> {
        self.0.host.borrow().clone()
    }

    /// Swap the capability host (e.g. a test installing a sandboxed,
    /// no-subprocess host to prove the capability gate, or a safe interp taking
    /// a restricted one). Interior-mutable since the interp is shared via `Rc`.
    pub fn set_host(&self, host: Rc<dyn tcl_platform::Host>) {
        self.invalidate_interpreter_policy();
        let system_encoding =
            tcl_cmd_core::encoding::initial_system_encoding(self.runtime_version(), &*host);
        *self.0.host.borrow_mut() = host;
        self.channels
            .borrow()
            .reset_process_state_if_owner(self.runtime_version(), system_encoding);
        let mut interp = self.clone();
        crate::cmd_registry::select(&mut interp);
        interp.rebootstrap_host_globals(false);
        if interp.is_safe.get() {
            interp.scrub_host_globals_for_safe();
        }
    }

    // emulated Tcl release

    /// Pin the Tcl release this interpreter emulates.
    ///
    /// Mirrors [`tcl_vm::Vm::set_runtime_version`]'s contract for the
    /// tree-walking runtime: every release-dependent *semantic* is derived
    /// from this one value rather than being set independently, so the two
    /// engines cannot drift apart by having one of them updated and not the
    /// other. Today that is the numeric-literal grammar (see
    /// [`install_ambient_release`]), the namespace-scope variable fallback
    /// (TIP 278), and the release-reporting globals.
    ///
    /// The fallback is a property of the **namespace table**, which every
    /// interpreter owns privately, so a child (`interp create`) and a safe
    /// interpreter each resolve against their own global namespace — setting
    /// it here never reaches across an interpreter boundary.
    pub fn set_runtime_version(&mut self, version: tcl_dialect::TclVersion) {
        // A bare release pin is the matching plain-Tcl profile: the emulated
        // release is one fact carrying the runtime semantics, the lexing
        // grammar, and the command-surface availability mask. The release
        // name is a dialect *name*, so it resolves through the one ingress
        // seam (`crate::environment`) rather than through `by_name`.
        self.set_dialect_profile(crate::environment::profile_for_dialect(
            version.dialect_name(),
        ));
    }

    /// Pin the dialect profile this interpreter emulates — the profile form
    /// of [`Self::set_runtime_version`], for hosts whose dialect is a vendor
    /// profile rather than a plain Tcl release. The runtime version follows
    /// the profile's pinned `vm_runtime_version`, scripts are lexed with the
    /// profile's grammar, and the profile's availability mask becomes the
    /// builtin command-surface filter.
    pub fn set_dialect_profile(&mut self, profile: &'static tcl_dialect::DialectProfile) {
        self.install_pin(tcl_registry::model::PinnedContext::for_profile(profile));
    }

    /// Pin the world this interpreter runs in: the environment, the release
    /// point within it, the build, the package floors and the registry overlay
    /// generation, resolved through the same ingress the compiler uses. The
    /// profile the environment resolves to is what
    /// [`Self::set_dialect_profile`] would pin, and the generation at the
    /// context's overlay is held for as long as the pin stands.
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
        context: &tcl_runtime_api::RuntimeContext,
    ) -> Result<(), tcl_registry::model::PinError> {
        self.install_pin(crate::environment::pin_context(context)?);
        Ok(())
    }

    /// The world this interpreter is pinned to.
    #[must_use]
    pub fn runtime_context(&self) -> tcl_runtime_api::RuntimeContext {
        self.0.pin.borrow().context.clone()
    }

    /// The identity this interpreter states of itself — its pinned context,
    /// this build's ABI, intrinsic table and embedded library, and no pack
    /// facts — in the shape a compiled artefact states its own.
    #[must_use]
    pub fn held_identity(&self) -> tcl_runtime_api::ArtefactIdentityManifest {
        self.0.pin.borrow().identity().clone()
    }

    fn install_pin(&mut self, pin: tcl_registry::model::PinnedContext) {
        let profile = pin.profile;
        *self.0.pin.borrow_mut() = pin;
        let version = profile.vm_runtime_version;
        // Ahead of the unchanged-profile short-circuit: the numeric grammar is
        // *thread*-ambient, not per-interp, so "this interp already emulates
        // `version`" does not imply the thread's grammar is this interp's. A
        // second interpreter constructed on a thread where an earlier one
        // installed 8.4 must re-install its own release even when its version
        // field needs no change.
        if self.runtime_version() != version {
            *self.0.precision.borrow_mut() =
                Rc::new(Cell::new(version.number_syntax().default_precision()));
        }
        install_ambient_release(version);
        tcl_syntax::number::set_runtime_print(
            version
                .number_syntax()
                .double_format(self.precision().get()),
        );
        if std::ptr::eq(self.dialect_profile(), profile) {
            return;
        }
        self.invalidate_interpreter_policy();
        self.0.dialect_profile.set(profile);
        self.0
            .profile_registry
            .set((!profile.is_fallback()).then(|| crate::environment::store_for_profile(profile)));
        self.0.dialect_point.set(Some(
            tcl_registry::model::runtime_context::execution_surface_point(profile, version),
        ));
        if self.runtime_version() != version {
            self.packages.borrow_mut().repin_loaders(version);
        }
        let initial =
            |version| tcl_cmd_core::encoding::initial_system_encoding(version, &*self.host());
        let encodings = (initial(self.runtime_version()), initial(version));
        self.0.runtime_version.set(version);
        self.channels
            .borrow()
            .follow_release_if_owner(version, encodings);
        {
            let mut namespaces = self.namespaces.borrow_mut();
            namespaces.ns_var_global_fallback = version.namespace_var_global_fallback();
            namespaces.select_release(version);
        }
        self.write_release_globals();
        // `package provide Tcl` is a release fact, not a runtime constant, and
        // the pre-provided entries were written against the *previous* pin —
        // re-derive them.
        self.packages.borrow_mut().provide_core(version);
        crate::cmd_registry::select(self);
    }

    /// The printing precision, shared with the interpreter's children.
    pub(crate) fn precision(&self) -> Rc<Cell<u8>> {
        Rc::clone(&self.0.precision.borrow())
    }

    /// Print this thread's doubles at this interpreter's precision.
    pub(crate) fn claim_print(&self) {
        let syntax = self.runtime_version().number_syntax();
        tcl_syntax::number::set_runtime_print(syntax.double_format(self.precision().get()));
    }

    /// Install this interpreter's release and precision as the thread's.
    #[cfg(feature = "engine")]
    pub(crate) fn claim_numbers(&self) {
        install_ambient_release(self.runtime_version());
        self.claim_print();
    }

    /// The Tcl release this interpreter emulates (see
    /// [`Self::set_runtime_version`]).
    #[must_use]
    pub fn runtime_version(&self) -> tcl_dialect::TclVersion {
        self.0.runtime_version.get()
    }

    /// The mutable `encoding system` value shared by this interpreter tree.
    #[must_use]
    pub(crate) fn system_encoding(&self) -> tcl_cmd_core::encoding::Encoding {
        self.channels.borrow().system_encoding()
    }

    /// Replace the system encoding used to initialise subsequently opened
    /// channels. Channels already used keep their own configuration.
    pub(crate) fn set_system_encoding(&self, encoding: tcl_cmd_core::encoding::Encoding) {
        self.channels
            .borrow()
            .set_system_encoding(self.runtime_version(), encoding);
    }

    /// The dialect profile this interpreter validates its command surface
    /// against (see [`Self::set_dialect_profile`]).
    #[must_use]
    pub fn dialect_profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.0.dialect_profile.get()
    }

    /// The lexer configuration scripts evaluate under: the pinned profile's
    /// grammar — `{*}` expansion off and the first-close `${…}` rule on when
    /// the interpreter emulates Tcl 8.4.
    pub(crate) fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::from_grammar(self.dialect_profile().grammar)
    }

    /// Whether a builtin command is exposed on this interpreter's selected
    /// runtime surface. The registry recognises versioned builtin entries;
    /// unrecognised names remain available for user-defined commands.
    ///
    /// Two registry-backed cases: the math-function surface
    /// (`::tcl::mathfunc::*` vs the 8.4 fixed table), and release
    /// availability — a builtin whose registry spec the pinned profile's
    /// availability mask does not admit (`lassign` at 8.4, `lpop` before
    /// 9.0) resolves like C Tcl, to `invalid command name`. Only
    /// registry-known builtins are gated: user procs and names the registry
    /// does not know remain callable, so a polyfill proc shadowing a hidden
    /// builtin keeps working.
    pub(crate) fn builtin_command_visible_for_surface(&self, name: &[u8]) -> bool {
        core::str::from_utf8(name).map_or(true, |name| {
            tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(self.runtime_version())
                .permits_builtin_math_function_command(name)
                && tcl_registry::shipped_ensembles::member_command_exists(
                    name,
                    self.runtime_version(),
                )
                && tcl_cmd_core::tcloo_define::command_exists(name, self.runtime_version())
                && self.profile_admits_registry_builtin(name)
        })
    }

    /// Record `owner` as an engine-installed TclOO root object command. The
    /// registry spelling is retained only as the dialect availability key;
    /// command rename changes the display projection, not this identity.
    pub(crate) fn declare_registry_object_root(&self, owner: OoId, registry_name: &[u8]) {
        self.0
            .registry_object_roots
            .borrow_mut()
            .insert(owner, registry_name.to_vec());
    }

    /// Whether the emulated release has this object: a script's own always, an
    /// installed one from the release its [root](Self::declare_registry_object_root)
    /// is dated to.
    pub(crate) fn release_has_object(&self, object: OoId) -> bool {
        let roots = self.0.registry_object_roots.borrow();
        roots
            .get(&object)
            .is_none_or(|name| self.builtin_command_visible_for_surface(name))
    }

    /// Drop an engine-installed root marking with the OO identity it described.
    pub(crate) fn forget_registry_object_root(&self, owner: OoId) {
        self.0.registry_object_roots.borrow_mut().remove(&owner);
    }

    /// Whether `fqn` is an engine-installed TclOO root that this release does
    /// **not** have (e.g. `::oo::configurable` on an 8.6 surface). Such a root
    /// is invisible to every dispatch and enumeration path, so for anything
    /// that asks "is this name taken?" it must read as free — real tclsh 8.6
    /// has no `::oo::configurable`, and a script may define one.
    pub(crate) fn is_gate_hidden_object_root(&self, fqn: &[u8]) -> bool {
        let owner = match self.0.namespaces.borrow().resolve(GLOBAL, fqn) {
            Some(Command::OoObject(owner)) => owner,
            _ => return false,
        };
        self.0
            .registry_object_roots
            .borrow()
            .get(&owner)
            .is_some_and(|registry_name| !self.builtin_command_visible_for_surface(registry_name))
    }

    /// Retire the engine root hidden at `fqn` by the selected dialect before a
    /// script claims that spelling. Its OO lifecycle must finish before the
    /// replacement creates or adopts the same instance namespace.
    pub(crate) fn retire_gate_hidden_object_root(&mut self, fqn: &[u8]) -> bool {
        let owner = match self.0.namespaces.borrow().resolve(GLOBAL, fqn) {
            Some(Command::OoObject(owner)) => owner,
            _ => return false,
        };
        let hidden = self
            .0
            .registry_object_roots
            .borrow()
            .get(&owner)
            .is_some_and(|registry_name| !self.builtin_command_visible_for_surface(registry_name));
        if hidden {
            self.oo_command_renamed(owner, None);
        }
        hidden
    }

    /// The availability half of [`Self::builtin_command_visible_for_surface`]:
    /// whether the pinned profile admits registry builtin `name`. Names the
    /// registry does not know are always admitted — they may be engine
    /// extensions the registry has no spec for.
    fn profile_admits_registry_builtin(&self, name: &str) -> bool {
        let Some(registry) = self.0.profile_registry.get() else {
            return true; // the permissive fallback profile gates nothing
        };
        registry.builtin_visible_for_surface(name, self.0.dialect_point.get())
    }

    /// Apply the selected dialect's command-surface gate to an already-bound
    /// command token. Engine builtins retain their registry identity by exact
    /// generation across rename and hide; other native commands use their
    /// current Tcl-facing spelling as before.
    pub(crate) fn command_visible_for_surface_at(
        &self,
        command: &Command,
        fqn: &[u8],
        generation: Option<u64>,
    ) -> bool {
        match command {
            Command::Builtin(_) => {
                let registry_name = generation.and_then(|generation| {
                    self.0
                        .registry_builtin_names
                        .borrow()
                        .get(&generation)
                        .cloned()
                });
                self.builtin_command_visible_for_surface(registry_name.as_deref().unwrap_or(fqn))
            }
            Command::Ensemble(token) => token
                .shipped_name()
                .is_none_or(|name| self.builtin_command_visible_for_surface(name.as_bytes())),
            Command::OoObject(id) => self.release_has_object(*id),
            _ => true,
        }
    }

    /// Resolve `name` (from namespace `origin`) to a command handle, applying
    /// the availability gate of [`Self::builtin_command_visible_for_surface`]
    /// to the **final** resolved builtin identity: a builtin the emulated
    /// release does not carry resolves to `None`, exactly as if no command of
    /// that name existed.
    ///
    /// This is the single owner of the gate on the dispatch side. Without it,
    /// a resolve-then-[`Self::invoke`] shape — the alias trampoline
    /// ([`Self::dispatch_alias`]) or the `namespace import` redirect
    /// ([`Command::Imported`]) — could reach the builtin behind an ungated
    /// second resolution, making a release-hidden builtin callable through an
    /// alias or an imported spelling. Every name→`Command` step that feeds
    /// `invoke` goes through here, so a new dispatch path cannot silently
    /// reopen that hole.
    ///
    /// A gated miss is deliberately indistinguishable from a deleted command:
    /// each caller then reports the miss the way it already reports a target
    /// that genuinely does not exist (`invalid command name "<target>"`,
    /// naming the resolved target rather than the alias — matching real tclsh
    /// 8.6/9.0 for `interp alias {} la {} nosuchcmd; la`), which is precisely
    /// the "this release does not have that command" contract this gate
    /// implements.
    pub(crate) fn resolve_dispatchable(&self, origin: NsId, name: &[u8]) -> Option<Command> {
        let (command, fqn, generation) = {
            let ns = self.namespaces.borrow();
            (
                ns.resolve(origin, name)?,
                ns.resolve_fqn(origin, name)?,
                ns.resolve_generation(origin, name),
            )
        };
        if self.command_visible_for_surface_at(&command, &fqn, generation) {
            return Some(command);
        }
        // A member command of a later release (`::tcl::array::set` on 8.5)
        // does not hide the global command of its name.
        if origin == GLOBAL || name.starts_with(b"::") {
            return None;
        }
        self.resolve_dispatchable(GLOBAL, name)
    }

    /// Convert `obj` to the byte view consumed by Tcl's `binary` command.
    ///
    /// Byte-array objects retain their own raw payload. Ordinary string objects
    /// are converted through the release profile instead: Tcl 8 truncates a
    /// wide code point to one byte, while Tcl 9 rejects it. Keeping this at the
    /// interpreter boundary makes every `binary` subcommand use the same
    /// dual-representation and version rule.
    pub(crate) fn binary_bytes(&mut self, obj: *mut TclObj) -> Result<Vec<u8>, Code> {
        crate::bytearray::binary_bytes(obj, self.runtime_version().byte_string_encoding())
            .map_err(|err| self.report_cmd_error(err.into()))
    }

    /// Invoke a Tcl 8.4 fixed-table `expr` math function selected by the
    /// registry. This bypasses the command table deliberately: TIP 232 had not
    /// introduced `::tcl::mathfunc::*` command wrappers yet, so a similarly
    /// named proc or alias cannot replace the C function-table entry.
    #[cfg(have_tommath)]
    pub(crate) fn eval_fixed_math_call(
        &mut self,
        spec: &'static tcl_registry::CommandSpec,
        args: &[*mut TclObj],
    ) -> Code {
        let name = new_string(spec.name.as_bytes());
        let mut argv = Vec::with_capacity(args.len() + 1);
        // SAFETY: the fresh name and each live argument gain the ownership the
        // temporary argv carries until `release_all` below.
        unsafe { obj::incr_ref_count(name) };
        argv.push(name);
        for &arg in args {
            unsafe { obj::incr_ref_count(arg) };
            argv.push(arg);
        }
        let code = crate::cmd_mathfunc::mathfunc(self, &argv);
        release_all(&argv);
        code
    }

    /// Write the release-reporting globals (`tcl_version` / `tcl_patchLevel`)
    /// for the currently-emulated release.  Called at interpreter creation
    /// (C does this in `Tcl_CreateInterp`) and again whenever
    /// [`Self::set_runtime_version`] changes the answer.
    pub(crate) fn write_release_globals(&mut self) {
        let version = self.runtime_version();
        for (name, val) in [
            (&b"::tcl_version"[..], version.version_string()),
            (b"::tcl_patchLevel", version.patchlevel()),
        ] {
            self.write_release_global(name, val);
        }
        self.write_tcloo_versions();
        self.oo_select_slot_release();
    }

    /// Set `::oo::version` and `::oo::patchlevel`, once TclOO is installed.
    pub(crate) fn write_tcloo_versions(&mut self) {
        let installed = self.resolve_namespace_name(b"::oo").is_some();
        let versions = self.runtime_version().tcloo_versions();
        if let Some((version, patchlevel)) = versions.filter(|_| installed) {
            self.write_release_global(b"::oo::version", version);
            self.write_release_global(b"::oo::patchlevel", patchlevel);
        }
    }

    fn write_release_global(&mut self, name: &[u8], val: &str) {
        let o = new_string(val.as_bytes());
        if self.var_set(name, o).is_err() {
            drop_fresh(o);
        }
        self.write_release_user();
    }

    fn write_release_user(&mut self) {
        if self.runtime_version() == tcl_dialect::TclVersion::V8_4
            && !self.is_safe.get()
            && !self.stores_confined.get()
        {
            let user = tcl_platform::bootstrap::environment_user(&*self.host());
            self.set_global_element_raw(b"::tcl_platform", b"user", user.as_bytes());
        }
    }

    // command registry

    /// Register a built-in command (a possibly-qualified `name`, creating
    /// intermediate namespaces; overwrites any existing command of `name`).
    pub fn register_builtin(&mut self, name: &[u8], f: BuiltinFn) {
        self.bind_builtin(name, f);
    }

    /// Bind a builtin, returning the token generation it is bound under.
    fn bind_builtin(&mut self, name: &[u8], f: BuiltinFn) -> u64 {
        let ns = self.namespaces.borrow_mut().command_home_ns(GLOBAL, name);
        let tail = tcl_syntax::naming::written_command_tail(name).to_vec();
        self.bind_command_replacement(ns, &tail, Command::Builtin(f));
        let (fqn, generation) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.command_fqn_at(ns, &tail),
                namespaces
                    .command_generation(ns, &tail)
                    .expect("the builtin command was just bound"),
            )
        };
        self.0
            .registry_builtin_names
            .borrow_mut()
            .insert(generation, fqn);
        generation
    }

    /// Bind a builtin and attest `identities` for the token it is bound under.
    /// The token it displaces takes its attestation with it.
    fn bind_attested_builtin(
        &mut self,
        name: &[u8],
        f: BuiltinFn,
        identities: std::collections::BTreeSet<GuardIdentity>,
    ) {
        let displaced = self.namespaces.borrow().resolve_generation(GLOBAL, name);
        let generation = self.bind_builtin(name, f);
        self.attest(generation, displaced, identities);
    }

    /// The one writer of the attestation table: attest `identities` for the
    /// command token `generation` and drop the entry of the token it displaced.
    /// What is already attested for `generation` stays.
    fn attest(
        &self,
        generation: u64,
        displaced: Option<u64>,
        identities: std::collections::BTreeSet<GuardIdentity>,
    ) {
        let mut attested = self.guarded_commands.borrow_mut();
        if let Some(displaced) = displaced {
            attested.remove(&displaced);
        }
        if !identities.is_empty() {
            attested.entry(generation).or_default().extend(identities);
        }
    }

    /// Register a builtin with a stable semantic identity understood by
    /// offline-generated code. Ordinary registration never infers identity
    /// from a spelling or function address.
    pub fn register_guarded_builtin(&mut self, name: &[u8], f: BuiltinFn, identity: GuardIdentity) {
        self.bind_attested_builtin(name, f, std::collections::BTreeSet::from([identity]));
    }

    /// Register a builtin that only refuses: a call answers "not supported"
    /// where an unregistered command would answer `invalid command name`. The
    /// backing report says so ([`RegisteredBacking::Unsupported`]) rather than
    /// counting it as a handler.
    pub(crate) fn register_unsupported(&mut self, name: &[u8], f: BuiltinFn) {
        let generation = self.bind_builtin(name, f);
        self.0.unsupported_builtins.borrow_mut().insert(generation);
    }

    /// Attach the registry's intrinsic identities to the builtins this
    /// interpreter registered, from the generation it is pinned to.
    ///
    /// The sweep reads that generation's shipped store and nothing an overlay
    /// installed: a pack's command is not a runtime implementation, and only
    /// the runtime may attest. A name is attested only while the command bound
    /// at it is still the builtin registered there, so a name a script has
    /// since redefined or renamed over gains no attestation for a procedure,
    /// and a builtin moved to another name keeps the one it already has (the
    /// table is keyed by the command token's generation, which a rename
    /// carries). It runs once, at the end of registration: the table survives
    /// the profile pin, and a later sweep would attest whatever an embedder
    /// registered at a registry name as the registry's command.
    pub(crate) fn attach_identities(&mut self) {
        let registry = crate::environment::store_for_profile(self.dialect_profile());
        self.attach_identities_from(registry);
        let mut namespaces = self.namespaces.borrow_mut();
        for name in tcl_registry::shipped_ensembles::shipped_ensemble_names() {
            if let Some(ns) = namespaces.find_namespace(GLOBAL, format!("::tcl::{name}").as_bytes())
            {
                namespaces.watch_commands(ns, &self.members_changed);
            }
        }
    }

    /// The sweep over one generation's store. Only [`Self::attach_identities`]
    /// chooses the store in production: the generation the interpreter is
    /// pinned to.
    fn attach_identities_from(&mut self, registry: &tcl_registry::CommandRegistry) {
        for name in registry.command_names() {
            let Some(spec) = registry.get_exact(name) else {
                continue;
            };
            let identities: std::collections::BTreeSet<GuardIdentity> = spec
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
            let name = spec.name.as_bytes();
            let Some(generation) = self
                .shipped_builtin_generation(name)
                .or_else(|| self.shipped_ensemble_generation(name))
            else {
                continue;
            };
            self.attest(generation, None, identities);
        }
    }

    /// The token generation of the builtin this interpreter registered at
    /// `name`, when that is still the command `name` resolves to from the
    /// global namespace.
    fn shipped_builtin_generation(&self, name: &[u8]) -> Option<u64> {
        let namespaces = self.namespaces.borrow();
        let generation = namespaces.resolve_generation(GLOBAL, name)?;
        let fqn = namespaces.resolve_fqn(GLOBAL, name)?;
        (self.0.registry_builtin_names.borrow().get(&generation) == Some(&fqn))
            .then_some(generation)
    }

    /// The generation registered for this shipped ensemble at its canonical name.
    fn shipped_ensemble_generation(&self, name: &[u8]) -> Option<u64> {
        let namespaces = self.namespaces.borrow();
        let Command::Ensemble(token) = namespaces.resolve(GLOBAL, name)? else {
            return None;
        };
        if token.shipped_name().map(str::as_bytes) != Some(name) {
            return None;
        }
        namespaces.resolve_generation(GLOBAL, name)
    }

    /// Whether a procedure `name` with `body`, defined here and now, is the
    /// Tcl library's `clock` or a member of it, where this runtime has its own.
    pub(crate) fn is_clock_library_proc(&self, name: &[u8], body: &[u8]) -> bool {
        use tcl_registry::shipped_ensembles::{is_clock_library_member, makes_clock_loaders};
        let tail = tcl_syntax::naming::written_command_tail(name);
        if !matches!(tail, b"clock" | b"add" | b"format" | b"scan") {
            return false;
        }
        let body = String::from_utf8_lossy(body);
        let home = {
            let mut namespaces = self.namespaces.borrow_mut();
            let home = namespaces.command_home_ns(self.current_ns.get(), name);
            namespaces.qualified_name(home)
        };
        if tail == b"clock" {
            return home == b"::"
                && makes_clock_loaders(&body)
                && (self.shipped_builtin_generation(tail).is_some()
                    || self.shipped_ensemble_generation(tail).is_some());
        }
        let member = [&home, b"::".as_slice(), tail].concat();
        is_clock_library_member(&String::from_utf8_lossy(&member), &body)
            && self.shipped_builtin_generation(&member).is_some()
    }

    /// An ensemble intrinsic is valid while the shipped map and the builtins
    /// it targets retain their registered identities.
    fn ensemble_uses_shipped_targets(&self, token: &crate::ensemble::EnsembleToken) -> bool {
        let release = self.runtime_version();
        !token.is_deleted()
            && token.has_shipped_config(release, PartialEq::eq)
            && token.config_for(release).map.as_deref().is_some_and(|map| {
                map.iter().all(|(_, prefix)| {
                    let [target] = prefix.as_slice() else {
                        return false;
                    };
                    self.shipped_builtin_generation(target).is_some()
                        || !target.starts_with(b"::tcl::")
                })
            })
    }

    /// What this interpreter's handler table backs, by command name: the
    /// runtime's own answer to "what did you register", which a spec's
    /// `runtime_backing` declaration is held to.
    ///
    /// Every command bound in any namespace is classified by what it is — a
    /// native handler, an engine-installed `TclOO` root, or a handler that only
    /// refuses. Two kinds of name are reported that no table entry holds: the
    /// commands the object system binds in every object's namespace, which
    /// exist once the roots do; and, in a build that embeds the Tcl library,
    /// the commands that library defines, which exist once `init_library` has
    /// sourced it. A build without the numeric tower reports the commands a
    /// build with it registers as needing the tower. Names are without a
    /// leading `::`, and a name this runtime does not mention is absent.
    #[must_use]
    pub fn backing_report(&self) -> Vec<(String, RegisteredBacking)> {
        let mut report = std::collections::BTreeMap::new();
        {
            let namespaces = self.namespaces.borrow();
            let unsupported = self.0.unsupported_builtins.borrow();
            let roots = self.0.registry_object_roots.borrow();
            for ns in namespaces.descendant_ids(GLOBAL) {
                for name in namespaces.command_names(ns) {
                    let backing = match namespaces.command_in(ns, name) {
                        Some(Command::Builtin(_)) => {
                            let refuses = namespaces
                                .command_generation(ns, name)
                                .is_some_and(|generation| unsupported.contains(&generation));
                            if refuses {
                                RegisteredBacking::Unsupported
                            } else {
                                RegisteredBacking::Builtin
                            }
                        }
                        Some(Command::Ensemble(token)) if token.shipped_name().is_some() => {
                            RegisteredBacking::Builtin
                        }
                        Some(Command::OoObject(id)) if roots.contains_key(&id) => {
                            RegisteredBacking::Object
                        }
                        _ => continue,
                    };
                    let fqn = namespaces.command_fqn_at(ns, name);
                    report.insert(
                        String::from_utf8_lossy(&fqn)
                            .trim_start_matches("::")
                            .to_owned(),
                        backing,
                    );
                }
            }
            if !roots.is_empty() {
                for name in crate::cmd_oo::object_namespace_command_names() {
                    report.insert(name.to_owned(), RegisteredBacking::Object);
                }
            }
        }
        #[cfg(feature = "wasm_stdlib")]
        for (name, file) in crate::embedded_stdlib::DEFINED_COMMANDS {
            report
                .entry((*name).to_owned())
                .or_insert(RegisteredBacking::Stdlib { file });
        }
        #[cfg(not(have_tommath))]
        for name in builtins::tower_command_names() {
            report
                .entry(name)
                .or_insert(RegisteredBacking::NeedsNumericTower);
        }
        report.into_iter().collect()
    }

    /// The identities attested for the command `name` resolves to from the
    /// current namespace. The name is resolved afresh, so a command that was
    /// replaced, renamed away, hidden, or is no longer admitted by the pinned
    /// surface answers `None`, and one restored by `rename` or `expose` answers
    /// what it did before.
    fn attested_identities(
        &self,
        name: &[u8],
    ) -> Option<std::collections::BTreeSet<GuardIdentity>> {
        let current = self.current_ns.get();
        let (fqn, generation, command) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.resolve_fqn(current, name)?,
                namespaces.resolve_generation(current, name)?,
                namespaces.resolve(current, name)?,
            )
        };
        if !self.command_visible_for_surface_at(&command, &fqn, Some(generation)) {
            return None;
        }
        let identities = self.guarded_commands.borrow().get(&generation).cloned()?;
        let ensemble = match command {
            Command::Ensemble(token) => Some(token),
            Command::Builtin(_) if self.members_changed.get() => {
                self.shipped_ensemble_token(generation)
            }
            _ => None,
        };
        if ensemble.is_some_and(|token| !self.ensemble_uses_shipped_targets(&token)) {
            return None;
        }
        Some(identities)
    }

    /// Verify live command identity and issue a guard over `domains`.
    ///
    /// A request for a registry intrinsic must cover the domains its family
    /// requires ([`tcl_registry::IntrinsicId::family`]) whatever the caller
    /// asked for: a Family-B member reaches the variable store, so its guard is
    /// refused while a variable trace exists and stales when one is added.
    pub fn prepare_command_guard(
        &self,
        name: &[u8],
        expected: GuardIdentity,
        domains: GuardDomains,
    ) -> Result<GuardToken, GuardError> {
        self.synchronise_unknown_binding_guards();
        if !domains.covers(tcl_registry::IntrinsicId::required_guard_domains(expected)) {
            return Err(GuardError::DomainsInsufficient);
        }
        let traces = self.traces.borrow();
        if (domains.contains(GuardDomain::CommandTrace) && !traces.cmd_traces.is_empty())
            || (domains.contains(GuardDomain::VariableTrace) && traces.has_script_var_trace())
        {
            return Err(GuardError::PrerequisiteUnsatisfied);
        }
        drop(traces);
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
            .namespaces
            .borrow()
            .command_generation(GLOBAL, b"unknown");
        self.guards.borrow_mut().observe_unknown_binding(unknown);
    }

    /// Re-check a guard against the current resolved implementation identity.
    #[must_use]
    pub fn check_command_guard(&self, token: GuardToken, name: &[u8]) -> bool {
        self.synchronise_unknown_binding_guards();
        let Some(identities) = self.attested_identities(name) else {
            return false;
        };
        identities
            .iter()
            .any(|identity| self.guards.borrow().check(token, Some(*identity)))
    }

    /// Re-check a guard for one exact registry intrinsic identity.
    ///
    /// This is the current-interpreter boundary used by generated code: it
    /// refuses a token minted for another intrinsic form even when both forms
    /// share one command head.
    #[must_use]
    pub fn check_command_guard_identity(
        &self,
        token: GuardToken,
        name: &[u8],
        expected: GuardIdentity,
    ) -> bool {
        self.synchronise_unknown_binding_guards();
        if !self
            .attested_identities(name)
            .is_some_and(|identities| identities.contains(&expected))
        {
            return false;
        }
        self.guards
            .borrow()
            .check_expected(token, expected, Some(expected))
    }

    /// Execute one registry intrinsic over arguments after command and
    /// subcommand dispatch. `None` declines to the caller's slow path.
    pub fn execute_intrinsic(
        &mut self,
        intrinsic: tcl_registry::IntrinsicId,
        args: &[*mut TclObj],
    ) -> Option<Code> {
        match (intrinsic, args) {
            (tcl_registry::IntrinsicId::StringLength, [value]) => {
                let result = tcl_cmd_core::string::length(self, value);
                self.set_result(result);
                Some(Code::Ok)
            }
            _ => None,
        }
    }

    /// Release one runtime guard token exactly once.
    #[must_use]
    pub fn release_command_guard(&self, token: GuardToken) -> bool {
        self.guards.borrow_mut().release(token)
    }

    pub(crate) fn invalidate_guard_domain(&self, domain: GuardDomain) {
        if domain == GuardDomain::VariableTrace {
            // Every change to the variable-trace set already funnels through
            // here, so this is the one place the per-cell trace bit's epoch
            // needs to move.
            self.var_trace_epoch
                .set(self.var_trace_epoch.get().wrapping_add(1).max(1));
        }
        self.guards.borrow_mut().invalidate(domain);
    }

    /// Invalidate speculative assumptions about this interpreter's visibility,
    /// safety, topology/lifecycle, capability, and execution policy.
    ///
    /// Keep every write to the corresponding private [`InterpState`] fields
    /// behind a method that calls this owner. The epoch is deliberately broader
    /// than any one intrinsic needs: registry dispatch dependencies describe
    /// interpreter policy as an irreducible live-runtime fact.
    fn invalidate_interpreter_policy(&self) {
        self.invalidate_guard_domain(GuardDomain::Interpreter);
    }

    pub(crate) fn on_namespace_event(&self, event: NamespaceEvent) {
        self.guards.borrow_mut().on_namespace_event(event);
    }

    /// Command names in the current namespace, filtered through the selected
    /// runtime surface (`info commands`).
    #[must_use]
    pub fn command_names(&self) -> Vec<Vec<u8>> {
        self.visible_command_names_in(self.current_ns.get())
    }

    /// `rename old new` (or `rename old ""` to delete), relative to the current
    /// namespace. Drives the one command table: the guards C's
    /// `TclRenameCommand` applies before anything observable happens, then
    /// [`Self::move_bound_command`] or [`Self::delete_bound_command`].
    pub(crate) fn rename_command(&mut self, old: &[u8], new: &[u8]) -> RenameOutcome {
        // Inside an open `rename` window the vacating name still resolves, but
        // it *is* the destination command — C's two hash entries reference the
        // one `Command` — so a callback's `rename <old> <third>` or `rename
        // <old> {}` moves or destroys that command rather than a second copy
        // standing at the vacating name. Resolved up front, because every guard
        // below and both halves address the binding through this name.
        let through_window = self
            .resolve_cmd_fqn(old)
            .and_then(|fqn| self.renamed_cmd_key(&fqn));
        let old: &[u8] = through_window.as_deref().unwrap_or(old);
        if self.resolve_cmd_fqn(old).is_none() {
            return RenameOutcome::NoSuchCommand;
        }
        // C's `TclPreventAliasLoop` guards `rename` too, and refuses before
        // anything observable happens — no rename trace fires for a rename that
        // does not take place.
        if self
            .namespaces
            .borrow_mut()
            .rename_creates_alias_loop(self.current_ns.get(), old, new)
        {
            return RenameOutcome::AliasLoop;
        }
        // C's `TclRenameCommand` checks the destination's hash table before
        // touching `old`'s (tclBasic.c), so an occupied destination — self-
        // rename onto the same slot included — is refused before anything
        // observable happens, same as the alias-loop guard above. A
        // release-gated TclOO root this build hides reads as free here too
        // (`is_gate_hidden_object_root`), same as every other "is this name
        // taken?" check.
        let occupant_fqn = self
            .namespaces
            .borrow_mut()
            .destination_occupant_fqn(self.current_ns.get(), new);
        if let Some(occupant_fqn) = occupant_fqn {
            if self.is_gate_hidden_object_root(&occupant_fqn) {
                self.retire_gate_hidden_object_root(&occupant_fqn);
            } else {
                return RenameOutcome::TargetExists;
            }
        }
        // A builtin the emulated release does not carry is not there to be
        // renamed or deleted: rebinding it under a name the registry has no
        // spec for would hand it back ungated, defeating the availability
        // mask outright. Checked before any observable effect, like the
        // alias-loop refusal above.
        let bound = self
            .namespaces
            .borrow()
            .resolve(self.current_ns.get(), old)
            .is_some();
        if bound
            && self
                .resolve_dispatchable(self.current_ns.get(), old)
                .is_none()
        {
            return RenameOutcome::NoSuchCommand;
        }
        if new.is_empty() {
            self.delete_bound_command(old)
        } else {
            self.move_bound_command(old, new)
        }
    }

    /// The `rename old new` half, after [`Self::rename_command`]'s guards.
    ///
    /// C's `TclRenameCommand` (`tclBasic.c` 9.0.4) creates the destination hash
    /// entry, fires the `rename` traces, and only *then* deletes the source
    /// one; both entries reference the one `Command`, and the traces hang off
    /// that rather than off either entry. So for the callbacks' duration the
    /// vacating name **is** the destination command: both names resolve and are
    /// callable, `trace info` answers the same list through either, a `trace
    /// add`/`remove` through either edits it, and a `rename` or delete through
    /// either moves or destroys that one command. Everything the command
    /// carries therefore moves to the destination *before* the callbacks run,
    /// and the window
    /// ([`rename_windows`](crate::cmd_trace::TraceTable::rename_windows))
    /// records the equivalence our name-keyed registries cannot express.
    fn move_bound_command(&mut self, old: &[u8], new: &[u8]) -> RenameOutcome {
        let Some(old_fqn) = self.resolve_cmd_fqn(old) else {
            return RenameOutcome::NoSuchCommand;
        };
        let oo_object = match self.namespaces.borrow().resolve(self.current_ns.get(), old) {
            Some(Command::OoObject(id)) => Some(id),
            _ => None,
        };
        let Some(publication) = self.namespaces.borrow_mut().publish_rename_destination(
            self.current_ns.get(),
            old,
            new,
        ) else {
            return RenameOutcome::NoSuchCommand;
        };
        let new_fqn = publication.destination_fqn.clone();
        // The trace list (and any OO object) follows to the new name, and so
        // does every `namespace import` redirect of the old name — C's imports
        // hold the source's command token, so they survive a source rename
        // (tclsh-pinned; see `Namespaces::retarget_imports`). All of it happens
        // here, before the callbacks, because C had moved its one `Command`
        // before it fired them.
        self.move_cmd_traces(&old_fqn, &new_fqn, publication.generation);
        self.retarget_import_sources(publication.generation, &new_fqn);
        crate::cmd_coro::on_command_renamed(self, &old_fqn, &new_fqn);
        if let Some(object) = oo_object {
            self.oo_command_renamed(object, Some(&new_fqn));
        }
        self.traces
            .borrow_mut()
            .rename_windows
            .push((old_fqn.clone(), new_fqn.clone()));
        self.fire_cmd_trace_of_token(
            &new_fqn,
            &old_fqn,
            &new_fqn,
            crate::cmd_trace::ops::RENAME,
            Some(publication.generation),
        );
        self.traces.borrow_mut().rename_windows.pop();
        // C's `Tcl_DeleteHashEntry(oldHPtr)` at the tail of `TclRenameCommand`:
        // a plain table removal, firing no `delete` trace, after which the
        // command stands under its new name alone. Whatever occupies the slot
        // goes — C's captured entry pointer does not care either, and a
        // callback that rebound the vacating name left C dereferencing freed
        // memory, so there is no behaviour there to match.
        self.namespaces
            .borrow_mut()
            .retire_rename_source(&publication);
        RenameOutcome::Renamed
    }

    /// The `rename old ""` half, after [`Self::rename_command`]'s guards — C's
    /// `Tcl_DeleteCommandFromToken`, whose `delete` traces fire while the
    /// command is still bound under its name.
    fn delete_bound_command(&mut self, old: &[u8]) -> RenameOutcome {
        let (ensemble_token, import_token) =
            match self.namespaces.borrow().resolve(self.current_ns.get(), old) {
                Some(Command::Ensemble(token)) => (Some(token), None),
                Some(Command::Imported { identity, .. }) => (None, Some(identity)),
                _ => (None, None),
            };
        // Command traces fire *before* the table mutation (the command still
        // exists under its name during the callback), with the fully-qualified
        // old name and an empty new one. C deletes the command *token* it
        // captured here, not whatever the name holds when the callback returns
        // — so the binding is captured alongside the name.
        let bound_before = self.namespaces.borrow().resolve(self.current_ns.get(), old);
        let oo_object = match &bound_before {
            Some(Command::OoObject(id)) => Some(*id),
            _ => None,
        };
        let oo_my = match &bound_before {
            Some(Command::OoMy(id)) => Some(*id),
            _ => None,
        };
        // The token whose trace list this deletion frees, captured before the
        // callbacks can bind a replacement at the same name.
        let dying_token = self.resolve_cmd_token(old);
        let old_fqn = self.resolve_cmd_fqn(old);
        if let Some(of) = &old_fqn {
            if !self.traces.borrow().cmd_traces.is_empty() {
                self.fire_cmd_trace_of_token(
                    of,
                    of,
                    b"",
                    crate::cmd_trace::ops::DELETE,
                    dying_token,
                );
            }
        }
        let existed = old_fqn.is_some();
        // Deleting a suspended coroutine's command tears down its worker first.
        if let Some(of) = &old_fqn {
            crate::cmd_coro::on_command_deleted(self, of);
        }
        // An imported command carries a stable identity. Its delete trace may
        // force-reimport or otherwise replace the same binding; delete the
        // captured old identity wherever it moved, never the callback's fresh
        // command at the old name.
        let removed_import_fqn = import_token
            .as_ref()
            .and_then(|identity| self.remove_import_identity(identity));
        // A delete-trace callback that re-creates the command (`proc foo {} …`)
        // has bound a *new* command at the old name. C's captured token is
        // `CMD_DYING` and no longer owns the hash entry, so its deletion leaves
        // the fresh command standing (`Tcl_DeleteCommandFromToken`,
        // tclBasic.c) — `foo` still exists, and calls the new body. Deleting
        // "whatever is at the name now" would remove the callback's work
        // instead. This is the command half of the rule the import branch just
        // above already applies to its own identity.
        let recreated = match (
            &bound_before,
            self.namespaces.borrow().resolve(self.current_ns.get(), old),
        ) {
            (Some(before), Some(now)) => !before.is_same_binding(&now),
            _ => false,
        };
        let raw = if recreated {
            RenameOutcome::Deleted
        } else if let Some(object) = oo_object {
            // The object's destructor still finds its command (C's
            // `deleteProc` runs ahead of the table removal).
            if let Some(of) = &old_fqn {
                self.remove_cmd_traces_of_token(of, dying_token);
            }
            self.oo_command_renamed(object, None);
            if self.resolve_cmd_token(old) == dying_token {
                self.namespaces
                    .borrow_mut()
                    .delete(self.current_ns.get(), old);
            }
            RenameOutcome::Deleted
        } else if import_token.is_some() {
            if removed_import_fqn.is_some() {
                RenameOutcome::Deleted
            } else {
                RenameOutcome::NoSuchCommand
            }
        } else if self
            .namespaces
            .borrow_mut()
            .delete(self.current_ns.get(), old)
        {
            RenameOutcome::Deleted
        } else {
            RenameOutcome::NoSuchCommand
        };
        // A delete-trace callback may itself delete the command (e.g. by
        // deleting the object's namespace). C captured the command token before
        // the callback, so the deletion still succeeds — treat "existed at
        // entry, gone now" as a normal delete (cleanup is idempotent) rather
        // than reporting "command doesn't exist".
        let outcome = if existed && matches!(raw, RenameOutcome::NoSuchCommand) {
            RenameOutcome::Deleted
        } else {
            raw
        };
        // The command is gone; the dying token's traces and OO registry entry
        // go with it. A replacement the delete callback bound at the same name
        // keeps its own traces (C frees only `cmdPtr->tracePtr`).
        if let (Some(of), RenameOutcome::Deleted) = (old_fqn, outcome) {
            self.remove_cmd_traces_of_token(&of, dying_token);
            let tokens: Vec<_> = ensemble_token.into_iter().collect();
            let mut origins: Vec<u64> = dying_token.into_iter().collect();
            if let Some((removed_fqn, removed_generation)) = removed_import_fqn {
                if removed_fqn != of {
                    self.remove_cmd_traces_of_token(&removed_fqn, Some(removed_generation));
                }
                origins.push(removed_generation);
            }
            self.remove_imports_for_deleted_origins(origins, &tokens);
            if let Some(object) = oo_my {
                self.oo_my_deleted(object);
            }
        }
        outcome
    }

    /// Install an `interp alias` redirect named `name` → `target ?prefix...?`.
    ///
    /// A definition that would close an alias loop is refused the way C's
    /// `TclPreventAliasLoop` refuses it: bind first, walk the chain, and unbind
    /// again on a hit — which is why a refused definition also destroys the
    /// command it displaced (`proc x …; interp alias {} x {} x` leaves no `x`
    /// at all, tclsh 8.6/9.0-pinned). `Err` carries the alias's simple command
    /// name for the caller's error message.
    fn install_alias_binding(
        &mut self,
        name: &[u8],
        target: Vec<u8>,
        prefix: Vec<Vec<u8>>,
        target_interp: Option<&Interp>,
    ) -> Result<Vec<u8>, Vec<u8>> {
        let command = if let Some(interp) = target_interp {
            Command::InterpAlias {
                interp: AliasInterp(Rc::downgrade(&interp.0)),
                target: target.clone(),
                prefix: prefix.clone(),
                identity: Rc::new(()),
            }
        } else {
            Command::Alias {
                target: target.clone(),
                prefix: prefix.clone(),
                identity: Rc::new(()),
            }
        };
        let simple = tcl_syntax::naming::written_command_tail(name).to_vec();
        let origin = if tcl_cmd_core::namespace::qualifiers(name).is_empty() {
            GLOBAL
        } else {
            self.current_ns.get()
        };
        let ns = self.namespaces.borrow_mut().command_home_ns(origin, name);
        self.bind_command_replacement(ns, &simple, command);
        if self.alias_chain_loops(ns, &simple) {
            self.namespaces.borrow_mut().unbind_in(ns, &simple);
            return Err(simple);
        }
        let generation = self
            .namespaces
            .borrow()
            .command_generation(ns, &simple)
            .expect("the alias command was just bound");

        if self.runtime_version() == tcl_dialect::TclVersion::V8_4 {
            while let Some(old) = self.alias_generation(name) {
                self.retire_alias_generation(old);
            }
        }
        if self.raw_command_by_generation(generation).is_some() {
            return Ok(self.namespaces.borrow_mut().alias_tokens.record(
                name,
                generation,
                (target, prefix),
            ));
        }
        Ok(name.to_vec())
    }

    /// [`Namespaces::alias_chain_loops`] for a chain that may pass through
    /// other interpreters.
    fn alias_chain_loops(&self, ns: NsId, simple: &[u8]) -> bool {
        let mut interp = self.clone();
        let mut hop = (ns, simple.to_vec());
        let mut seen = vec![(Rc::as_ptr(&interp.0), hop.clone())];
        loop {
            let command = interp.namespaces.borrow().command_in(hop.0, &hop.1);
            let target = match command {
                Some(Command::Alias { target, .. }) => target,
                Some(Command::InterpAlias {
                    interp: next,
                    target,
                    ..
                }) => {
                    let Some(next) = next.0.upgrade() else {
                        return false;
                    };
                    interp = Interp(next);
                    target
                }
                _ => return false,
            };
            let next = interp.namespaces.borrow().home_of(GLOBAL, &target);
            let Some(next) = next else {
                return false;
            };
            let key = (Rc::as_ptr(&interp.0), next.clone());
            if seen.contains(&key) {
                return true;
            }
            seen.push(key);
            hop = next;
        }
    }

    /// Bind an alias in the interpreter at `source` whose target runs in the
    /// one at `target_path`. `None` when a path names no interpreter, and
    /// `Some(Err(simple))` for a refused loop.
    pub(crate) fn install_interp_alias(
        &mut self,
        source: &[Vec<u8>],
        name: &[u8],
        target_path: &[Vec<u8>],
        target: Vec<u8>,
        prefix: Vec<Vec<u8>>,
    ) -> Option<Result<Vec<u8>, Vec<u8>>> {
        let target_interp = self.at_path(target_path)?;
        self.with_child_path(source, |source| {
            let elsewhere = !Rc::ptr_eq(&source.0, &target_interp.0);
            source.install_alias_binding(name, target, prefix, elsewhere.then_some(&target_interp))
        })
    }

    /// A handle on the interpreter at `path`.
    pub(crate) fn at_path(&self, path: &[Vec<u8>]) -> Option<Interp> {
        path.iter().try_fold(self.clone(), |interp, name| {
            let child = interp.children.borrow().get(name).cloned();
            child
        })
    }

    /// Whether `other` is a handle on this interpreter.
    pub(crate) fn is_same_interp(&self, other: &Interp) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    fn parent_interp(&self) -> Option<Interp> {
        self.parent.borrow().upgrade().map(Interp)
    }

    /// The name this interpreter gives its child `child`.
    fn child_name(&self, child: &Interp) -> Option<Vec<u8>> {
        self.children
            .borrow()
            .iter()
            .find_map(|(name, candidate)| candidate.is_same_interp(child).then(|| name.to_vec()))
    }

    /// This interpreter and all its descendants.
    fn family(&self) -> Vec<Interp> {
        let mut family = vec![self.clone()];
        let mut next = 0;
        while next < family.len() {
            let children: Vec<Interp> = family[next].children.borrow().values().cloned().collect();
            family.extend(children);
            next += 1;
        }
        family
    }

    /// Delete the aliases that run in `dying` or its descendants from every
    /// interpreter that outlives them, as C does when an alias target dies.
    fn retire_aliases_into(&self, dying: &Interp) {
        let dying = dying.family();
        let is_dying = |interp: &Interp| dying.iter().any(|other| other.is_same_interp(interp));
        let mut root = self.clone();
        while let Some(parent) = root.parent_interp() {
            root = parent;
        }
        for mut interp in root.family() {
            if is_dying(&interp) {
                continue;
            }
            let generations: Vec<u64> = interp
                .namespaces
                .borrow()
                .alias_tokens
                .generations()
                .collect();
            for generation in generations {
                if let Some(Command::InterpAlias { interp: target, .. }) =
                    interp.raw_command_by_generation(generation)
                {
                    if target.0.upgrade().is_some_and(|t| is_dying(&Interp(t))) {
                        interp.retire_alias_generation(generation);
                    }
                }
            }
        }
    }

    /// Look up the exact registration token in this interpreter.
    pub(crate) fn alias_info(&self, token: &[u8]) -> Option<crate::namespace::AliasPrefix> {
        self.namespaces
            .borrow()
            .alias_tokens
            .get(token)
            .map(|(_, prefix)| prefix.clone())
    }

    pub(crate) fn alias_generation(&self, token: &[u8]) -> Option<u64> {
        self.namespaces
            .borrow()
            .alias_tokens
            .get(token)
            .map(|(generation, _)| generation)
    }

    pub(crate) fn retire_alias_generation(&mut self, generation: u64) {
        if let Some((fqn, _)) = self.raw_command_location_by_generation(generation) {
            self.fire_delete_traces_of_token(&fqn, Some(generation));
        }
        self.namespaces
            .borrow_mut()
            .retire_alias_generation(generation);
        let hidden =
            self.hidden.borrow().iter().find_map(|(name, binding)| {
                (binding.generation == generation).then(|| name.clone())
            });
        if let Some(hidden) = hidden {
            self.hidden.borrow_mut().remove(&hidden);
        }
        self.namespaces.borrow_mut().alias_tokens.retire(generation);
        self.remove_imports_for_deleted_origins([generation], &[]);
    }

    /// `interp target`: the path from this interpreter to the one where the
    /// alias `alias` of the interpreter at `path` runs. `Err(true)` when there
    /// is no such alias, `Err(false)` when its target is not a descendant.
    pub(crate) fn alias_target_path(
        &self,
        path: &[Vec<u8>],
        alias: &[u8],
    ) -> Result<Vec<Vec<u8>>, bool> {
        let source = self.at_path(path).ok_or(true)?;
        let generation = source.alias_generation(alias).ok_or(true)?;
        let mut at = match source.raw_command_by_generation(generation) {
            Some(Command::Alias { .. }) => source,
            Some(Command::InterpAlias { interp, .. }) => Interp(interp.0.upgrade().ok_or(true)?),
            _ => return Err(true),
        };
        let mut names = Vec::new();
        while !at.is_same_interp(self) {
            let parent = at.parent_interp().ok_or(false)?;
            names.push(parent.child_name(&at).ok_or(false)?);
            at = parent;
        }
        names.reverse();
        Ok(names)
    }

    /// Delete the command bound to `name` (the alias-clear form); returns whether
    /// it existed.
    pub(crate) fn delete_command(&mut self, name: &[u8]) -> bool {
        // If `name` is a suspended coroutine, terminate its worker first.
        crate::cmd_coro::on_command_deleted(self, name);
        let source_generation = self.resolve_cmd_token(name);
        let ensemble_token = match self
            .namespaces
            .borrow()
            .resolve(self.current_ns.get(), name)
        {
            Some(Command::Ensemble(token)) => Some(token),
            _ => None,
        };
        let deleted = self
            .namespaces
            .borrow_mut()
            .delete(self.current_ns.get(), name);
        if deleted {
            if let Some(source_generation) = source_generation {
                let tokens: Vec<_> = ensemble_token.into_iter().collect();
                self.remove_imports_for_deleted_origins([source_generation], &tokens);
            }
        }
        deleted
    }

    pub(crate) fn register_shipped_ensemble(
        &mut self,
        name: &[u8],
        cfg: crate::ensemble::EnsembleConfig,
        registry_name: &'static str,
    ) {
        let fqn = self.fqn_for(name);
        let token = crate::ensemble::EnsembleToken::new_shipped(
            cfg,
            fqn,
            registry_name,
            crate::cmd_ensemble::set_shipped_map,
        );
        let ns = self.namespaces.borrow_mut().command_home_ns(GLOBAL, name);
        let tail = tcl_syntax::naming::written_command_tail(name);
        self.bind_command_replacement(ns, tail, Command::Ensemble(Rc::new(token)));
    }

    /// Register an ensemble command (`namespace ensemble create`); `name` is the
    /// ensemble command (possibly qualified — rooted at global like any builtin).
    pub(crate) fn create_ensemble(&mut self, name: &[u8], cfg: crate::ensemble::EnsembleConfig) {
        let fqn = self.fqn_for(name);
        // The `-command` name resolves relative to the current namespace, like a
        // proc name (C's `TclGetNamespaceForQualName(name, cxtPtr=nsPtr, ...)` in
        // `NamespaceEnsembleCmd`). `namespace ensemble create -command path`
        // inside `namespace eval ::tcl::tm` therefore binds `::tcl::tm::path`,
        // not a bare `::path` at global scope.
        let ns = self
            .namespaces
            .borrow_mut()
            .command_home_ns(self.current_ns.get(), name);
        // Written-name tail: empty for a trailing separator run (the `{}`
        // command) — must match `home_of`'s resolution split.
        let tail = tcl_syntax::naming::written_command_tail(name).to_vec();
        let displaced = self.namespaces.borrow().command_in(ns, &tail);
        let old_token = match displaced.as_ref() {
            Some(Command::Ensemble(token)) => Some(token),
            _ => None,
        };
        let new_token = Rc::new(crate::ensemble::EnsembleToken::new(cfg, fqn.clone()));

        // Creating an ensemble at an occupied name is command replacement, not
        // in-place token mutation. The old token must become dead (an active
        // unknown callback observes UNKNOWN_DELETED), while imports of the
        // occupied source binding are explicitly reattached to the new token.
        if let Some(old_token) = old_token.as_ref() {
            self.retire_ensemble_identity(old_token);
        } else {
            self.on_command_replaced(&fqn);
        }
        self.namespaces
            .borrow_mut()
            .bind(ns, &tail, Command::Ensemble(Rc::clone(&new_token)));
        let (new_fqn, new_generation) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.command_fqn_at(ns, &tail),
                namespaces
                    .command_generation(ns, &tail)
                    .expect("the new ensemble was just bound"),
            )
        };
        if displaced.is_some() {
            self.reattach_missing_import_sources(&new_fqn, new_generation);
        }
        self.retarget_imports_to_ensemble(new_generation, &new_token);
    }

    /// Define a user proc (`proc name params body`). The proc's defining
    /// namespace (where its body runs, and where it is bound) is the namespace
    /// `name` lands in — **relative to the current namespace** (so `proc next`
    /// inside `namespace eval counter` binds `::counter::next`, not a global).
    pub(crate) fn define_proc(&mut self, name: &[u8], params: Vec<Param>, body_obj: *mut TclObj) {
        self.define_proc_native(name, params, body_obj, None);
    }

    /// [`define_proc`](Self::define_proc) with a compiled body entry.
    ///
    /// The one funnel that builds a [`ProcDef`] field by field, so `native` has
    /// exactly one origin: a generated module's
    /// `tcl_codegen_proc_define_native`. Every other construction site clones
    /// an existing definition (`rename`'s re-homing, TclOO's namespace copy)
    /// and carries the entry along with it; the `proc` command reaches this
    /// through [`define_proc`](Self::define_proc) with `None`, which is what
    /// makes a redefinition drop back to the source body.
    pub(crate) fn define_proc_native(
        &mut self,
        name: &[u8],
        params: Vec<Param>,
        body_obj: *mut TclObj,
        native: Option<NativeProcEntry>,
    ) {
        let body = obj_bytes(body_obj);
        let ns = self
            .namespaces
            .borrow_mut()
            .command_home_ns(self.current_ns.get(), name);
        // Written-name tail: empty for a trailing separator run (`proc x::`
        // defines `::x::`, the `{}` command in `::x` — matching tclsh);
        // must match `home_of`'s resolution split or the proc just defined
        // could not be invoked.
        let tail = tcl_syntax::naming::written_command_tail(name).to_vec();
        // The proc's FQN (`info frame` `proc` key): `<ns>::<tail>`, the global ns
        // contributing just the leading `::`.
        let qn = self.namespaces.borrow().qualified_name(ns);
        let mut fqn = qn.clone();
        if qn != b"::" {
            fqn.extend_from_slice(b"::");
        }
        fqn.extend_from_slice(&tail);
        // The proc's body frame reports `type source` with file-absolute lines
        // when its body argument is a located literal (TIP 280 LABC) — the body
        // word, not the `proc` command, carries the location, so a `proc` whose
        // body opens on a later line than the command is still file-accurate, and
        // a *dynamic* body (`proc p {} $bodyVar`, or a body from a dynamically
        // built list) has no location and stays body-relative (`type proc`),
        // matching C's literal line table rather than a whole-file "am I
        // sourcing" flag.
        let origin = self.definition_origin(body_obj);
        let def = Rc::new(ProcDef {
            params,
            body,
            ns,
            identity: Rc::default(),
            origin,
            native,
        });
        self.bind_command_replacement(ns, &tail, Command::Proc(def));
    }

    /// Install a fresh command token at an exact namespace binding, applying
    /// Tcl's command-replacement lifecycle first. The displaced command's
    /// delete trace runs while it is still visible, and all command/execution
    /// trace sidecars belonging to that old token are discarded before the new
    /// command is bound. Fresh bindings use the same funnel (the lifecycle step
    /// is then a no-op).
    pub(crate) fn bind_command_replacement(&mut self, ns: NsId, tail: &[u8], command: Command) {
        let displaced = self.namespaces.borrow().command_in(ns, tail);
        self.on_bound_command_replaced(ns, tail);
        if let Some(owner) = displaced.as_ref().and_then(Command::oo_object) {
            // Its destructor still finds the displaced command.
            self.oo_command_renamed(owner, None);
            let still_displaced =
                self.namespaces
                    .borrow()
                    .command_in(ns, tail)
                    .is_some_and(|current| {
                        displaced
                            .as_ref()
                            .is_some_and(|old| old.is_same_binding(&current))
                    });
            if still_displaced {
                self.namespaces.borrow_mut().remove_in(ns, tail);
            }
        }
        self.namespaces.borrow_mut().bind(ns, tail, command);
        if displaced.is_some() {
            let (fqn, generation) = {
                let namespaces = self.namespaces.borrow();
                (
                    namespaces.command_fqn_at(ns, tail),
                    namespaces
                        .command_generation(ns, tail)
                        .expect("the replacement command was just bound"),
                )
            };
            self.reattach_missing_import_sources(&fqn, generation);
        }
    }

    /// A command at `fqn` is being replaced or deleted: fire its `delete`
    /// command traces, then drop every command/execution trace on it (the
    /// command — and its trace list — go away). No-op when it has no traces.
    ///
    /// Only the *dying token's* traces are dropped. C frees `cmdPtr->tracePtr`,
    /// so a trace the callback adds to the command being deleted dies with it,
    /// while one it registers on a replacement it bound at the same name lives
    /// on that new token.
    pub(crate) fn on_command_replaced(&mut self, fqn: &[u8]) {
        let dying = self.resolve_cmd_token(fqn);
        self.fire_delete_traces_of_token(fqn, dying);
    }

    /// [`on_command_replaced`] for an exact binding the caller already holds.
    /// A fully-qualified name is not a token identity once a retained
    /// namespace and a same-named recreation both hold `::N::q`: resolving the
    /// name again would find the live one and fire its traces instead. An
    /// unbound slot has no token, so — like C's `TclCreateObjCommandInNs`,
    /// which only deletes when `Tcl_FindHashEntry` found an entry — nothing
    /// fires and nothing is dropped.
    pub(crate) fn on_bound_command_replaced(&mut self, ns: NsId, tail: &[u8]) {
        let (fqn, dying) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.command_fqn_at(ns, tail),
                namespaces.command_generation(ns, tail),
            )
        };
        if dying.is_none() {
            return;
        }
        self.fire_delete_traces_of_token(&fqn, dying);
    }

    /// Current visible, retained, and hidden locations of an owner's exact
    /// command tokens, optionally restricted to one TclOO dispatcher role.
    pub(crate) fn oo_command_locations(
        &self,
        owner: OoId,
        role: Option<OoCommandRole>,
    ) -> Vec<(Vec<u8>, u64)> {
        let mut locations = self
            .namespaces
            .borrow()
            .oo_command_role_locations(owner, role);
        locations.extend(
            self.hidden
                .borrow()
                .iter()
                .filter(|(_, binding)| {
                    binding.command.oo_binding().is_some_and(|(id, candidate)| {
                        id == owner && role.is_none_or(|expected| expected == candidate)
                    })
                })
                .map(|(name, binding)| {
                    let mut fqn = b"::".to_vec();
                    fqn.extend_from_slice(name);
                    (fqn, binding.generation)
                }),
        );
        locations
    }

    /// Fire one delete-trace walk per command generation, resolving the
    /// generation's current placement immediately before its turn. An earlier
    /// callback may rename or hide a later token. The callback may also move
    /// the token currently firing, so clean its trace sidecar again at every
    /// post-callback placement rather than falling back to a display name.
    pub(crate) fn fire_oo_command_delete_traces(
        &mut self,
        owner: OoId,
        role: Option<OoCommandRole>,
    ) {
        let generations: std::collections::BTreeSet<u64> = self
            .oo_command_locations(owner, role)
            .into_iter()
            .map(|(_, generation)| generation)
            .collect();
        for generation in generations {
            let location = self
                .oo_command_locations(owner, role)
                .into_iter()
                .find(|(_, candidate)| *candidate == generation);
            if let Some((fqn, _)) = location {
                self.fire_delete_traces_of_token(&fqn, Some(generation));
            }
            for (fqn, _) in self
                .oo_command_locations(owner, role)
                .into_iter()
                .filter(|(_, candidate)| *candidate == generation)
            {
                self.remove_cmd_traces_of_token(&fqn, Some(generation));
            }
        }
    }

    /// Fire an owner's public and private command-token traces in TclOO's
    /// semantic teardown order. Resolving each role immediately before its
    /// turn lets an earlier callback relocate a later dispatcher.
    pub(crate) fn fire_oo_command_role_delete_traces(&mut self, owner: OoId) {
        for role in OO_COMMAND_RETIREMENT_ORDER {
            self.fire_oo_command_delete_traces(owner, Some(role));
        }
    }

    /// Remove already-prefired command roles without replaying their delete
    /// callbacks. Object teardown uses this for the private dispatchers before
    /// instance-variable traces run; the public command remains until after
    /// that namespace phase.
    pub(crate) fn remove_prefired_oo_private_commands(&mut self, owner: OoId) {
        self.remove_oo_command_roles(owner, &OO_PRIVATE_COMMAND_ROLES);
    }

    /// Remove an owner's command tokens after its semantic role walk already
    /// fired. The namespace arena covers both visible and retained generations;
    /// the interpreter-owned hidden table is folded into the same transaction.
    /// A later-role callback may add a trace to an earlier-role token; final
    /// removal discards that late trace without revisiting the role.
    pub(crate) fn retire_prefired_oo_command_identity(&mut self, owner: OoId) {
        if !self.0.retiring_oo_commands.borrow_mut().insert(owner) {
            return;
        }
        self.remove_oo_command_roles(owner, &OO_COMMAND_RETIREMENT_ORDER);
        self.forget_registry_object_root(owner);
        self.0.retiring_oo_commands.borrow_mut().remove(&owner);
    }

    fn remove_oo_command_roles(&mut self, owner: OoId, roles: &[OoCommandRole]) {
        let mut removed: Vec<(Vec<u8>, u64)> = self
            .namespaces
            .borrow_mut()
            .remove_oo_command_roles(owner, roles);
        let hidden_names: Vec<Vec<u8>> = self
            .hidden
            .borrow()
            .iter()
            .filter(|(_, binding)| {
                binding
                    .command
                    .oo_binding()
                    .is_some_and(|(id, role)| id == owner && roles.contains(&role))
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in hidden_names {
            if let Some(binding) = self.hidden.borrow_mut().remove(&name) {
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(&name);
                removed.push((fqn, binding.generation));
            }
        }
        let origins: std::collections::BTreeSet<u64> =
            removed.iter().map(|(_, generation)| *generation).collect();
        self.remove_imports_for_deleted_origins(origins, &[]);
        for (fqn, generation) in removed {
            self.remove_cmd_traces_of_token(&fqn, Some(generation));
        }
    }

    /// Fire `fqn`'s `delete` traces and drop the ones the dying token owned.
    fn fire_delete_traces_of_token(&mut self, fqn: &[u8], dying: Option<u64>) {
        if self
            .traces
            .borrow()
            .cmd_traces
            .iter()
            .all(|t| t.name != fqn)
        {
            return;
        }
        self.fire_cmd_trace_of_token(fqn, fqn, b"", crate::cmd_trace::ops::DELETE, dying);
        self.remove_cmd_traces_of_token(fqn, dying);
    }

    /// The generation of the command token `name` resolves to — the identity a
    /// command trace hangs off.
    pub(crate) fn resolve_cmd_token(&self, name: &[u8]) -> Option<u64> {
        self.namespaces
            .borrow()
            .resolve_generation(self.current_ns.get(), name)
    }

    /// Resolve one retained command token wherever rename or visibility moves
    /// placed it, distinguishing an unavailable token from a retired one.
    fn command_by_generation(&self, generation: u64) -> CommandGenerationLookup {
        let Some((fqn, command)) = self.raw_command_location_by_generation(generation) else {
            return CommandGenerationLookup::Missing;
        };
        if !self.command_visible_for_surface_at(&command, &fqn, Some(generation)) {
            return CommandGenerationLookup::Unavailable;
        }
        CommandGenerationLookup::Found { fqn, command }
    }

    /// Resolve an exact generation and its current projection without applying
    /// dispatch-surface policy.
    fn raw_command_location_by_generation(&self, generation: u64) -> Option<(Vec<u8>, Command)> {
        if let Some((fqn, command)) = self.namespaces.borrow().command_by_generation(generation) {
            return Some((fqn, command));
        }
        self.hidden.borrow().iter().find_map(|(name, binding)| {
            if binding.generation != generation {
                return None;
            }
            let mut fqn = b"::".to_vec();
            fqn.extend_from_slice(name);
            Some((fqn, binding.command.clone()))
        })
    }

    /// The name of the command that now holds a procedure definition, or `None`
    /// once it is deleted.
    fn procedure_name(&self, identity: &Rc<()>) -> Option<Vec<u8>> {
        let visible = self.namespaces.borrow().procedure_fqn(identity);
        if let Some(fqn) = visible {
            return Some(self.renamed_cmd_key(&fqn).unwrap_or(fqn));
        }
        self.hidden.borrow().iter().find_map(|(name, binding)| {
            matches!(&binding.command, Command::Proc(def) if Rc::ptr_eq(&def.identity, identity))
                .then(|| [b"::".as_slice(), name].concat())
        })
    }

    /// The command half of [`Self::raw_command_location_by_generation`].
    fn raw_command_by_generation(&self, generation: u64) -> Option<Command> {
        self.raw_command_location_by_generation(generation)
            .map(|(_, command)| command)
    }

    /// Whether an exact imported-command source chain reaches another command
    /// generation. The import loop gate must not substitute a recreated
    /// same-FQN namespace token for a retained source.
    pub(crate) fn import_chain_contains(&self, source_generation: u64, needle: u64) -> bool {
        let mut generation = source_generation;
        let mut visited = std::collections::BTreeSet::new();
        while visited.insert(generation) {
            if generation == needle {
                return true;
            }
            let Some(Command::Imported {
                source_generation, ..
            }) = self.raw_command_by_generation(generation)
            else {
                return false;
            };
            generation = source_generation;
        }
        false
    }

    /// Resolve an import's retained source token. Tcl redirects follow the
    /// exact generation through rename and visibility moves. Once that token
    /// truly retires, command replacement deliberately falls back through the
    /// mutable source projection; a merely surface-gated token is still
    /// present and must not take that fallback.
    fn resolve_import_source(&self, source: &[u8], generation: u64) -> Option<Command> {
        match self.command_by_generation(generation) {
            CommandGenerationLookup::Found { command, .. } => Some(command),
            CommandGenerationLookup::Unavailable => None,
            CommandGenerationLookup::Missing => self.resolve_dispatchable(GLOBAL, source),
        }
    }

    /// Drop the command/execution traces on `fqn` that belonged to the token
    /// being deleted — C's "free the whole `cmdPtr->tracePtr` list".
    ///
    /// Generations are minted in binding order, so a trace registered on a
    /// replacement the delete callback bound at this same name compares
    /// greater and survives. An unidentifiable dying token (an unbound or
    /// hidden name) takes the whole list, as it did before tokens were
    /// tracked.
    fn remove_cmd_traces_of_token(&mut self, fqn: &[u8], dying: Option<u64>) {
        let mut traces = self.traces.borrow_mut();
        let old_len = traces.cmd_traces.len();
        traces
            .cmd_traces
            .retain(|t| t.name != fqn || !cmd_trace_owned_by(t.token, dying));
        let removed = traces.cmd_traces.len() != old_len;
        drop(traces);
        if removed {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
    }

    /// Log the command now running at the top of the `info frame` stack as an
    /// error unwinds through it ([`Self::log_command_bytes`]).
    pub(crate) fn log_current_command(&mut self) {
        let Some((line, cmd)) = self
            .cmd_frames
            .borrow()
            .last()
            .map(|f| (f.line.saturating_sub(f.place.line_base), f.cmd.clone()))
        else {
            return;
        };
        self.log_command_bytes(line, &cmd);
    }

    /// Whether `name` resolves to an ensemble command (`namespace ensemble
    /// exists`).
    pub(crate) fn is_ensemble(&self, name: &[u8]) -> bool {
        self.ensemble_config_at(name).is_some()
    }

    /// The configuration of the ensemble command `name` resolves to (or `None`
    /// if `name` is not an ensemble), plus the fully-qualified name of the
    /// command that actually **owns** that config.
    ///
    /// `namespace import` is followed to its source: in C an imported command
    /// shares the source's command token, and the ensemble config hangs off
    /// that token, so configuring through an alias configures the origin and
    /// both spellings observe one config (tclsh 9.0.4-pinned). Reading through
    /// the alias likewise reads the origin's config, and the alias stays an
    /// alias — `namespace origin` still answers the source.
    pub(crate) fn ensemble_config_at(
        &self,
        name: &[u8],
    ) -> Option<Rc<crate::ensemble::EnsembleToken>> {
        let mut cur = self
            .namespaces
            .borrow()
            .resolve(self.current_ns.get(), name)?;
        let mut generation = self
            .namespaces
            .borrow()
            .resolve_generation(self.current_ns.get(), name);
        // Bounded walk: an import chain cannot outlive the table, and a
        // malformed cycle terminates instead of spinning.
        for _ in 0..64 {
            match cur {
                Command::Ensemble(token) => return Some(token),
                Command::Builtin(_) => return self.shipped_ensemble_token(generation?),
                Command::Imported {
                    source,
                    source_generation,
                    ensemble,
                    ..
                } => {
                    generation = Some(source_generation);
                    if let Some(token) = ensemble {
                        if !token.is_deleted() {
                            return Some(token);
                        }
                    }
                    cur = self.resolve_import_source(&source, source_generation)?;
                }
                _ => return None,
            }
        }
        None
    }

    /// The configuration of the builtin bound under `generation`, where C ships
    /// that command as an ensemble in the emulated release.
    fn shipped_ensemble_token(
        &self,
        generation: u64,
    ) -> Option<Rc<crate::ensemble::EnsembleToken>> {
        let registered = self
            .registry_builtin_names
            .borrow()
            .get(&generation)
            .cloned()?;
        let name = core::str::from_utf8(registered.strip_prefix(b"::")?).ok()?;
        tcl_registry::shipped_ensembles::shipped_ensemble_map(name, self.runtime_version())?;
        let name = tcl_registry::shipped_ensembles::shipped_ensemble_name(name)?;
        let CommandGenerationLookup::Found { fqn, .. } = self.command_by_generation(generation)
        else {
            return None;
        };
        let namespaces = self.namespaces.borrow();
        let config = crate::ensemble::EnsembleConfig {
            ns: namespaces.find_namespace(GLOBAL, format!("::tcl::{name}").as_bytes())?,
            map: None,
            subcommands: None,
            prefixes: true,
            parameters: Vec::new(),
            unknown: Vec::new(),
        };
        Some(Rc::new(crate::ensemble::EnsembleToken::new_shipped(
            config,
            fqn,
            name,
            crate::cmd_ensemble::set_shipped_map,
        )))
    }

    /// Let the reconfigured shipped ensemble `token` take the place of the
    /// builtin that implemented it, which stays the same command to Tcl.
    pub(crate) fn adopt_shipped_ensemble(&mut self, token: &Rc<crate::ensemble::EnsembleToken>) {
        let fqn = token.name();
        let (resolved, generation) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.resolve(GLOBAL, &fqn),
                namespaces.resolve_generation(GLOBAL, &fqn),
            )
        };
        if let (Some(Command::Builtin(_)), Some(generation)) = (resolved, generation) {
            // Generated code may no longer assume the builtin.
            self.registry_builtin_names.borrow_mut().remove(&generation);
            self.guarded_commands.borrow_mut().remove(&generation);
            self.invalidate_guard_domain(GuardDomain::CommandEnvironment);
            self.namespaces
                .borrow_mut()
                .replace_implementation(&fqn, Command::Ensemble(Rc::clone(token)));
        }
    }

    /// Where `ns` is the namespace of a shipped ensemble which a builtin stands
    /// in for, make the builtin the ensemble that goes with it.
    fn adopt_ensemble_of(&mut self, ns: NsId) {
        let namespace = self.namespaces.borrow().qualified_name(ns);
        let Some(name) = namespace.strip_prefix(b"::tcl") else {
            return;
        };
        let generation = self
            .registry_builtin_names
            .borrow()
            .iter()
            .find_map(|(generation, registered)| (registered == name).then_some(*generation));
        if let Some(token) = generation.and_then(|it| self.shipped_ensemble_token(it)) {
            self.adopt_shipped_ensemble(&token);
        }
    }

    /// Every alias command's name across the whole tree (`interp aliases`).
    pub(crate) fn alias_names(&self) -> Vec<Vec<u8>> {
        self.namespaces.borrow().alias_names()
    }

    /// The current namespace (the eval context) — for the `namespace` builtin.
    pub(crate) fn current_ns(&self) -> NsId {
        self.current_ns.get()
    }

    /// Run `f` with names resolved in the namespace `ns`.
    pub(crate) fn in_namespace<T>(&mut self, ns: NsId, f: impl FnOnce(&mut Self) -> T) -> T {
        let caller = self.current_ns.replace(ns);
        let result = f(self);
        self.current_ns.set(caller);
        result
    }

    /// Enter a **compiled activation** — the eval-loop activation a generated
    /// function or ABI dispatch stands in for.
    ///
    /// The eval loop's outermost-eval rule (`eval_script_mode`, depth 0) is what
    /// publishes an uncaught error's trace. Compiled code that dispatches a
    /// command without entering that loop
    /// therefore runs at depth 0, and any command that evaluates a body — `catch`
    /// above all — sees the rule fire *inside* its body, resetting the exception
    /// state before it can read `error_code()`. Holding an activation for the
    /// span of compiled work restores the invariant that interpreted Tcl always
    /// has: the enclosing activation is depth ≥ 1, so only the true outermost
    /// completion publishes.
    ///
    /// Returns `false` — with the interpreter's error set, and **no** activation
    /// entered, so the caller must not leave one — when the activation would
    /// exceed the native nesting bound. Pair every `true` with exactly one
    /// [`codegen_activation_leave`](Self::codegen_activation_leave).
    pub(crate) fn codegen_activation_enter(&mut self) -> bool {
        if NATIVE_EVAL_DEPTH_LIMIT.exceeded(self.eval_depth.get() + 1) {
            self.error(b"too many nested evaluations (infinite loop?)");
            return false;
        }
        self.eval_depth.set(self.eval_depth.get() + 1);
        true
    }

    /// Leave a compiled activation entered by
    /// [`codegen_activation_enter`](Self::codegen_activation_enter), applying the
    /// outermost-eval rule with `code` as the activation's completion.
    ///
    /// Like `eval_script_mode`, it publishes an uncaught error's trace to
    /// `::errorInfo` and `::errorCode` after decrementing the depth. The event
    /// queue delivers background errors at idle.
    pub(crate) fn codegen_activation_leave(&mut self, code: Code) {
        let depth = self.eval_depth.get().saturating_sub(1);
        self.eval_depth.set(depth);
        self.cancellation.borrow_mut().finish_evaluation(depth == 0);
        self.finish_outermost_eval(code);
    }

    /// Record the activation `Tcl_PushCallFrame` adds to the namespace token a
    /// new call frame runs in. Every frame counts — proc, `apply`, TclOO
    /// method, `namespace eval`/`inscope` — and a namespace deleted while the
    /// count is non-zero keeps its contents until the matching pop.
    pub(crate) fn enter_namespace_activation(&self, ns: NsId) {
        self.namespaces.borrow_mut().activation_enter(ns);
    }

    /// Give back the activation a popped frame held. When it was the last one
    /// holding a namespace whose deletion waited on it, the teardown runs here,
    /// exactly as C's `Tcl_PopCallFrame` calls `Tcl_DeleteNamespace` again —
    /// with the frame already gone and the caller's namespace current.
    pub(crate) fn leave_namespace_activation(&mut self, popped: Option<NsId>) {
        let Some(ns) = popped else { return };
        if self.namespaces.borrow_mut().activation_leave(ns) {
            self.delete_namespace_by_id(ns);
        }
    }

    /// Enter a generated procedure body using the ordinary Tcl variable frame.
    pub(crate) fn codegen_frame_push(&mut self) {
        let ns = self.current_ns.get();
        self.enter_namespace_activation(ns);
        self.frames.borrow_mut().push(ns);
    }

    /// Leave a generated procedure body and restore its caller's namespace.
    pub(crate) fn codegen_frame_pop(&mut self) {
        let popped = {
            let mut frames = self.frames.borrow_mut();
            let popped = frames.pop();
            self.current_ns.set(frames.frame_ns(frames.current_level()));
            popped
        };
        self.leave_namespace_activation(popped);
    }

    /// Associate an indexed generated local with its name-addressable Tcl cell.
    pub(crate) fn codegen_bind_slot(&self, slot: usize, name: &[u8]) {
        self.frames.borrow_mut().bind_compiled_slot(slot, name);
    }

    /// Resolve a generated local index to its Tcl-visible name.
    pub(crate) fn codegen_slot_name(&self, slot: usize) -> Option<Vec<u8>> {
        self.frames
            .borrow()
            .compiled_slot_name(slot)
            .map(<[u8]>::to_vec)
    }

    /// Whether any variable trace can observe accesses to `name` — the runtime
    /// half of a guarded `TraceBarrier`.
    ///
    /// The name is resolved to the same `(home, simple name)` identity trace
    /// *firing* uses, so this follows `upvar`/`global`/`variable` links to the
    /// target's traces and reports an array as traced when any of its elements
    /// is. It is deliberately conservative in that direction: a `true` may be
    /// broader than the exact access, but a `false` is a promise that nothing
    /// can observe the cell.
    pub(crate) fn var_is_traced(&self, name: &[u8]) -> bool {
        if !self.traces_may_observe(name) {
            return false;
        }
        let (base, _) = crate::frame::split_array_ref(name);
        let home = self.trace_identity(&base);
        self.native_trace_reaches(&home)
            || self
                .traces
                .borrow()
                .traces
                .iter()
                .any(|t| crate::cmd_trace::same_variable(t, &home.base, home.ns, home.level))
    }

    /// Traces that keep C Tcl from incrementing this cell inline: all traces
    /// in 8.4, and read and write traces in the Tcl 9 local immediate opcode.
    #[cfg(have_tommath)]
    pub(crate) fn incr_has_traces(&self, base: &[u8], elem: Option<&[u8]>, classic: bool) -> bool {
        if !self.traces_may_observe(base) {
            return false;
        }
        let home = self.trace_identity(base);
        let elem = elem.or(home.link_elem.as_deref());
        self.native_trace_reaches(&home)
            || self.traces.borrow().traces.iter().any(|trace| {
                crate::cmd_trace::same_variable(trace, &home.base, home.ns, home.level)
                    && (trace.elem.is_none() || trace.elem.as_deref() == elem)
                    && (classic
                        || trace
                            .ops
                            .iter()
                            .any(|op| matches!(op.as_slice(), b"read" | b"write")))
            })
    }

    /// [`var_is_traced`](Self::var_is_traced) for a compiled slot, answered from
    /// the cell's own cached bit when it is current for this interpreter's
    /// variable-trace epoch.
    pub(crate) fn codegen_slot_is_traced(&self, slot: usize) -> bool {
        let epoch = self.var_trace_epoch.get();
        if let Some(cached) = self.frames.borrow().compiled_slot_trace_flag(slot, epoch) {
            return cached;
        }
        let Some(name) = self.codegen_slot_name(slot) else {
            return false;
        };
        let traced = self.var_is_traced(&name);
        self.frames
            .borrow()
            .set_compiled_slot_trace_flag(slot, epoch, traced);
        traced
    }

    /// The value a generated local slot addresses, by the **O(1) cell path**.
    ///
    /// Taken only when nothing can observe the read differently from a plain
    /// cell load: the cell holds a scalar (not a link, which crosses tables and
    /// is the coordinator's walk), and no script has a variable trace. A running
    /// `vwait`'s trace is not for reads. `None` means "no fast path" — an unbound slot, an undefined or
    /// linked cell, or a traced interpreter — and the caller takes the name path,
    /// which owns the link walk, the trace firing, and the error text.
    pub(crate) fn codegen_slot_scalar(&self, slot: usize) -> Option<*mut TclObj> {
        if self.traces.borrow().has_script_var_trace() {
            return None;
        }
        match self.frames.borrow().compiled_slot_var(slot)? {
            crate::frame::Var::Scalar(value) => Some(*value),
            _ => None,
        }
    }

    /// The namespace tree (read) — for the `namespace` builtin's queries. The
    /// returned `Ref` must not be held across a call that mutably borrows the
    /// namespaces (it would panic); callers use it for a single query.
    pub(crate) fn namespaces(&self) -> std::cell::Ref<'_, Namespaces> {
        self.namespaces.borrow()
    }

    /// The namespace tree (mutable) — for the `namespace` builtin's mutations
    /// (`export`/`import`/`forget`/`path`).
    pub(crate) fn namespaces_mut(
        &self,
        event: NamespaceEvent,
    ) -> std::cell::RefMut<'_, Namespaces> {
        self.on_namespace_event(event);
        self.namespaces.borrow_mut()
    }

    /// Bootstrap the standard library like C's `Tcl_Init`: source
    /// `$tcl_library/init.tcl`. After this the
    /// pure-Tcl `unknown`/auto-load/`package` machinery is live, so
    /// `package require` works through `pkgIndex.tcl`/`tclIndex`.
    /// Set the predefined variables (`tcl_version`/`tcl_platform`/`env`/
    /// `argv`/…) that C installs in `Tcl_CreateInterp`, before `Tcl_Init`.
    pub(crate) fn set_startup_globals(&mut self) {
        let set = |i: &mut Interp, name: &[u8], val: &[u8]| {
            let o = new_string(val);
            if i.var_set(name, o).is_err() {
                drop_fresh(o);
            }
        };
        // `tcl_version`/`tcl_patchLevel` are NOT set here: C sets them in
        // `Tcl_CreateInterp`, and so does this runtime (see `Interp::new`).
        // Re-derived rather than re-literalled so a non-9.0
        // `set_runtime_version` is not silently overwritten by `Tcl_Init`.
        self.write_release_globals();
        set(self, b"::tcl_interactive", b"0");
        set(self, b"::argv", b"");
        set(self, b"::argv0", b"");
        set(self, b"::argc", b"0");
        self.rebootstrap_host_globals(true);
    }

    pub(crate) fn set_global_raw(&mut self, name: &[u8], value: &[u8]) {
        let object = new_string(value);
        if self.var_set_at(name, object, 0).is_err() {
            drop_fresh(object);
        }
    }

    fn set_global_element_raw(&mut self, name: &[u8], key: &[u8], value: &[u8]) {
        let object = new_string(value);
        if self.var_set_elem_at(name, key, object, 0).is_err() {
            drop_fresh(object);
        }
    }

    /// Replace the complete host-derived bootstrap surface without firing Tcl
    /// variable traces between its clear and install phases.
    fn rebootstrap_host_globals(&mut self, fresh: bool) {
        let snapshot =
            tcl_platform::bootstrap::snapshot(&*self.host(), "treewalk", env!("CARGO_PKG_VERSION"));
        if fresh && snapshot.prefers_latest_package() {
            self.packages.borrow_mut().prefer_latest();
        }
        self.disarm_env_trace();
        for name in tcl_platform::bootstrap::HOST_ARRAYS {
            self.var_unset_at(format!("::{name}").as_bytes(), 0);
        }
        for name in tcl_platform::bootstrap::HOST_PATH_GLOBALS {
            self.var_unset_at(format!("::{name}").as_bytes(), 0);
        }
        self.ensure_array(b"::tcl_platform")
            .expect("fresh tcl_platform array");
        self.ensure_array(b"::env").expect("fresh env array");
        self.set_global_raw(b"::tcl_library", snapshot.tcl_library().as_bytes());
        self.set_global_raw(b"::auto_path", b"");
        for (name, value) in snapshot.platform() {
            self.set_global_element_raw(b"::tcl_platform", name.as_bytes(), value.as_bytes());
        }
        for (name, value) in snapshot.environment() {
            self.set_global_element_raw(b"::env", name.as_bytes(), value.as_bytes());
        }
        self.write_release_user();
        // C's `TclSetupEnv` traces `env` in every interpreter it creates; a
        // safe one loses the array, and a confined one never reads the host.
        if !self.is_safe.get() && !self.stores_confined.get() {
            self.arm_env_trace();
        }
    }

    pub fn init_library(&mut self) -> Code {
        let lib = self.host().env().get("TCL_LIBRARY").unwrap_or_default();
        match self.init_library_from(lib) {
            Ok(code) => code,
            Err(_) => Code::Error,
        }
    }

    /// Source `init.tcl` from the directory `lib`. The error is taken before
    /// the script that raised it ends, for an interpreter that created this one.
    pub(crate) fn init_library_from(&mut self, lib: String) -> Result<Code, Box<ErrorTransfer>> {
        // init.tcl sets up unknown/auto-load/package and appends tcl_library
        // (and its parent) to auto_path.
        let init_path = format!("{lib}/init.tcl");
        let bytes = self
            .host()
            .filesystem()
            .and_then(|fs| fs.read(&init_path).ok());
        let Some(bytes) = bytes else {
            let mut m = b"can't find ".to_vec();
            m.extend_from_slice(init_path.as_bytes());
            m.extend_from_slice(b" (set TCL_LIBRARY)");
            self.error(&m);
            return Err(Box::new(self.error_transfer()));
        };
        let code = self.eval_sourced_boundary(
            ScriptSource::Bytes(&bytes),
            Owned::fresh(new_string(init_path.as_bytes())),
            self.source_evaluation(),
            |interp, code| match code {
                Code::Error => Err(Box::new(interp.error_transfer())),
                code => Ok(code),
            },
        )?;
        *self.initialised_library.borrow_mut() = Some(lib);
        Ok(code)
    }

    /// Record `return -level L -code C` state (set by the `return` command).
    pub(crate) fn set_return_state(&mut self, level: usize, code: Code) {
        self.return_level.set(level);
        self.return_code.set(code);
    }

    /// Replace the arbitrary option pairs carried by the current `return`.
    pub(crate) fn set_return_options(&self, options: Vec<(Vec<u8>, Vec<u8>)>) {
        *self.return_options.borrow_mut() = options;
    }

    /// Snapshot the current `return`'s non-control option pairs.
    pub(crate) fn pending_return_options(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.return_options.borrow().clone()
    }

    /// Move the active completion's carried option pairs out of the
    /// interpreter. SaveInterpState-style callbacks use this to run with a
    /// fresh completion and restore the caller's pairs when the callback's
    /// completion is ignored.
    fn take_return_options(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        std::mem::take(&mut *self.return_options.borrow_mut())
    }

    /// Restore a previously saved carried-options set.
    fn restore_return_options(&self, options: Vec<(Vec<u8>, Vec<u8>)>) {
        *self.return_options.borrow_mut() = options;
    }

    fn save_trace_completion(&self) -> TraceCompletionState {
        TraceCompletionState {
            exception: self.exc.borrow().clone(),
            error_stack: self.error_stack.borrow().clone(),
            error_line: self.error_line.get(),
            return_code: self.return_code.get(),
            return_level: self.return_level.get(),
            return_options: self.take_return_options(),
        }
    }

    fn restore_trace_completion(&self, state: TraceCompletionState) {
        *self.exc.borrow_mut() = state.exception;
        *self.error_stack.borrow_mut() = state.error_stack;
        self.error_line.set(state.error_line);
        self.return_code.set(state.return_code);
        self.return_level.set(state.return_level);
        self.restore_return_options(state.return_options);
    }

    /// Begin an evaluation/completion boundary with no carried options.
    pub(crate) fn clear_return_options(&self) {
        self.return_options.borrow_mut().clear();
    }

    /// Enter a control-command body under the shared completion-option policy.
    pub(crate) fn begin_control_options(
        &self,
        policy: tcl_runtime_api::completion_options::ControlOptionPolicy,
    ) {
        if policy.begins_fresh() {
            self.clear_return_options();
        }
    }

    /// Settle a control command's successful completion under the shared policy.
    pub(crate) fn settle_control_options(
        &self,
        policy: tcl_runtime_api::completion_options::ControlOptionPolicy,
        code: Code,
    ) {
        if code == Code::Ok && policy.settles_success() {
            self.clear_return_options();
        }
    }

    /// The pending `return` `-code`/`-level` (the options a body that completed
    /// via `return` would propagate) — for `catch`/`try`'s options dict and TIP
    /// 329 `-during` chaining.
    pub(crate) fn pending_return_code(&self) -> Code {
        self.return_code.get()
    }

    pub(crate) fn pending_return_level(&self) -> usize {
        self.return_level.get()
    }

    /// Apply a procedure/source **return boundary** to a body completion code
    /// (`TclUpdateReturnInfo`): a `Code::Return` decrements the pending
    /// `-level`; when it reaches 0 the boundary completes with the pending
    /// `-code` (so `return` → Ok, `return -code error` → Error). Other codes
    /// pass through.
    fn settle_return(&mut self, code: Code) -> Code {
        if code != Code::Return {
            return code;
        }
        self.return_level
            .set(self.return_level.get().saturating_sub(1));
        if self.return_level.get() == 0 {
            let c = self.return_code.get();
            self.return_code.set(Code::Ok);
            c
        } else {
            Code::Return
        }
    }

    /// Evaluate one source boundary, projecting its completion before an
    /// outermost error is published and its live return-options state reset.
    fn eval_sourced_boundary<T>(
        &mut self,
        script: ScriptSource<'_>,
        filename: Owned,
        evaluation: CommandEvaluation,
        project: impl FnOnce(&mut Self, Code) -> T,
    ) -> T {
        self.clear_return_options();
        let name = obj_bytes(filename.as_ptr());
        let previous_filename = self.script_filename.replace(Some(filename));
        // A `source`d file is its own `info frame` level: `type source` + the
        // file path, inheriting the enclosing proc/level. Its commands are
        // numbered by the file's own lines (base 0, the file *is* the script).
        let mut frame = self.inherited_cmd_frame();
        frame.kind = FrameKind::Source;
        frame.file = Some(
            self.normalised_script_filename()
                .unwrap_or_else(|| Rc::from(name.as_slice())),
        );
        frame.place = ScriptPlace::default();
        self.next_evaluation.set(Some(evaluation));
        let code = self.eval_framed_unpublished(script, frame);
        self.script_filename.replace(previous_filename);
        // An error a `return` settles to names no file, as C's `else if`.
        let raised = code == Code::Error;
        let code = self.settle_return(code);
        if raised {
            self.append_frame_line(&tcl_cmd_core::error::file_frame_text(
                &name,
                self.runtime_version(),
            ));
            self.clear_error_logged();
        }
        let projected = project(self, code);
        self.finish_outermost_eval(code);
        projected
    }

    /// `source`: evaluate `script` as a sourced file named `name` (`info script`).
    /// A top-level `return` ends the file (the
    /// return boundary maps `return` → Ok); other codes propagate.
    ///
    /// Each command is compiled, as the `source` command's script is, but
    /// where the release evaluates a sourced file directly (8.4's
    /// `Tcl_EvalFile`).
    pub fn eval_sourced(&mut self, script: &[u8], name: &[u8]) -> Code {
        self.eval_sourced_input(ScriptSource::Bytes(script), Owned::fresh(new_string(name)))
    }

    pub(crate) fn eval_sourced_obj(&mut self, script: &[u8], filename: Owned) -> Code {
        self.eval_sourced_input(ScriptSource::Bytes(script), filename)
    }

    pub(crate) fn eval_sourced_utf8(&mut self, script: &str, filename: Owned) -> Code {
        self.eval_sourced_input(ScriptSource::Utf8(script), filename)
    }

    fn eval_sourced_input(&mut self, script: ScriptSource<'_>, filename: Owned) -> Code {
        self.eval_sourced_boundary(script, filename, self.source_evaluation(), |_, code| code)
    }

    /// How the release evaluates the commands of a sourced file.
    fn source_evaluation(&self) -> CommandEvaluation {
        if tcl_registry::release_compilation::evaluates_script_directly(
            self.runtime_version(),
            "source",
            1,
        ) {
            CommandEvaluation::Direct
        } else {
            CommandEvaluation::Compiled
        }
    }

    /// Run `f`, whose script loop evaluates the script the command `command`
    /// runs from `script_words` words, evaluating that script's commands
    /// directly where the release does
    /// (`tcl_registry::release_compilation::evaluates_script_directly`).
    pub(crate) fn with_script_evaluation<T>(
        &mut self,
        command: &str,
        script_words: usize,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let direct = tcl_registry::release_compilation::evaluates_script_directly(
            self.runtime_version(),
            command,
            script_words,
        );
        if direct {
            self.next_evaluation.set(Some(CommandEvaluation::Direct));
        }
        let result = f(self);
        if direct {
            self.next_evaluation.set(None);
        }
        result
    }

    /// The script file `tclsh` is given, named `name`, and its owned,
    /// byte-preserving completion: its commands are evaluated directly with no
    /// command active, so a completion leaving one is settled as C settles one
    /// at `numLevels == 0` and an error is logged against the command, before
    /// the file's own frame is added.
    pub fn eval_script_file_completion(
        &mut self,
        script: &[u8],
        name: &[u8],
    ) -> tcl_runtime_api::ScriptCompletion {
        let text = tcl_cmd_core::channel::decode_source_text(
            script,
            &String::from_utf8_lossy(name),
            self.runtime_version(),
            self.system_encoding(),
            None,
        );
        let text = match text {
            Ok(text) => text,
            Err(error) => {
                let code = self.report_cmd_error(error);
                return crate::completion::capture_bytes(self, code);
            }
        };
        self.next_top_level_file.set(true);
        self.eval_sourced_boundary(
            ScriptSource::Bytes(text.as_bytes()),
            Owned::fresh(new_string(name)),
            CommandEvaluation::Direct,
            crate::completion::capture_bytes,
        )
    }

    /// Evaluate a sourced script and return its owned, byte-preserving
    /// completion.
    ///
    /// The source return boundary is settled before the snapshot. An uncaught
    /// error is published to Tcl's globals only after its live options,
    /// including `-during`, have been captured. Each command is evaluated
    /// directly.
    pub fn eval_sourced_completion(
        &mut self,
        script: &[u8],
        name: &[u8],
    ) -> tcl_runtime_api::ScriptCompletion {
        self.eval_sourced_boundary(
            ScriptSource::Bytes(script),
            Owned::fresh(new_string(name)),
            CommandEvaluation::Direct,
            crate::completion::capture_bytes,
        )
    }

    /// The retained filename object for `info script`.
    pub(crate) fn current_script(&self) -> Option<*mut TclObj> {
        self.script_filename.borrow().as_ref().map(Owned::as_ptr)
    }

    /// Normalise the retained filename for a source frame.
    fn normalised_script_filename(&self) -> Option<Rc<[u8]>> {
        self.normalise_filename(self.current_script()?)
    }

    /// Convert the original filename object to a path while keeping its spelling.
    pub(crate) fn normalise_filename(&self, filename: *mut TclObj) -> Option<Rc<[u8]>> {
        let release = self.runtime_version();
        let host = self.host();
        if let Some(path) = obj::normalised_path(filename)
            .and_then(|path| path.bytes_if_current(release, host.env()))
        {
            return Some(path);
        }
        let name = obj_bytes(filename);
        let path =
            tcl_cmd_core::path::NormalisedPath::new(&name, release, host.env(), host.filesystem())
                .ok()?;
        let bytes = Rc::clone(path.bytes());
        obj::set_normalised_path(filename, path);
        Some(bytes)
    }

    /// Replace the object returned by `info script`.
    pub(crate) fn set_current_script(&self, filename: Owned) {
        self.script_filename.replace(Some(filename));
    }

    /// Evaluate a TclOO definition body. With an `origin` in a
    /// file (the body was defined while sourcing one) it runs in a `type source`
    /// frame, so its commands — and the method bodies they define — report
    /// file-absolute `info frame` lines (TIP 280). Otherwise it is a plain
    /// evaluation with lines of its own.
    pub(crate) fn eval_def_body(&mut self, body: &[u8], origin: Option<ScriptOrigin>) -> Code {
        self.clear_return_options();
        let mut frame = self.inherited_cmd_frame();
        frame.oo = None;
        frame.proc = None;
        frame.omit_level = false;
        {
            let frames = self.frames.borrow();
            frame.level = frames.current_level();
            frame.frame_index = frames.current_frame_index();
        }
        self.eval_framed(body, frame.at(origin.unwrap_or_default()))
    }

    /// `uplevel`: evaluate `script` in the variable scope **and** namespace of
    /// frame `target_level` (restore caller ns + frame depth
    /// together), then restore. Transparent — the body's completion
    /// code (incl. `return`) propagates unchanged.
    pub(crate) fn eval_uplevel(&mut self, target_level: usize, script: &[u8]) -> Code {
        let code = self.eval_uplevel_unpublished(target_level, script);
        self.finish_outermost_eval(code);
        code
    }

    /// Evaluate an event callback's script, which 8.4 evaluates directly, and
    /// leave its trace for the caller to report. With nothing else running in
    /// the interpreter its completion is settled as C settles one at
    /// `numLevels == 0`, an unexpected code logging the command 8.4 ran or the
    /// whole compiled script.
    pub(crate) fn eval_event_script(&mut self, script: &[u8]) -> Code {
        let direct = !self.runtime_version().has_return_options_dictionary();
        let outermost = self.eval_depth.get() == 0;
        self.end_error_episode();
        if direct {
            self.next_evaluation.set(Some(CommandEvaluation::Direct));
            self.next_top_level_file.set(outermost);
        }
        let code = self.eval_uplevel_unpublished(0, script);
        if direct || !outermost {
            if code != Code::Error {
                self.error_line.set(1);
            }
            return code;
        }
        match self.settle_return(code) {
            settled @ (Code::Ok | Code::Error) => settled,
            unexpected => {
                let (message, error_code) = self.unexpected_result(unexpected);
                self.error_line.set(1);
                let code = self.error_with_code(&message, &error_code);
                self.log_command_bytes(1, script);
                code
            }
        }
    }

    fn eval_uplevel_unpublished(&mut self, target_level: usize, script: &[u8]) -> Code {
        self.clear_return_options();
        let prev_level = self.frames.borrow_mut().set_active_level(target_level);
        let prev_ns = self.current_ns.get();
        self.current_ns
            .set(self.frames.borrow().frame_ns(target_level));
        // The `uplevel` body is a fresh dynamically-evaluated script: `type
        // eval`, **no** file, body-relative lines (base 0) — but it keeps the
        // invoking proc's name and runs at the target call level (with no
        // `level` key, the redirected scope). Matches tclsh, where `uplevel`'s
        // body is not inlined into the proc bytecode.
        let origin = ScriptOrigin::relative(self.folded_literals.get(script));
        let frame = self.uplevel_frame(target_level).at(origin);
        let code = self.eval_framed_unpublished(ScriptSource::Bytes(script), frame);
        self.frames.borrow_mut().set_active_level(prev_level);
        self.current_ns.set(prev_ns);
        code
    }

    /// `namespace eval name body`: switch the current namespace to `name`
    /// (creating it, relative to the current ns unless `::`-anchored), evaluate
    /// `body` there, then restore. The current-ns switch is what makes commands
    /// defined in `body` land in the right table.
    pub(crate) fn ns_eval(&mut self, name: &[u8], body: &[u8], call: &[*mut TclObj]) -> Code {
        self.ns_eval_framed(name, body, None, None, Some(("eval", call)))
    }

    /// [`Self::ns_eval`] for `namespace inscope`, whose error frame names it.
    /// `script` is its sole argument, if it has one.
    pub(crate) fn ns_inscope(
        &mut self,
        name: &[u8],
        body: &[u8],
        script: Option<*mut TclObj>,
        call: &[*mut TclObj],
    ) -> Code {
        let folds = script.and_then(|script| self.value_folds(script));
        let origin = Some(ScriptOrigin::relative(folds));
        self.ns_eval_framed(name, body, origin, None, Some(("inscope", call)))
    }

    /// `namespace eval`-style body evaluation in `name` for callers that supply
    /// their *own* errorInfo frame (the TclOO `eval`/`my eval` method, which logs
    /// `(in "my eval" script line N)` instead of the `namespace eval` frame).
    pub(crate) fn ns_eval_no_frame(&mut self, name: &[u8], body: &[u8]) -> Code {
        self.ns_eval_framed(name, body, None, None, None)
    }

    /// `namespace eval` of a single body **object** — like
    /// [`ns_eval`](Self::ns_eval), but a literal obj with a recorded TIP 280
    /// source location runs as `type source` at its file+line (so a `proc`/
    /// command defined inside `namespace eval { … }` reports file-absolute
    /// `info frame` lines), rather than the dynamic `type eval`.
    pub(crate) fn ns_eval_obj(
        &mut self,
        name: &[u8],
        obj: *mut TclObj,
        call: &[*mut TclObj],
    ) -> Code {
        let origin = self.script_origin(obj);
        let bytes = obj_bytes(obj);
        let list = crate::list::is_pure_list(obj).then_some(obj);
        self.ns_eval_framed(name, &bytes, origin, list, Some(("eval", call)))
    }

    /// Shared `namespace eval` core: enter `name`, push a namespace var-scope
    /// frame *and* a `CmdFrame` for the body (C's `namespace eval` is its own
    /// `info frame` level — depth and `info level` both advance — with `proc`
    /// cleared and `level` reported relative to the new scope). `origin` is the
    /// body's TIP 280 location when it is a located literal (`type source`),
    /// else `None` (`type eval`). A `list` body is that canonical list, one
    /// command dispatched directly (`TclEvalObjEx`).
    fn ns_eval_framed(
        &mut self,
        name: &[u8],
        body: &[u8],
        origin: Option<ScriptOrigin>,
        list: Option<*mut TclObj>,
        invoked: Option<(&'static str, &[*mut TclObj])>,
    ) -> Code {
        self.clear_return_options();
        let dying_name = {
            let namespaces = self.namespaces.borrow();
            namespaces
                .dying_namespace(self.current_ns.get(), name)
                .filter(|&id| !namespaces.is_unlinked(id))
                .map(|id| namespaces.qualified_name(id))
        };
        if let Some(dying_name) = dying_name {
            let mut message = b"can't create namespace \"".to_vec();
            message.extend_from_slice(&dying_name);
            message.extend_from_slice(b"\": already exists");
            return self.set_error(&message);
        }
        if self
            .namespaces
            .borrow()
            .find_namespace(self.current_ns.get(), name)
            .is_none()
        {
            self.on_namespace_event(NamespaceEvent::Created);
        }
        let target = self
            .namespaces
            .borrow_mut()
            .ensure_namespace(self.current_ns.get(), name);
        self.with_namespace_frame(target, |interp| {
            if let Some((_, call)) = invoked {
                interp
                    .frames
                    .borrow_mut()
                    .set_words(call.iter().map(|&word| Owned::share(word)).collect());
            }
            let (ns_level, ns_index) = {
                let f = interp.frames.borrow();
                (f.current_level(), f.current_frame_index())
            };
            let frame = CmdFrame {
                level: ns_level,
                frame_index: ns_index,
                ..CmdFrame::root()
            }
            .at(origin.unwrap_or_default());
            // 8.4 compiles the text of a list here.
            let list = list.filter(|_| interp.runtime_version() >= tcl_dialect::TclVersion::V8_5);
            let code = match list {
                Some(list) => interp.dispatch_list_obj(list, frame),
                None => interp.eval_framed(body, frame),
            };
            if let (Code::Error, Some((command, _))) = (code, invoked) {
                // `(in namespace eval "::ns" script line N)` — the body's own frame.
                let fqn = interp.namespaces.borrow().qualified_name(target);
                interp.append_namespace_eval_frame(command, &fqn);
            }
            code
        })
    }

    /// Enter a non-procedure variable frame for an existing namespace token.
    pub(crate) fn with_namespace_frame<R>(
        &mut self,
        target: NsId,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let saved = self.current_ns.get();
        self.current_ns.set(target);
        self.enter_namespace_activation(target);
        self.frames.borrow_mut().push_namespace(target);
        let result = body(self);
        let popped = self.frames.borrow_mut().pop();
        self.current_ns.set(saved);
        self.leave_namespace_activation(popped);
        result
    }

    /// Evaluate a procedure or lambda body, which the release compiles as one
    /// unit making its own locals ([`InterpState::proc_body`]).
    fn eval_proc_body(&mut self, body: &[u8], frame: CmdFrame) -> Code {
        self.next_proc_body.set(true);
        self.eval_framed(body, frame)
    }

    /// Whether the active variable frame is a proc call frame (vs. global /
    /// `namespace eval` scope).
    pub(crate) fn in_proc(&self) -> bool {
        self.frames.borrow().in_proc()
    }

    /// Record the code an `exit` requested. See [`InterpState::exit_code`].
    pub(crate) fn set_exit(&self, code: i32) {
        self.exit_code.set(Some(code));
    }

    /// Whether an `exit` is pending — the unwinding completion propagates
    /// uncatchably (C Tcl's `Tcl_Exit`), so `catch` re-propagates while it holds.
    #[must_use]
    pub fn exit_pending(&self) -> bool {
        self.exit_code.get().is_some()
    }

    /// Take the pending `exit` code, if any. An embedder calls this after an
    /// eval to learn a script asked to exit (and with what code); the runtime
    /// itself never terminates the process.
    pub fn take_exit(&self) -> Option<i32> {
        self.exit_code.take()
    }

    // variables (the var resolver; `crate::vars`)
    //
    // Every variable op routes through the one classification + link walk
    // (frame-local vs namespace, qualified vs not), instead of the old flat
    // per-frame table. The `name` here is the array *base* (callers split
    // `a(k)` via `split_array_ref` first), so `::ns::base` qualifies correctly.

    /// `set name` — borrowed value (the table keeps its +1), or `None`.
    pub(crate) fn var_get(&self, name: &[u8]) -> Option<*mut TclObj> {
        crate::vars::get(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    // frame-addressed access (the `VarStore` `FrameId`-honouring path)
    //
    // Resolve `name` as if `level` were the active frame. Used only for a
    // non-active `FrameId`; the active frame keeps the by-name accessors above.

    /// Frame-addressed [`var_get`](Self::var_get).
    pub(crate) fn var_get_at(&self, name: &[u8], level: usize) -> Option<*mut TclObj> {
        crate::vars::get_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            name,
            level,
        )
    }

    /// Frame-addressed `set name(key)`. The base and element stay separate at
    /// the variable-store boundary, avoiding an ambiguous reconstructed name.
    pub(crate) fn var_get_elem_at(
        &self,
        name: &[u8],
        key: &[u8],
        level: usize,
    ) -> Option<*mut TclObj> {
        crate::vars::get_elem_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            name,
            key,
            level,
        )
    }

    /// Frame-addressed [`var_set`](Self::var_set) — the cell takes a **+1**.
    pub(crate) fn var_set_at(
        &mut self,
        name: &[u8],
        obj: *mut TclObj,
        level: usize,
    ) -> Result<(), VarError> {
        if self.store_escapes_at(name, level) {
            return Err(VarError::Confined);
        }
        crate::vars::set_at(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            name,
            obj,
            level,
        )
    }

    /// Frame-addressed `set name(key) value`. The table takes its +1 on `obj`.
    pub(crate) fn var_set_elem_at(
        &mut self,
        name: &[u8],
        key: &[u8],
        obj: *mut TclObj,
        level: usize,
    ) -> Result<(), VarError> {
        if self.store_escapes_at(name, level) {
            return Err(VarError::Confined);
        }
        crate::vars::set_elem_at(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            name,
            key,
            obj,
            level,
        )
    }

    /// Frame-addressed [`var_unset`](Self::var_unset).
    pub(crate) fn var_unset_at(&mut self, name: &[u8], level: usize) -> bool {
        crate::vars::unset_at(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            name,
            level,
            self.runtime_version().traces_recover_linked_array_element(),
        )
    }

    /// Frame-addressed `unset name(key)`.
    pub(crate) fn var_unset_elem_at(&mut self, name: &[u8], key: &[u8], level: usize) -> bool {
        crate::vars::unset_elem_at(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            name,
            key,
            level,
        )
    }

    /// Frame-addressed [`var_exists`](Self::var_exists).
    pub(crate) fn var_exists_at(&self, name: &[u8], level: usize) -> bool {
        crate::vars::exists_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            name,
            level,
        )
    }

    /// `set name(key)` — borrowed.
    pub(crate) fn var_get_elem(&self, name: &[u8], key: &[u8]) -> Option<*mut TclObj> {
        crate::vars::get_elem(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
            key,
        )
    }

    /// `set name value` — the cell takes a **+1** on `obj`.
    pub(crate) fn var_set(&mut self, name: &[u8], obj: *mut TclObj) -> Result<(), VarError> {
        if self.store_escapes(name) {
            return Err(VarError::Confined);
        }
        crate::vars::set(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            obj,
        )?;
        if self.traces_may_observe(name) {
            let (base, elem) = crate::frame::split_array_ref(name);
            if self.fire_store_trace(&base, elem.as_deref(), obj) {
                // A write trace errored: the value is set, but the command
                // fails (C's TclObjCallVarTraces). `var_error` wraps the
                // message from `pending_err` as `can't set "name": <msg>`.
                return Err(VarError::TraceError);
            }
        }
        Ok(())
    }

    /// Fire a store's write traces. The command that stored `obj` may still use
    /// it, so if they leave it without an owner, it lives until that command
    /// ends.
    fn fire_store_trace(&mut self, base: &[u8], elem: Option<&[u8]>, obj: *mut TclObj) -> bool {
        let held = obj::Owned::share(obj);
        let errored = self.fire_var_trace(base, elem, b"write");
        if held.is_sole() {
            self.replaced_values.borrow_mut().push(held);
        }
        errored
    }

    /// Store into the variable a command's argument names, an element where
    /// it is spelled `name(key)`.
    pub(crate) fn var_set_named(&mut self, name: &[u8], obj: *mut TclObj) -> Result<(), VarError> {
        match crate::frame::split_array_ref(name) {
            (base, Some(key)) => self.var_set_elem(&base, &key, obj),
            (base, None) => self.var_set(&base, obj),
        }
    }

    /// `set name(key) value`.
    pub(crate) fn var_set_elem(
        &mut self,
        name: &[u8],
        key: &[u8],
        obj: *mut TclObj,
    ) -> Result<(), VarError> {
        if self.store_escapes(name) {
            return Err(VarError::Confined);
        }
        crate::vars::set_elem(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            key,
            obj,
        )?;
        if self.traces_may_observe(name) && self.fire_store_trace(name, Some(key), obj) {
            return Err(VarError::TraceError);
        }
        Ok(())
    }

    /// Store `obj` into the `(base, elem)` variable and, on success, publish it
    /// as the interp result — while holding a **protective reference** across the
    /// store. `var_set`/`var_set_elem` fire the write trace, and a trace that
    /// `unset`s the variable drops the store's reference; for a *fresh* `obj`
    /// (the value `lappend`/`append` just built) that was the only reference, so
    /// without this bracket the object is freed mid-command and the following
    /// `set_result` reads freed memory — a use-after-free that a write-traced
    /// `lappend`/`append` hits (append-7.x, var-traces). On a store error the
    /// bracket releases the reference (freeing a fresh `obj`, as the old
    /// `drop_fresh` did) and the error is returned for the caller to render.
    pub(crate) fn store_var_result(
        &mut self,
        base: &[u8],
        elem: Option<&[u8]>,
        obj: *mut TclObj,
    ) -> Result<(), VarError> {
        // SAFETY: `obj` is a live object the caller just built or read; the
        // increment/decrement bracket keeps it alive across the trace firing.
        unsafe { obj::incr_ref_count(obj) };
        let stored = match elem {
            Some(k) => self.var_set_elem(base, k, obj),
            None => self.var_set(base, obj),
        };
        if stored.is_ok() {
            // The result is the variable's value *after* the write trace ran, not
            // necessarily the value we stored: a trace may have rewritten the
            // variable (C returns the new value) or unset it (C returns empty).
            // `var_get*` are trace-free store reads, so this fires no read trace.
            let final_val = match elem {
                Some(k) => self.var_get_elem(base, k),
                None => self.var_get(base),
            };
            match final_val {
                Some(v) => self.set_result(v),
                None => self.set_result_bytes(b""),
            }
        }
        // SAFETY: balances the protective increment above (the store retained its
        // own reference on success; `set_result` retained the result's).
        unsafe { obj::decr_ref_count(obj) };
        stored
    }

    /// Flag the scalar `name` `const` (the `const` command, after its value is
    /// stored and its write traces have fired).
    pub(crate) fn mark_constant(&self, name: &[u8]) {
        crate::vars::mark_constant(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
        );
    }

    /// `Some(error)` — `can't set "name": variable is a constant` — when the
    /// (possibly `arr(idx)`) `name` targets a `const` scalar; `None` otherwise.
    /// The read-modify-write commands (`lappend`/`dict set`/`regsub`/`gets`)
    /// call this before mutating, since their in-place value update would
    /// otherwise bypass the store-time constant check.
    pub(crate) fn const_write_check(&mut self, name: &[u8]) -> Option<Code> {
        let (base, elem) = crate::frame::split_array_ref(name);
        if self.store_escapes(&base) {
            return Some(self.confined_store_error(name));
        }
        if elem.is_none() && self.is_constant(&base) {
            let mut m = b"can't set \"".to_vec();
            m.extend_from_slice(name);
            m.extend_from_slice(b"\": variable is a constant");
            return Some(self.set_error(&m));
        }
        None
    }

    /// Confine every later store to the running procedure's own frame, and
    /// remove the globals the host seeded (`::env`, `::tcl_platform` and the
    /// library paths), so an evaluation reads nothing of the machine it runs
    /// on and leaves nothing behind for the next one to read.
    ///
    /// A store, an array's creation and an unset are refused, as a Tcl error
    /// raised before anything is written or removed, when they would land
    /// anywhere else: at the global level, in a namespace (a qualified name,
    /// `variable`, `namespace eval`), in another frame (`uplevel`), or through
    /// a link a local holds to a variable outside the frame (`global`,
    /// `upvar`). So is a draw from the `rand()` generator,
    /// whose seed every evaluation shares. Reads are unaffected, and an error
    /// is not published to `::errorInfo` and `::errorCode`, which are globals.
    pub fn confine_stores(&mut self) {
        self.stores_confined.set(true);
        self.disarm_env_trace();
        for name in tcl_platform::bootstrap::HOST_ARRAYS
            .iter()
            .chain(tcl_platform::bootstrap::HOST_PATH_GLOBALS)
        {
            self.var_unset_at(format!("::{name}").as_bytes(), 0);
        }
    }

    /// Whether stores are confined ([`Self::confine_stores`]).
    #[must_use]
    pub fn stores_confined(&self) -> bool {
        self.stores_confined.get()
    }

    /// Whether a store to `name` from the current frame must be refused:
    /// stores are confined and it would land outside the running procedure's
    /// own frame.
    pub(crate) fn store_escapes(&self, name: &[u8]) -> bool {
        self.stores_confined.get()
            && !crate::vars::lands_in_own_frame(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                self.current_ns.get(),
                name,
            )
    }

    /// [`Self::store_escapes`] for a store resolved as if `level` were active.
    pub(crate) fn store_escapes_at(&self, name: &[u8], level: usize) -> bool {
        self.stores_confined.get()
            && !crate::vars::lands_in_own_frame_at(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                name,
                level,
            )
    }

    /// The error a confined store to `name` is refused with — the bytecode
    /// VM's words and code.
    pub(crate) fn confined_store_error(&mut self, name: &[u8]) -> Code {
        let mut message = b"can't set \"".to_vec();
        message.extend_from_slice(name);
        message.extend_from_slice(b"\": stores are confined to the activation");
        self.error_with_code(&message, b"TCL WRITE VARNAME")
    }

    /// The error a confined unset of `name` is refused with — the bytecode
    /// VM's words and code.
    pub(crate) fn confined_unset_error(&mut self, name: &[u8]) -> Code {
        let mut message = b"can't unset \"".to_vec();
        message.extend_from_slice(name);
        message.extend_from_slice(b"\": stores are confined to the activation");
        self.error_with_code(&message, b"TCL UNSET VARNAME")
    }

    /// The error a draw from the `rand()` generator is refused with while
    /// stores are confined, or `None` when they are not. The math functions
    /// need the numeric tower, so without it there is no generator to refuse.
    #[cfg(have_tommath)]
    pub(crate) fn confined_generator_error(&mut self, function: &[u8]) -> Option<Code> {
        if !self.stores_confined.get() {
            return None;
        }
        let mut message = b"can't call \"".to_vec();
        message.extend_from_slice(function);
        message.extend_from_slice(
            b"\": stores are confined to the activation and the generator's seed is not",
        );
        Some(self.error(&message))
    }

    /// Delete every command, in every namespace, whose unrooted name (`set`,
    /// `tcl::mathfunc::abs`) `keep` refuses: the whitelist an engine confines
    /// a body to. A command `keep` names keeps its own binding; nothing is
    /// renamed or replaced.
    pub fn retain_commands(&mut self, keep: &dyn Fn(&str) -> bool) {
        let mut refused: Vec<Vec<u8>> = Vec::new();
        {
            let namespaces = self.namespaces.borrow();
            let mut pending = vec![crate::namespace::GLOBAL];
            while let Some(ns) = pending.pop() {
                let qualified = namespaces.qualified_name(ns);
                let mut prefix = qualified.clone();
                if qualified != b"::" {
                    prefix.extend_from_slice(b"::");
                }
                for name in namespaces.command_names(ns) {
                    let mut full = prefix.clone();
                    full.extend_from_slice(name);
                    if !keep(&String::from_utf8_lossy(&full[2..])) {
                        refused.push(full);
                    }
                }
                pending.extend(namespaces.children(ns));
            }
        }
        for name in refused {
            self.delete_command(&name);
        }
    }

    /// Whether `name` resolves to a `const` scalar.
    pub(crate) fn is_constant(&self, name: &[u8]) -> bool {
        crate::vars::is_constant(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    /// Whether `name`, resolved as if `level` were active, is a `const` cell.
    pub(crate) fn is_constant_at(&self, name: &[u8], level: usize) -> bool {
        crate::vars::is_constant_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            name,
            level,
        )
    }

    /// `array default set arrayName value` — set the array's TIP 508 default
    /// (creating an empty array if needed). `Err` if the name is a scalar / its
    /// namespace is missing.
    pub(crate) fn set_array_default(
        &mut self,
        name: &[u8],
        obj: *mut TclObj,
    ) -> Result<(), VarError> {
        crate::vars::set_array_default(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            obj,
        )
    }

    /// Whether the namespace a variable of this name would live in exists.
    pub(crate) fn parent_namespace_exists(&self, name: &[u8]) -> bool {
        crate::vars::parent_namespace_exists(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    /// Ensure `name` is an array (creating an empty one if unset) — backs
    /// `array set name {}` with an empty value list. A scalar `name` errors.
    pub(crate) fn ensure_array(&self, name: &[u8]) -> Result<(), VarError> {
        crate::vars::ensure_array(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
        )
    }

    /// Materialise an unset variable cell for `trace add variable` without
    /// firing write traces or making `info exists` true.
    pub(crate) fn ensure_trace_variable(&self, name: &[u8]) -> Result<(), VarError> {
        crate::vars::ensure_undefined(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
        )
    }

    pub(crate) fn ensure_traced_array_element(
        &self,
        name: &[u8],
        key: &[u8],
    ) -> Result<(), VarError> {
        crate::vars::ensure_traced_array_element(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            key,
        )
    }

    /// Whether a link under another name reaches the variable at `home`.
    pub(crate) fn links_rename(&self, home: &crate::vars::TraceHome) -> bool {
        crate::vars::links_rename(&self.frames.borrow(), &self.namespaces.borrow(), home)
    }

    pub(crate) fn discard_trace_binding(&self, name: &[u8]) {
        crate::vars::discard_trace_binding(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
        );
    }

    /// The array's TIP 508 default value (borrowed), or `None`.
    pub(crate) fn array_default(&self, name: &[u8]) -> Option<*mut TclObj> {
        crate::vars::array_default(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    /// `array default unset arrayName` — drop the array's default value.
    pub(crate) fn unset_array_default(&mut self, name: &[u8]) {
        crate::vars::unset_array_default(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
        );
    }

    /// The `(home namespace, home frame level, simple name)` identity a variable
    /// trace on `base` belongs to.
    ///
    /// Registration and firing both key on this, so every spelling that
    /// resolves to the one cell shares one trace list — including an `upvar`
    /// alias, whose level can only be read off the *resolved* place. C gets
    /// this for free: there the alias and its target are the same `Var`, and
    /// the trace list hangs off that `Var`.
    pub(crate) fn trace_identity(&self, base: &[u8]) -> crate::vars::TraceHome {
        crate::vars::trace_home(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            base,
        )
    }

    /// Whether this release recovers an array element from the resolved `Var`
    /// when the access spelling names none — the release axis itself lives in
    /// `tcl-dialect`, beside `namespace_var_global_fallback`. The two visible
    /// consequences are pinned in `tests/trace_semantics.rs`:
    ///
    /// - `upvar #0 a(k) e; set e 5` fires the array's traces *and* the
    ///   element's with `name2 = k` at 9.0; at 8.6 only the element's own, with
    ///   `name2 = k` too; before, with an empty `name2`.
    /// - `unset a(k)` reports `name1 = a(k)` at 9.0 (the recovered `part2`
    ///   stops `TclCallVarTraces` re-splitting the name) and `name1 = a` at
    ///   8.6.
    fn traces_recover_the_linked_element(&self) -> bool {
        self.runtime_version().traces_recover_linked_array_element()
    }

    /// The unset-trace callbacks a proc frame's locals contribute as the frame
    /// is torn down — C's `TclDeleteVars`, which runs `UnsetVarStruct` (and,
    /// for an array local, `DeleteArray`) over every variable in the frame.
    ///
    /// Read while the frame is still on the stack: after the pop its variables
    /// are gone, and an array local's elements with them. Each variable's own
    /// callbacks fire newest-first and contiguously; *which* variable comes
    /// first is C's local-slot / hash walk and is not a pinned property, so the
    /// frame's own (sorted) name order stands in for it.
    fn frame_teardown_unset_traces(&self, level: usize) -> Vec<VarTeardownCallback> {
        if self
            .traces
            .borrow()
            .traces
            .iter()
            .all(|t| t.frame_level != Some(level))
        {
            return Vec::new();
        }
        let names: Vec<Vec<u8>> = match self.frames.borrow().table(level) {
            Some(table) => table.names().into_iter().map(<[u8]>::to_vec).collect(),
            None => return Vec::new(),
        };
        let mut victims = Vec::new();
        for name in names {
            let home = crate::vars::TraceHome {
                ns: None,
                level: Some(level),
                base: name.clone(),
                link_elem: None,
                detached: None,
            };
            victims.extend(self.cell_unset_traces(&home, None, &name, b""));
            let elements = self
                .frames
                .borrow()
                .table(level)
                .and_then(|t| t.physical_array_names(&name))
                .unwrap_or_default();
            for elem in elements {
                victims.extend(self.cell_unset_traces(&home, Some(&elem), &name, &elem));
            }
        }
        victims
    }

    /// Drop every variable trace tied to call-frame `level` (the frame is being
    /// popped; its local variables and their traces go away).
    pub(crate) fn clear_frame_var_traces(&self, level: usize) {
        let mut t = self.traces.borrow_mut();
        let removed = t.traces.iter().any(|v| v.frame_level == Some(level));
        if removed {
            t.traces.retain(|v| v.frame_level != Some(level));
        }
        drop(t);
        if removed {
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
    }

    /// Fire a read trace for `name` before a read (the `&mut` chokepoints that
    /// resolve `$var` call this). Returns `Some(Code::Error)` — with the interp
    /// result set to `can't read "name": <msg>` — if a read trace callback
    /// errored (C's `TclObjCallVarTraces` propagation); else `None`.
    pub(crate) fn fire_read_trace(&mut self, name: &[u8], key: Option<&[u8]>) -> Option<Code> {
        if !self.traces_may_observe(name) {
            return None;
        }
        let (base, elem) = crate::frame::split_array_ref(name);
        let key = key.or(elem.as_deref());
        if !self.fire_var_trace(&base, key, b"read") {
            return None;
        }
        let msg = self
            .traces
            .borrow_mut()
            .pending_err
            .take()
            .unwrap_or_default();
        // Display name: `base` or `base(key)`.
        let mut display = base.clone();
        if let Some(k) = key {
            display.push(b'(');
            display.extend_from_slice(k);
            display.push(b')');
        }
        Some(self.var_trace_error(&display, b"read", &msg))
    }

    /// Fire `name`'s read traces for `info exists`, as C's `TclVarTraceExists`
    /// does: a trace error is swallowed and the interpreter state restored, so
    /// the answer comes from whatever the traces left. That is what lets
    /// `info exists env(X)` see a host variable the array has not cached yet.
    pub(crate) fn fire_exists_read_trace(&mut self, name: &[u8]) {
        if !self.traces_may_observe(name) {
            return;
        }
        let (base, elem) = crate::frame::split_array_ref(name);
        let saved = self.exc.borrow().clone();
        if self.fire_var_trace(&base, elem.as_deref(), b"read") {
            self.traces.borrow_mut().pending_err = None;
            *self.exc.borrow_mut() = saved;
        }
    }

    /// Read a variable's current value for a **read-modify-write** command
    /// (`lappend`, `incr`), firing its read trace but **swallowing** any error
    /// the trace raises — the value simply reads as absent.
    ///
    /// This is C's `TclPtrGetVarIdx` seen from a caller that treats a `NULL`
    /// return as "no current value" rather than as a failure:
    /// `Tcl_LappendObjCmd` creates the element instead (bug 3057639,
    /// append-7.2/7.3/9.0) and `TclPtrIncrObjVar` substitutes 0. Both are
    /// oracle-pinned in `tests/trace_semantics.rs`: with an erroring read trace
    /// on `x`, tclsh 8.6.16 and 9.0.4 both leave `incr x` succeeding with 1.
    ///
    /// `set`/`append`-read, by contrast, propagate the error via
    /// [`fire_read_trace`](Self::fire_read_trace).
    pub(crate) fn read_for_update(
        &mut self,
        base: &[u8],
        elem: Option<&[u8]>,
    ) -> Option<*mut TclObj> {
        if self.swallow_update_read_trace(base, elem) {
            return None;
        }
        match elem {
            Some(k) => self.var_get_elem(base, k),
            None => self.var_get(base),
        }
    }

    fn swallow_update_read_trace(&mut self, base: &[u8], elem: Option<&[u8]>) -> bool {
        if !self.traces_may_observe(base) || !self.fire_var_trace(base, elem, b"read") {
            return false;
        }
        // The update treats the value as absent. Tcl keeps the trace's
        // error globals visible after the successful write.
        self.traces.borrow_mut().pending_err.take();
        self.stamp_trace_error_code(b"TCL READ VARNAME", false);
        self.publish_error();
        true
    }

    /// Read a variable for `incr`. Where the selected release creates an
    /// absent cell this is [`read_for_update`](Self::read_for_update); before
    /// 8.5 `incr` fetches like `set name` (8.4's `TclIncrVar2`), so a missing
    /// variable or element and a read-trace error both raise. The release
    /// question is the registry's `safe_on_uninit` fact for `incr`.
    pub(crate) fn read_for_incr(
        &mut self,
        argv: &[*mut TclObj],
        base: &[u8],
        elem: Option<&[u8]>,
    ) -> Result<Option<*mut TclObj>, Code> {
        const READING_VALUE: &[u8] = b"reading value of variable to increment";
        let rows = tcl_registry::default_registry()
            .get("incr")
            .and_then(|spec| spec.safe_on_uninit);
        let creates = tcl_registry::value_transfer::creates_absent_in(rows, self.runtime_version());
        if creates {
            if self.swallow_update_read_trace(base, elem) {
                return Ok(None);
            }
        } else if let Some(code) = self.fire_read_trace(base, elem) {
            self.append_frame_noline(READING_VALUE);
            return Err(code);
        }
        match self.var_read_or_miss(base, elem) {
            Ok(value) => Ok(Some(value)),
            Err(miss)
                if creates && !matches!(miss, VarMiss::ParentNamespace | VarMiss::NotArray) =>
            {
                Ok(None)
            }
            Err(miss) => {
                let miss = if !creates && miss == VarMiss::ParentNamespace {
                    VarMiss::NoSuchVariable
                } else {
                    miss
                };
                let lookup = self.variable_lookup(argv, 1, base);
                let code = self.report_variable_miss_as(VarOp::Read, base, elem, miss, lookup);
                self.append_frame_noline(READING_VALUE);
                Err(code)
            }
        }
    }

    /// `lappend`'s name for [`read_for_update`](Self::read_for_update).
    pub(crate) fn lappend_read(&mut self, base: &[u8], elem: Option<&[u8]>) -> Option<*mut TclObj> {
        self.read_for_update(base, elem)
    }

    /// `unset name` — returns whether it existed.
    pub(crate) fn var_unset(&mut self, name: &[u8]) -> bool {
        // Resolve the trace key BEFORE removing the variable. Resolution can
        // depend on the cell still existing — the 8.x namespace-scope fallback
        // only reaches the global when the global cell is present — so
        // re-resolving after the removal would silently pick a different
        // variable and the unset trace would never fire. C resolves the
        // `Var`, fires its traces, and only then frees it.
        let (base, elem) = crate::frame::split_array_ref(name);
        let key = self
            .traces_may_observe(name)
            .then(|| self.trace_identity(&base));
        // Unsetting a whole array destroys each element cell too, and C's
        // `DeleteArray` fires each element's own traces — with `arrayPtr` NULL,
        // so only that element's list runs — after the array's own firing
        // (tclVar.c). The elements have to be read while the array is still
        // there.
        let elements = if !self.traces.borrow().traces.is_empty() && elem.is_none() {
            crate::vars::physical_array_names(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                self.current_ns.get(),
                &base,
            )
            .unwrap_or_default()
        } else {
            Vec::new()
        };
        // The `env` trace dies with its variable, whoever spells it; the
        // binding it hangs off is gone once the variable is.
        let unsets_env = elem.is_none()
            && key
                .as_ref()
                .is_some_and(|home| home.link_elem.is_none() && self.env_trace_reaches(home));
        let result = crate::vars::unset(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            self.runtime_version().traces_recover_linked_array_element(),
        );
        if result.is_ok() && unsets_env {
            self.disarm_env_trace();
        }
        let had_cell = matches!(
            result,
            Ok(()) | Err(tcl_cmd_core::VarMiss::UndefinedElement)
        );
        if let Some(home) = key.filter(|home| had_cell || home.detached.is_some()) {
            let access = self.trace_access(name, &base, elem.as_deref(), &home, true);
            // Then, for a whole-array unset, each element cell in turn.
            let per_element: Vec<VarTeardownCallback> = elements
                .iter()
                .flat_map(|e| self.cell_unset_traces(&home, Some(e), &access.reported, e))
                .collect();
            let taken = self.take_unset_traces(&home, access.match_elem.as_deref());
            self.fire_var_trace_resolved(&home, &access, b"unset", &taken);
            self.fire_unset_callbacks(per_element);
            // The variable (and its traces) go away — drop every trace on it
            // (C frees the Var's trace list on unset). Element unset drops only
            // that element's traces (whole-variable traces survive) — and an
            // alias for an element (`upvar #0 a(k) e; unset e`) is an element
            // unset, so the element comes from the access shape, not the
            // spelling.
            self.retire_unset_traces(&taken);
        }
        result.is_ok()
    }

    /// `unset name(key)` — returns whether it existed.
    pub(crate) fn var_unset_elem(&mut self, name: &[u8], key: &[u8]) -> bool {
        self.var_unset_elem_result(name, None, key).is_ok()
    }

    /// [`Self::var_unset_elem`], with `reported` (when given) as the name the
    /// unset traces are told in every release — C's `Tcl_UnsetVar2` with the
    /// array and element passed apart, where 9.0 would otherwise report the
    /// `name(key)` spelling.
    pub(crate) fn var_unset_elem_reported(
        &mut self,
        name: &[u8],
        reported: Option<&[u8]>,
        key: &[u8],
    ) -> bool {
        self.var_unset_elem_result(name, reported, key).is_ok()
    }

    pub(crate) fn var_unset_elem_result(
        &mut self,
        name: &[u8],
        reported: Option<&[u8]>,
        key: &[u8],
    ) -> Result<(), tcl_cmd_core::VarMiss> {
        // Resolved before the removal — see [`Self::var_unset`].
        let trace_key = self
            .traces_may_observe(name)
            .then(|| self.trace_identity(name));
        let result = crate::vars::unset_elem(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            name,
            key,
        );
        if let (Ok(()) | Err(tcl_cmd_core::VarMiss::UndefinedElement), Some(home)) =
            (result, trace_key)
        {
            let access = if let Some(reported) = reported {
                self.trace_access(reported, reported, Some(key), &home, true)
            } else {
                let mut spelling = name.to_vec();
                spelling.push(b'(');
                spelling.extend_from_slice(key);
                spelling.push(b')');
                self.trace_access(&spelling, name, Some(key), &home, true)
            };
            let taken = self.take_unset_traces(&home, Some(key));
            self.fire_var_trace_resolved(&home, &access, b"unset", &taken);
            self.retire_unset_traces(&taken);
        }
        result
    }

    /// Take the traces of the variable an `unset` removes, an array's elements'
    /// with it, as C moves them to a dummy `Var` before it runs any: what the
    /// callbacks do to a new variable of the name reaches none of them.
    fn take_unset_traces(&self, home: &crate::vars::TraceHome, elem: Option<&[u8]>) -> Vec<u64> {
        let mut traces = self.traces.borrow_mut();
        let mut taken = Vec::new();
        for trace in &mut traces.traces {
            if crate::cmd_trace::same_trace_home(trace, home)
                && (elem.is_none() || trace.elem.as_deref() == elem)
            {
                trace.taken = true;
                taken.push(trace.id);
            }
        }
        taken
    }

    /// Retire registrations on the old binding after its unset callbacks run.
    fn retire_unset_traces(&self, taken: &[u64]) {
        let mut traces = self.traces.borrow_mut();
        let before = traces.traces.len();
        traces.traces.retain(|trace| !taken.contains(&trace.id));
        let removed = traces.traces.len() != before;
        drop(traces);
        if removed {
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
    }

    /// Invoke every variable trace matching `(base, elem, op)`, as
    /// `command base element op`. A running callback suppresses nested traces
    /// on the same resolved variable cell, while traces on unrelated cells
    /// remain active. The interp result is preserved across the callbacks (the
    /// triggering operation owns the result). For `read`/`write` ops a callback
    /// error is **propagated**: the message is stashed in `pending_err` and the
    /// function returns `true` (the access then fails; C's `TclCallVarTraces`).
    /// `unset`/`array` errors are ignored (C does too). Returns whether a
    /// read/write callback errored.
    fn fire_var_trace(&mut self, base: &[u8], elem: Option<&[u8]>, op: &[u8]) -> bool {
        // Resolve the access to the same identity registration used, so a trace
        // matches every spelling of the variable it is on (`::v` vs `v`, an
        // `upvar` alias, and the 8.x namespace-scope fallback).
        let home = self.trace_identity(base);
        if elem.is_some() && home.link_elem.is_some() {
            return false;
        }
        let access = self.trace_access(base, base, elem, &home, false);
        self.fire_var_trace_resolved(&home, &access, op, &[])
    }

    /// How one access presents itself to the trace machinery: which cell's
    /// element the traces match, what the callback is told, and whether the
    /// containing array's whole-array traces take part.
    ///
    /// `spelling` is the access as written (`a(k)`), `base`/`elem` its split
    /// halves, and `home` the resolved cell. Three shapes:
    ///
    /// - an explicit element (`set a(k) 2`) matches and reports that element,
    ///   and reports `name1 = a` — C's `TclCallVarTraces` splits `part1` at the
    ///   `(` when the caller left `part2` NULL. The `unset` path is where 9.0
    ///   differs: it recovers `part2` from the `Var` *before* the call, so the
    ///   split never runs and `name1` stays the whole `a(k)`.
    /// - a link into an element (`upvar #0 a(k) e`) matches that element. At
    ///   9.0 it reports it too, and the array's traces fire; at 8.6 it
    ///   reports it, but for `unset`; at 8.4 and 8.5 `part2` stays NULL, so
    ///   `name2` is empty and only the element's own traces run. See [`traces_recover_the_linked_element`](
    ///   Self::traces_recover_the_linked_element).
    /// - anything else is a plain scalar/whole-array access.
    fn trace_access(
        &self,
        spelling: &[u8],
        base: &[u8],
        elem: Option<&[u8]>,
        home: &crate::vars::TraceHome,
        unset: bool,
    ) -> TraceAccess {
        let version = self.runtime_version();
        let recover = self.traces_recover_the_linked_element();
        match (elem, home.link_elem.as_deref()) {
            (Some(e), _) => TraceAccess {
                reported: if unset && recover { spelling } else { base }.to_vec(),
                match_elem: Some(e.to_vec()),
                report_elem: Some(e.to_vec()),
                spelling_elem: Some(e.to_vec()),
                linked_key: None,
                whole_array: true,
            },
            (None, Some(k)) => TraceAccess {
                reported: base.to_vec(),
                match_elem: Some(k.to_vec()),
                report_elem: (recover || !unset && version.traces_name_linked_array_element())
                    .then(|| k.to_vec()),
                spelling_elem: None,
                linked_key: version
                    .trace_errors_name_linked_array_element()
                    .then(|| k.to_vec()),
                whole_array: recover && home.detached.is_none(),
            },
            (None, None) => TraceAccess {
                reported: base.to_vec(),
                match_elem: None,
                report_elem: None,
                spelling_elem: None,
                linked_key: None,
                whole_array: true,
            },
        }
    }

    /// [`Self::fire_var_trace`] with the identity already resolved — for
    /// `unset`, which must resolve *before* it removes the variable (resolution
    /// can depend on the cell existing).
    fn fire_var_trace_resolved(
        &mut self,
        home: &crate::vars::TraceHome,
        access: &TraceAccess,
        op: &[u8],
        taken: &[u64],
    ) -> bool {
        let elem = access.match_elem.as_deref();
        let reported = access.reported.as_slice();
        // The cell this access reaches, and the array cell containing it — C's
        // `varPtr` and `arrayPtr`, each with its own `VAR_TRACE_ACTIVE`.
        let cell = crate::cmd_trace::VarTraceScope::cell(home, elem);
        let traces = self.traces.borrow();
        // "If there are already similar trace functions active for the
        // variable, don't call them again" — C's early return on
        // `TclIsVarTraceActive(varPtr)` (tclTrace.c 9.0.4:2513). Per *cell*: a
        // callback writing a different element of the same array is a different
        // `Var` and fires. An unset takes the traces first and marks nothing.
        let unset = op == b"unset";
        if !unset && self.active_var_trace_scopes.borrow().contains(&cell) {
            return false;
        }
        let array_active = elem.is_some()
            && self
                .active_var_trace_scopes
                .borrow()
                .contains(&cell.array());
        let whole_array = access.whole_array && !array_active;
        let any = traces.traces.iter().any(|trace| {
            (trace.elem.is_some() || whole_array)
                && (crate::cmd_trace::matches(trace, home, elem, op)
                    || taken.contains(&trace.id) && crate::cmd_trace::fires_for(trace, elem, op))
        });
        drop(traces);
        if !(any || (whole_array && self.native_trace_reaches(home))) {
            return false;
        }
        // C aborts the chain on the first callback error for every op *except*
        // unset — "ignore errors in unset traces" (tclTrace.c 9.0.4:2600). An
        // `array` trace's error therefore fails the `array` subcommand.
        let propagate = !unset;
        // Preserve the result object across the callbacks.
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        let saved_options = self.take_return_options();

        // The cell is marked active for the whole firing, as C marks `varPtr`
        // once on entry and clears it on the way out — not per callback.
        if !unset {
            self.active_var_trace_scopes.borrow_mut().push(cell.clone());
        }

        let mut errored = false;
        let op_name = String::from_utf8_lossy(op).into_owned();
        'groups: for whole_array_group in [true, false] {
            if whole_array_group && !whole_array {
                continue;
            }
            // Resolve each group only when Tcl reaches it. A whole-array
            // callback can therefore add or remove the selected element's
            // trace before the element group begins.
            let own = unset && (elem.is_none() || !whole_array_group);
            let order: Vec<u64> = self
                .traces
                .borrow()
                .traces
                .iter()
                .rev()
                .filter(|trace| trace.elem.is_none() == whole_array_group)
                .filter(|trace| {
                    if own {
                        taken.contains(&trace.id) && crate::cmd_trace::fires_for(trace, elem, op)
                    } else {
                        crate::cmd_trace::matches(trace, home, elem, op)
                    }
                })
                .map(|trace| trace.id)
                .collect();
            for id in order {
                // Still registered? A previous callback in this group may
                // have removed it from C's live linked-list walk.
                let Some((action, old_style)) = self
                    .traces
                    .borrow()
                    .traces
                    .iter()
                    .find(|trace| trace.id == id)
                    .map(|trace| (trace.action.clone(), trace.old_style))
                else {
                    continue;
                };
                let cmd = match action {
                    VarTraceAction::Script(command) => command,
                    VarTraceAction::Wait(changed) => {
                        changed.set(true);
                        continue;
                    }
                };
                let op_word = tcl_cmd_core::trace::callback_op_word(&op_name, old_style);
                let args = crate::list::new_list_obj(&[
                    new_string(reported),
                    new_string(access.report_elem.as_deref().unwrap_or(b"")),
                    new_string(op_word.as_bytes()),
                ]);
                let mut line = cmd;
                line.push(b' ');
                line.extend_from_slice(&obj_bytes(args));
                drop_fresh(args);
                self.clear_return_options();
                let code = crate::cmd_coro::without_yield(|| self.eval_str(&line));
                if propagate && code == Code::Error {
                    // Stop firing: C aborts the trace chain on the first error.
                    self.var_trace_failed(op, reported, access);
                    errored = true;
                    break 'groups;
                }
                self.restore_return_options(saved_options.clone());
            }
            // A native trace is its variable's oldest, so it runs last among the
            // whole-array traces — after any a script added to it, before
            // the element's own (tclsh 8.4-9.1). Re-checked here because a
            // callback may have unset the array.
            if whole_array_group {
                let by_name = access.spelling_elem.is_some();
                let refused = self.run_native_trace(home, reported, elem, op, by_name);
                if let Some(message) = refused.filter(|_| propagate) {
                    self.error(message.as_bytes());
                    self.var_trace_failed(op, reported, access);
                    errored = true;
                    break 'groups;
                }
            }
        }
        if !unset {
            let popped = self.active_var_trace_scopes.borrow_mut().pop();
            debug_assert_eq!(popped, Some(cell));
        }
        // Restore the saved result (release the trace's, adopt our held +1).
        unsafe {
            obj::decr_ref_count(self.result.get());
            self.result.set(saved);
        }
        if !errored {
            self.restore_return_options(saved_options);
        }
        errored
    }

    /// Record a variable trace's failure, whose message is the interp result:
    /// stash it for the aborted access and add the `(<op> trace on "…")`
    /// frame to `errorInfo`.
    fn var_trace_failed(&mut self, op: &[u8], reported: &[u8], access: &TraceAccess) {
        let msg = self.result_bytes();
        self.traces.borrow_mut().pending_err = Some(crate::cmd_trace::PendingTraceError {
            message: msg,
            linked_key: access.linked_key.clone(),
        });
        let mut frame = op.to_vec();
        frame.extend_from_slice(b" trace on \"");
        frame.extend_from_slice(reported);
        if let Some(k) = access
            .spelling_elem
            .as_deref()
            .or(access.linked_key.as_deref())
        {
            frame.push(b'(');
            frame.extend_from_slice(k);
            frame.push(b')');
        }
        frame.push(b'"');
        self.append_frame_noline(&frame);
    }

    /// C's `TclVarErrMsg` tail after a variable trace aborted an access: the
    /// *result* becomes `can't <verb> "<name>": <reason>` and `-errorcode`
    /// becomes `TCL <READ|WRITE> VARNAME` (`tclVar.c` 9.0.4:1472 / :2073),
    /// while `errorInfo` keeps the chain `TclCallVarTraces` already built — the
    /// callback's own trace plus its `(<type> trace on "…")` frame.
    ///
    /// This is why it is not `set_error`: that starts a *fresh* error and would
    /// throw the callback's trace away, leaving `errorInfo` as the bare
    /// `can't set "x": …` line.
    pub(crate) fn var_trace_error(
        &mut self,
        name: &[u8],
        op: &[u8],
        failure: &crate::cmd_trace::PendingTraceError,
    ) -> Code {
        // C's `TclCallVarTraces` verb table (tclTrace.c 9.0.4:2668-2681). The
        // `-errorcode` is *not* set there but by the access that failed, and
        // only `TclPtrGetVarIdx`/`TclPtrSetVarIdx` do so — `TclCheckArrayTraces`
        // has no such tail, so an `array` trace error keeps whatever
        // `-errorcode` the callback left (tclsh: `NONE` for a bare `error`).
        let (verb, code): (&[u8], Option<&[u8]>) = match op {
            b"read" => (b"read", Some(b"TCL READ VARNAME")),
            b"array" => (b"trace array", None),
            _ => (b"set", Some(b"TCL WRITE VARNAME")),
        };
        let mut msg = b"can't ".to_vec();
        msg.extend_from_slice(verb);
        msg.extend_from_slice(b" \"");
        msg.extend_from_slice(name);
        if let Some(key) = &failure.linked_key {
            msg.push(b'(');
            msg.extend_from_slice(key);
            msg.push(b')');
        }
        msg.extend_from_slice(b"\": ");
        msg.extend_from_slice(&failure.message);
        self.set_result_bytes(&msg);
        if let Some(code) = code {
            self.stamp_trace_error_code(code, true);
        }
        Code::Error
    }

    fn stamp_trace_error_code(&self, code: &[u8], propagated: bool) {
        let release = self.runtime_version();
        let code = if release.sets_error_code(code) {
            code
        } else if propagated && release == tcl_dialect::TclVersion::V8_4 {
            b"NONE"
        } else {
            return;
        };
        let mut exc = self.exc.borrow_mut();
        exc.code = code.to_vec();
        exc.code_explicit = false;
    }

    /// Locate one array binding, retain its opaque identity across the array
    /// operation trace, and expose it to the shared command core.
    pub(crate) fn with_array_trace_target(
        &mut self,
        name: &[u8],
        operation: impl FnOnce(&mut Self, &tcl_runtime_api::ArrayTarget) -> Code,
    ) -> Code {
        let frame = tcl_runtime_api::FrameId(self.frames.borrow().current_level());
        let located = crate::vars::array_target_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            name,
            frame.0,
        );
        let display = String::from_utf8_lossy(name).into_owned();
        let target = located.as_ref().map_or_else(
            || tcl_runtime_api::ArrayTarget::named(frame, display.clone()),
            |record| tcl_runtime_api::ArrayTarget::cell(frame, display.clone(), record.id()),
        );
        if let Some(record) = located {
            let retained = crate::vars::retain_array_target(
                &mut self.frames.borrow_mut(),
                &mut self.namespaces.borrow_mut(),
                &record,
            );
            debug_assert!(retained);
            self.array_operation_targets
                .borrow_mut()
                .push(ArrayOperationTarget { target: record });
        }
        let result = match self.fire_array_trace(name) {
            Some(code) => code,
            None => operation(self, &target),
        };
        if let Some(id) = target.cell_id() {
            let popped = self.array_operation_targets.borrow_mut().pop();
            debug_assert_eq!(popped.as_ref().map(|record| record.target.id()), Some(id));
            if let Some(record) = popped {
                crate::vars::release_array_target(
                    &mut self.frames.borrow_mut(),
                    &mut self.namespaces.borrow_mut(),
                    &record.target,
                );
            }
        }
        result
    }

    pub(crate) fn array_operation_target(
        &self,
        target: &tcl_runtime_api::ArrayTarget,
    ) -> Option<crate::vars::ArrayCellTarget> {
        let id = target.cell_id()?;
        self.array_operation_targets
            .borrow()
            .iter()
            .rev()
            .find(|record| record.target.id() == id)
            .map(|record| record.target.clone())
    }

    pub(crate) fn array_keys_at_target(
        &self,
        target: &tcl_runtime_api::ArrayTarget,
    ) -> Option<Vec<Vec<u8>>> {
        let record = self.array_operation_target(target)?;
        crate::vars::array_names_at_target(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            &record,
        )
    }

    /// Tcl's `TclPtrGetVarIdx` read used by `array get`: select the live
    /// element before callbacks, fire containing-array then element traces,
    /// and read that same element afterwards. Trace errors are swallowed but
    /// published to `errorInfo`/`errorCode`; destruction of the array selected
    /// for the enclosing operation remains a hard read error.
    pub(crate) fn array_read_elem_at_target(
        &mut self,
        target: &tcl_runtime_api::ArrayTarget,
        key: &[u8],
    ) -> tcl_runtime_api::ArrayElementRead<*mut TclObj> {
        let live_array = crate::vars::array_target_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            target.name().as_bytes(),
            target.frame().0,
        );
        let live_was_array = live_array.as_ref().is_some_and(|live| {
            crate::vars::array_names_at_target(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                live,
            )
            .is_some()
        });
        let selected = crate::vars::array_element_target_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            target.name().as_bytes(),
            key,
            target.frame().0,
        );
        let selected_retained = selected.as_ref().is_some_and(|(array, element)| {
            crate::vars::retain_array_element_target(
                &mut self.frames.borrow_mut(),
                &mut self.namespaces.borrow_mut(),
                array,
                key,
                *element,
            )
        });
        let trace_errored = self
            .fire_read_trace(target.name().as_bytes(), Some(key))
            .is_some();
        let trace_failure = trace_errored.then(|| {
            (
                self.result_bytes(),
                self.error_code(),
                self.error_info(),
                i64::from(self.error_line()),
            )
        });

        let outcome = match self.array_operation_target(target) {
            Some(operation)
                if crate::vars::array_names_at_target(
                    &self.frames.borrow(),
                    &self.namespaces.borrow(),
                    &operation,
                )
                .is_some() =>
            {
                if let Some((_, _, info, line)) = trace_failure {
                    self.publish_and_reset_error();
                    tcl_runtime_api::ArrayElementRead::Missing(
                        tcl_runtime_api::ArrayReadMiss::trace_error(Some(info), line),
                    )
                } else {
                    let value = selected.as_ref().map_or_else(
                        || self.var_get_elem(target.name().as_bytes(), key),
                        |(array, element)| {
                            crate::vars::get_element_at_target(
                                &self.frames.borrow(),
                                &self.namespaces.borrow(),
                                array,
                                key,
                                *element,
                            )
                        },
                    );
                    value.map_or_else(
                        || {
                            let miss = if live_was_array {
                                tcl_runtime_api::ArrayReadMiss::missing()
                            } else {
                                tcl_runtime_api::ArrayReadMiss::lookup(error_code_list(&[
                                    b"TCL",
                                    b"LOOKUP",
                                    b"VARNAME",
                                    target.name().as_bytes(),
                                ]))
                            };
                            tcl_runtime_api::ArrayElementRead::Missing(miss)
                        },
                        tcl_runtime_api::ArrayElementRead::Value,
                    )
                }
            }
            Some(operation) => {
                let invalidation = if crate::vars::array_target_is_set(
                    &self.frames.borrow(),
                    &self.namespaces.borrow(),
                    &operation,
                ) {
                    tcl_runtime_api::ArrayInvalidation::Retyped
                } else {
                    tcl_runtime_api::ArrayInvalidation::Unset
                };
                trace_failure.map_or(
                    tcl_runtime_api::ArrayElementRead::ArrayInvalidated(invalidation),
                    |(message, code, info, line)| {
                        tcl_runtime_api::ArrayElementRead::TraceError(
                            tcl_runtime_api::ArrayReadFailure::new(
                                String::from_utf8_lossy(&message),
                                code,
                                Some(info),
                                Some(line),
                            ),
                        )
                    },
                )
            }
            None => trace_failure.map_or(
                {
                    tcl_runtime_api::ArrayElementRead::ArrayInvalidated(
                        tcl_runtime_api::ArrayInvalidation::Unset,
                    )
                },
                |(message, code, info, line)| {
                    tcl_runtime_api::ArrayElementRead::TraceError(
                        tcl_runtime_api::ArrayReadFailure::new(
                            String::from_utf8_lossy(&message),
                            code,
                            Some(info),
                            Some(line),
                        ),
                    )
                },
            ),
        };
        if let tcl_runtime_api::ArrayElementRead::Value(value) = &outcome {
            // The selected element's retained cell is released immediately
            // below. Transfer one hold to the shared array core first so no
            // raw pointer can die between this return and list materialisation.
            tcl_syntax::value::ValueOps::pin_value(self, value);
        }
        if selected_retained {
            if let Some((array, element)) = selected {
                crate::vars::release_array_element_target(
                    &mut self.frames.borrow_mut(),
                    &mut self.namespaces.borrow_mut(),
                    &array,
                    key,
                    element,
                );
            }
        }
        outcome
    }

    /// Fire `name`'s `array` traces — C's `TclCheckArrayTraces`, which every
    /// `array` subcommand reaches through `LocateArray` (tclVar.c:330-350).
    /// `Some(Code::Error)` when a callback errored and the subcommand must
    /// fail with `can't trace array "name": <msg>` (`LocateArray` passes
    /// `leaveErrMsg` 1), else `None`.
    ///
    /// C gates on `TclIsVarArray(varPtr) || TclIsVarUndefined(varPtr)`, so an
    /// `array` trace fires for an array or for a variable that does not exist
    /// yet, and never for a scalar — nor for an array *element*, which is not
    /// an array however it was spelled or aliased. Ordinary element reads and
    /// writes do not fire it at all: it is the `array` command's own hook.
    pub(crate) fn fire_array_trace(&mut self, name: &[u8]) -> Option<Code> {
        if !self.traces_may_observe(name) {
            return None;
        }
        let (base, elem) = crate::frame::split_array_ref(name);
        if elem.is_some() || (!self.var_is_array(&base) && self.var_exists(&base)) {
            return None;
        }
        if !self.fire_var_trace(&base, None, b"array") {
            return None;
        }
        let msg = self
            .traces
            .borrow_mut()
            .pending_err
            .take()
            .unwrap_or_default();
        Some(self.var_trace_error(&base, b"array", &msg))
    }

    /// Fire `var`'s `op` traces; on a read/write callback error return the
    /// access-aborting message, already wrapped as `can't read/set "var": <msg>`
    /// (`TclCallVarTraces`), else `None`. The `Traces::fire` engine (`state_traits.rs`)
    /// — it keeps the trace internals (the firing guard, `pending_err`, the
    /// per-op wrapping) here; `unset`/`array` callback errors do not abort, so
    /// they yield `None`.
    pub(crate) fn fire_var_traces_for(&mut self, var: &[u8], op: &[u8]) -> Option<Vec<u8>> {
        let (base, elem) = crate::frame::split_array_ref(var);
        if !self.fire_var_trace(&base, elem.as_deref(), op) {
            return None;
        }
        let raw = self
            .traces
            .borrow_mut()
            .pending_err
            .take()
            .unwrap_or_default();
        // The user-facing verb: a write trace reports `can't set` (C's wording).
        let verb: &[u8] = if op == b"read" { b"read" } else { b"set" };
        let mut m = b"can't ".to_vec();
        m.extend_from_slice(verb);
        m.extend_from_slice(b" \"");
        m.extend_from_slice(var);
        if let Some(key) = &raw.linked_key {
            m.push(b'(');
            m.extend_from_slice(key);
            m.push(b')');
        }
        m.extend_from_slice(b"\": ");
        m.extend_from_slice(&raw.message);
        Some(m)
    }

    /// Fire matching command traces (`rename`/`delete`) as `command oldName
    /// newName op` (C's `TraceCommandProc`). `new_fqn` is empty for a delete.
    /// Callback errors are **ignored** (C: "We ignore errors in these traced
    /// commands"). Re-entrant firing on *this* command is suppressed (C's
    /// per-`Command` `CMD_TRACE_ACTIVE`/`CMD_DYING`); the interp result is
    /// preserved across the callbacks.
    /// Fire one command token's own trace list.
    /// C walks `cmdPtr->tracePtr`, so a trace registered on a *later* token
    /// bound at the same name — a replacement, or a same-named command in a
    /// namespace that took the retained one's spelling — never fires for the
    /// token being deleted. `dying` is `None` only when an internal caller has
    /// no bound token to discriminate by.
    ///
    /// `key` addresses the trace list and gates re-entry; `old_fqn` only names
    /// the command in the callback's first word. They differ for a rename,
    /// which fires from the *destination's* list (see
    /// [`Self::move_bound_command`]) while still naming the command it is
    /// leaving.
    fn fire_cmd_trace_of_token(
        &mut self,
        key: &[u8],
        old_fqn: &[u8],
        new_fqn: &[u8],
        op_bit: u8,
        dying: Option<u64>,
    ) {
        if self.cancellation.borrow().is_rewinding() {
            return;
        }
        if self
            .traces
            .borrow()
            .firing_cmd_traces
            .iter()
            .any(|firing| firing.0 == key && firing.1 == dying)
        {
            return;
        }
        // C prepends each new command trace (`Tcl_TraceCommand`, tclTrace.c
        // 9.0.4:1016-1018) and `CallCommandTraces` walks the list head→tail
        // (tclBasic.c:3972-3974), so the newest fires first. Our Vec pushes
        // newest-last.
        // The callbacks are captured up front, not re-read per step: this walk
        // owns the dying token's list, which a callback's re-creation of the
        // command detaches from the name. See [`Self::cmd_trace_untraced`].
        let entries: Vec<(u64, Vec<u8>)> = self
            .traces
            .borrow()
            .cmd_traces
            .iter()
            .rev()
            // Both mechanisms are needed and neither can do the other's
            // job: the token generation says which registrations this
            // deletion *owns* (a callback's re-creation binds a different
            // token under the same name), while the id lets the walk skip a
            // registration an explicit `trace remove` cancelled mid-walk.
            .filter(|t| {
                t.name == key && (t.ops & op_bit) != 0 && cmd_trace_owned_by(t.token, dying)
            })
            .map(|t| (t.id, t.command.clone()))
            .collect();
        if entries.is_empty() {
            return;
        }
        let op: &[u8] = if op_bit == crate::cmd_trace::ops::RENAME {
            b"rename"
        } else {
            b"delete"
        };
        // Preserve the result object across the callbacks.
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        let saved_options = self.take_return_options();

        // Only `firing_cmd_traces` is raised, never `exec_firing`: C sets
        // `INTERP_TRACE_IN_PROGRESS` in exactly one place — `TraceExecutionProc`
        // (tclTrace.c 9.0.4:1765), around an *execution* trace's callback —
        // and `CallCommandTraces` sets nothing. So a command dispatched from a
        // `rename`/`delete` callback is traced like any other: its `enter` and
        // `leave` traces fire, and an enclosing `enterstep`/`leavestep` scope
        // steps the callback's own commands. Re-entering *this* command's
        // rename/delete traces is what is suppressed, per command, above.
        // `firing_cmd_traces` is therefore what marks this walk as in flight
        // for `TraceTable::trace_walk_in_flight`.
        self.traces
            .borrow_mut()
            .firing_cmd_traces
            .push((key.to_vec(), dying));
        for (id, cmd) in entries {
            if self.cmd_trace_untraced(id) {
                continue;
            }
            // Append `oldName newName op` as properly-quoted list elements.
            let args = crate::list::new_list_obj(&[
                new_string(old_fqn),
                new_string(new_fqn),
                new_string(op),
            ]);
            let mut line = cmd;
            line.push(b' ');
            line.extend_from_slice(&obj_bytes(args));
            drop_fresh(args);
            self.clear_return_options();
            let _ = self.eval_str(&line);
            self.restore_return_options(saved_options.clone());
        }
        {
            let mut traces = self.traces.borrow_mut();
            traces.firing_cmd_traces.pop();
            if !traces.trace_walk_in_flight() {
                traces.untraced_cmd_trace_ids.clear();
            }
        }

        unsafe {
            obj::decr_ref_count(self.result.get());
            self.result.set(saved);
        }
        self.restore_return_options(saved_options);
    }

    /// The callback prefix of the live command/execution trace `id`, or `None`
    /// when a callback has since removed it. C walks the trace list through
    /// `nextPtr` and `Tcl_UntraceCommand` unlinks a record at once, so a trace
    /// removed mid-firing never fires in that pass.
    ///
    /// This is the **execution** rule: `TclCheckExecutionTraces` follows the
    /// list of whatever command the name now holds, so a callback that
    /// redefines the traced command stops the rest of the walk — measured on
    /// tclsh 8.6.16 and 9.0.4, where `proc t {}` inside an `enter` callback
    /// keeps the older `enter` callback from running. The delete walk answers
    /// differently; see [`Self::cmd_trace_untraced`].
    fn live_cmd_trace(&self, id: u64) -> Option<Vec<u8>> {
        self.traces
            .borrow()
            .cmd_traces
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.command.clone())
    }

    /// Whether execution trace `id` is currently running its own callback —
    /// C's per-trace `TCL_TRACE_EXEC_IN_PROGRESS` (`tclTrace.c` 9.0.4:1655),
    /// which is what bounds a callback that invokes the command it traces. Per
    /// *trace*: a second trace on the same command still fires for that inner
    /// call, and so does a `leave` trace while an `enter` one is running
    /// (tclsh 8.6/9.0-pinned).
    fn exec_trace_is_firing(&self, id: u64) -> bool {
        self.traces.borrow().firing_exec_traces.contains(&id)
    }

    /// Whether `trace remove` has unlinked command trace `id` since this walk
    /// began. `CallCommandTraces` is handed the dying token's own list
    /// (`tclBasic.c` 9.0.4:3972-3993), so a callback that re-creates the
    /// command under the same name takes the name-keyed table entry over while
    /// the remaining callbacks still run; only an explicit untrace cancels one.
    /// Measured on tclsh 8.6.16 and 9.0.4: with two `delete` traces whose newer
    /// callback runs `proc foo …`, **both** fire.
    fn cmd_trace_untraced(&self, id: u64) -> bool {
        self.traces.borrow().untraced_cmd_trace_ids.contains(&id)
    }

    /// Fire `enter` execution traces on `fqn` (creation order), invoking each as
    /// `<prefix> {cmd args} enter`. Returns `Some(code)` if a callback completed
    /// non-OK — the command is then aborted with that code and the callback's
    /// result (C's `TclEvalObjvInternal`: `traceCode != TCL_OK ⇒ return`).
    fn fire_exec_enter(
        &mut self,
        fqn: &[u8],
        token: Option<u64>,
        cmd_word: &[u8],
        source: &[u8],
    ) -> Option<Code> {
        use crate::cmd_trace::ops;
        // C fires `enter` newest-first (the trace list is prepended; the loop
        // walks it head→tail). Our Vec pushes newest-last, so iterate reversed.
        let ids: Vec<u64> = self
            .traces
            .borrow()
            .cmd_traces
            .iter()
            .rev()
            .filter(|t| t.name == fqn && t.token == token && (t.ops & ops::ENTER) != 0)
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        let saved_options = self.take_return_options();
        self.traces.borrow_mut().exec_firing += 1;
        let mut abort: Option<Code> = None;
        for id in ids {
            // A trace whose own callback is running is skipped, per trace
            // rather than per command (C's `TCL_TRACE_EXEC_IN_PROGRESS`).
            if self.exec_trace_is_firing(id) {
                continue;
            }
            let Some(cmd) = self.live_cmd_trace(id) else {
                continue;
            };
            let args = crate::list::new_list_obj(&[new_string(cmd_word), new_string(b"enter")]);
            let mut line = cmd;
            line.push(b' ');
            line.extend_from_slice(&obj_bytes(args));
            drop_fresh(args);
            self.traces.borrow_mut().firing_exec_traces.push(id);
            self.clear_return_options();
            // The callback's own commands make C forget which words the
            // command stands for (`TclResetRewriteEnsemble`).
            self.rewrites.take();
            let c = self.eval_str(&line);
            self.traces.borrow_mut().firing_exec_traces.pop();
            if c != Code::Ok {
                self.exec_trace_failed("enter", source, false, c);
                // The callback's result becomes the command's result; abort.
                abort = Some(c);
                break;
            }
        }
        self.traces.borrow_mut().exec_firing -= 1;
        if abort.is_some() {
            // Drop the preserved result; the callback's result stands.
            unsafe { obj::decr_ref_count(saved) };
        } else {
            unsafe {
                obj::decr_ref_count(self.result.get());
                self.result.set(saved);
            }
            self.restore_return_options(saved_options);
        }
        abort
    }

    /// An execution trace called before (`enter`) or after (`leave`) the
    /// command `command` spells completed with `code`. From 8.6 C names a failed one in
    /// a frame of its own, and in Tcl 9 the command is not logged again; before,
    /// the command logs the failure as any other. 8.4 then drops the
    /// trace's own frames, unless the command had failed already.
    fn exec_trace_failed(&mut self, op: &str, command: &[u8], command_failed: bool, code: Code) {
        const LIMIT: usize = 55;
        if code != Code::Error {
            return;
        }
        let version = self.runtime_version();
        if !version.has_execution_trace_error_frames() {
            let mut exception = self.exc.borrow_mut();
            exception.pass_procedure();
            if !command_failed && !version.has_return_options_dictionary() {
                exception.info = None;
                exception.code.clear();
                exception.code_explicit = false;
            }
            return;
        }
        let mut end = command.len().min(LIMIT);
        while end < command.len() && command[end] & 0xC0 == 0x80 {
            end -= 1;
        }
        let mut frame = format!("{op} trace on \"").into_bytes();
        frame.extend_from_slice(&command[..end]);
        if end < command.len() {
            frame.extend_from_slice(b"...");
        }
        frame.push(b'"');
        self.append_frame_noline(&frame);
        if version.logs_command_of_failed_execution_trace() {
            self.exc.borrow_mut().pass_procedure();
            return;
        }
        self.exc.borrow_mut().already_logged = true;
        // The command is not logged, so its line is the callback's.
        self.error_line.set(1);
    }

    /// Fire `leave` execution traces on `fqn` (reverse creation order), invoking
    /// each as `<prefix> {cmd args} <code> <result> leave`. A leave-trace non-OK
    /// code overrides the command's result/code (C's `TEOV_RunLeaveTraces`).
    fn fire_exec_leave(
        &mut self,
        fqn: &[u8],
        token: Option<u64>,
        cmd_word: &[u8],
        source: &[u8],
        code: Code,
    ) -> Option<Code> {
        use crate::cmd_trace::ops;
        // C fires `leave` oldest-first (reverse-scan of the prepended list). Our
        // Vec pushes newest-last, so iterate forward.
        let ids: Vec<u64> = self
            .traces
            .borrow()
            .cmd_traces
            .iter()
            .filter(|t| t.name == fqn && t.token == token && (t.ops & ops::LEAVE) != 0)
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let keep_result = self.runtime_version().leave_traces_keep_command_result();
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        self.publish_unwinding_error(Some(code));
        let saved_state = self.save_trace_completion();
        let code_str = code.as_int().to_string().into_bytes();

        self.traces.borrow_mut().exec_firing += 1;
        let mut override_code: Option<Code> = None;
        for id in ids {
            // A trace whose own callback is running is skipped, per trace
            // rather than per command (C's `TCL_TRACE_EXEC_IN_PROGRESS`).
            if self.exec_trace_is_firing(id) {
                continue;
            }
            let Some(cmd) = self.live_cmd_trace(id) else {
                continue;
            };
            let result_bytes = obj_bytes(if keep_result {
                saved
            } else {
                self.result.get()
            });
            let args = crate::list::new_list_obj(&[
                new_string(cmd_word),
                new_string(&code_str),
                new_string(&result_bytes),
                new_string(b"leave"),
            ]);
            let mut line = cmd;
            line.push(b' ');
            line.extend_from_slice(&obj_bytes(args));
            drop_fresh(args);
            self.traces.borrow_mut().firing_exec_traces.push(id);
            self.clear_return_options();
            let c = self.eval_str(&line);
            self.traces.borrow_mut().firing_exec_traces.pop();
            if c != Code::Ok {
                self.exec_trace_failed("leave", source, code == Code::Error, c);
                override_code = Some(c);
                break;
            }
        }
        self.traces.borrow_mut().exec_firing -= 1;

        match override_code {
            // A leave-trace error/return overrides; the callback's result stands.
            Some(c) => {
                unsafe { obj::decr_ref_count(saved) };
                Some(c)
            }
            // Restore the command's own completion.
            None => {
                unsafe {
                    obj::decr_ref_count(self.result.get());
                    self.result.set(saved);
                }
                self.restore_trace_completion(saved_state);
                None
            }
        }
    }

    /// The name a command's identity lives under now, following any open
    /// `rename` window (see [`crate::cmd_trace::TraceTable::rename_windows`]) —
    /// `None` outside one. Inside a rename's callbacks the vacating name still
    /// resolves, but it *is* the destination command, so a `trace`, a `rename`
    /// or a delete through it must reach the destination's state.
    pub(crate) fn renamed_cmd_key(&self, fqn: &[u8]) -> Option<Vec<u8>> {
        self.traces
            .borrow()
            .rename_windows
            .iter()
            .find(|(from, _)| from == fqn)
            .map(|(_, to)| to.clone())
    }

    /// A command moved `old_fqn` → `new_fqn`: point every open `rename` window
    /// and every in-flight firing record that named the old key at the new one.
    /// C needs no equivalent — both its hash entries reference one `Command`, so
    /// a nested rename cannot strand them — but our name-keyed state would
    /// otherwise be left on a name the move just vacated: an enclosing window
    /// would stop answering through the vacating name, and the
    /// `firing_cmd_traces` record standing in for `CMD_TRACE_ACTIVE` would stop
    /// suppressing the command's own remaining callbacks.
    fn relocate_rename_state(&self, old_fqn: &[u8], new_fqn: &[u8], generation: u64) {
        let mut traces = self.traces.borrow_mut();
        for (_, destination) in &mut traces.rename_windows {
            if destination == old_fqn {
                *destination = new_fqn.to_vec();
            }
        }
        for (firing, token) in &mut traces.firing_cmd_traces {
            if firing == old_fqn && *token == Some(generation) {
                *firing = new_fqn.to_vec();
            }
        }
    }

    /// Move every command/execution trace on `old_fqn` to `new_fqn` (the trace
    /// follows a renamed command, as C keeps the trace list on the moving
    /// `Command`).
    fn move_cmd_traces(&mut self, old_fqn: &[u8], new_fqn: &[u8], generation: u64) {
        self.relocate_rename_state(old_fqn, new_fqn, generation);
        // C moves one `Command` and its trace list. A visible and hidden token
        // may legally share display spelling, so move only this generation.
        let mut traces = self.traces.borrow_mut();
        let mut moved = false;
        for t in traces.cmd_traces.iter_mut() {
            if t.name == old_fqn && t.token == Some(generation) {
                t.name = new_fqn.to_vec();
                moved = true;
            }
        }
        drop(traces);
        if moved {
            self.invalidate_guard_domain(GuardDomain::CommandTrace);
        }
    }

    /// Whether `name` resolves to an array variable (`set a` array-vs-scalar
    /// diagnostic, `array exists`).
    pub(crate) fn var_is_array(&self, name: &[u8]) -> bool {
        crate::vars::is_array(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    /// Resolve a `global`/`variable`/`upvar` name argument to its
    /// `(target namespace, simple tail)`, in the given `context_ns` (global for
    /// `global`, the current ns for `variable`). `None` if the name is qualified
    /// into a namespace that doesn't exist.
    pub(crate) fn resolve_var_target(
        &self,
        context_ns: NsId,
        name: &[u8],
    ) -> Option<(NsId, Vec<u8>)> {
        if tcl_syntax::naming::is_qualified(name) {
            self.namespaces.borrow().var_home(context_ns, name)
        } else {
            Some((context_ns, name.to_vec()))
        }
    }

    /// The current call-frame level (`upvar` relative-level arithmetic).
    pub(crate) fn current_level(&self) -> usize {
        self.frames.borrow().current_level()
    }

    /// `variable tail` / `global tail` — link `tail` in the current frame to
    /// `target_ns::tail` (a no-op when the current context already is that var).
    pub(crate) fn make_variable(&mut self, target_ns: NsId, tail: &[u8]) {
        self.note_variable_link(tail, tail);
        crate::vars::make_variable(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            target_ns,
            tail,
        );
    }

    /// Link local name `local` to `target_ns::target` (TIP 500 private instance
    /// variables, whose storage name is mangled per declaring class).
    pub(crate) fn make_variable_mapped(&mut self, target_ns: NsId, local: &[u8], target: &[u8]) {
        self.note_variable_link(local, target);
        crate::vars::make_variable_mapped(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            target_ns,
            local,
            target,
        );
    }

    /// Why [`Self::make_variable_mapped`] may not link `local`.
    pub(crate) fn variable_conflict(
        &self,
        target_ns: NsId,
        local: &[u8],
        target: &[u8],
    ) -> Option<LinkConflict> {
        let home = crate::vars::current_home(&self.frames.borrow(), self.current_ns.get());
        let target = Link {
            home: VarHome::Namespace(target_ns),
            name: target.to_vec(),
            elem: None,
        };
        self.link_conflict(home, local, &target)
    }

    /// Why `local` at `home` may not become a link to `target`.
    fn link_conflict(&self, home: VarHome, local: &[u8], target: &Link) -> Option<LinkConflict> {
        let traced = |home, name: &[u8]| {
            let (ns, level) = match home {
                VarHome::Namespace(id) => (Some(id), None),
                VarHome::Frame(level) => (None, Some(level)),
            };
            self.traces.borrow().traces.iter().any(|trace| {
                trace.elem.is_none() && crate::cmd_trace::same_variable(trace, name, ns, level)
            })
        };
        crate::vars::link_conflict(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            home,
            local,
            target,
            traced,
        )
    }

    pub(crate) fn element_of_non_array(&self, target: &Link) -> bool {
        crate::vars::element_of_non_array(&self.frames.borrow(), &self.namespaces.borrow(), target)
    }

    /// Every [`Self::link_conflict`] but `Itself`, which the installation finds.
    fn refuse_existing(
        &self,
        home: VarHome,
        local: &[u8],
        target: &Link,
    ) -> Result<(), LinkConflict> {
        match self.link_conflict(home, local, target) {
            Some(conflict @ (LinkConflict::Traced | LinkConflict::Exists)) => Err(conflict),
            Some(LinkConflict::Itself) | None => Ok(()),
        }
    }

    /// Declare the variable `tail` of `target_ns`, where no procedure runs.
    pub(crate) fn declare_variable(&mut self, target_ns: NsId, tail: &[u8]) {
        self.namespaces
            .borrow_mut()
            .var_table_mut(target_ns)
            .ensure_undefined(tail, VarHome::Namespace(target_ns), false);
    }

    /// The name of the variable that the absolute name `written` leads to.
    ///
    /// # Errors
    ///
    /// Why there can be no such variable.
    pub(crate) fn object_variable_name(&mut self, written: &[u8]) -> Result<Vec<u8>, &'static str> {
        let modern = self.runtime_version() >= tcl_dialect::TclVersion::V9_0;
        crate::vars::object_variable_name(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            written,
            modern,
        )
    }

    /// Install an automatic `TclOO` instance-variable projection in the active
    /// method frame.
    pub(crate) fn make_tcloo_variable_mapped(
        &mut self,
        target_ns: NsId,
        local: &[u8],
        target: &[u8],
    ) {
        self.note_variable_link(local, target);
        crate::vars::make_tcloo_variable_mapped(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            target_ns,
            local,
            target,
        );
    }

    /// The fully-qualified name of an existing namespace `name` (absolute or
    /// relative to the current namespace), or `None` if it does not exist —
    /// for `definitionnamespace`, which requires the namespace to exist.
    pub(crate) fn resolve_namespace_name(&self, name: &[u8]) -> Option<Vec<u8>> {
        let ns = self.namespaces.borrow();
        let id = ns.find_namespace(self.current_ns.get(), name)?;
        Some(ns.qualified_name(id))
    }

    /// Resolve (creating if needed) a namespace by name, relative to the current
    /// namespace — for `apply`'s optional namespace term.
    pub(crate) fn ensure_namespace(&mut self, name: &[u8]) -> NsId {
        self.on_namespace_event(NamespaceEvent::Ensured);
        self.namespaces
            .borrow_mut()
            .ensure_namespace(self.current_ns.get(), name)
    }

    /// Resolve (creating if needed) a namespace by name, anchored at the
    /// **global** namespace regardless of the current one — C's
    /// `TclGetNamespaceForQualName(..., TCL_GLOBAL_ONLY |
    /// TCL_CREATE_NS_IF_UNKNOWN)`. Used by `interp invokehidden -namespace`:
    /// `-namespace bar` names `::bar` even when called from inside another
    /// namespace (tclsh 9.0.4-pinned).
    pub(crate) fn ensure_global_namespace(&mut self, name: &[u8]) -> NsId {
        self.on_namespace_event(NamespaceEvent::Ensured);
        self.namespaces.borrow_mut().ensure_namespace(GLOBAL, name)
    }

    /// Delete the namespace `ns` (by id), e.g. an OO object's instance namespace
    /// when the object is destroyed.
    pub(crate) fn delete_namespace_by_id(&mut self, ns: NsId) {
        self.on_namespace_event(NamespaceEvent::Deleted);
        // An object goes even while its namespace is in use (C's
        // `earlyDeleteProc`).
        self.oo_namespace_deleted(ns);
        if self.defer_namespace_teardown(ns) {
            return;
        }
        let teardown_ids = self.namespaces.borrow().descendant_ids(ns);
        self.delete_namespace_token(ns);
        self.sweep_dying_namespace(ns, &teardown_ids);
        self.namespaces.borrow_mut().finish_namespace_teardown(ns);
    }

    /// C's `activationCount > (nsPtr == globalNsPtr)` branch of
    /// `Tcl_DeleteNamespace`: a token a call frame is still running in retires
    /// its owned ensembles and drops its public name now, but keeps its command
    /// table, variables and children for those frames. `Tcl_PopCallFrame` calls
    /// the deletion again once the last of them goes away. Reports whether the
    /// teardown was deferred.
    fn defer_namespace_teardown(&mut self, ns: NsId) -> bool {
        if !self.namespaces.borrow().namespace_is_active(ns) {
            return false;
        }
        self.retire_namespace_owned_ensembles(ns);
        self.namespaces.borrow_mut().defer_namespace(ns);
        true
    }

    /// The same token teardown, entered the way C's
    /// `TclDeleteNamespaceChildren` enters it — through `Tcl_DeleteNamespace`,
    /// so a child with its own live frame defers in turn.
    fn delete_namespace_token_checked(&mut self, ns: NsId) {
        self.oo_namespace_deleted(ns);
        if self.defer_namespace_teardown(ns) {
            return;
        }
        self.delete_namespace_token(ns);
    }

    /// Retire the ensemble tokens configured against `ns`, and the imports of
    /// the commands they were bound to. C pops `nsPtr->ensembles` before it
    /// looks at the activation count, so an owned ensemble dies immediately
    /// even when the namespace itself is retained.
    fn retire_namespace_owned_ensembles(&mut self, ns: NsId) {
        self.adopt_ensemble_of(ns);
        let ids = std::collections::HashSet::from([ns]);
        let mut deleted_origins = std::collections::HashSet::<u64>::new();
        let mut ensemble_victims = self.namespaces.borrow().ensembles_for(&ids);
        let hidden_tokens: Vec<(Vec<u8>, Rc<crate::ensemble::EnsembleToken>)> = self
            .hidden
            .borrow()
            .iter()
            .filter_map(|(name, binding)| match &binding.command {
                Command::Ensemble(token) if ids.contains(&token.config().ns) => {
                    let mut fqn = b"::".to_vec();
                    fqn.extend_from_slice(name);
                    Some((fqn, Rc::clone(token)))
                }
                _ => None,
            })
            .collect();
        ensemble_victims.extend(hidden_tokens);
        let mut deleted_tokens = Vec::with_capacity(ensemble_victims.len());
        for (_fqn, token) in ensemble_victims {
            if deleted_tokens.iter().any(|seen| Rc::ptr_eq(seen, &token)) {
                continue;
            }
            if let Some((_, generation)) = self.ensemble_identity_location(&token) {
                deleted_origins.insert(generation);
            }
            if let Some((_, generation)) = self.retire_ensemble_identity(&token) {
                deleted_origins.insert(generation);
            }
            deleted_tokens.push(token);
        }
        self.remove_imports_for_deleted_origins(deleted_origins, &deleted_tokens);
    }

    /// Tear down one exact namespace token in Tcl's recursive order. Its owned
    /// ensembles retire while this token and all children are live; then only
    /// this token becomes dying and loses its ordinary command table. Children
    /// receive the same lifecycle recursively after the parent's callbacks.
    fn delete_namespace_token(&mut self, ns: NsId) {
        // Ensemble commands are tied to their configured namespace, even when
        // their binding lives elsewhere (for example the default global `::ns`
        // command), so they retire before this token is marked dying. Every
        // other command in the table retires one token at a time below.
        self.retire_namespace_owned_ensembles(ns);
        self.namespaces.borrow_mut().begin_namespace_teardown(ns);
        // Before 9.0 a command lookup skips a dying namespace of the path.
        if self.runtime_version() < tcl_dialect::TclVersion::V9_0 {
            self.namespaces.borrow_mut().drop_from_paths(ns);
        }
        self.tear_down_namespace_variables(ns);
        self.tear_down_command_table(ns);
        self.namespaces.borrow_mut().drop_from_paths(ns);
        self.namespaces.borrow_mut().begin_child_teardown(ns);

        // Tcl snapshots and recursively deletes children only after this
        // token's ordinary command callbacks have completed. A callback may
        // already have deleted one; skip any token no longer publicly live.
        let children = self.namespaces.borrow().children_hash_order(ns);
        for child in children {
            if self.namespaces.borrow().namespace_is_live(child) {
                self.delete_namespace_token_checked(child);
            }
        }
        // The callbacks above can have set variables here.
        self.tear_down_namespace_variables(ns);
    }

    /// Unset the variables of the dying namespace `ns`, those an unset callback
    /// sets included. As in C (`TclDeleteNamespaceVars`), a variable a callback
    /// sets again goes without a second callback.
    fn tear_down_namespace_variables(&mut self, ns: NsId) {
        let mut unset = std::collections::HashSet::<Vec<u8>>::new();
        loop {
            let mut victims = self.take_ns_unset_traces(ns);
            self.namespaces.borrow_mut().clear_namespace_token(ns);
            victims.retain(|(name, ..)| !unset.contains(name));
            if victims.is_empty() {
                break;
            }
            unset.extend(victims.iter().map(|(name, ..)| name.clone()));
            self.fire_unset_callbacks(victims);
        }
    }

    /// Delete one dying namespace's command table the way `TclTeardownNamespace`
    /// does: snapshot `cmdTable` in `Tcl_FirstHashEntry` order, then delete each
    /// snapshotted token in turn, repeating while the table is non-empty.
    ///
    /// Each token's `delete` traces fire while its entry is still in the table
    /// (`Tcl_DeleteCommandFromToken` calls `CallCommandTraces` before
    /// `Tcl_DeleteHashEntry`), and its imports retire depth-first straight
    /// after — not in a bulk pass over the whole namespace. A callback that
    /// deletes or redefines a snapshotted entry changes its generation; C's
    /// `CMD_DYING` early return then leaves the replacement to the next
    /// snapshot.
    fn tear_down_command_table(&mut self, ns: NsId) {
        loop {
            let snapshot = self.namespaces.borrow().command_hash_order(ns);
            if snapshot.is_empty() {
                break;
            }
            let mut retired_any = false;
            for (tail, generation) in snapshot {
                if self.namespaces.borrow().command_generation(ns, &tail) != Some(generation) {
                    continue;
                }
                self.on_bound_command_replaced(ns, &tail);
                if self.namespaces.borrow().command_generation(ns, &tail) != Some(generation) {
                    // The callback deleted this token, or redefined the name:
                    // its own deletion already unlinked the entry, and any
                    // replacement is a distinct token for the next snapshot.
                    retired_any = true;
                    continue;
                }
                let command = self.namespaces.borrow().command_in(ns, &tail);
                let ensemble_tokens = match &command {
                    Some(Command::Ensemble(token)) => vec![Rc::clone(token)],
                    _ => Vec::new(),
                };
                self.remove_imports_for_deleted_origins([generation], &ensemble_tokens);
                if let Some(owner) = command.as_ref().and_then(Command::oo_object) {
                    // Its destructor still finds the command.
                    self.oo_command_renamed(owner, None);
                }
                if self.namespaces.borrow().command_generation(ns, &tail) == Some(generation) {
                    self.namespaces.borrow_mut().remove_in(ns, &tail);
                }
                retired_any = true;
            }
            if !retired_any {
                break;
            }
        }
    }

    /// `root`'s subtree with every retained token's subtree stepped over — the
    /// nodes this teardown still owns.
    fn retained_teardown_ids(&self, root: NsId) -> Vec<NsId> {
        let namespaces = self.namespaces.borrow();
        namespaces
            .descendant_ids(root)
            .into_iter()
            .filter(|id| !namespaces.under_deferred_token(*id))
            .collect()
    }

    /// Finish commands created re-entrantly while a namespace's original
    /// delete callbacks ran. The detached namespace remains command-addressable
    /// during this sweep, but never reappears in the visible namespace tree.
    fn sweep_dying_namespace(&mut self, root: NsId, retained_ids: &[NsId]) {
        // A child whose own frame was still running deferred its teardown; it
        // and its subtree keep every binding they had until that frame pops.
        let mut ids: Vec<NsId> = {
            let namespaces = self.namespaces.borrow();
            retained_ids
                .iter()
                .copied()
                .filter(|id| !namespaces.under_deferred_token(*id))
                .collect()
        };
        let mut traced = std::collections::HashSet::<(NsId, Vec<u8>)>::new();
        let mut origins = std::collections::HashSet::<u64>::new();
        let mut tokens = Vec::<Rc<crate::ensemble::EnsembleToken>>::new();

        loop {
            for id in self.retained_teardown_ids(root) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let id_set: std::collections::HashSet<NsId> = ids.iter().copied().collect();

            let mut ensemble_victims = self.namespaces.borrow().ensembles_for(&id_set);
            ensemble_victims.extend(self.hidden.borrow().iter().filter_map(|(name, binding)| {
                let Command::Ensemble(token) = &binding.command else {
                    return None;
                };
                if !id_set.contains(&token.config().ns)
                    || tokens.iter().any(|seen| Rc::ptr_eq(seen, token))
                {
                    return None;
                }
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(name);
                Some((fqn, Rc::clone(token)))
            }));
            let mut found_new_token = false;
            for (_fqn, token) in ensemble_victims {
                if tokens.iter().any(|seen| Rc::ptr_eq(seen, &token)) {
                    continue;
                }
                found_new_token = true;
                if let Some((_, generation)) = self.ensemble_identity_location(&token) {
                    origins.insert(generation);
                }
                if let Some((_, generation)) = self.retire_ensemble_identity(&token) {
                    origins.insert(generation);
                }
                tokens.push(token);
            }

            let slots = self.namespaces.borrow().command_slots_in_ids(&ids);
            let new_slots: Vec<(NsId, Vec<u8>)> = slots
                .into_iter()
                .filter(|slot| !traced.contains(slot))
                .collect();
            for (id, tail) in &new_slots {
                // Callback-created command traces fire while the command is
                // still addressable through the dying namespace token.
                self.on_bound_command_replaced(*id, tail);
                traced.insert((*id, tail.clone()));
            }

            for id in self.retained_teardown_ids(root) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            origins.extend(
                self.namespaces
                    .borrow()
                    .command_locations_in_ids(&ids)
                    .into_iter()
                    .map(|(_, generation)| generation),
            );
            self.remove_imports_for_deleted_origins(origins.iter().copied(), &tokens);

            let remaining = self.namespaces.borrow().command_slots_in_ids(&ids);
            if !found_new_token
                && new_slots.is_empty()
                && remaining.iter().all(|slot| traced.contains(slot))
            {
                break;
            }
        }

        // Import delete callbacks may have added a new child under the detached
        // root during the last fixed-point pass.
        for id in self.retained_teardown_ids(root) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        origins.extend(
            self.namespaces
                .borrow()
                .command_locations_in_ids(&ids)
                .into_iter()
                .map(|(_, generation)| generation),
        );
        self.remove_imports_for_deleted_origins(origins.iter().copied(), &tokens);
        let cleared = self.namespaces.borrow().command_locations_in_ids(&ids);
        self.namespaces.borrow_mut().clear_namespace_ids(&ids);
        for (fqn, generation) in cleared {
            self.remove_cmd_traces_of_token(&fqn, Some(generation));
        }
    }

    /// The unset-trace callbacks a **cell** contributes when it is destroyed,
    /// newest-first — C walks the `Var`'s prepended trace list head to tail.
    /// Non-destructive: the caller's own sweep drops the traces.
    fn cell_unset_traces(
        &self,
        home: &crate::vars::TraceHome,
        elem: Option<&[u8]>,
        report_name: &[u8],
        report_elem: &[u8],
    ) -> Vec<VarTeardownCallback> {
        self.traces
            .borrow()
            .traces
            .iter()
            .rev()
            .filter(|t| {
                crate::cmd_trace::same_variable(t, &home.base, home.ns, home.level)
                    && t.elem.as_deref() == elem
                    && t.ops.iter().any(|o| o == b"unset")
            })
            .map(|t| {
                (
                    report_name.to_vec(),
                    report_elem.to_vec(),
                    t.action.clone(),
                    t.old_style,
                )
            })
            .collect()
    }

    /// Remove and return the `(fullName, command)` of every *unset* variable
    /// trace registered directly on a namespace variable in `ns`. Descendants
    /// retain their traces until recursive teardown reaches their own token.
    fn take_ns_unset_traces(&self, ns: NsId) -> Vec<VarTeardownCallback> {
        if self.traces.borrow().traces.iter().all(|t| t.ns.is_none()) {
            return Vec::new();
        }
        let mut victims = Vec::new();
        let mut traces = self.traces.borrow_mut();
        let old_len = traces.traces.len();
        let ns_ref = self.namespaces.borrow();
        traces.traces.retain(|t| {
            let hit =
                t.ns.is_some_and(|n| n == ns && t.ops.iter().any(|o| o == b"unset"));
            if hit {
                let home = t.ns.unwrap();
                let mut fqn = ns_ref.qualified_name(home);
                if fqn != b"::" {
                    fqn.extend_from_slice(b"::");
                }
                // `base` may be qualified (registered as `::n::x`); use its
                // simple tail under the home namespace.
                let simple = match t.base.windows(2).rposition(|w| w == b"::") {
                    Some(i) => &t.base[i + 2..],
                    None => &t.base[..],
                };
                fqn.extend_from_slice(simple);
                if let Some(e) = &t.elem {
                    fqn.push(b'(');
                    fqn.extend_from_slice(e);
                    fqn.push(b')');
                }
                victims.push((fqn, Vec::new(), t.action.clone(), t.old_style));
            }
            !hit
        });
        let removed = traces.traces.len() != old_len;
        drop(ns_ref);
        drop(traces);
        if removed {
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
        }
        // Grouped per variable, newest-first inside each group — see
        // [`Self::group_newest_first_per_entity`].
        Self::group_newest_first_per_entity(victims, |victim| victim.0.clone())
    }

    /// Order a namespace's collected teardown callbacks the way C fires them.
    ///
    /// C tears a namespace down one entity at a time — a per-`Var` loop for
    /// variables, a per-`Command` loop for commands — and each of those
    /// completes that entity's whole trace list before the next entity starts.
    /// So an entity's callbacks are **contiguous**, and within an entity the
    /// newest registration fires first (the list is prepended and walked head
    /// to tail).
    ///
    /// We collect with `retain` over one flat, registration-ordered Vec, which
    /// interleaves entities. Regroup it: entities keep the order they were
    /// first seen, each group runs newest-first. *Which* entity comes first is
    /// C's hash-table walk and is deliberately not pinned — but that a group is
    /// contiguous is pinned regardless of hash order, which a flat reverse got
    /// wrong (`A1 B1 A2 B2` fired `B2 A2 B1 A1`, not C's `A2 A1 B2 B1`).
    fn group_newest_first_per_entity<T>(victims: Vec<T>, key: impl Fn(&T) -> Vec<u8>) -> Vec<T> {
        let mut order: Vec<Vec<u8>> = Vec::new();
        let mut groups: std::collections::HashMap<Vec<u8>, Vec<T>> =
            std::collections::HashMap::new();
        for victim in victims {
            let entity = key(&victim);
            groups
                .entry(entity.clone())
                .or_insert_with(|| {
                    order.push(entity);
                    Vec::new()
                })
                .push(victim);
        }
        order
            .into_iter()
            .flat_map(|key| {
                let mut group = groups.remove(&key).unwrap_or_default();
                group.reverse();
                group
            })
            .collect()
    }

    /// Fire collected unset-trace callbacks as `command name {} unset`. Errors
    /// are ignored (an unset trace's result is discarded, as in C).
    fn fire_unset_callbacks(&mut self, victims: Vec<VarTeardownCallback>) {
        if victims.is_empty() {
            return;
        }
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        let saved_options = self.take_return_options();
        // C ends the unwinding of a deleted coroutine for an unset trace.
        let rewinding = self.cancellation.borrow().is_rewinding();
        for (name, elem, action, old_style) in victims {
            let cmd = match action {
                VarTraceAction::Script(command) => command,
                VarTraceAction::Wait(changed) => {
                    changed.set(true);
                    continue;
                }
            };
            // A trace registered the deprecated way is called with the `rwua`
            // letter, not the operation name — the teardown path must honour
            // that exactly as the explicit-unset path does (`TraceVarProc`,
            // tclTrace.c 8.6.16:2002-2011).
            let op = tcl_cmd_core::trace::callback_op_word("unset", old_style);
            let args = crate::list::new_list_obj(&[
                new_string(&name),
                new_string(&elem),
                new_string(op.as_bytes()),
            ]);
            let mut line = cmd;
            line.push(b' ');
            line.extend_from_slice(&obj_bytes(args));
            drop_fresh(args);
            self.clear_return_options();
            let fire = |interp: &mut Self| {
                let _ = interp.eval_str(&line);
            };
            if rewinding {
                self.with_cancellation(Default::default(), fire);
            } else {
                fire(self);
            }
            self.restore_return_options(saved_options.clone());
        }
        unsafe {
            obj::decr_ref_count(self.result.get());
            self.result.set(saved);
        }
        self.restore_return_options(saved_options);
    }

    /// Resolve a (relative/absolute) namespace name to its id, or `None`.
    pub(crate) fn find_namespace_id(&self, name: &[u8]) -> Option<NsId> {
        self.namespaces
            .borrow()
            .find_namespace(self.current_ns.get(), name)
    }

    /// Namespace lookup for defining a qualified command. A detached dying
    /// namespace is intentionally invisible to namespace introspection but its
    /// retained command table remains a valid definition target until the
    /// teardown callback sweep completes.
    pub(crate) fn find_command_namespace_id(&self, name: &[u8]) -> Option<NsId> {
        let namespaces = self.namespaces.borrow();
        namespaces
            .find_namespace(self.current_ns.get(), name)
            .or_else(|| namespaces.dying_namespace(self.current_ns.get(), name))
    }

    // introspection (`info` / `array`)

    /// `info exists name` — whether a scalar/array/element variable is set
    /// (splitting `arr(key)`).
    pub(crate) fn var_exists(&self, name: &[u8]) -> bool {
        let (base, elem) = crate::frame::split_array_ref(name);
        match elem {
            Some(k) => crate::vars::exists_elem(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                self.current_ns.get(),
                &base,
                &k,
            ),
            None => crate::vars::exists(
                &self.frames.borrow(),
                &self.namespaces.borrow(),
                self.current_ns.get(),
                &base,
            ),
        }
    }

    /// The element names of array `name` (`array names`/`get`), or `None`.
    pub(crate) fn array_names(&self, name: &[u8]) -> Option<Vec<Vec<u8>>> {
        crate::vars::array_names(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
        )
    }

    /// The invoking command words at call `level` (`info level N`), or `None`
    /// when the level has none.
    pub(crate) fn level_words(&self, level: usize) -> Option<Rc<[Owned]>> {
        self.frames
            .borrow()
            .words_at(level)
            .filter(|w| !w.is_empty())
            .cloned()
    }

    /// The directly-bound command names that the selected runtime surface
    /// permits callers to enumerate. This is the common filter behind the
    /// `info commands` adapter and internal namespace listings.
    pub(crate) fn visible_command_names_in(&self, id: NsId) -> Vec<Vec<u8>> {
        let ns = self.namespaces.borrow();
        let mut prefix = ns.qualified_name(id);
        if prefix != b"::" {
            prefix.extend_from_slice(b"::");
        }
        ns.command_names(id)
            .iter()
            .filter_map(|name| {
                // Mirror `resolve_dispatchable`'s gate exactly: a command the
                // release does not have must not be *listed* either, or
                // `info commands ::oo::*` on an 8.4 surface advertises names
                // that then fail to dispatch. The TclOO roots the engine
                // installs on the registry's behalf are gated alongside
                // builtins; every script-created object stays invariant. Use
                // the exact generation too, so a renamed builtin is gated by
                // the same stable registry identity as dispatch.
                let command = ns.command_in(id, name)?;
                let mut fqn = prefix.clone();
                fqn.extend_from_slice(name);
                self.command_visible_for_surface_at(&command, &fqn, ns.command_generation(id, name))
                    .then(|| name.to_vec())
            })
            .collect()
    }

    /// The unqualified names of `id`'s commands that `namespace import`
    /// created — C's `NamespaceImportCmd` introspection form (`objc == 1`),
    /// which walks the namespace's `cmdTable` for entries whose `deleteProc`
    /// is `DeleteImportedCmd`. Sorted: C yields hash order, which is not
    /// reproducible, and the VM sorts for the same reason.
    pub(crate) fn imported_command_tails(&self, id: NsId) -> Vec<Vec<u8>> {
        let ns = self.namespaces.borrow();
        let mut names: Vec<Vec<u8>> = ns
            .command_names(id)
            .iter()
            .filter(|name| matches!(ns.resolve(id, name), Some(Command::Imported { .. })))
            .map(|name| name.to_vec())
            .collect();
        names.sort();
        names
    }

    /// The proc definition bound to `name` (for `info body`/`args`/`default`).
    pub(crate) fn proc_def(&self, name: &[u8]) -> Option<Rc<ProcDef>> {
        let mut cmd = self
            .namespaces
            .borrow()
            .resolve(self.current_ns.get(), name)?;
        // Follow `namespace import` redirects to the underlying proc, so
        // `info args`/`body`/`default` work on an imported proc (info-1.7/2.4).
        for _ in 0..64 {
            match cmd {
                Command::Proc(def) => return Some(def),
                Command::Imported {
                    source,
                    source_generation,
                    ensemble,
                    ..
                } if ensemble.as_ref().is_none_or(|token| token.is_deleted()) => {
                    cmd = self.resolve_import_source(&source, source_generation)?;
                }
                _ => return None,
            }
        }
        None
    }

    /// The `upvar` target `spelling` names in the variable context of frame
    /// `level`, or `None` when its qualifier names a missing namespace.
    pub(crate) fn upvar_target_at(
        &self,
        level: usize,
        relative_here: bool,
        spelling: &[u8],
    ) -> Option<Link> {
        crate::vars::upvar_target_at(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            spelling,
            level,
            // `interp invokehidden -namespace` can set the current namespace
            // without altering the frame saved at this level.
            relative_here.then(|| self.current_ns()),
        )
    }

    /// `upvar` — link `local` in the current frame to the resolved `target`.
    pub(crate) fn make_upvar(&mut self, target: Link, local: &[u8]) -> Result<(), LinkConflict> {
        let home = crate::vars::current_home(&self.frames.borrow(), self.current_ns.get());
        self.refuse_existing(home, local, &target)?;
        let target_name = target.name.clone();
        let installed = crate::vars::make_upvar(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            target,
            local,
        );
        if !installed {
            return Err(LinkConflict::Itself);
        }
        self.note_variable_link(local, &target_name);
        Ok(())
    }

    /// Whether an `upvar` alias would name an element whose array is gone.
    pub(crate) fn upvar_targets_orphan(&self, target: &Link, local: &[u8]) -> bool {
        crate::vars::upvar_targets_orphan(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            target,
            local,
        )
    }

    /// The storage resolver's lifetime check for an `upvar` alias.
    pub(crate) fn upvar_would_invert(&self, target: &Link, local: &[u8]) -> bool {
        crate::vars::upvar_would_invert(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            target,
            local,
        )
    }

    /// `upvar … target ns::tail` — install the link as namespace variable
    /// `home_ns::tail` (a qualified local name).
    pub(crate) fn make_upvar_in(
        &mut self,
        home_ns: NsId,
        tail: &[u8],
        target: Link,
    ) -> Result<(), LinkConflict> {
        self.refuse_existing(VarHome::Namespace(home_ns), tail, &target)?;
        let target_name = target.name.clone();
        let installed = crate::vars::make_upvar_in(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            home_ns,
            tail,
            target,
        );
        if !installed {
            return Err(LinkConflict::Itself);
        }
        self.note_variable_link(tail, &target_name);
        Ok(())
    }

    // result

    /// `Tcl_SetObjResult`: retain `obj` into the result slot, release the prior.
    ///
    /// # Safety
    /// `obj` must be a live `TclObj`.
    pub unsafe fn set_obj_result(&mut self, obj: *mut TclObj) {
        let old = self.result.get();
        // SAFETY: `obj` live (caller); `old` is the interp's owned result.
        unsafe {
            obj::incr_ref_count(obj);
            self.result.set(obj);
            obj::decr_ref_count(old);
        }
    }

    /// Set the result to `obj` (the safe wrapper builtins use on objects they
    /// already hold — argv elements, or fresh objects they just minted).
    ///
    /// Not marked `unsafe`: in the runtime every `TclObj *` in flight is a live
    /// object from our single allocator (the Tcl C model), and builtins handle
    /// these pointers ubiquitously — threading `unsafe` through every call site
    /// would add noise without adding safety. The invariant is upheld by the
    /// eval loop's retain/release discipline.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn set_result(&mut self, obj: *mut TclObj) {
        // SAFETY: builtins only pass live objects (argv elements / fresh objs).
        unsafe { self.set_obj_result(obj) }
    }

    /// Set the result to a fresh string object with `bytes`.
    pub fn set_result_bytes(&mut self, bytes: &[u8]) {
        let obj = new_string(bytes);
        // SAFETY: fresh obj; set_obj_result retains it, then we drop our 0-ref
        // (the obj was rc 0; set_obj_result took it to rc 1, interp-owned).
        unsafe { self.set_obj_result(obj) };
    }

    /// Set the result to a byte-array object with `bytes` as its exact raw
    /// payload. Its normal string representation is generated only when a
    /// string consumer requests it.
    pub(crate) fn set_result_byte_array(&mut self, bytes: &[u8]) {
        let obj = crate::bytearray::new_byte_array(bytes);
        // SAFETY: fresh byte-array object; the interpreter takes its owning
        // reference exactly as it does for an ordinary fresh string object.
        unsafe { self.set_obj_result(obj) };
    }

    /// `Tcl_GetObjResult` — borrowed (interp keeps its +1).
    pub fn get_obj_result(&self) -> *mut TclObj {
        self.result.get()
    }

    /// `Tcl_ResetResult`: an empty result, no error in flight (the next one
    /// starts its own `errorInfo`, `-errorcode` and error stack) and no pending
    /// `return`, so its level and code are the defaults again.
    pub(crate) fn reset_result(&mut self) {
        self.set_result_bytes(b"");
        *self.exc.borrow_mut() = ExceptionState::default();
        self.mark_error_stack_reset();
        self.set_return_state(1, Code::Ok);
        self.clear_return_options();
    }

    /// An error a C API call reports: `message` as the result and, when given,
    /// `code` as its `-errorcode` (`NONE` otherwise), starting a new error.
    /// `code` as the release sets it
    /// ([`tcl_dialect::TclVersion::release_error_code`]).
    fn release_error_code<'c>(&self, code: &'c [u8]) -> &'c [u8] {
        self.runtime_version().release_error_code(code)
    }

    pub(crate) fn c_api_error(&mut self, message: &[u8], code: Option<&[u8]>) {
        self.set_result_bytes(message);
        let code = code.map(|code| self.release_error_code(code));
        *self.exc.borrow_mut() = ExceptionState {
            info: None,
            code: code.map(<[u8]>::to_vec).unwrap_or_default(),
            code_explicit: code.is_some(),
            already_logged: false,
            logged_through_frames: false,
            arity: None,
        };
        self.c_api_errors.set(self.c_api_errors.get() + 1);
    }

    /// `Tcl_SetObjErrorCode`: `code` is the `-errorcode` of the error the running
    /// C command is about to return, whatever its result.
    pub(crate) fn set_c_error_code(&mut self, code: &[u8]) {
        *self.exc.borrow_mut() = ExceptionState {
            info: None,
            code: code.to_vec(),
            code_explicit: true,
            already_logged: false,
            logged_through_frames: false,
            arity: None,
        };
        self.c_api_errors.set(self.c_api_errors.get() + 1);
    }

    /// Note that a C API call left an error the interpreter already holds (a
    /// command's own, such as `package provide`'s), as [`Self::c_api_error`]
    /// would have.
    pub(crate) fn note_c_api_error(&self) {
        self.c_api_errors.set(self.c_api_errors.get() + 1);
    }

    /// `Tcl_AppendResult`'s one piece: the result grows by `piece`, in place when
    /// it is a plain string nothing else holds.
    pub(crate) fn append_result_bytes(&mut self, piece: &[u8]) {
        let current = self.result.get();
        if obj::is_plain_string(current) && !obj::is_shared(current) {
            obj::string_append_inplace(current, piece);
            return;
        }
        let mut bytes = obj_bytes(current);
        bytes.extend_from_slice(piece);
        self.set_result_bytes(&bytes);
    }

    /// The current result's string bytes (copied).
    pub fn result_bytes(&self) -> Vec<u8> {
        obj_bytes(self.result.get())
    }

    /// Run an implicit callback while preserving the caller's result and
    /// carried completion options. The callback may inspect and replace the
    /// live result internally; its final value is discarded when `f` returns.
    pub(crate) fn with_preserved_result<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.result.get();
        // SAFETY: the interpreter owns `saved`; hold an independent reference
        // while callback evaluation replaces the result slot.
        unsafe { obj::incr_ref_count(saved) };
        let saved_options = self.take_return_options();
        let output = f(self);
        // SAFETY: discard the callback's owned result and transfer the saved
        // reference back into the interpreter result slot.
        unsafe { obj::decr_ref_count(self.result.get()) };
        self.result.set(saved);
        self.restore_return_options(saved_options);
        output
    }

    /// The current result **object** — a borrowed pointer (the interp keeps its
    /// reference; the caller must not release it without first taking its own
    /// `+1`). Backs `Commands::dispatch`'s completion capture in `state_traits.rs`.
    pub(crate) fn result_obj(&self) -> *mut TclObj {
        self.result.get()
    }

    /// Intern an exact command token to a stable, dense raw `CommandId`, minting
    /// one on first sight. Backs `Namespaces::find_command`.
    fn intern_cmd(&self, fqn: &[u8], generation: u64) -> u32 {
        let mut a = self.cmd_arena.borrow_mut();
        let key = (fqn.to_vec(), generation);
        if let Some(&id) = a.ids.get(&key) {
            return id;
        }
        let id = u32::try_from(a.commands.len()).expect("command count fits u32");
        a.commands.push(key.clone());
        a.ids.insert(key, id);
        id
    }

    /// Resolve `name` from namespace context `cxt` (through the namespace tree to
    /// the root) to its command's FQN, then intern that to a stable raw
    /// `CommandId`. `None` if it resolves to no command. The `Namespaces::find_command`
    /// engine (`state_traits.rs`), keeping the namespace-table access here.
    pub(crate) fn find_command_id(&self, cxt: NsId, name: &[u8]) -> Option<u32> {
        let (fqn, generation) = self.visible_command_location(cxt, name)?;
        Some(self.intern_cmd(&fqn, generation))
    }

    /// The name and generation of the command `name` resolves to from `cxt`,
    /// where the emulated release has it.
    fn visible_command_location(&self, cxt: NsId, name: &[u8]) -> Option<(Vec<u8>, u64)> {
        let (fqn, generation) = {
            let namespaces = self.namespaces.borrow();
            (
                namespaces.resolve_fqn(cxt, name)?,
                namespaces.resolve_generation(cxt, name)?,
            )
        };
        let (_, command) = self.raw_command_location_by_generation(generation)?;
        self.command_visible_for_surface_at(&command, &fqn, Some(generation))
            .then_some((fqn, generation))
    }

    /// The exact `(FQN, generation)` an interned raw `CommandId` names.
    pub(crate) fn command_identity(&self, id: u32) -> Option<(Vec<u8>, u64)> {
        self.cmd_arena.borrow().commands.get(id as usize).cloned()
    }

    /// The FQN projection of an interned raw `CommandId`.
    pub(crate) fn command_fqn(&self, id: u32) -> Option<Vec<u8>> {
        let (_, generation) = self.command_identity(id)?;
        self.raw_command_location_by_generation(generation)
            .map(|(fqn, _)| fqn)
    }

    /// The command an interned command was ultimately imported from — C's
    /// `TclGetOriginalCommand` (following an imported command's retained
    /// ensemble token or by-name source to a fixed point), interned in its turn.
    /// `None` when it is not an imported command. Backs
    /// `Namespaces::command_origin`. Bounded against a cycle a retargeting bug
    /// could leave behind; a well-formed chain is acyclic.
    pub(crate) fn imported_source_id(&self, id: u32) -> Option<u32> {
        let (_, mut generation) = self.command_identity(id)?;
        let (mut fqn, mut command) = self.raw_command_location_by_generation(generation)?;
        let mut hops = 0;
        while let Command::Imported {
            source,
            source_generation,
            ensemble,
            ..
        } = command
        {
            let source = ensemble
                .filter(|token| !token.is_deleted())
                .map_or(source, |token| token.name());
            if let Some(next) = self.raw_command_by_generation(source_generation) {
                fqn = source;
                generation = source_generation;
                command = next;
            } else {
                let namespaces = self.namespaces.borrow();
                fqn = namespaces.resolve_fqn(GLOBAL, &source)?;
                generation = namespaces.resolve_generation(GLOBAL, &source)?;
                command = namespaces.resolve(GLOBAL, &source)?;
            }
            hops += 1;
            if hops >= 64 {
                break;
            }
        }
        (hops > 0).then(|| self.intern_cmd(&fqn, generation))
    }

    /// Immediate source binding and optional real-ensemble identity for a new
    /// `namespace import`. Import-of-import chains deliberately keep every hop:
    /// replacing or deleting the intermediate command must affect its own
    /// importers before `namespace origin` walks any farther toward the root.
    /// Only a *direct* ensemble source contributes an ensemble token; an
    /// imported ensemble is reached through its intermediate command binding.
    pub(crate) fn import_metadata_in(
        &self,
        source_ns: NsId,
        simple: &[u8],
    ) -> Option<(Vec<u8>, u64, Option<Rc<crate::ensemble::EnsembleToken>>)> {
        let namespaces = self.namespaces.borrow();
        let fqn = namespaces.command_fqn_at(source_ns, simple);
        let source_generation = namespaces.command_generation(source_ns, simple)?;
        let ensemble = match namespaces.command_in(source_ns, simple)? {
            Command::Ensemble(token) => Some(token),
            _ => None,
        };
        Some((fqn, source_generation, ensemble))
    }

    /// The fully-qualified name of namespace `ns` (`"::"` for the root). Backs
    /// `Namespaces::name` (`state_traits.rs`), keeping the namespace-table access here.
    pub(crate) fn ns_qualified_name(&self, ns: NsId) -> Vec<u8> {
        self.namespaces.borrow().qualified_name(ns)
    }

    /// Raise an error with result `msg` and return [`Code::Error`] — the generic
    /// throw. Resets the [`ExceptionState`] to a fresh error: the source trace
    /// (`::errorInfo`) is then built up **as the error unwinds**
    /// ([`log_command_info`](Self::log_command_info) /
    /// [`make_proc_error`](Self::make_proc_error)) and published to the globals at
    /// the catch / outermost-eval boundary — not stamped here.
    ///
    /// The `-errorcode` taxonomy here only distinguishes `wrong # args` (⇒
    /// `TCL WRONGARGS`) from everything else (⇒ `NONE`); `error`/`throw` set a
    /// richer code on their own paths.
    pub(crate) fn error(&mut self, msg: &[u8]) -> Code {
        self.set_result_bytes(msg);
        // `Tcl_WrongNumArgs` and the list parser tag their errors only from
        // 8.6; before it `$errorCode` is `NONE`.
        let tags = self.runtime_version().tags_usage_error_codes();
        let code: &[u8] = if !tags {
            b"NONE"
        } else if msg.starts_with(b"wrong # args:") {
            b"TCL WRONGARGS"
        } else {
            std::str::from_utf8(msg)
                .ok()
                .and_then(tcl_syntax::list::ListError::from_message)
                .map_or(b"NONE", |error| error.error_code().as_bytes())
        };
        *self.exc.borrow_mut() = ExceptionState {
            info: None,
            code: code.to_vec(),
            code_explicit: false,
            already_logged: false,
            logged_through_frames: false,
            arity: None,
        };
        Code::Error
    }

    /// Like [`error`](Self::error) but with an explicit `-errorcode` (the trace
    /// still builds up as the error unwinds). For commands that mirror C's
    /// richer error codes (`TCL LOOKUP INDEX …`, `TCL OO …`).
    pub(crate) fn error_with_code(&mut self, msg: &[u8], code: &[u8]) -> Code {
        self.set_result_bytes(msg);
        let code = self.release_error_code(code);
        *self.exc.borrow_mut() = ExceptionState {
            info: None,
            code: code.to_vec(),
            code_explicit: false,
            already_logged: false,
            logged_through_frames: false,
            arity: None,
        };
        Code::Error
    }

    /// Whether the current error has no trace yet: no command has logged it and
    /// no script supplied one.
    pub(crate) fn error_is_unlogged(&self) -> bool {
        let exception = self.exc.borrow();
        !exception.already_logged && exception.info.is_none()
    }

    pub(crate) fn has_arity_error(&self) -> bool {
        self.exc.borrow().arity.is_some()
    }

    pub(crate) fn keep_arity_error(&self, error: ArityError) {
        self.exc.borrow_mut().arity = Some(Box::new(error));
    }

    pub(crate) fn take_arity_error(&self) -> Option<Box<ArityError>> {
        self.exc.borrow_mut().arity.take()
    }

    /// The name the builtin that `called` resolves to was registered under.
    pub(crate) fn registered_builtin_name(&self, called: &[u8]) -> Option<Vec<u8>> {
        let mut generation = {
            let namespaces = self.namespaces.borrow();
            namespaces.resolve_generation(self.current_ns.get(), called)?
        };
        // Bounded as in `ensemble_config_at`.
        for _ in 0..64 {
            if let Some(name) = self.registry_builtin_names.borrow().get(&generation) {
                return Some(name.clone());
            }
            match self.command_by_generation(generation) {
                CommandGenerationLookup::Found {
                    command:
                        Command::Imported {
                            source_generation, ..
                        },
                    ..
                } => generation = source_generation,
                _ => return None,
            }
        }
        None
    }

    /// Start the error trace at the result message, where none is started, so
    /// the command holding the failure logs `invoked from within` rather than
    /// `while executing` — C's trace for an error a compile-time fold raised.
    pub(crate) fn start_error_info_at_message(&mut self) {
        let message = self.result_bytes();
        let mut exc = self.exc.borrow_mut();
        if exc.info.is_none() {
            exc.info = Some(message);
        }
    }

    /// Publish a portable command-layer error through this runtime's result
    /// and exception-state ABI without losing a structured error code.
    pub(crate) fn report_cmd_error(&mut self, error: tcl_cmd_core::CmdError) -> Code {
        let (message, code, info, line) = error.into_details();
        if let Some(info) = info {
            self.set_result_bytes(message.as_bytes());
            *self.exc.borrow_mut() = ExceptionState {
                info: Some(info),
                code: code.map_or_else(|| b"NONE".to_vec(), String::into_bytes),
                code_explicit: false,
                // The variable-trace frame is already present, but the array
                // command which propagated it still has to log while unwinding.
                already_logged: false,
                logged_through_frames: false,
                arity: None,
            };
            if let Some(line) = line.and_then(|value| u32::try_from(value).ok()) {
                self.error_line.set(line);
            }
            return Code::Error;
        }
        match code {
            Some(code) => self.error_with_code(message.as_bytes(), code.as_bytes()),
            None => self.set_error(message.as_bytes()),
        }
    }

    /// Publish a failed typed read with the message and `-errorcode` C sets.
    pub(crate) fn report_typed_error(&mut self, error: &crate::typed_value::TypedError) -> Code {
        self.error_with_code(&error.message, error.code)
    }

    /// Report a refused `incr` operand, noting in `errorInfo` one that is the
    /// increment.
    pub(crate) fn report_incr_refusal(
        &mut self,
        error: &crate::typed_value::TypedError,
        is_increment: bool,
    ) -> Code {
        let code = self.report_typed_error(error);
        if is_increment {
            self.append_frame_noline(b"reading increment");
        }
        code
    }

    /// Publish a list parse failure using the shared list owner's message and
    /// structured code.
    pub(crate) fn report_list_error(&mut self, source: &[u8], error: parse::ListError) -> Code {
        self.error_with_code(
            &parse::list_error_message(source, error),
            error.error_code(),
        )
    }

    /// The `interp bgerror` handler command prefix (empty ⇒ default).
    pub(crate) fn bgerror_handler(&self) -> Vec<u8> {
        let stored = self.bgerror.borrow();
        if stored.is_empty() {
            tcl_cmd_core::event::DEFAULT_BGERROR_PREFIX
                .as_bytes()
                .to_vec()
        } else {
            stored.clone()
        }
    }

    /// Set the `interp bgerror` handler command prefix.
    pub(crate) fn set_bgerror_handler(&self, prefix: &[u8]) {
        self.invalidate_interpreter_policy();
        *self.bgerror.borrow_mut() = prefix.to_vec();
    }

    /// `interp bgerror` get / set on this interp. With no `prefix` it returns
    /// the current handler; with one it must be a list of length ≥ 1 (set, then
    /// returned). Returns the handler bytes, or the error message.
    pub(crate) fn bgerror_apply(
        &self,
        prefix: Option<*mut TclObj>,
    ) -> Result<Vec<u8>, tcl_cmd_core::CmdError> {
        match prefix {
            None => Ok(self.bgerror_handler()),
            Some(p) => {
                if crate::list::list_length(p).unwrap_or(0) < 1 {
                    return Err(tcl_cmd_core::event::invalid_bgerror_prefix(
                        self.runtime_version(),
                    ));
                }
                let bytes = obj_bytes(p);
                self.set_bgerror_handler(&bytes);
                Ok(bytes)
            }
        }
    }

    /// Queue a background error (a destructor failing during implicit teardown,
    /// etc.) for later processing by `update` — Tcl defers it to the event loop
    /// rather than firing at the error site.
    pub(crate) fn report_bg_error(&mut self, msg: &[u8], options: &[u8]) {
        let schedule = self
            .bg_queue
            .borrow_mut()
            .push((msg.to_vec(), options.to_vec()));
        if schedule {
            self.events_mut()
                .schedule_background_errors(self.event_owner());
        }
    }

    pub(crate) fn event_owner(&self) -> EventOwner {
        EventOwner(Rc::downgrade(&self.0))
    }

    /// Mutable access to the event loop's pending-event queue (`after`/`vwait`/
    /// `update`, in `cmd_event`). Callers must drop the borrow before evaluating
    /// an event script.
    pub(crate) fn events_mut(&self) -> std::cell::RefMut<'_, crate::cmd_event::EventQueue> {
        self.events.borrow_mut()
    }

    /// The pump discards callbacks from deleted interpreters before selecting
    /// an event or deciding how long to wait.
    pub(crate) fn ready_event_queue(&self) -> std::cell::RefMut<'_, crate::cmd_event::EventQueue> {
        let mut events = self.events_mut();
        events.retain_interpreters(EventOwner::is_live);
        events
    }

    pub(crate) fn run_event_for(&mut self, owner: EventOwner, f: impl FnOnce(&mut Self)) {
        let Some(target) = owner.0.upgrade() else {
            return;
        };
        if target.pending_delete.get() {
            return;
        }
        if Rc::ptr_eq(&target, &self.0) {
            f(self);
            return;
        }
        let parent = target.parent.borrow().upgrade();
        if let Some(parent) = parent {
            let mut parent = Interp(parent);
            let name = parent.child_name(&Interp(target));
            if let Some(name) = name {
                let _ = parent.with_child(&name, f);
            }
        } else {
            f(&mut Interp(target));
        }
    }

    /// Mutable access to the live-coroutine registry (`cmd_coro`). Callers must
    /// drop the borrow before blocking on a coroutine handoff (the worker thread
    /// reaches the same registry to swap its context).
    pub(crate) fn coros_mut(
        &self,
    ) -> std::cell::RefMut<'_, std::collections::BTreeMap<Vec<u8>, crate::cmd_coro::CoroEntry>>
    {
        self.coros.borrow_mut()
    }

    /// Swap the interp's per-flow *execution context* (call frames, the
    /// `info frame` stack, current namespace, recursion depth, return/error
    /// state, the TclOO call/define stacks, …) with `ctx`. This is how a
    /// coroutine handoff installs the resuming side's context: a single swap is
    /// its own inverse, so resume (caller→coro) and yield (coro→caller) each
    /// call it once. The shared *definitions* (namespaces, commands, classes,
    /// channels, the result object, and the script filename) are shared.
    pub(crate) fn swap_coro_ctx(&self, ctx: &mut CoroContext) {
        {
            let mut f = self.frames.borrow_mut();
            std::mem::swap(&mut *f, &mut ctx.frames);
        }
        std::mem::swap(&mut *self.cmd_frames.borrow_mut(), &mut ctx.cmd_frames);
        std::mem::swap(&mut *self.arg_locs.borrow_mut(), &mut ctx.arg_locs);
        std::mem::swap(&mut *self.exc.borrow_mut(), &mut ctx.exc);
        std::mem::swap(&mut *self.error_stack.borrow_mut(), &mut ctx.error_stack);
        self.oo.borrow_mut().swap_exec(&mut ctx.oo);
        let ns = self.current_ns.replace(ctx.current_ns);
        ctx.current_ns = ns;
        let rd = self.recursion_depth.replace(ctx.recursion_depth);
        ctx.recursion_depth = rd;
        let rc = self.return_code.replace(ctx.return_code);
        ctx.return_code = rc;
        let rl = self.return_level.replace(ctx.return_level);
        ctx.return_level = rl;
        std::mem::swap(
            &mut *self.return_options.borrow_mut(),
            &mut ctx.return_options,
        );
        std::mem::swap(
            &mut *self.array_operation_targets.borrow_mut(),
            &mut ctx.array_operation_targets,
        );
        std::mem::swap(
            &mut *self.active_var_trace_scopes.borrow_mut(),
            &mut ctx.active_var_trace_scopes,
        );
        std::mem::swap(
            &mut *self.compiled_literals.borrow_mut(),
            &mut ctx.compiled_literals,
        );
        ctx.evaluation = self.evaluation.replace(ctx.evaluation);
        ctx.proc_body = self.proc_body.replace(ctx.proc_body);
        let ed = self.eval_depth.replace(ctx.eval_depth);
        ctx.eval_depth = ed;
        let el = self.error_line.replace(ctx.error_line);
        ctx.error_line = el;
    }

    /// Swap the execution context of the coroutine named `name` with the live
    /// interpreter context (the resume/yield handoff in `cmd_coro`). A no-op if
    /// the coroutine is gone. The registry borrow is released before any
    /// blocking handoff.
    pub(crate) fn coro_swap_named(&self, name: &[u8]) {
        // Take the context out (releasing the registry borrow), swap, put back —
        // so `swap_coro_ctx`'s RefCell touches never overlap the registry borrow.
        let taken = self
            .coros
            .borrow_mut()
            .get_mut(name)
            .map(|e| std::mem::replace(&mut e.context, CoroContext::placeholder()));
        if let Some(mut ctx) = taken {
            self.swap_coro_ctx(&mut ctx);
            if let Some(e) = self.coros.borrow_mut().get_mut(name) {
                e.context = ctx;
            }
        }
    }

    /// A second owning handle to the same interpreter state (an `Rc` clone) —
    /// handed to a coroutine worker thread (`cmd_coro`).
    pub(crate) fn clone_handle(&self) -> Interp {
        Interp(Rc::clone(&self.0))
    }

    /// Whether `name` resolves to a command in the current namespace.
    pub(crate) fn command_exists(&self, name: &[u8]) -> bool {
        self.namespaces
            .borrow()
            .resolve(self.current_ns.get(), name)
            .is_some()
    }

    /// Register coroutine command `name` (its invocation resumes it).
    pub(crate) fn register_coroutine_command(&mut self, name: &[u8]) {
        self.ns_register(name, Command::Builtin(crate::cmd_coro::coro_resume_command));
    }

    /// Process queued background errors (called by `update`): invoke the
    /// `interp bgerror` handler as `{*}$handler $msg $options` for each.
    pub(crate) fn process_bg_errors(&mut self) {
        loop {
            let report = self.bg_queue.borrow_mut().next_report();
            let Some((msg, options)) = report else {
                break;
            };
            let result = self.result_bytes();
            let saved = self.save_trace_completion();
            let code = if self.pending_delete.get() {
                self.refuse_bg_error(&msg, &options)
            } else {
                self.deliver_bg_error(&msg, &options)
            };
            self.restore_trace_completion(saved);
            self.set_result_bytes(&result);
            if code == Code::Break {
                self.bg_queue.borrow_mut().discard();
                break;
            }
        }
    }

    /// The handler's words for one report, as one list object.
    fn bg_handler_call(&self, message: &[u8], options: &[u8]) -> *mut TclObj {
        let mut words = crate::parse::split_list(&self.bgerror_handler())
            .expect("validated background-error prefix");
        words.push(message.to_vec());
        words.push(options.to_vec());
        let argv: Vec<_> = words
            .iter()
            .map(|word| obj::new_string_bytes(word))
            .collect();
        crate::list::new_list_obj(&argv)
    }

    fn deliver_bg_error(&mut self, message: &[u8], options: &[u8]) -> Code {
        self.end_error_episode();
        if !self.runtime_version().has_return_options_dictionary() {
            let opts = obj::new_string_bytes(options);
            for (option, variable) in [(b"-errorinfo", b"errorInfo"), (b"-errorcode", b"errorCode")]
            {
                if let Ok(Some(value)) = crate::dict::dict_get(opts, option) {
                    self.set_global_raw(variable, &obj_bytes(value));
                }
            }
            drop_fresh(opts);
            return self.invoke_bgerror(message);
        }
        let call = self.bg_handler_call(message, options);
        let code = self.eval_uplevel_obj(0, call);
        if code == Code::Error {
            self.report_handler_error();
        }
        drop_fresh(call);
        code
    }

    /// Report a completion whose interpreter an earlier report's handler
    /// deleted.
    fn refuse_bg_error(&mut self, message: &[u8], options: &[u8]) -> Code {
        if self.runtime_version().has_return_options_dictionary() {
            self.end_error_episode();
            let call = self.bg_handler_call(message, options);
            self.set_result_bytes(tcl_cmd_core::event::DELETED_INTERPRETER.as_bytes());
            self.log_command_bytes(1, &obj_bytes(call));
            self.report_handler_error();
            drop_fresh(call);
        }
        Code::Error
    }

    /// Write a failed handler's trace to stderr.
    fn report_handler_error(&mut self) {
        let mut diagnostic = b"error in background error handler:\n".to_vec();
        diagnostic.extend_from_slice(&self.error_info());
        self.report_background_stderr(&diagnostic);
    }

    /// Call the script's `bgerror`. One that fails is answered by a safe
    /// interpreter's hidden `bgerror`, and otherwise reported to stderr.
    pub(crate) fn invoke_bgerror(&mut self, message: &[u8]) -> Code {
        let argv = [
            obj::new_string_bytes(b"::bgerror"),
            obj::new_string_bytes(message),
        ];
        for word in argv {
            // SAFETY: a live fresh object, released below.
            unsafe { obj::incr_ref_count(word) };
        }
        let call = crate::list::new_list_obj(&argv);
        let code = self.eval_uplevel_obj(0, call);
        drop_fresh(call);
        let failure = self.result_bytes();
        self.end_error_episode();
        let code = if code != Code::Error {
            code
        } else {
            if self.is_safe() {
                let _ = self.invoke_hidden(b"bgerror", &argv);
                self.end_error_episode();
            } else if self.resolve_dispatchable(GLOBAL, b"bgerror").is_some() {
                let mut diagnostic =
                    b"bgerror failed to handle background error.\n    Original error: ".to_vec();
                diagnostic.extend_from_slice(message);
                diagnostic.extend_from_slice(b"\n    Error in bgerror: ");
                diagnostic.extend_from_slice(&failure);
                self.report_background_stderr(&diagnostic);
            } else if let Some(info) = self.var_get(b"::errorInfo").map(obj_bytes) {
                self.report_background_stderr(&info);
            }
            Code::Ok
        };
        release_all(&argv);
        code
    }

    fn report_background_stderr(&self, text: &[u8]) {
        if !self.is_safe() {
            let host = self.host();
            host.stdio().write_stderr(text);
            host.stdio().write_stderr(b"\n");
        }
    }

    /// Pre-seed the error trace for `error msg info ?code?` / `throw`: the result
    /// is `msg`, the trace starts at `info` (so the throwing command is **not**
    /// re-logged — `ERR_ALREADY_LOGGED`), and `-errorcode` is `code`. Returns
    /// [`Code::Error`].
    pub(crate) fn raise_with_info(&mut self, msg: &[u8], info: &[u8], code: &[u8]) -> Code {
        self.set_result_bytes(msg);
        *self.exc.borrow_mut() = ExceptionState {
            info: Some(info.to_vec()),
            code: code.to_vec(),
            code_explicit: false,
            already_logged: true,
            logged_through_frames: false,
            arity: None,
        };
        Code::Error
    }

    /// Begin a fresh error whose result the caller has already set, with
    /// `-errorcode` `code` and an empty trace (it accumulates as the error
    /// unwinds). Used by `error msg`/`throw`. Returns [`Code::Error`].
    pub(crate) fn set_error_state(&mut self, code: &[u8]) -> Code {
        *self.exc.borrow_mut() = ExceptionState {
            info: None,
            code: code.to_vec(),
            code_explicit: false,
            already_logged: false,
            logged_through_frames: false,
            arity: None,
        };
        Code::Error
    }

    /// Apply the error-related options of a `return -code error` to the live
    /// exception state (`TclProcessReturn`'s `TCL_ERROR` arm). This populates the
    /// interp's errorInfo/errorCode/errorStack — *not* the `::errorInfo`/
    /// `::errorCode` globals, which are written only when the error is actually
    /// reported (caught as code 1 / reaching the top level). An explicit non-empty
    /// `-errorinfo` is taken verbatim and marks the error already-logged (so the
    /// unwind does not append a `while executing` frame); otherwise the trace
    /// accumulates normally. `-errorcode` defaults to `NONE`; a valid `-errorstack`
    /// replaces the built stack.
    pub(crate) fn process_return_error(
        &mut self,
        errorinfo: Option<&[u8]>,
        errorcode: Option<&[u8]>,
        errorstack: Option<&[u8]>,
    ) {
        let (info, already_logged) = match errorinfo {
            Some(i) if !i.is_empty() => (Some(i.to_vec()), true),
            _ => (None, false),
        };
        self.error_is_body_fault.set(false);
        *self.exc.borrow_mut() = ExceptionState {
            info,
            code: errorcode.unwrap_or(b"NONE").to_vec(),
            code_explicit: errorcode.is_some(),
            already_logged,
            logged_through_frames: false,
            arity: None,
        };
        if let Some(es) = errorstack.filter(|_| self.runtime_version().has_error_stack()) {
            if let Ok(parts) = validate_error_stack(crate::parse::split_list(es)) {
                let _ = self.error_stack.borrow_mut().adopt(parts);
            }
        }
    }

    /// Append one `while executing` / `invoked from within` frame for the command
    /// `src[cmd.start..cmd.end]` as an error unwinds through it — the
    /// `TclLogCommandInfo` mirror (`tclNamesp.c`). A no-op (consuming the flag)
    /// when the command was already logged deeper in the same script; otherwise
    /// it computes the 1-based source line, seeds `errorInfo` from the result on
    /// the first frame, truncates the command to 150 bytes (`...` on overflow),
    /// and sets `already_logged`.
    fn log_command_info(&mut self, src: &[u8], cmd: &parse::Command) {
        // The same guard [`log_command_bytes`] applies. Repeated here so the
        // already-logged path — the common one on a deep unwind — skips the
        // newline scan `line_of` costs.
        if self.exc.borrow().already_logged {
            return;
        }
        self.log_command_bytes(line_of(src, cmd.start), &src[cmd.start..cmd.end]);
    }

    /// [`log_command_info`](Self::log_command_info) over the command's bytes
    /// and its 1-based line within the enclosing script.
    ///
    /// The one implementation of C's `TclLogCommandInfo`, shared by the eval
    /// loop and by `tcl_codegen_log_command` — so `error_line` keeps its
    /// single writer, and a compiled statement gets the identical
    /// `already_logged` protocol, error-stack entry, and 150-byte truncation
    /// rather than a second, drifting copy of them.
    pub(crate) fn log_command_bytes(&mut self, raw_line: u32, cmd_bytes: &[u8]) {
        // Already logged deeper in the same script (e.g. an inner `[cmd]` subst,
        // or an inline `if`/`while` body): the enclosing command is the same C
        // bytecode frame, so it is *not* re-logged. The flag stays set and is
        // cleared only at a real frame boundary (`make_proc_error` /
        // `append_body_frame`), which is what lets the proc-*call* command log.
        if self.exc.borrow().already_logged {
            return;
        }
        self.error_is_body_fault.set(false);
        // TIP 348: record this frame's inner context / uplevel boundary into the
        // error stack (the errorStack half of C's `Tcl_LogCommandInfo`).
        self.error_stack_log(cmd_bytes);
        self.exc.borrow_mut().arity = None;
        // errorLine, measured against the enclosing `codePtr->source` (C's
        // `TclLogCommandInfo`): the command's file-absolute line
        // (`line_base + 1 + count('\n')`) minus the proc/eval body's base, so an
        // inline `catch`/`if` body's commands still report their proc-body line.
        // This is the *only* writer of `error_line`; it persists across `catch`
        // and a subsequent `error msg info`.
        let line = self.cmd_frames.borrow().last().map_or(raw_line, |f| {
            (f.place.line_base + raw_line)
                .saturating_sub(f.proc_line_base)
                .max(1)
        });
        self.error_line.set(line);
        let started = self.exc.borrow().info.is_some();
        if !started {
            // First frame: errorInfo is seeded from the error message (the result).
            let msg = self.result_bytes();
            self.exc.borrow_mut().info = Some(msg);
        }
        let verb: &[u8] = if started {
            b"invoked from within"
        } else {
            b"while executing"
        };
        let overflow = cmd_bytes.len() > 150;
        let slice = if overflow {
            &cmd_bytes[..150]
        } else {
            cmd_bytes
        };
        let mut exc = self.exc.borrow_mut();
        let buf = exc.info.as_mut().expect("seeded above");
        buf.extend_from_slice(b"\n    ");
        buf.extend_from_slice(verb);
        buf.extend_from_slice(b"\n\"");
        buf.extend_from_slice(slice);
        if overflow {
            buf.extend_from_slice(b"...");
        }
        buf.push(b'"');
        exc.already_logged = true;
        drop(exc);
        // Pre-8.5 compatibility (C's `TclLogCommandInfo`, tclNamesp.c): if user
        // code traces `::errorInfo` for writes, push the value out to the variable
        // *now*, mid-unwind — firing the write trace while the failing command's
        // call frame is still live (so the handler's `info level` sees it). Skipped
        // (no var write) when nothing traces `::errorInfo`, so the normal path
        // still publishes once, at the `catch`/top level.
        if self.errorinfo_has_write_trace() {
            let info = self.error_info();
            let ei = new_string(&info);
            if self.var_set(b"::errorInfo", ei).is_err() {
                drop_fresh(ei);
            }
        }
    }

    /// Whether `::errorInfo` carries a user write-trace — C's `TclIsVarTraced`
    /// gate in `TclLogCommandInfo` (we install no core `EstablishErrorInfoTraces`,
    /// so any matching write trace qualifies).
    fn errorinfo_has_write_trace(&self) -> bool {
        if self.traces.borrow().traces.is_empty() {
            return false;
        }
        // Same `(home, simple name)` key registration and firing use — a
        // literal `::errorInfo` here would miss every trace now that traces
        // are keyed by the resolved variable rather than the spelling.
        let home = self.trace_identity(b"::errorInfo");
        self.traces
            .borrow()
            .traces
            .iter()
            .any(|t| crate::cmd_trace::matches(t, &home, None, b"write"))
    }

    /// Append the `(procedure "NAME" line N)` / `(lambda term "..." line N)`
    /// frame when a proc/lambda body unwinds with an error (`MakeProcError` /
    /// `MakeLambdaError`, `tclProc.c`), then clear `already_logged` so the
    /// proc-call command itself is logged by its enclosing eval. The line is the
    /// body-relative `error_line` the innermost body command recorded.
    fn make_proc_error(&mut self, frame: ProcFrame) {
        // `(procedure "NAME" line N)` / `(lambda term "NAME" line N)` — the name
        // quoted, truncated to 60 bytes (`...` on overflow).
        // Append a name quoted and truncated to 60 bytes (`...` on overflow),
        // C's ELLIPSIFY.
        fn push_ellipsified(out: &mut Vec<u8>, name: &[u8]) {
            let overflow = name.len() > 60;
            out.push(b'"');
            out.extend_from_slice(if overflow { &name[..60] } else { name });
            if overflow {
                out.extend_from_slice(b"...");
            }
            out.push(b'"');
        }
        let inner = match frame {
            ProcFrame::Proc(n) | ProcFrame::Lambda(n) => {
                let kind: &[u8] = if matches!(frame, ProcFrame::Lambda(_)) {
                    b"lambda term"
                } else {
                    b"procedure"
                };
                let mut inner = Vec::with_capacity(kind.len() + n.len() + 8);
                inner.extend_from_slice(kind);
                inner.push(b' ');
                push_ellipsified(&mut inner, n);
                inner
            }
            ProcFrame::Method {
                kind, owner, what, ..
            } => {
                // `KIND "OWNER" method "NAME"` / `KIND "OWNER" constructor`.
                let mut inner = Vec::new();
                inner.extend_from_slice(kind);
                inner.push(b' ');
                push_ellipsified(&mut inner, owner);
                match what {
                    MethodFrameWhat::Named(name) => {
                        inner.extend_from_slice(b" method ");
                        push_ellipsified(&mut inner, name);
                    }
                    MethodFrameWhat::Constructor => inner.extend_from_slice(b" constructor"),
                    MethodFrameWhat::Destructor => inner.extend_from_slice(b" destructor"),
                }
                inner
            }
        };
        self.append_frame_line(&inner);
        self.exc.borrow_mut().pass_procedure();
    }

    /// Append a `("LABEL" body line N)` frame (the `eval`/`uplevel`/`foreach`
    /// body trace, e.g. `("eval" body line 1)`), then clear `already_logged` so
    /// the enclosing command logs. C emits these for script bodies that evaluate
    /// through a fresh `CmdFrame` (`eval`/`uplevel`/`foreach`), unlike the
    /// inline-compiled `if`/`while`/`for`/`switch`.
    pub(crate) fn append_body_frame(&mut self, label: &[u8]) {
        // The `"label" body` shape: `("eval" body line N)`.
        let mut inner = Vec::with_capacity(label.len() + 8);
        inner.push(b'"');
        inner.extend_from_slice(label);
        inner.extend_from_slice(b"\" body");
        self.append_frame_line(&inner);
        self.exc.borrow_mut().pass_frame();
    }

    /// Append the `(in namespace eval "<fqn>" script line N)` errorInfo frame
    /// when a `namespace eval` (`command` `eval`) or `namespace inscope` body
    /// unwinds with an error (C's `NsEval_Callback`), then clear
    /// `already_logged` so the command itself logs.
    pub(crate) fn append_namespace_eval_frame(&mut self, command: &str, fqn: &[u8]) {
        let inner =
            tcl_cmd_core::namespace::script_frame_text(command, fqn, self.runtime_version());
        self.append_frame_line(&inner);
        self.exc.borrow_mut().pass_frame();
    }

    /// Shared tail of the `(... line N)` frames: append `"\n    (<inner> line
    /// <N>)"` to `errorInfo` (seeding it from the result message if no frame has
    /// been logged yet), where `inner` is the caller-built body — e.g.
    /// `procedure "p"`, `lambda term "..."`, or `"eval" body`.
    /// Clear `already_logged` after adding a frame at a real frame boundary
    /// (e.g. an OO definition script), so the enclosing command logs its own
    /// `invoked from within` frame.
    pub(crate) fn clear_error_logged(&self) {
        self.exc.borrow_mut().pass_frame();
    }

    /// Keep the error logged past every frame up to a procedure's.
    #[cfg(have_tommath)]
    pub(crate) fn keep_error_logged(&self) {
        let mut exc = self.exc.borrow_mut();
        exc.already_logged = true;
        exc.logged_through_frames = true;
    }

    /// Append `"\n    (parsing lambda expression \"<name>\")"` to errorInfo — the
    /// `apply` lambda-parse failure frame (C's `Tcl_AppendObjToErrorInfo` in
    /// `Tcl_ApplyObjCmd`). Unlike [`append_frame_line`](Self::append_frame_line)
    /// it carries no `line N` suffix. Clears `already_logged` so the enclosing
    /// `apply` command still logs its own `invoked from within` frame.
    pub(crate) fn append_lambda_parse_frame(&mut self, name: &[u8]) {
        if self.exc.borrow().info.is_none() {
            let msg = self.result_bytes();
            self.exc.borrow_mut().info = Some(msg);
        }
        {
            let mut exc = self.exc.borrow_mut();
            let buf = exc.info.as_mut().expect("seeded above");
            buf.extend_from_slice(b"\n    (parsing lambda expression \"");
            buf.extend_from_slice(name);
            buf.extend_from_slice(b"\")");
        }
        self.exc.borrow_mut().pass_frame();
    }

    pub(crate) fn append_frame_line(&mut self, inner: &[u8]) {
        let line = self.error_line.get();
        if self.exc.borrow().info.is_none() {
            let msg = self.result_bytes();
            self.exc.borrow_mut().info = Some(msg);
        }
        let mut exc = self.exc.borrow_mut();
        let buf = exc.info.as_mut().expect("seeded above");
        buf.extend_from_slice(b"\n    (");
        buf.extend_from_slice(inner);
        buf.extend_from_slice(b" line ");
        buf.extend_from_slice(line.to_string().as_bytes());
        buf.push(b')');
    }

    /// Log the command `argv`, whose words are all the source there is of it, for
    /// the error it completed with, and let the command around it log itself.
    pub(crate) fn log_body_command(&mut self, argv: &[*mut TclObj]) {
        let list = crate::list::new_list_obj(argv);
        let text = obj_bytes(list);
        drop_fresh(list);
        self.log_command_bytes(1, &text);
        self.clear_error_logged();
    }

    /// The error trace so far.
    pub(crate) fn error_trace(&self) -> Option<Vec<u8>> {
        self.exc.borrow().info.clone()
    }

    /// Go on with an earlier trace for the error raised now.
    pub(crate) fn keep_error_trace(&self, trace: Option<Vec<u8>>) {
        if trace.is_some() {
            self.exc.borrow_mut().info = trace;
        }
    }

    /// Forget the trace so far: the error raised next replaces its error.
    pub(crate) fn keep_new_error_only(&self) {
        let mut exc = self.exc.borrow_mut();
        exc.info = None;
        exc.already_logged = false;
    }

    /// Forget the error so far: a compiled command's instruction `inner`
    /// raised the one that replaces it.
    pub(crate) fn restart_error(&self, inner: &str) {
        self.keep_new_error_only();
        if self.runtime_version().has_error_stack() {
            let mut stack = self.error_stack.borrow_mut();
            stack.restart_inner(b"INNER".to_vec(), inner.as_bytes().to_vec());
        }
    }

    /// Append a frame with no `line N` suffix — `"\n    (<text>)"`, e.g.
    /// `("for" initial command)` / `("for" loop-end command)` (C's
    /// `Tcl_AddErrorInfo` for the `for` init/next scripts) — seeding errorInfo
    /// from the result if needed, then clear `already_logged` so the enclosing
    /// command logs its own `invoked from within` frame.
    pub(crate) fn append_frame_noline(&mut self, text: &[u8]) {
        if self.exc.borrow().info.is_none() {
            let msg = self.result_bytes();
            self.exc.borrow_mut().info = Some(msg);
        }
        {
            let mut exc = self.exc.borrow_mut();
            let buf = exc.info.as_mut().expect("seeded above");
            buf.extend_from_slice(b"\n    (");
            buf.extend_from_slice(text);
            buf.push(b')');
        }
        self.exc.borrow_mut().pass_frame();
    }

    /// Append a literal `"\n    <text>"` errorInfo context line. Ensemble
    /// unknown-handler result diagnostics use this Tcl_AddErrorInfo shape (no
    /// parentheses and no line suffix), then allow the enclosing command to log
    /// its ordinary `invoked from within` frame.
    fn append_error_info_context(&mut self, text: &[u8]) {
        if self.exc.borrow().info.is_none() {
            let msg = self.result_bytes();
            self.exc.borrow_mut().info = Some(msg);
        }
        {
            let mut exc = self.exc.borrow_mut();
            let buf = exc.info.as_mut().expect("seeded above");
            buf.extend_from_slice(b"\n    ");
            buf.extend_from_slice(text);
        }
        self.exc.borrow_mut().pass_frame();
    }

    /// The current accumulated `errorInfo` (for `catch`'s `-errorinfo`): the
    /// trace if any frame was logged, else the bare error message.
    pub(crate) fn error_info(&self) -> Vec<u8> {
        let info = self.exc.borrow().info.clone();
        info.unwrap_or_else(|| self.result_bytes())
    }

    /// Capture the error trace state (`errorInfo`/`errorCode` accumulation), so a
    /// command run in a *different* flow can transplant it into this one. Used by
    /// `coroprobe`: the probe runs in the coroutine's (swapped-in) exception
    /// state, but its error must surface in the *caller's* trace once that state
    /// is swapped back out.
    pub(crate) fn snapshot_error(&self) -> ErrorSnapshot {
        let exc = self.exc.borrow();
        ErrorSnapshot {
            info: exc.info.clone(),
            code: exc.code.clone(),
            code_explicit: exc.code_explicit,
            stack: self.error_stack.borrow().clone(),
        }
    }

    /// Restore an [`ErrorSnapshot`] captured by [`snapshot_error`] into this
    /// flow's exception state (the trace continues from there — e.g. `coroprobe`
    /// then appends its own `(injected coroutine probe command)` frame).
    pub(crate) fn restore_error(&self, snap: ErrorSnapshot) {
        let mut exc = self.exc.borrow_mut();
        exc.info = snap.info;
        exc.code = snap.code;
        exc.code_explicit = snap.code_explicit;
        *self.error_stack.borrow_mut() = snap.stack;
    }

    /// `info frame` (no arg): the depth of the source-location stack.
    pub(crate) fn cmd_frame_depth(&self) -> usize {
        self.resumer_frames(<[CmdFrame]>::len).iter().sum::<usize>()
            + self.cmd_frames.borrow().len()
    }

    /// What `read` makes of the `info frame` stack of each flow around the
    /// running coroutine, outermost first: that of the first resumer, then
    /// those of the coroutines that resumed one another.
    fn resumer_frames<T>(&self, read: impl Fn(&[CmdFrame]) -> T) -> Vec<T> {
        let coroutines = self.coros.borrow();
        let mut running: Vec<_> = coroutines
            .values()
            .filter_map(|entry| Some((entry.running?, &entry.context.cmd_frames)))
            .collect();
        running.sort_by_key(|(order, _)| *order);
        running.iter().map(|(_, frames)| read(frames)).collect()
    }

    /// The `info frame N` description for stack position `n` (C's level
    /// arithmetic: `n > 0` is absolute, 1-based from the root; `n <= 0` is
    /// relative to the current top, `0` = current). Returns the dict's
    /// (key, value) pairs in C's key order (`type line [file] cmd [proc]
    /// level`), or `None` if out of range.
    pub(crate) fn cmd_frame_info(&self, n: i64) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
        let depth = self.cmd_frame_depth() as i64;
        let pos = if n > 0 { n } else { depth + n };
        if pos < 1 || pos > depth {
            return None;
        }
        let cmd_frames = self.cmd_frames.borrow();
        let index = (pos - 1) as usize;
        let own = (index + cmd_frames.len()).checked_sub(depth as usize);
        let resumer;
        let f = if let Some(own) = own {
            &cmd_frames[own]
        } else {
            resumer = self.resumer_frames(<[CmdFrame]>::to_vec).concat();
            &resumer[index]
        };
        let mut pairs = vec![
            (b"type".to_vec(), f.kind.as_bytes().to_vec()),
            (
                b"line".to_vec(),
                (f.line + f.line_folds).to_string().into_bytes(),
            ),
        ];
        if let Some(file) = &f.file {
            pairs.push((b"file".to_vec(), file.to_vec()));
        }
        pairs.push((b"cmd".to_vec(), f.cmd.clone()));
        // A TclOO method frame reports `method`/`class`|`object` (the declarer),
        // and an `apply` lambda reports `lambda <expr>`, in place of `proc`
        // (C's `TclInfoFrame`).
        if let Some((method, kind, declarer)) = &f.oo {
            if !method.is_empty() {
                pairs.push((b"method".to_vec(), method.clone()));
            }
            // Empty once the declarer is destroyed.
            pairs.push((kind.clone(), self.oo_name(*declarer)));
        } else if let Some(l) = &f.lambda {
            pairs.push((b"lambda".to_vec(), l.clone()));
        } else if let Some(name) = f.proc.as_ref().and_then(|p| self.procedure_name(p)) {
            pairs.push((b"proc".to_vec(), name));
        }
        // `level` is the distance from the current call level — but C only adds
        // it when the frame's CallFrame is *reachable* from the current var frame
        // by walking the caller chain (`TclInfoFrame`). A frame bypassed by an
        // `uplevel` redirection (e.g. the proc that called `uplevel`, when viewed
        // from the uplevel'd callee) is off the chain and omits `level`, even
        // though it shares a level with a chain frame. `omit_level` short-circuits
        // the explicit `uplevel`-body case (C's `framePtr->framePtr == NULL`).
        if !f.omit_level {
            let frames = self.frames.borrow();
            // A coroutine's call frames stand on the global one alone.
            let reachable = if own.is_some() {
                frames.caller_chain_indices().contains(&f.frame_index)
            } else {
                f.frame_index == 0
            };
            if reachable {
                let level = frames.current_level().saturating_sub(f.level);
                pairs.push((b"level".to_vec(), level.to_string().into_bytes()));
            }
        }
        Some(pairs)
    }

    /// Capture the error result and exception chain for child evaluation or
    /// cleanup that must restore the original error.
    pub(crate) fn error_snapshot(&self) -> ErrorResultSnapshot {
        ErrorResultSnapshot {
            result: self.result_bytes(),
            exception: self.exc.borrow().clone(),
            during: self.during_opts().map(obj_bytes),
        }
    }

    /// This interpreter's error, for the interpreter that called into it.
    pub(crate) fn error_transfer(&self) -> ErrorTransfer {
        ErrorTransfer {
            error: self.error_snapshot(),
            line: self.error_line(),
            stack: self.error_stack.borrow().entries().to_vec(),
        }
    }

    /// Raise the error another interpreter handed back (C's
    /// `Tcl_TransferResult`): the trace goes on from its trace, so the command
    /// running here is logged next.
    pub(crate) fn adopt_error(&mut self, transfer: ErrorTransfer) {
        let ErrorTransfer {
            mut error,
            line,
            stack,
        } = transfer;
        error.exception.pass_procedure();
        error
            .exception
            .info
            .get_or_insert_with(|| error.result.clone());
        self.error_restore(error);
        self.error_line.set(line);
        let release = self.runtime_version();
        if child_error_needs_frame(release, line, &self.error_info()) {
            self.append_body_frame(CHILD_BODY.as_bytes());
        }
        let _ = self.error_stack.borrow_mut().adopt(stack);
    }

    /// Restore a previously taken [`error_snapshot`](Self::error_snapshot).
    pub(crate) fn error_restore(&mut self, snap: ErrorResultSnapshot) {
        self.set_result_bytes(&snap.result);
        *self.exc.borrow_mut() = snap.exception;
        if let Some(during) = snap.during {
            self.set_during(new_string(&during));
        } else {
            self.clear_during();
        }
    }

    /// The current `errorCode` (for `catch`'s `-errorcode`): the stamped value,
    /// or `NONE`.
    pub(crate) fn error_code(&self) -> Vec<u8> {
        let exc = self.exc.borrow();
        if exc.code.is_empty() && !exc.code_explicit {
            b"NONE".to_vec()
        } else {
            exc.code.clone()
        }
    }

    /// Mark the live error's `-errorcode` as explicitly supplied (so an explicit
    /// empty code is preserved instead of defaulting to `NONE`; error-4.5).
    pub(crate) fn mark_error_code_explicit(&mut self) {
        self.exc.borrow_mut().code_explicit = true;
    }

    /// Record one command frame into the TIP 348 error stack as an error unwinds
    /// (`Tcl_LogCommandInfo`'s errorStack half). On the first log of a new error
    /// episode (`reset_error_stack`), the stack is cleared and seeded with `INNER
    /// <command>`. Then, if the active frame is an `uplevel`-redirected one
    /// (`framePtr != varFramePtr`), an `UP <delta>` entry is appended, and a
    /// `CALL <info level 0>` entry where a proc, lambda or method frame runs it.
    pub(crate) fn error_stack_log(&self, command: &[u8]) {
        if !self.runtime_version().has_error_stack() {
            return;
        }
        let mut es = self.error_stack.borrow_mut();
        let _ = es.begin_inner(b"INNER".to_vec(), command.to_vec());
        let (top, active) = {
            let f = self.frames.borrow();
            (f.top_level(), f.current_level())
        };
        if top > active {
            let _ = es.push_pair(b"UP".to_vec(), (top - active).to_string().into_bytes());
        } else if let Some(words) = self.level_words(active) {
            let mut call = Vec::new();
            for (i, word) in words.iter().enumerate() {
                if i > 0 {
                    call.push(b' ');
                }
                crate::list::append_list_element(&mut call, &obj_bytes(word.as_ptr()), i == 0);
            }
            let _ = es.push_pair(b"CALL".to_vec(), call);
        }
    }

    /// Render the TIP 348 error stack as a Tcl list (`info errorstack` / the
    /// options-dict `-errorstack` value).
    pub(crate) fn error_stack_value(&self) -> Vec<u8> {
        let es = self.error_stack.borrow();
        let mut buf = Vec::new();
        for (i, e) in es.entries().iter().enumerate() {
            if i > 0 {
                buf.push(b' ');
            }
            crate::list::append_list_element(&mut buf, e, false);
        }
        buf
    }

    /// The innermost error command's 1-based source line.
    pub(crate) fn error_line(&self) -> u32 {
        self.error_line.get()
    }

    /// Mark the start of a new error episode (C's `iPtr->resetErrorStack = 1`,
    /// set by `Tcl_ResetResult`): the *next* logged command rebuilds the stack.
    /// The current contents are kept until then (so `info errorstack` after a
    /// `catch` still reports the last error).
    pub(crate) fn mark_error_stack_reset(&self) {
        self.error_stack.borrow_mut().mark_reset();
    }

    /// Publish the accumulated trace to the `::errorInfo`/`::errorCode` globals
    /// and reset the accumulator for the next error. Called when the error is
    /// caught (`catch`) or reaches the outermost eval.
    fn publish_error(&mut self) {
        let info = self.error_info();
        let code = self.error_code();
        let ei = new_string(&info);
        if self.var_set(b"::errorInfo", ei).is_err() {
            drop_fresh(ei);
        }
        let ec = new_string(&code);
        if self.var_set(b"::errorCode", ec).is_err() {
            drop_fresh(ec);
        }
        self.end_error_episode();
    }

    /// Publish the error `code` stands for as far as it has been logged, as C
    /// keeps `errorInfo` and `errorCode` current while an error unwinds.
    fn publish_unwinding_error(&mut self, code: Option<Code>) {
        if code != Some(Code::Error) || self.exc.borrow().info.is_none() {
            return;
        }
        for (name, value) in [
            (&b"::errorInfo"[..], self.error_info()),
            (b"::errorCode", self.error_code()),
        ] {
            let value = new_string(&value);
            if self.var_set(name, value).is_err() {
                drop_fresh(value);
            }
        }
    }

    /// Forget an error whose completion has been consumed.
    pub(crate) fn end_error_episode(&mut self) {
        *self.exc.borrow_mut() = ExceptionState::default();
        // The exception is consumed: drop any `-during` chain link with it.
        self.clear_during();
        // A new error episode starts fresh: the next logged command rebuilds the
        // TIP 348 error stack (C's `Tcl_ResetResult` sets `resetErrorStack`).
        self.mark_error_stack_reset();
    }

    /// Publish + reset, for `catch`/`try` once they have captured the options.
    pub(crate) fn publish_and_reset_error(&mut self) {
        self.error_is_body_fault.set(false);
        self.publish_error();
    }

    /// Stash the `-during` chain link for the next error-options build (TIP 329
    /// exception chaining): `opts` is the options dict of the exception the
    /// just-thrown handler/`finally` exception supersedes. Takes its own owning
    /// reference (releasing any prior link); the caller keeps its own.
    pub(crate) fn set_during(&self, opts: *mut TclObj) {
        // SAFETY: `opts` is a live object; retain it for the field's own ref.
        unsafe { obj::incr_ref_count(opts) };
        if let Some(old) = self.during.replace(Some(opts)) {
            // SAFETY: drop the previously-held link's owning reference.
            unsafe { obj::decr_ref_count(old) };
        }
    }

    /// Drop the pending `-during` chain link, if any (no error to chain).
    pub(crate) fn clear_during(&self) {
        if let Some(old) = self.during.take() {
            // SAFETY: release the field's owning reference.
            unsafe { obj::decr_ref_count(old) };
        }
    }

    /// The pending `-during` chain link (borrowed), for
    /// [`completion_options`](crate::cmd_error::completion_options) to splice
    /// into an error's options dict. `None` when no chaining is active.
    pub(crate) fn during_opts(&self) -> Option<*mut TclObj> {
        let d = self.during.take();
        self.during.set(d);
        d
    }

    // eval

    /// Evaluate through the common outer boundary, projecting the live
    /// completion before applying its publication tail.
    fn eval_str_boundary<T>(
        &mut self,
        src: &[u8],
        evaluation: CommandEvaluation,
        project: impl FnOnce(&mut Self, Code) -> T,
    ) -> T {
        let owned = self.cmd_frames.borrow().is_empty().then(CmdFrame::root);
        self.eval_framed_boundary(src, evaluation, owned, project)
    }

    /// [`Self::eval_str_boundary`] in the `info frame` level `owned`, if any.
    fn eval_framed_boundary<T>(
        &mut self,
        src: &[u8],
        evaluation: CommandEvaluation,
        owned: Option<CmdFrame>,
        project: impl FnOnce(&mut Self, Code) -> T,
    ) -> T {
        if self.eval_depth.get() == 0 {
            self.clear_return_options();
        }
        if owned.is_some() {
            self.next_evaluation.set(Some(evaluation));
        }
        let code = self.eval_script_mode_unpublished(ScriptSource::Bytes(src), owned, false);
        let projected = project(self, code);
        self.finish_outermost_eval(code);
        projected
    }

    /// Evaluate a whole script; the result is left in the interp result. Returns
    /// the completion code of the last command (or `Ok` for an empty script).
    ///
    /// At the true top level (no `info frame` stack yet) this owns the root
    /// `CmdFrame`; nested calls (command substitution `[cmd]`) run in the
    /// enclosing frame and add none — matching C, where `[cmd]` is the same
    /// `cmdFramePtr` level. A proc body / `eval` / `source` body gets its own
    /// frame via [`eval_framed`](Self::eval_framed).
    ///
    /// The script's own commands are evaluated directly, as `Tcl_EvalEx` does;
    /// a nested call takes the evaluation of the script it runs within.
    pub fn eval_str(&mut self, src: &[u8]) -> Code {
        self.eval_str_boundary(src, CommandEvaluation::Direct, |_, code| code)
    }

    /// Evaluate a script and return an owned, byte-preserving completion.
    ///
    /// This is the public host/embedding boundary. The result and live return
    /// options are captured before an outermost error is published and resets
    /// the exception state; Tcl's error globals are still published before this
    /// method returns. No text encoding is applied.
    pub fn eval_completion(&mut self, script: &[u8]) -> tcl_runtime_api::ScriptCompletion {
        self.eval_str_boundary(
            script,
            CommandEvaluation::Direct,
            crate::completion::capture_bytes,
        )
    }

    /// [`Self::eval_completion`] with each command compiled, as `tclsh`
    /// compiles every command its stdin feeds it.
    pub fn eval_compiled_completion(&mut self, script: &[u8]) -> tcl_runtime_api::ScriptCompletion {
        self.eval_str_boundary(
            script,
            CommandEvaluation::Compiled,
            crate::completion::capture_bytes,
        )
    }

    /// One chunk `tclsh` read from its stdin, compiled and evaluated with no
    /// command active: a completion leaving it is settled as C settles one at
    /// `numLevels == 0` (`TclUpdateReturnInfo`, then
    /// `ProcessUnexpectedResult`).
    fn eval_top_level_chunk(&mut self, chunk: &[u8]) -> tcl_runtime_api::ScriptCompletion {
        if self.eval_depth.get() == 0 {
            self.clear_return_options();
        }
        let owned = self.cmd_frames.borrow().is_empty().then(CmdFrame::root);
        if owned.is_some() {
            self.next_evaluation.set(Some(CommandEvaluation::Compiled));
        }
        let code = self.eval_script_mode_unpublished(ScriptSource::Bytes(chunk), owned, false);
        let code = match self.settle_return(code) {
            settled @ (Code::Ok | Code::Error) => settled,
            unexpected => {
                let (message, error_code) = self.unexpected_result(unexpected);
                self.raise_with_info(&message, &message, &error_code)
            }
        };
        let projected = crate::completion::capture_bytes(self, code);
        self.finish_outermost_eval(code);
        projected
    }

    /// The message and error code C's `ProcessUnexpectedResult` gives a
    /// completion code no context takes.
    fn unexpected_result(&self, code: Code) -> (Vec<u8>, Vec<u8>) {
        let message = tcl_cmd_core::error::unexpected_result_message(code.as_int()).into_bytes();
        let error_code = if self.runtime_version().has_unexpected_result_error_codes() {
            format!("TCL UNEXPECTED_RESULT_CODE {}", code.as_int()).into_bytes()
        } else {
            b"NONE".to_vec()
        };
        (message, error_code)
    }

    /// `code`, which the command `cmd` of the script file `tclsh` was given
    /// left, settled as C settles a completion with no command active
    /// (`TclUpdateReturnInfo`, then `ProcessUnexpectedResult`), and an error
    /// it leaves logged against `cmd` (`TclEvalEx`). From 8.5 a `return`
    /// carrying `-errorinfo` has logged its error already; 8.4's
    /// `TclUpdateReturnInfo` leaves the command to log it.
    fn settle_top_level_command(&mut self, src: &[u8], cmd: &parse::Command, code: Code) -> Code {
        let returned = code == Code::Return;
        let code = match self.settle_return(code) {
            settled @ (Code::Ok | Code::Error) => settled,
            unexpected => {
                let (message, error_code) = self.unexpected_result(unexpected);
                self.error_with_code(&message, &error_code)
            }
        };
        if code == Code::Error {
            if returned && !self.runtime_version().has_return_options_dictionary() {
                self.exc.borrow_mut().pass_procedure();
            }
            self.log_command_info(src, cmd);
        }
        code
    }

    /// The commands `tclsh` reads from its stdin `script`: line by line until
    /// the lines read form complete commands
    /// ([`tcl_lexer::stdin_chunk_ends`]), each such chunk evaluated by
    /// [`Self::eval_compiled_completion`]. A chunk that does not complete
    /// normally hands its result to `report`, and the next runs, as `tclsh`
    /// prints the error and reads on; an `exit` ends the run, and an
    /// incomplete last chunk never runs. The completion is the last chunk's.
    pub fn eval_stdin(
        &mut self,
        script: &[u8],
        mut report: impl FnMut(&mut Self, &[u8]),
    ) -> tcl_runtime_api::ScriptCompletion {
        // Reading the script uses the standard channels.
        let _ = self.channels.borrow().config(b"stdin");
        let mut completion = tcl_runtime_api::ScriptCompletion::new(
            tcl_runtime_api::Code::Ok,
            Vec::new(),
            b"-code 0 -level 0".to_vec(),
        );
        let Some(text) = tcl_cmd_core::channel::decode_stdin(
            script,
            self.runtime_version(),
            self.system_encoding(),
        ) else {
            return completion;
        };
        let script = text.as_bytes();
        let mut start = 0;
        for end in tcl_lexer::stdin_chunk_ends(script, &self.lexer_config()) {
            completion = self.eval_top_level_chunk(&script[start..end]);
            start = end;
            if self.exit_pending() {
                break;
            }
            if !completion.is_ok() {
                report(self, &completion.result);
            }
        }
        completion
    }

    /// Evaluate `src` as the body of its own `info frame` level (`frame` is
    /// pushed for the duration). Used by proc calls, `eval`/`uplevel`, and
    /// `source`.
    fn eval_framed(&mut self, src: &[u8], frame: CmdFrame) -> Code {
        let code = self.eval_inlined(src, frame);
        self.continue_leaves_script.set(false);
        code
    }

    /// [`Self::eval_framed`] for a body in the bytecode of the script around it.
    fn eval_inlined(&mut self, src: &[u8], mut frame: CmdFrame) -> Code {
        frame.proc_line_base = frame.place.line_base;
        self.eval_script(src, Some(frame))
    }

    /// [`Self::eval_framed`] before its outermost publication tail. This is
    /// reserved for a source boundary, which must settle `return` first and may
    /// snapshot the resulting completion before publication.
    fn eval_framed_unpublished(&mut self, src: ScriptSource<'_>, mut frame: CmdFrame) -> Code {
        // A freshly pushed frame is its own `codePtr->source`, so `errorLine` is
        // measured from this body's base (an inline `catch`/`if` body, by
        // contrast, shares the enclosing frame via `eval_shared_located_body` and
        // keeps the proc's `proc_line_base`).
        frame.proc_line_base = frame.place.line_base;
        self.eval_script_mode_unpublished(src, Some(frame), false)
    }

    /// The shared command loop. If `owned` is `Some`, it is pushed as this
    /// script's `CmdFrame` and updated to each command as the loop steps through
    /// it (so `info frame` sees the live command/line); an unframed call (`None`,
    /// i.e. command substitution) leaves the enclosing frame untouched.
    fn eval_script(&mut self, src: &[u8], owned: Option<CmdFrame>) -> Code {
        self.eval_script_mode(src, owned, false)
    }

    /// [`eval_script`](Self::eval_script) with an explicit `advance_shared` mode:
    /// when `owned` is `None` but `advance_shared` is set, the enclosing frame is
    /// shared (not pushed — no new level) yet its `line`/`cmd` still advance with
    /// each command. This is the command-substitution case (see
    /// [`eval_command_subst`](Self::eval_command_subst)); the caller sets up and
    /// restores the shared frame's `line_base`.
    fn eval_script_mode(
        &mut self,
        src: &[u8],
        owned: Option<CmdFrame>,
        advance_shared: bool,
    ) -> Code {
        let code =
            self.eval_script_mode_unpublished(ScriptSource::Bytes(src), owned, advance_shared);
        self.finish_outermost_eval(code);
        code
    }

    /// The shared command loop through depth/frame unwind, stopping before the
    /// outermost publication tail. Public result adapters use this seam to
    /// snapshot live return options; ordinary evaluators immediately pass the
    /// code to [`Self::finish_outermost_eval`].
    fn eval_script_mode_unpublished(
        &mut self,
        script: ScriptSource<'_>,
        owned: Option<CmdFrame>,
        advance_shared: bool,
    ) -> Code {
        // Native-stack safety net — see `NATIVE_EVAL_DEPTH_LIMIT`'s doc
        // comment. Checked before incrementing / doing any other setup, so
        // bailing out here needs no unwind: `owned` (not yet pushed) simply
        // drops normally.
        let next_proc_body = self.next_proc_body.replace(false);
        let top_level_file = self.next_top_level_file.replace(false) && owned.is_some();
        if NATIVE_EVAL_DEPTH_LIMIT.exceeded(self.eval_depth.get() + 1) {
            return self.error(b"too many nested evaluations (infinite loop?)");
        }
        let src = script.as_bytes();
        let pushed = owned.is_some();
        let evaluation = self.next_evaluation.take().unwrap_or(if pushed {
            CommandEvaluation::Compiled
        } else {
            self.evaluation.get()
        });
        if let Some(code) = self.poll_cancellation() {
            return code;
        }
        // A release that compiles a script whole refuses it before any of it
        // runs; a procedure body is compiled as its procedure is called, and
        // stdin a chunk at a time.
        if pushed && evaluation == CommandEvaluation::Compiled && !next_proc_body {
            if let Some(failure) = self.compile_failure_84(src, false) {
                return self.raise_compile_failure(&failure, b"");
            }
        }
        self.eval_depth.set(self.eval_depth.get() + 1);
        let outer_evaluation = self.evaluation.replace(evaluation);
        let proc_body = pushed && next_proc_body;
        let outer_proc_body = if pushed {
            self.proc_body.replace(proc_body)
        } else {
            self.proc_body.get()
        };
        let owns_frame = pushed || advance_shared;
        if let Some(f) = owned {
            self.cmd_frames.borrow_mut().push(f);
        }
        let mut last = Code::Ok;
        let commands = script.parse(self.lexer_config());
        if commands.is_empty() {
            // A script with no commands (empty / whitespace / comments only)
            // evaluates to the empty result — `Tcl_EvalEx` resets the result at
            // entry, and with nothing to set it the result is empty. Without this
            // a stale prior result leaks through (e.g. an empty proc body, `eval
            // {}`, or an `lmap`/`foreach` body that produces nothing).
            self.set_result_bytes(b"");
        }
        let mut lines = LineCursor::new(src);
        for cmd in &commands {
            let line = owns_frame.then(|| lines.line_at(cmd.start));
            last = self.eval_command(src, cmd, line);
            if last != Code::Ok {
                if top_level_file {
                    last = self.settle_top_level_command(src, cmd, last);
                }
                break; // error/return/break/continue propagate up
            }
        }
        if pushed {
            self.cmd_frames.borrow_mut().pop();
        }
        self.evaluation.set(outer_evaluation);
        self.proc_body.set(outer_proc_body);
        let depth = self.eval_depth.get() - 1;
        self.eval_depth.set(depth);
        self.cancellation.borrow_mut().finish_evaluation(depth == 0);
        last
    }

    /// Apply the one outermost-evaluation tail after any result/options
    /// projection has observed the live completion state.
    fn finish_outermost_eval(&mut self, code: Code) {
        if self.eval_depth.get() != 0 {
            return;
        }
        // Publish the accumulated trace to the globals so an uncaught error
        // leaves `::errorInfo`/`::errorCode` set, exactly as a `catch` would.
        if code == Code::Error {
            self.publish_error();
        }
    }

    /// A `CmdFrame` for an `eval` body, inheriting the current frame's
    /// kind/proc/level/file context (the body runs in the enclosing CallFrame).
    /// `line_base` is the line of the `eval` command minus one — the body opens
    /// on that line, so in a sourced context its commands stay file-absolute
    /// (e.g. `eval` at file line 5 → its body at line 5). `uplevel`/`source`
    /// override fields ([`eval_uplevel`](Self::eval_uplevel)/
    /// [`eval_sourced`](Self::eval_sourced)).
    fn inherited_cmd_frame(&self) -> CmdFrame {
        let cmd_frames = self.cmd_frames.borrow();
        let top = cmd_frames.last();
        let line_base = top.map_or(0, |f| f.line.saturating_sub(1));
        CmdFrame {
            kind: top.map_or(FrameKind::Eval, |f| f.kind),
            file: top.and_then(|f| f.file.clone()),
            proc: top.and_then(|f| f.proc.clone()),
            level: top.map_or(0, |f| f.level),
            // Inherit the enclosing frame's level-reachability (an inline body
            // of an `uplevel`-redirected script also omits `level`).
            omit_level: top.is_some_and(|f| f.omit_level),
            // An `eval`/body frame runs in the enclosing call frame — inherit its
            // identity so the `info frame` `level` reachability test sees it as
            // the same CallFrame.
            frame_index: top.map_or(0, |f| f.frame_index),
            place: ScriptPlace {
                line_base,
                folded: top.map_or(0, |f| f.line_folds),
                folds: None,
            },
            proc_line_base: line_base,
            cmd: Vec::new(),
            line: 1,
            line_folds: 0,
            substituted: false,
            oo: top.and_then(|f| f.oo.clone()),
            lambda: top.and_then(|f| f.lambda.clone()),
        }
    }

    /// [`Self::eval_control_body`] for a command whose caller knows whether the
    /// release compiles it ([`Self::release_compiles_control`]).
    pub(crate) fn eval_compiled_control_body(&mut self, body: *mut TclObj, compiled: bool) -> Code {
        self.compiled_control_body.set(Some(compiled));
        let code = self.eval_control_body(body);
        self.pass_body_fault(compiled, code)
    }

    /// Let a command that compiled the body `code` left be logged itself when
    /// the body cannot be parsed.
    fn pass_body_fault(&self, compiled: bool, code: Code) -> Code {
        if compiled && code == Code::Error && self.error_is_body_fault() {
            self.clear_error_logged();
        }
        code
    }

    /// The body of a `dict` subcommand, which C locates by the word `before` it,
    /// not counting the subcommand's own (`DictForNRCmd`).
    pub(crate) fn eval_dict_body(
        &mut self,
        before: *mut TclObj,
        body: *mut TclObj,
        compiled: bool,
    ) -> Code {
        self.compiled_control_body.set(Some(compiled));
        let code = self.eval_control_body_at(body, before);
        self.pass_body_fault(compiled, code)
    }

    /// Evaluate a catch or try body and decide whether its compiled exception
    /// range must propagate the original completion. An inline literal shares
    /// that range; a substituted script runs in its own bytecode unit first.
    pub(crate) fn eval_exception_body(
        &mut self,
        body: *mut TclObj,
        literal_if_compiled: Option<bool>,
    ) -> (Code, bool) {
        let depth = self.cmd_frames.borrow().len();
        let frame = (literal_if_compiled == Some(true)).then(|| {
            let shares_frame = depth > 0 && self.is_compiled_literal(body);
            depth + usize::from(!shares_frame)
        });
        let enclosing = self.cancellation_handler_frame.replace(frame);
        let saved_skip = self.skip_inline_handlers.replace(false);
        if literal_if_compiled != Some(true) && !crate::list::is_pure_list(body) {
            self.error_line.set(1);
        }
        if literal_if_compiled == Some(true) && self.arg_loc(body).is_some() {
            self.compiled_control_body.set(Some(true));
        }
        let code = self.eval_control_body(body);
        self.continue_leaves_script.set(false);
        let nested_skip = self.skip_inline_handlers.replace(saved_skip);
        self.cancellation_handler_frame.set(enclosing);

        let completion = if literal_if_compiled.is_some() && code != Code::Ok {
            let loop_cancellation = matches!(code, Code::Break | Code::Continue)
                .then(|| self.poll_cancellation())
                .flatten();
            loop_cancellation.map_or_else(
                || {
                    (
                        code,
                        nested_skip || self.cancellation.borrow_mut().skip_exception_handler(),
                    )
                },
                |canceled| (canceled, true),
            )
        } else {
            (code, false)
        };
        if completion.1 && enclosing == Some(depth) {
            self.skip_inline_handlers.set(true);
        }
        completion
    }

    /// Evaluate an inline **control-command body** (`if`/`while`/`for`/`foreach`/
    /// …). A body that is a located literal (TIP 280) runs as its own
    /// line-advancing source frame at the body's file line, so `info frame`
    /// reports the executing command's true line; a pure list dispatches by
    /// element identity; a dynamic body (a script in a variable) runs as its own
    /// `type eval` level with body-relative lines (C's `TclEvalObjEx` always
    /// pushes a cmdframe — `info frame` reports `line 3` for the body's 3rd line,
    /// not the enclosing command's line).
    pub(crate) fn eval_control_body(&mut self, body: *mut TclObj) -> Code {
        self.eval_control_body_at(body, body)
    }

    /// [`Self::eval_control_body`], a body that is not inlined located by
    /// `word`, another word of the call.
    fn eval_control_body_at(&mut self, body: *mut TclObj, word: *mut TclObj) -> Code {
        let compiled = self.compiled_control_body.take();
        let inline = compiled.unwrap_or_else(|| self.in_proc());
        if crate::list::is_pure_list(body) {
            let frame = self.unlocated_frame();
            return self.dispatch_list_obj(body, frame);
        }
        if !inline {
            self.error_line.set(1);
        }
        // A compiled literal can advance its enclosing frame even when it
        // has only a procedure-relative line, as on stdin.
        let word = if inline { body } else { word };
        if let Some(mut origin) = self.own_literal_origin(word) {
            if word != body {
                origin.place.folds = self.value_folds(body);
            }
            // A command the release compiles inline (inside a proc where its
            // caller cannot say) runs its literal body in the **same** `info
            // frame` level — no new frame, the shared frame's line just
            // advances to each body command (C's bytecode inlining). One it
            // runs evaluates the body as its own frame (`TclEvalObjEx`),
            // matching tclsh's `info frame` depth.
            if inline {
                return self.eval_shared_located_body(&obj_bytes(body), origin.place);
            }
            let frame = self.inherited_cmd_frame().at(origin);
            return self.eval_framed(&obj_bytes(body), frame);
        }
        // As a located body inside a procedure, compiled with the procedure
        // body holding it.
        if inline && self.compiles_locals() {
            self.next_proc_body.set(true);
        }
        let handler_frame = self.cancellation_handler_frame.get();
        let depth = self.cmd_frames.borrow().len();
        if inline && handler_frame == Some(depth) {
            // This body gets a location frame while remaining in the same
            // bytecode unit as the enclosing exception range.
            self.cancellation_handler_frame.set(Some(depth + 1));
        }
        let origin = ScriptOrigin::relative(self.value_folds(body));
        let frame = self.inherited_cmd_frame().at(origin);
        let code = if inline {
            self.eval_inlined(&obj_bytes(body), frame)
        } else {
            self.eval_framed(&obj_bytes(body), frame)
        };
        self.cancellation_handler_frame.set(handler_frame);
        code
    }

    /// Evaluate a located-literal control body that is **inlined** into the
    /// enclosing frame (the in-proc case of [`eval_control_body`]). The enclosing
    /// frame is shared (no new `info frame` level); its `line_base` is shifted so
    /// the body's commands report their own file-absolute lines, then restored.
    /// The body literal lives in the same source as the enclosing frame, so the
    /// frame's `kind`/`file` already match — only the line mapping changes.
    pub(crate) fn eval_shared_located_body(&mut self, body: &[u8], place: ScriptPlace) -> Code {
        let saved = (self.cmd_frames.borrow_mut().last_mut()).map(|top| top.enter(place));
        let Some(saved) = saved else {
            // No enclosing frame to share (shouldn't happen under `in_proc`) —
            // fall back to a body-relative eval rather than panic.
            return self.eval_unlocated_body(body);
        };
        let code = self.eval_script_mode(body, None, true);
        if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
            top.leave(saved);
        }
        code
    }

    /// Whether a literal word a procedure compiles with its body is known to
    /// be one, which it is whether or not a file holds the procedure.
    pub(crate) fn is_compiled_literal(&self, obj: *mut TclObj) -> bool {
        self.in_proc() && self.literal_origin(obj, true).is_some()
    }

    /// Locate a literal word by its index in the original call (or its last
    /// word when `index` is `None`). Definition subcommands may receive a
    /// tail of that call's argument vector.
    pub(crate) fn original_arg_origin(
        &self,
        argv: &[*mut TclObj],
        index: Option<usize>,
    ) -> Option<ScriptOrigin> {
        let argv_end = argv.as_ptr_range().end;
        self.arg_locs
            .borrow()
            .iter()
            .rev()
            .find(|loc| {
                loc.argv_end == argv_end
                    && match index {
                        Some(index) => loc.index == index,
                        None => argv.last() == Some(&loc.obj),
                    }
            })
            .map(|loc| loc.origin.clone())
    }

    /// Point the current shared frame at `word`, an expression written as a
    /// literal, so that the command substitutions in it report the line they
    /// are on (TIP 280). Returns the place to hand back to
    /// [`restore_place`](Self::restore_place).
    #[cfg(have_tommath)]
    pub(crate) fn enter_expression(&self, word: *mut TclObj) -> Option<ScriptPlace> {
        let place = self.literal_origin(word, true)?.place;
        let mut frames = self.cmd_frames.borrow_mut();
        Some(std::mem::replace(&mut frames.last_mut()?.place, place))
    }

    /// Run `evaluate`, which evaluates an operand `lines` below the start of an
    /// expression whose script is at `range` there, at its own line. An expression not `inline` with its
    /// command is code of its own, and its commands run a level down.
    #[cfg(have_tommath)]
    pub(crate) fn eval_expression_operand<T>(
        &mut self,
        lines: u32,
        range: std::ops::Range<usize>,
        place: ExpressionPlace,
        evaluate: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if place == ExpressionPlace::Inline || self.cmd_frames.borrow().is_empty() {
            let saved = self.cmd_frames.borrow_mut().last_mut().map(|top| {
                let saved = top.enter(top.place.within(lines, range));
                top.cmd.clone_from(&saved.cmd);
                saved
            });
            let result = evaluate(self);
            if let Some(saved) = saved {
                if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
                    top.leave(saved);
                }
            }
            return result;
        }
        let mut frame = self.unlocated_frame();
        frame.place.line_base = lines;
        let replaced = match place {
            ExpressionPlace::Replacing => self.cmd_frames.borrow_mut().pop(),
            _ => None,
        };
        self.cmd_frames.borrow_mut().push(frame);
        let evaluation = self.evaluation.replace(CommandEvaluation::Compiled);
        let proc_body = self.proc_body.replace(false);
        let result = evaluate(self);
        self.proc_body.set(proc_body);
        self.evaluation.set(evaluation);
        self.cmd_frames.borrow_mut().pop();
        self.cmd_frames.borrow_mut().extend(replaced);
        result
    }

    /// Evaluate `src` in the current `info frame` level, whose line advances
    /// with its commands.
    #[cfg(have_tommath)]
    pub(crate) fn eval_shared_script(&mut self, src: &[u8]) -> Code {
        self.eval_script_mode(src, None, true)
    }

    /// Restore a place saved by [`enter_expression`](Self::enter_expression).
    #[cfg(have_tommath)]
    pub(crate) fn restore_place(&self, place: ScriptPlace) {
        if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
            top.place = place;
        }
    }

    /// Where list element `index` of the literal `obj` is written — for a body
    /// that is a sub-element of a located list literal (an `apply` lambda's
    /// body, C's `TclListLines`, which notes none of the lines it folds). `None`
    /// when `obj` is a dynamic value or lacks a file (then the body is
    /// body-relative).
    pub(crate) fn list_element_origin(
        &self,
        obj: *mut TclObj,
        index: usize,
    ) -> Option<ScriptOrigin> {
        let mut origin = self.arg_loc(obj)?.list_element(&obj_bytes(obj), index)?;
        origin.place.folds = None;
        Some(origin)
    }

    /// Evaluate a body whose `origin` was computed by the caller (C's
    /// `switch`/list-element TIP 280 path, where the body is a sub-element of a
    /// list literal, so it has no `Tcl_Obj` of its own to carry a location).
    pub(crate) fn eval_located_body(&mut self, origin: ScriptOrigin, body: &[u8]) -> Code {
        let frame = self.inherited_cmd_frame().at(origin);
        self.eval_framed(body, frame)
    }

    /// A `type eval`, no-file, body-relative `CmdFrame` (inheriting the enclosing
    /// proc/level) — the frame for a body with no source location (a dynamic
    /// script, or a canonical-list body).
    fn unlocated_frame(&self) -> CmdFrame {
        self.inherited_cmd_frame().at(ScriptOrigin::default())
    }

    /// The frame of an `uplevel` body run in the call frame at `target_level`,
    /// whose `level` is told only where that is the frame running now.
    fn uplevel_frame(&self, target_level: usize) -> CmdFrame {
        let mut frame = self.unlocated_frame();
        frame.omit_level |= target_level != self.frames.borrow().top_level();
        frame.level = target_level;
        frame
    }

    /// Evaluate a body whose source location is unknown (C's switch `line = -1`
    /// case: a dynamically-built list body). It runs as `type eval` with **no
    /// file**, so a command defined inside (e.g. `proc`) is body-relative
    /// (`type proc`, line 1) rather than inheriting the enclosing file's lines.
    pub(crate) fn eval_unlocated_body(&mut self, body: &[u8]) -> Code {
        let frame = self.unlocated_frame();
        self.eval_framed(body, frame)
    }

    /// Evaluate a multi-arg `eval`/`uplevel` body (the args were space-joined
    /// into a fresh dynamic script) as its own `info frame` level. Such a body has
    /// no source location, so it is `type eval` with body-relative lines (C's
    /// `TclEvalObjEx` of a non-literal). The errorInfo `("eval" body line N)`
    /// frame is appended separately by the caller.
    pub(crate) fn eval_body(&mut self, script: &[u8]) -> Code {
        self.clear_return_options();
        self.error_line.set(1);
        self.eval_unlocated_body(script)
    }

    /// [`Self::eval_body`] of the value of `word`, which counts its own lines
    /// wherever it is written.
    pub(crate) fn eval_body_apart(&mut self, word: *mut TclObj, script: &[u8]) -> Code {
        self.clear_return_options();
        self.error_line.set(1);
        let origin = ScriptOrigin::relative(self.value_folds(word));
        self.eval_located_body(origin, script)
    }

    /// Evaluate a `[...]` command substitution's inner `script`. A `[cmd]` is
    /// **not** a new `info frame` level (C compiles it into the enclosing
    /// command's bytecode — `info frame` depth is unchanged), but it *does*
    /// advance the reported `line`: a command inside the brackets reports the
    /// line it actually appears on, even when the bracket spans lines or follows
    /// a `\`-newline continuation. `script` is a sub-slice of `src` (it borrows
    /// from the parsed buffer), so its start offset — and thus its file-absolute
    /// line — comes straight from the original source: bs+nl continuations are
    /// real newlines there, so plain newline counting matches C's TIP 280 result
    /// without C's separate continuation-line `adjust` bookkeeping.
    ///
    /// The enclosing frame's location (`place`/`line`/`cmd`) is saved and
    /// restored around the inner eval so the rest of the enclosing command keeps
    /// reporting its own line once the substitution returns.
    fn eval_command_subst(&mut self, src: &[u8], script: &[u8]) -> Code {
        let offset = (script.as_ptr() as usize).wrapping_sub(src.as_ptr() as usize);
        let source = self.evaluation.get() == CommandEvaluation::Direct
            && self
                .cmd_frames
                .borrow()
                .last()
                .is_some_and(|frame| frame.kind == FrameKind::Source);
        let file = if source {
            self.normalised_script_filename()
        } else {
            None
        };
        let saved = {
            let mut frames = self.cmd_frames.borrow_mut();
            match frames.last_mut() {
                Some(top) if offset <= src.len() => {
                    // Shift the body-relative base so the inner script's line 1
                    // maps to the bracket's file-absolute line.
                    let lines = line_of(src, offset) - 1;
                    let place = top.place.within(lines, offset..offset + script.len());
                    let saved_file = top.file.clone();
                    if let Some(file) = file {
                        top.file = Some(file);
                    }
                    let substituted = std::mem::replace(&mut top.substituted, true);
                    Some((top.enter(place), saved_file, substituted))
                }
                _ => None,
            }
        };
        // Share the enclosing frame but advance its line/cmd through the inner
        // commands (the third eval mode: no new frame, but line tracking on).
        let code = self.eval_script_mode(script, None, saved.is_some());
        // A script evaluated directly substitutes its own (C's `TclEvalEx`),
        // whose error leaves the enclosing command to log itself.
        if code == Code::Error && self.evaluation.get() == CommandEvaluation::Direct {
            self.clear_error_logged();
        }
        if let Some((saved, file, substituted)) = saved {
            if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
                top.leave(saved);
                top.substituted = substituted;
                top.file = file;
            }
        }
        code
    }

    /// `eval` of a single body **object** — like [`eval_body`](Self::eval_body),
    /// but a literal obj with a recorded source location (TIP 280 LABC) runs as
    /// `type source` at its original file+line (the test-body case) rather than
    /// `type eval`.
    pub(crate) fn eval_body_obj(&mut self, obj: *mut TclObj) -> Code {
        self.clear_return_options();
        // A pure list is one command, dispatched by element identity (so a
        // contained literal keeps its source location — C's list-eval path),
        // inside its own `type eval` frame.
        if crate::list::is_pure_list(obj) {
            let frame = self.unlocated_frame();
            return self.dispatch_list_obj(obj, frame);
        }
        self.error_line.set(1);
        let frame = self.script_frame(self.script_origin(obj));
        let bytes = obj_bytes(obj);
        self.eval_framed(&bytes, frame)
    }

    /// The frame of a script written at `origin`. A dynamic one
    /// (`eval $script`) is `type eval`, body-relative: it does not inherit the
    /// enclosing file's lines (C's `TclEvalObjEx`).
    fn script_frame(&self, origin: Option<ScriptOrigin>) -> CmdFrame {
        self.inherited_cmd_frame().at(origin.unwrap_or_default())
    }

    /// The script that the `words` of an `eval` in an interpreter make. A sole
    /// word that is no literal is found at the command's name, and canonical
    /// lists run without being compiled.
    pub(crate) fn child_script(&self, words: &[*mut TclObj]) -> ChildScript {
        let list = words
            .iter()
            .all(|&word| crate::list::is_pure_list(word) || obj_bytes(word).is_empty());
        let origin = match words {
            &[script] => self.script_origin(script).or_else(|| {
                let frames = self.cmd_frames.borrow();
                let command = frames.last().filter(|_| !list)?;
                Some(ScriptOrigin {
                    file: Some(command.file.clone()?),
                    place: ScriptPlace {
                        line_base: command.line.saturating_sub(1),
                        folded: command.line_folds,
                        folds: None,
                    },
                    in_procedure: false,
                })
            }),
            _ => None,
        };
        ChildScript {
            text: crate::cmd_eval::join_body(words),
            origin,
            evaluation: if list {
                CommandEvaluation::Direct
            } else {
                CommandEvaluation::Compiled
            },
        }
    }

    /// The error of a `break` or `continue` that left a procedure
    /// (`InterpProcNR2`).
    fn escaped_loop_code(&mut self, command: &str) -> Code {
        // 8.5 resets the result, and its options with it.
        if self.runtime_version() < tcl_dialect::TclVersion::V8_6 {
            self.clear_return_options();
        }
        let message = format!("invoked \"{command}\" outside of a loop");
        if self.runtime_version().has_unexpected_result_error_codes() {
            self.error_with_code(message.as_bytes(), b"TCL RESULT UNEXPECTED")
        } else {
            self.error(message.as_bytes())
        }
    }

    /// Dispatch a pure-list script object as a single command, using its element
    /// objects directly (no stringify/re-parse) — this preserves each element's
    /// `Tcl_Obj` identity, so a nested `eval`/`uplevel $bodyVar` still finds the
    /// body's TIP 280 source location.
    fn dispatch_list_obj(&mut self, obj: *mut TclObj, frame: CmdFrame) -> Code {
        // How the release evaluates this script says nothing of those its
        // command runs.
        self.next_evaluation.set(None);
        let elems = match crate::list::list_elements(obj) {
            Ok(e) => e,
            Err(e) => return self.error(e.message()),
        };
        if elems.is_empty() {
            self.set_result_bytes(b"");
            return Code::Ok;
        }
        // The pure list is exactly one command; push its `info frame` level (a
        // canonical-list body has no source location, so the frame is the
        // `type eval`, body-relative one the caller supplies) and report the list
        // string as the executing command, before dispatching by element identity.
        let mut owned = frame;
        owned.cmd = obj_bytes(obj);
        owned.line = owned.place.line_base + 1;
        owned.line_folds = owned.place.folded;
        self.cmd_frames.borrow_mut().push(owned);
        for &e in &elems {
            // SAFETY: live element; take an owning +1 for the call.
            unsafe { obj::incr_ref_count(e) };
        }
        let code = self.dispatch(&elems);
        // The call is the script's own, whatever command evaluated the list.
        self.take_arity_error();
        if code == Code::Error {
            self.log_body_command(&elems);
        }
        release_all(&elems);
        self.cmd_frames.borrow_mut().pop();
        code
    }

    /// Run `run` in the variable scope and namespace of the frame that called
    /// the running method.
    pub(crate) fn in_caller_frame<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let caller = self.current_level().saturating_sub(1);
        let level = self.frames.borrow_mut().set_active_level(caller);
        let namespace = self.current_ns.get();
        self.current_ns.set(self.frames.borrow().frame_ns(caller));
        let result = run(self);
        self.frames.borrow_mut().set_active_level(level);
        self.current_ns.set(namespace);
        result
    }

    /// `uplevel` of a single body **object** — the redirected-scope variant of
    /// [`eval_body_obj`](Self::eval_body_obj). A located literal keeps its source
    /// provenance unless the release compiles the call it is written in; any
    /// other body is `type eval`, no file.
    pub(crate) fn eval_uplevel_obj(&mut self, target_level: usize, obj: *mut TclObj) -> Code {
        self.clear_return_options();
        let origin = self.uplevel_origin(obj);
        let prev_level = self.frames.borrow_mut().set_active_level(target_level);
        let prev_ns = self.current_ns.get();
        self.current_ns
            .set(self.frames.borrow().frame_ns(target_level));
        let code = if crate::list::is_pure_list(obj) {
            // Pure list → one command by element identity (see `dispatch_list_obj`),
            // in a `type eval` frame redirected to the target level.
            let frame = self.uplevel_frame(target_level);
            self.dispatch_list_obj(obj, frame)
        } else {
            self.error_line.set(1);
            let frame = self.uplevel_frame(target_level).at(origin);
            let bytes = obj_bytes(obj);
            self.eval_framed(&bytes, frame)
        };
        self.frames.borrow_mut().set_active_level(prev_level);
        self.current_ns.set(prev_ns);
        code
    }

    fn uplevel_origin(&self, body: *mut TclObj) -> ScriptOrigin {
        let locations = self.arg_locs.borrow();
        let mut written = locations.iter().rev().filter(|loc| loc.obj == body);
        let direct = written
            .clone()
            .find(|loc| !loc.compiled && loc.origin.file.is_some());
        if let Some(direct) = direct {
            return direct.origin.clone();
        }
        // A literal compiled with an `uplevel` that the release compiles into a
        // procedure does not keep the lines it folds.
        let depth = self.cmd_frames.borrow().len();
        if let Some(own) = written.next().filter(|loc| loc.depth >= depth) {
            let version = self.runtime_version();
            if version >= tcl_dialect::TclVersion::V9_1 && self.compiles_locals() {
                return ScriptOrigin::default();
            }
            if version < tcl_dialect::TclVersion::V8_6 && !own.compiled {
                return own.origin.clone();
            }
        }
        ScriptOrigin::relative(self.value_folds(body))
    }

    /// Evaluate one parsed command, then — if it errored — append its
    /// `while executing` / `invoked from within` frame to the error trace
    /// (`TclLogCommandInfo`), using the command's source slice and line.
    ///
    /// `line` is the command's line in `src` where the script owns the current
    /// frame.
    fn eval_command(&mut self, src: &[u8], cmd: &parse::Command, line: Option<u32>) -> Code {
        // Update the current `info frame` level to this command — the innermost
        // command executing at this level. A `[cmd]` substitution (and an inline
        // control body) shares the enclosing frame and adds no level, so it
        // updates the `cmd` but keeps the **enclosing** command's `line` (the
        // line the substitution appears on); only the frame-owning script
        // advances the line as it steps through its own commands.
        if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
            if let Some(line) = line {
                // `line_base` shifts a source-defined proc's body lines to be
                // file-absolute; it is 0 elsewhere (body-relative).
                top.line = top.place.line_base + line;
                top.line_folds = top.place.folded_before(cmd.start);
            }
            top.cmd = src[cmd.start..cmd.end].to_vec();
        }
        // C parses a command WHOLE before it substitutes any of it
        // (`Tcl_EvalEx` → `Tcl_ParseCommand` → `TclEvalObjvInternal`), so a
        // parse failure in a later word — or inside a later word's `[…]` —
        // stops an earlier word's command substitution from ever running.
        // Measured on 8.6.16 and 9.0.4: `list [sfx inner] {a}b` raises `extra
        // characters after close-brace` with `sfx` never called. Walking the
        // words in order and raising at the first `WordPart::ParseError` (this
        // engine's carrier for those failures — the scanner stays infallible so
        // the LSP can keep tokenising) matches that: substituting word by word
        // without this check would run `sfx` before the later parse error is
        // seen.
        if let Some(msg) = parse::first_parse_error(&cmd.words, self.lexer_config()) {
            let code = self.error(msg.as_bytes());
            self.log_parse_error_info(src, cmd, msg);
            return code;
        }
        let code = self.eval_words(src, &cmd.words, cmd.end);
        if code == Code::Error {
            self.log_command_info(src, cmd);
        }
        code
    }

    /// [`log_command_info`](Self::log_command_info) for a command that failed
    /// to parse with `message`: C quotes it only as far as the release's rule
    /// for the failed construct reaches
    /// ([`tcl_lexer::ParseFault::frame_end`]),
    /// or the whole parsed command where that construct cannot be placed.
    fn log_parse_error_info(&mut self, src: &[u8], cmd: &parse::Command, message: &str) {
        if self.exc.borrow().already_logged {
            return;
        }
        let end = parse::parse_error_fault(src, cmd, message, self.lexer_config())
            .map_or(cmd.end, |fault| {
                fault.frame_end(self.runtime_version(), src.len())
            });
        self.log_command_bytes(line_of(src, cmd.start), &src[cmd.start..end]);
        self.error_is_body_fault
            .set(self.runtime_version() >= tcl_dialect::TclVersion::V8_5);
    }

    /// Whether the error that leaves a body is the body's own parse fault. From
    /// 8.5 on a command compiles such a body into code that raises it, and the
    /// command is logged as well.
    pub(crate) fn error_is_body_fault(&self) -> bool {
        self.error_is_body_fault.get()
    }

    /// Where `words`, those of the current command in `src`, are written.
    fn command_words<'src>(&self, src: &'src [u8], words: &[parse::Word]) -> CommandWords<'src> {
        let frames = self.cmd_frames.borrow();
        let frame = frames.last();
        // 8.5 evaluates the script of an `eval` word by word as well, and
        // compiles a substitution's literals as it does any other.
        let notes_folds = frame.is_some_and(|frame| {
            self.evaluation.get() == CommandEvaluation::Direct
                || (frame.place.folds.is_none()
                    && (!frame.substituted
                        || self.runtime_version() < tcl_dialect::TclVersion::V8_6))
        });
        CommandWords {
            src,
            place: ScriptPlace {
                line_base: frame.map_or(0, |frame| frame.line.saturating_sub(1)),
                folded: frame.map_or(0, |frame| frame.line_folds),
                folds: frame.and_then(|frame| frame.place.folds.clone()),
            },
            start: words.first().map_or(0, |word| word.start.min(src.len())),
            file: frame.and_then(|frame| frame.file.clone()),
            in_procedure: frame.is_some_and(|frame| frame.kind == FrameKind::Proc),
            rule: self.dialect_profile().grammar.brace_backslash_newline,
            notes_folds,
        }
    }

    /// Substitute each word of a command (with `{*}` expansion), then dispatch.
    fn eval_words(&mut self, src: &[u8], words: &[parse::Word], end: usize) -> Code {
        // The command's reported line + source file (for TIP 280 argument-line
        // tracking and the LABC literal-location table), and the first word's
        // offset (to measure each word's line within the command).
        let located = self.command_words(src, words);

        let mut argv: Vec<*mut TclObj> = Vec::with_capacity(words.len());
        // The argv indices and places of the literal arguments to record in the
        // LABC table (`eval`/`uplevel`/proc body source locations). The command
        // word is no script.
        let mut places: Vec<(usize, ScriptPlace)> = Vec::with_capacity(words.len());
        // The literal words of a command the release compiles. The parser
        // expands a literal `{*}` whose elements are all literal into literal
        // words; any other `{*}` leaves the command to the generic
        // invocation, as does a substituted command word.
        let mut literals: Vec<usize> = Vec::new();
        let mut elements: Vec<usize> = Vec::new();
        let mut compiled = self.evaluation.get() == CommandEvaluation::Compiled;

        let written = |k: usize| {
            let end = words.get(k + 1).map_or(end, |next| next.start);
            src.get(words[k].start..end).unwrap_or_default()
        };
        for (position, w) in words.iter().enumerate() {
            let place = located.word(w, written(position));
            // The release's compiler takes no word with a continuation in it
            // for a literal.
            let folds_here = place.folds.is_some() && located.place.folds.is_none();
            let is_literal = w.is_literal() && !folds_here;
            let obj = match self.substitute_word(src, &w.body) {
                Ok(o) => o, // owned (+1)
                Err(code) => {
                    release_all(&argv);
                    return code;
                }
            };
            if w.expand {
                // Split the substituted value as a list; each element is an arg.
                // The elements are the list's own objects, so one that is a
                // located literal keeps its location.
                let elems = match crate::list::list_elements(obj) {
                    Ok(e) => e,
                    Err(e) => {
                        // SAFETY: the word is owned here.
                        unsafe { obj::decr_ref_count(obj) };
                        release_all(&argv);
                        return self.error_with_code(e.message(), e.error_code());
                    }
                };
                // For a `{*}` of a *literal* word, each element keeps its source
                // line (its offset within the literal — C's `TclListLines`), so a
                // body-defining element (`namespace {*}{eval ns {proc …}}`) is
                // `type source`. A dynamic `{*}$v` has no per-element location.
                // A folded continuation makes the parser leave the list to be
                // split later, which loses the positions.
                let offsets = matches!(w.body, parse::WordBody::Literal(_))
                    .then(|| scan_list_offsets(&obj_bytes(obj)))
                    .flatten();
                let parsed = offsets
                    .as_ref()
                    .is_some_and(|o| o.iter().all(|&(_, lit)| lit));
                compiled &= parsed;
                for (k, &eo) in elems.iter().enumerate() {
                    // SAFETY: a live element of the word's list.
                    unsafe { obj::incr_ref_count(eo) };
                    let idx = argv.len();
                    argv.push(eo);
                    let (nl, lit) = offsets
                        .as_ref()
                        .and_then(|o| o.get(k))
                        .copied()
                        .unwrap_or((0, false));
                    if lit && idx > 0 {
                        let place = ScriptPlace {
                            line_base: place.line_base + nl,
                            folded: place.folded,
                            folds: None,
                        };
                        places.push((idx, place));
                    }
                    literals.push(idx);
                }
                // SAFETY: the word is owned here, and its elements are retained.
                unsafe { obj::decr_ref_count(obj) };
            } else {
                let idx = argv.len();
                argv.push(obj); // already owned (+1)
                if let Some(folds) = place.folds.as_ref().filter(|_| located.notes_folds) {
                    self.folded_literals.note(&obj_bytes(obj), folds);
                }
                if idx > 0 && w.is_known() {
                    places.push((idx, place));
                }
                if is_literal {
                    literals.push(idx);
                } else if compiled && w.is_computed_element(written(position)) {
                    elements.push(idx | COMPUTED_ELEMENT);
                }
            }
        }

        if argv.is_empty() {
            // TclEvalObjvInternal's empty expanded argv is a successful empty
            // command. It still resets the prior interpreter result, just as
            // the ordinary dispatch boundary below does.
            self.set_result_bytes(b"");
            return Code::Ok;
        }

        // TIP 280 LABC: keep the word's line and any source file for a command
        // that evaluates the argument as a script.
        // Popped after dispatch (dynamic scope; the objs live until then).
        if !compiled || literals.first() != Some(&0) {
            literals.clear();
        }
        let pushed = places.len();
        if pushed > 0 {
            self.push_arg_locations(&argv, places, &located);
        }
        let replaced = self.replaced_values.borrow().len();
        self.source_argv.set(Some(argv.as_ptr() as usize));
        let code = if literals.is_empty() {
            self.dispatch(&argv)
        } else {
            self.dispatch_with_literals(&argv, literals.into_iter().chain(elements))
        };
        self.source_argv.set(None);
        self.release_replaced_values(replaced);
        if pushed > 0 {
            let mut locs = self.arg_locs.borrow_mut();
            let keep = locs.len() - pushed;
            locs.truncate(keep);
        }
        // Safe to release argv now: a command that made an argv element its
        // result did so via set_obj_result, which holds an independent +1.
        release_all(&argv);
        code
    }

    /// Release what the write traces of a finished command replaced, down to
    /// the `keep` values of the commands around it.
    fn release_replaced_values(&self, keep: usize) {
        let mut values = self.replaced_values.borrow_mut();
        if values.len() > keep {
            let released = values.split_off(keep);
            drop(values);
            drop(released);
        }
    }

    /// Finish building location entries before dispatch can recurse.
    fn push_arg_locations(
        &self,
        argv: &[*mut TclObj],
        places: Vec<(usize, ScriptPlace)>,
        located: &CommandWords,
    ) {
        let mut locations = self.arg_locs.borrow_mut();
        let argv_end = argv.as_ptr_range().end;
        let depth = self.cmd_frames.borrow().len();
        let compiled = self.evaluation.get() == CommandEvaluation::Compiled;
        locations.extend(places.into_iter().map(|(index, place)| ArgLoc {
            obj: argv[index],
            origin: ScriptOrigin {
                file: located.file.clone(),
                place,
                in_procedure: located.in_procedure,
            },
            argv_end,
            index,
            depth,
            compiled,
        }));
    }

    /// Record the literal operands an alias passes on against its target's
    /// argument vector, each at its index in the original call. Returns the
    /// table length to restore after the dispatch.
    fn forward_arg_locations(&self, argv: &[*mut TclObj], target_argv: &[*mut TclObj]) -> usize {
        let mut locations = self.arg_locs.borrow_mut();
        let keep = locations.len();
        let argv_end = argv.as_ptr_range().end;
        let target_end = target_argv.as_ptr_range().end;
        // This call's entries are the newest, a run at the end of the table.
        let run = locations
            .iter()
            .rposition(|loc| loc.argv_end != argv_end)
            .map_or(0, |at| at + 1);
        for at in run..keep {
            let loc = &locations[at];
            if argv[1..].contains(&loc.obj) {
                let forwarded = ArgLoc {
                    obj: loc.obj,
                    origin: loc.origin.clone(),
                    argv_end: target_end,
                    depth: loc.depth,
                    index: loc.index,
                    compiled: loc.compiled,
                };
                locations.push(forwarded);
            }
        }
        keep
    }

    /// Whether `argv` is a compiled call that names its command by a literal
    /// word.
    pub(crate) fn calls_by_compiled_literal(&self, argv: &[*mut TclObj]) -> bool {
        self.compiled_literals
            .borrow()
            .contains(&(argv.as_ptr() as usize, 0))
    }

    fn dispatch_with_literals(
        &mut self,
        argv: &[*mut TclObj],
        literal_indices: impl Iterator<Item = usize>,
    ) -> Code {
        let base = argv.as_ptr() as usize;
        let keep = {
            let mut literals = self.compiled_literals.borrow_mut();
            let keep = literals.len();
            literals.extend(literal_indices.map(|idx| (base, idx)));
            keep
        };
        let code = self.dispatch(argv);
        self.compiled_literals.borrow_mut().truncate(keep);
        code
    }

    /// `argv` with its index words at `at` respelt as the release compiles
    /// them, where the command is one it compiles, selected by literal words
    /// (`IndexCompiler::selecting_words`), and they are literals it reads
    /// apart from the command (`tcl_cmd_core::index::compiled_index_words`);
    /// `None` where it passes every word as written.
    pub(crate) fn compiled_index_argv(
        &self,
        compiler: tcl_cmd_core::index::IndexCompiler,
        argv: &[*mut TclObj],
        at: &[usize],
    ) -> Option<CompiledArgv> {
        if !tcl_cmd_core::index::compiles_literals_apart(self.runtime_version()) {
            return None;
        }
        let words: Vec<Option<String>> = {
            let literals = self.compiled_literals.borrow();
            let base = argv.as_ptr() as usize;
            if !(0..compiler.selecting_words()).all(|idx| literals.contains(&(base, idx))) {
                return None;
            }
            at.iter()
                .map(|&idx| {
                    (idx < argv.len() && literals.contains(&(base, idx)))
                        .then(|| String::from_utf8_lossy(&obj_bytes(argv[idx])).into_owned())
                })
                .collect()
        };
        let words: Vec<Option<&str>> = words.iter().map(Option::as_deref).collect();
        let respelt =
            tcl_cmd_core::index::compiled_index_words(compiler, &words, self.runtime_version());
        if respelt.iter().all(Option::is_none) {
            return None;
        }
        let mut compiled = CompiledArgv {
            argv: argv.to_vec(),
            fresh: Vec::new(),
        };
        for (&idx, spelling) in at.iter().zip(respelt) {
            if let Some(spelling) = spelling {
                let o = new_string(spelling.as_bytes());
                // SAFETY: a fresh object; `CompiledArgv` releases this hold.
                unsafe { obj::incr_ref_count(o) };
                compiled.argv[idx] = o;
                compiled.fresh.push(o);
            }
        }
        Some(compiled)
    }

    /// Which words of `argv` are literal where it is a command the release
    /// compiles, selected by its literal command word, and `None` where it
    /// is evaluated directly or invoked through a substituted word.
    pub(crate) fn compiled_words(&self, argv: &[*mut TclObj]) -> Option<Vec<bool>> {
        let literals = self.compiled_literals.borrow();
        let base = argv.as_ptr() as usize;
        literals.contains(&(base, 0)).then(|| {
            (0..argv.len())
                .map(|idx| literals.contains(&(base, idx)))
                .collect()
        })
    }

    /// Which words of `argv` name an array literally, whole or up to a
    /// substituted key, where [`Self::compiled_words`] answers.
    pub(crate) fn compiled_variable_words(&self, argv: &[*mut TclObj]) -> Option<Vec<bool>> {
        let mut named = self.compiled_words(argv)?;
        let literals = self.compiled_literals.borrow();
        let base = argv.as_ptr() as usize;
        for (idx, named) in named.iter_mut().enumerate() {
            *named |= literals.contains(&(base, idx | COMPUTED_ELEMENT));
        }
        Some(named)
    }

    /// Compiler inputs for an exception command that runs without tracing.
    pub(crate) fn compiled_exception_words(&self, argv: &[*mut TclObj]) -> Option<Vec<bool>> {
        if self.traced_argv.get() == Some(argv.as_ptr() as usize) {
            return None;
        }
        self.compiled_words(argv)
    }

    /// Whether the release compiles the structured control command `argv`
    /// where it stands ([`tcl_registry::release_compilation::compiles_control`]):
    /// its bodies then run as code of the script holding it, an error leaving
    /// no frame of the command's own.
    pub(crate) fn release_compiles_control(&self, argv: &[*mut TclObj]) -> bool {
        let Some(literal) = self.compiled_words(argv) else {
            return false;
        };
        let texts: Vec<String> = argv
            .iter()
            .map(|&word| String::from_utf8_lossy(&obj_bytes(word)).into_owned())
            .collect();
        let words: Vec<tcl_registry::release_compilation::CompileWord<'_>> = texts[1..]
            .iter()
            .zip(&literal[1..])
            .map(
                |(text, &literal)| tcl_registry::release_compilation::CompileWord { text, literal },
            )
            .collect();
        tcl_registry::release_compilation::compiles_control(
            self.runtime_version(),
            &texts[0],
            &words,
            self.compiles_locals(),
        ) == Some(true)
    }

    /// The inline codegen hook through which the release compiles `argv`,
    /// a command it compiles ([`Self::compiled_words`]) whose subcommand
    /// word, where it has one, is literal too, with which words are literal;
    /// `None` where the command runs it.
    pub(crate) fn release_compiled_hook(
        &self,
        argv: &[*mut TclObj],
    ) -> Option<(tcl_registry::hooks::InlineCodegenHookId, Vec<bool>)> {
        let literal = self.compiled_words(argv)?;
        let registry = self.0.profile_registry.get()?;
        // An inline hook is a command's or a subcommand's, never a form's, so
        // the command and subcommand words select it.
        let words: Vec<String> = argv
            .iter()
            .take(2)
            .map(|&word| String::from_utf8_lossy(&obj_bytes(word)).into_owned())
            .collect();
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let call = registry.resolve_call(&words[0], &args, self.0.dialect_point.get())?;
        if call.sub.is_some() && !literal.get(1).copied().unwrap_or(false) {
            return None;
        }
        Some((call.inline_codegen_hook?, literal))
    }

    /// Whether the active variable frame activates a procedure body, whose
    /// locals a script the release compiles in it finds.
    pub(crate) fn in_compiled_frame(&self) -> bool {
        self.frames.borrow().active_unit().is_some()
    }

    /// Whether each of `names` is a compiled local of the procedure body the
    /// active variable frame activates, which a script the release compiles
    /// in that frame finds (`TclFindCompiledLocal` without a `procPtr`).
    pub(crate) fn frame_compiled_locals(&self, names: &[Vec<u8>]) -> bool {
        let unit = self.frames.borrow().active_unit();
        unit.is_some_and(|unit| self.unit_has_locals(&unit, names))
    }

    /// Unbind the variables of a gone object from the method frame at `index`
    /// where the body has no compiled local for them: C looks those up again.
    pub(crate) fn drop_tcloo_instance_links(&self, index: usize) {
        let (unit, names) = {
            let frames = self.frames.borrow();
            (frames.unit_at(index), frames.tcloo_instance_names_at(index))
        };
        for name in names {
            let local = std::slice::from_ref(&name);
            let compiled = unit.as_ref();
            if !compiled.is_some_and(|unit| self.unit_has_locals(unit, local)) {
                self.frames.borrow_mut().drop_link_at(index, &name);
            }
        }
    }

    fn unit_has_locals(&self, unit: &crate::compiled_locals::ProcUnit, names: &[Vec<u8>]) -> bool {
        let Some(registry) = self.0.profile_registry.get() else {
            return false;
        };
        unit.has_locals(
            names,
            &crate::compiled_locals::Release {
                registry,
                point: self.0.dialect_point.get(),
                version: self.runtime_version(),
                config: self.lexer_config(),
            },
        )
    }

    /// The signature the registry states for the command `name` at the
    /// emulated release (`CommandRegistry::release_arity`); `None` where the
    /// pinned profile has no registry or the command no specification.
    pub(crate) fn release_arity(&self, name: &str) -> Option<tcl_registry::Arity> {
        let registry = self.0.profile_registry.get()?;
        registry.get(name).map(|spec| registry.release_arity(spec))
    }

    /// Why the emulated release refuses to compile `src` whole, as 8.4's
    /// `TclCompileScript` does (`tcl_registry::compile_84`), a procedure body
    /// where `in_procedure` says; `None` where it compiles, or the release
    /// compiles leniently.
    fn compile_failure_84(
        &self,
        src: &[u8],
        in_procedure: bool,
    ) -> Option<tcl_runtime_api::CompileFailure> {
        if !self.runtime_version().compile_errors_fail_scripts() {
            return None;
        }
        let registry = self.0.profile_registry.get()?;
        let source = std::str::from_utf8(src).ok()?;
        let parser = crate::compile_84::Parser {
            config: self.lexer_config(),
        };
        tcl_registry::compile_84::compile_failure(
            source,
            &tcl_registry::compile_84::Compile {
                registry,
                point: self.0.dialect_point.get(),
                segmenter: &parser,
                in_procedure,
                parses_expressions: self.dialect_profile().f5_core_expr_grammar().is_none(),
            },
        )
    }

    /// Raise a compile's refusal: its message, with its `while compiling`
    /// frames and `tail` as the trace so far, and its error code.
    fn raise_compile_failure(
        &mut self,
        failure: &tcl_runtime_api::CompileFailure,
        tail: &[u8],
    ) -> Code {
        let mut info = failure.message.as_bytes().to_vec();
        info.extend_from_slice(failure.error_info.as_bytes());
        info.extend_from_slice(tail);
        self.error_line.set(failure.line);
        let code = failure.error_code.as_deref().unwrap_or("NONE");
        self.raise_with_info(failure.message.as_bytes(), &info, code.as_bytes())
    }

    /// Whether the commands now running are compiled as part of a procedure
    /// body, so a compile procedure creates the locals it names
    /// ([`InterpState::proc_body`]).
    pub(crate) fn compiles_locals(&self) -> bool {
        self.proc_body.get()
    }

    /// The recorded TIP 280 source location of a script obj (C's `lineLABCPtr`
    /// lookup), or `None` for a dynamic/computed script. Scans newest-first.
    /// A word of an outer call the release compiled has no location.
    fn arg_loc(&self, obj: *mut TclObj) -> Option<ScriptOrigin> {
        self.literal_origin(obj, false)
    }

    /// [`arg_loc`](Self::arg_loc), which also answers for a word that no file
    /// holds when `include_fileless` is set.
    pub(crate) fn literal_origin(
        &self,
        obj: *mut TclObj,
        include_fileless: bool,
    ) -> Option<ScriptOrigin> {
        let depth = self.cmd_frames.borrow().len();
        self.arg_locs
            .borrow()
            .iter()
            .rev()
            .filter(|loc| !loc.compiled || loc.depth >= depth)
            .find(|loc| loc.obj == obj && (include_fileless || loc.origin.file.is_some()))
            .map(|loc| loc.origin.clone())
    }

    /// Where the script `obj` is written, for a command that evaluates it. A
    /// literal that no file holds counts the lines of the script around it,
    /// unless it is evaluated directly (8.5's `eval`); any other script counts
    /// its own.
    fn script_origin(&self, obj: *mut TclObj) -> Option<ScriptOrigin> {
        let compiled = self.next_evaluation.get() != Some(CommandEvaluation::Direct);
        self.arg_loc(obj)
            .or_else(|| self.own_literal_origin(obj).filter(|_| compiled))
            .or_else(|| Some(ScriptOrigin::relative(Some(self.value_folds(obj)?))))
    }

    /// Where the list `obj` that ends the command running now is written, for
    /// the script that is one of its elements, unless the script counts its own
    /// lines. In no file, that is so in a procedure and in a command not
    /// `compiled` with the script around it, and no folded line of the list
    /// counts.
    pub(crate) fn list_origin(&self, obj: *mut TclObj, compiled: bool) -> Option<ScriptOrigin> {
        let mut origin = self.literal_origin(obj, compiled).or_else(|| {
            self.own_literal_origin(obj).filter(|origin| {
                !origin.in_procedure
                    && self.evaluation.get() == CommandEvaluation::Compiled
                    && self.cmd_frames.borrow().len() > 1
            })
        })?;
        if !compiled && origin.file.is_none() {
            origin.place.folds = None;
        }
        Some(origin)
    }

    /// Where the body `obj` of a definition is written: C keeps its place in a
    /// file only.
    fn definition_origin(&self, obj: *mut TclObj) -> ScriptOrigin {
        self.arg_loc(obj)
            .unwrap_or_else(|| ScriptOrigin::relative(self.value_folds(obj)))
    }

    /// The lines that the script `obj` folded where it is or was a literal.
    pub(crate) fn value_folds(&self, obj: *mut TclObj) -> Option<FoldedLines> {
        let locations = self.arg_locs.borrow();
        let mut written = locations.iter().rev().filter(|loc| loc.obj == obj);
        written
            .find_map(|loc| loc.origin.place.folds.clone())
            .or_else(|| self.folded_literals.get(&obj_bytes(obj)))
    }

    /// Keep the lines that `script` folds for a later evaluation of its text.
    pub(crate) fn keep_folded_lines(&self, script: *mut TclObj) {
        if let Some(folds) = self.value_folds(script) {
            self.folded_literals.note(&obj_bytes(script), &folds);
        }
    }

    /// [`Self::literal_origin`] for a word of the command now running. A body
    /// that a variable carried here from an outer call has no location, unlike
    /// a script given to `eval`.
    fn own_literal_origin(&self, obj: *mut TclObj) -> Option<ScriptOrigin> {
        let depth = self.cmd_frames.borrow().len();
        self.arg_locs
            .borrow()
            .iter()
            .rev()
            .take_while(|loc| loc.depth >= depth)
            .find(|loc| loc.obj == obj)
            .map(|loc| loc.origin.clone())
    }

    /// Look up `argv[0]` and invoke it; on a miss, fall to the `unknown` handler
    /// (auto-load / `package` / friendly errors — the pure-Tcl `unknown` proc),
    /// matching C's `TclEvalObjvInternal`.
    pub(crate) fn dispatch(&mut self, argv: &[*mut TclObj]) -> Code {
        self.dispatch_prebound(argv, None)
    }

    /// Invoke the exact command token named by a shared-runtime `CommandId`.
    /// IDs retain a generation as well as an FQN, so a recreated same-named
    /// namespace command cannot capture a previously resolved handle.
    pub(crate) fn dispatch_command_id(&mut self, id: u32, argv: &[*mut TclObj]) -> Option<Code> {
        let (_, generation) = self.command_identity(id)?;
        let (fqn, command) = match self.command_by_generation(generation) {
            CommandGenerationLookup::Found { fqn, command } => (fqn, command),
            CommandGenerationLookup::Missing | CommandGenerationLookup::Unavailable => {
                return None;
            }
        };
        let mut full = Vec::with_capacity(argv.len() + 1);
        full.push(new_string(&fqn));
        full.extend_from_slice(argv);
        for &word in &full {
            // SAFETY: the head is fresh and every remaining word is borrowed
            // live from the caller for this dispatch.
            unsafe { obj::incr_ref_count(word) };
        }
        let code = self.dispatch_prebound(
            &full,
            Some((
                fqn,
                CommandBinding {
                    generation,
                    command,
                },
            )),
        );
        release_all(&full);
        Some(code)
    }

    /// The central dispatch boundary, optionally with a command binding whose
    /// table is not visible to normal namespace lookup (`interp invokehidden`).
    /// Pre-resolved bindings still pass through command counting and execution
    /// traces; their stored generation selects the exact trace sidecar.
    fn dispatch_prebound(
        &mut self,
        argv: &[*mut TclObj],
        prebound: Option<(Vec<u8>, CommandBinding)>,
    ) -> Code {
        let code = self.dispatch_command(argv, prebound);
        self.run_tailcalls(code)
    }

    /// Dispatch the command that `name` finds, given the words `argv`.
    pub(crate) fn dispatch_as(&mut self, name: &[u8], argv: &[*mut TclObj]) -> Code {
        let bound = self
            .resolve_dispatchable(self.current_ns.get(), name)
            .zip(self.resolve_cmd_fqn(name))
            .zip(self.resolve_cmd_token(name))
            .map(|((command, fqn), generation)| {
                let binding = CommandBinding {
                    generation,
                    command,
                };
                (fqn, binding)
            });
        self.dispatch_prebound(argv, bound)
    }

    /// Schedule `argv` in place of the active procedure; no words drop what is
    /// scheduled.
    pub(crate) fn schedule_tailcall(&mut self, argv: &[*mut TclObj]) {
        let call = (!argv.is_empty()).then(|| crate::frame::TailCall {
            ns: self.current_ns.get(),
            // SAFETY: argv owns a live reference to each word.
            words: argv
                .iter()
                .map(|&word| unsafe { Owned::retain_live(word) })
                .collect(),
        });
        self.frames.borrow_mut().set_tailcall(call);
    }

    /// Run the command that replaces the procedure that has just completed with
    /// `code`, and the one that replaces that in turn.
    pub(crate) fn run_tailcalls(&mut self, mut code: Code) -> Code {
        loop {
            let Some(call) = self.ready_tailcall.take() else {
                return code;
            };
            if code != Code::Ok {
                return code;
            }
            let argv: Vec<*mut TclObj> = call.words.iter().map(Owned::as_ptr).collect();
            let name = obj_bytes(argv[0]);
            let caller_ns = self.current_ns.replace(call.ns);
            let found = self
                .resolve_dispatchable(call.ns, &name)
                .zip(self.resolve_cmd_fqn(&name))
                .zip(self.resolve_cmd_token(&name));
            code = match found {
                Some(((command, fqn), generation)) => {
                    self.current_ns.set(caller_ns);
                    let binding = CommandBinding {
                        generation,
                        command,
                    };
                    self.dispatch_command(&argv, Some((fqn, binding)))
                }
                None => {
                    let code = self.dispatch_command(&argv, None);
                    self.current_ns.set(caller_ns);
                    code
                }
            };
            if code == Code::Error {
                self.log_body_command(&argv);
            }
        }
    }

    fn dispatch_command(
        &mut self,
        argv: &[*mut TclObj],
        prebound: Option<(Vec<u8>, CommandBinding)>,
    ) -> Code {
        // TclEvalObjvInternal resets the interpreter result before execution
        // traces and command dispatch. This is the central entry used by parsed
        // commands, canonical-list eval, aliases/ensembles, callbacks and the
        // native ABI. `argv` owns/borrows its objects independently, so dropping
        // the prior result here cannot invalidate an argument.
        self.set_result_bytes(b"");
        if let Some(code) = self
            .poll_cancellation()
            .or_else(|| self.rewinding_stops(argv))
        {
            self.rewrites.take();
            return code;
        }
        self.cmd_count.set(self.cmd_count.get() + 1);
        // An embedder's limits are charged here, where every command passes:
        // past one, the command fails instead of running.
        if let Some(code) = self
            .charge_dispatch()
            .or_else(|| self.charge_script_limits())
        {
            self.rewrites.take();
            return code;
        }
        // Fast path: nothing is registered, so nothing can fire. Being inside a
        // trace callback is *not* a reason to skip: C's
        // `TclCheckExecutionTraces` never consults `INTERP_TRACE_IN_PROGRESS`,
        // so a command dispatched from a callback still fires its own
        // `enter`/`leave` traces. Only the step machinery is gated, in
        // `dispatch_traced`.
        let traced = !self.traces.borrow().cmd_traces.is_empty();
        let code = if traced {
            self.dispatch_traced(argv, prebound)
        } else {
            match prebound {
                Some((_, binding)) => self.invoke(binding.command, argv),
                None => self.dispatch_inner(argv),
            }
        };
        let code = if code == Code::Ok {
            self.poll_cancellation().unwrap_or(code)
        } else {
            if matches!(code, Code::Error | Code::Return | Code::Other(_))
                && self.cancellation_handler_frame.get() != Some(self.cmd_frames.borrow().len())
            {
                self.cancellation.borrow_mut().discard_once();
            }
            code
        };
        self.cancellation
            .borrow_mut()
            .finish_evaluation(self.eval_depth.get() == 0);
        self.charge_result(code)
    }

    /// Slow path: the command may carry execution (enter/leave/step) traces, or
    /// a step trace is active. Mirrors C's `TclEvalObjvInternal` order: interp
    /// (step) enter traces fire before per-command enter; per-command leave
    /// fires before interp (step) leave.
    fn dispatch_traced(
        &mut self,
        argv: &[*mut TclObj],
        prebound: Option<(Vec<u8>, CommandBinding)>,
    ) -> Code {
        use crate::cmd_trace::ops;
        let name = obj_bytes(argv[0]);
        // Inside a rename's callbacks the vacating name still resolves, but the
        // one command's trace list has already moved to the destination key —
        // so look the traces up there, as C reaches them through the shared
        // `Command` from either hash entry. Only the *key* is canonicalised:
        // the callback's own words stay the spelling the caller invoked
        // (`cmd_word` below), which is what tclsh passes.
        let (fqn, token, prebound_command) = match prebound {
            Some((fqn, binding)) => (Some(fqn), Some(binding.generation), Some(binding.command)),
            None => {
                let fqn = self
                    .resolve_cmd_fqn(&name)
                    .map(|fqn| self.renamed_cmd_key(&fqn).unwrap_or(fqn));
                let token = fqn.as_deref().and_then(|fqn| self.resolve_cmd_token(fqn));
                (fqn, token, None)
            }
        };
        let (has_enter, has_leave, has_step) = match &fqn {
            Some(f) => {
                let t = self.traces.borrow();
                let (mut he, mut hl, mut hs) = (false, false, false);
                for tr in t
                    .cmd_traces
                    .iter()
                    .filter(|tr| tr.name == *f && tr.token == token)
                {
                    he |= (tr.ops & ops::ENTER) != 0;
                    hl |= (tr.ops & ops::LEAVE) != 0;
                    hs |= (tr.ops & ops::STEP_ANY) != 0;
                }
                (he, hl, hs)
            }
            None => (false, false, false),
        };
        // C's one read of `INTERP_TRACE_IN_PROGRESS`: `TclCheckInterpTraces`
        // returns immediately while an execution callback is running, so the
        // callback's own commands are never step-observed.
        let stepping = {
            let t = self.traces.borrow();
            !t.step_active.is_empty() && t.exec_firing == 0
        };
        // C looks for the handler of an unknown command before any trace.
        let unknown = prebound_command.is_none()
            && self
                .resolve_dispatchable(self.current_ns.get(), &name)
                .is_none();
        if unknown || (!has_enter && !has_leave && !has_step && !stepping) {
            return match prebound_command {
                Some(command) => self.invoke(command, argv),
                None => self.dispatch_inner(argv),
            };
        }
        // The `{cmd arg ...}` word: argv rendered as a single list element (C's
        // `TraceExecutionProc` builds it via per-arg `DStringAppendElement`).
        let cmd_word = {
            let lst = crate::list::new_list_obj(argv);
            let bytes = obj_bytes(lst);
            drop_fresh(lst);
            bytes
        };
        let source = self
            .cmd_frames
            .borrow()
            .last()
            .filter(|_| self.source_argv.get() == Some(argv.as_ptr() as usize))
            .map_or_else(|| cmd_word.clone(), |frame| frame.cmd.clone());
        // (A) enterstep for active step traces (interp traces fire on enter
        // before per-command enter); a non-OK enterstep aborts the command.
        if stepping {
            if let Some(c) = self.fire_step(&cmd_word, &source, ops::ENTERSTEP, None) {
                return c;
            }
        }
        // (B) per-command enter; a non-OK enter aborts with the callback result.
        if has_enter {
            if let Some(c) =
                self.fire_exec_enter(fqn.as_deref().unwrap(), token, &cmd_word, &source)
            {
                return c;
            }
        }
        // (C) install this command's step traces (deduped against recursion).
        let installed = if has_step {
            self.install_step_traces(fqn.as_deref().unwrap(), token)
        } else {
            0
        };
        let outer_traced_argv = self.traced_argv.replace(Some(argv.as_ptr() as usize));
        let code = match prebound_command {
            Some(command) => self.invoke(command, argv),
            None => self.dispatch_inner(argv),
        };
        self.traced_argv.set(outer_traced_argv);
        // (D) remove the step traces installed above (they are the last pushed).
        if installed > 0 {
            self.remove_installed_step_traces(installed);
        }
        // (E) per-command leave (before interp/step leave), then (F) leavestep.
        let replacement = self.ready_tailcall.take();
        if has_leave {
            if let Some(c) =
                self.fire_exec_leave(fqn.as_deref().unwrap(), token, &cmd_word, &source, code)
            {
                return c;
            }
        }
        if stepping {
            if let Some(c) = self.fire_step(&cmd_word, &source, ops::LEAVESTEP, Some(code)) {
                return c;
            }
        }
        *self.ready_tailcall.borrow_mut() = replacement;
        code
    }

    /// Push a `StepActive` for each step trace on `fqn`, newest first as C
    /// installs them, that is not already live (dedup
    /// by registration ID handles recursion: only the outermost installs). Returns
    /// how many were pushed (the last `n` of `step_active`, popped on exit).
    fn install_step_traces(&mut self, fqn: &[u8], token: Option<u64>) -> usize {
        use crate::cmd_trace::{ops, StepActive};
        let to_install: Vec<(u8, u64)> = {
            let t = self.traces.borrow();
            t.cmd_traces
                .iter()
                .rev()
                .filter(|c| c.name == fqn && c.token == token && (c.ops & ops::STEP_ANY) != 0)
                .filter(|c| !t.step_active.iter().any(|s| s.id == c.id))
                .map(|c| (c.ops & ops::STEP_ANY, c.id))
                .collect()
        };
        let n = to_install.len();
        let mut tt = self.traces.borrow_mut();
        for (ops_bits, id) in to_install {
            tt.step_active.push(StepActive { ops: ops_bits, id });
        }
        n
    }

    /// Pop the `n` step traces this command installed (balanced nesting keeps
    /// them at the end: any nested step-traced command popped its own first).
    fn remove_installed_step_traces(&mut self, n: usize) {
        let mut tt = self.traces.borrow_mut();
        let keep = tt.step_active.len() - n;
        tt.step_active.truncate(keep);
    }

    /// Fire active step traces for the current command. `ENTERSTEP` fires in
    /// install order with `<prefix> {cmd args} enterstep` (a non-OK code
    /// aborts); `LEAVESTEP` fires in reverse install order with `<prefix> {cmd args}
    /// <code> <result> leavestep` (a non-OK code overrides).
    fn fire_step(
        &mut self,
        cmd_word: &[u8],
        source: &[u8],
        op_bit: u8,
        code: Option<Code>,
    ) -> Option<Code> {
        use crate::cmd_trace::ops;
        let is_enter = op_bit == ops::ENTERSTEP;
        let mut ids: Vec<u64> = self
            .traces
            .borrow()
            .step_active
            .iter()
            .filter(|s| (s.ops & op_bit) != 0)
            .map(|s| s.id)
            .collect();
        if !is_enter {
            ids.reverse();
        }
        if ids.is_empty() {
            return None;
        }
        let saved = self.result.get();
        unsafe { obj::incr_ref_count(saved) };
        self.publish_unwinding_error(code);
        let saved_state = self.save_trace_completion();
        let keep_result = self.runtime_version().leave_traces_keep_command_result();
        let code_str = code.map(|c| c.as_int().to_string().into_bytes());
        let op_label: &[u8] = if is_enter { b"enterstep" } else { b"leavestep" };

        self.traces.borrow_mut().exec_firing += 1;
        let mut outcome: Option<Code> = None;
        for id in ids {
            let Some(cmd) = self.live_cmd_trace(id) else {
                continue;
            };
            let args = if is_enter {
                crate::list::new_list_obj(&[new_string(cmd_word), new_string(op_label)])
            } else {
                let result_bytes = obj_bytes(if keep_result {
                    saved
                } else {
                    self.result.get()
                });
                crate::list::new_list_obj(&[
                    new_string(cmd_word),
                    new_string(code_str.as_deref().unwrap_or(b"0")),
                    new_string(&result_bytes),
                    new_string(op_label),
                ])
            };
            let mut line = cmd;
            line.push(b' ');
            line.extend_from_slice(&obj_bytes(args));
            drop_fresh(args);
            self.clear_return_options();
            // As in `fire_exec_enter`.
            self.rewrites.take();
            let c = self.eval_str(&line);
            if c != Code::Ok {
                let op = if is_enter { "enter" } else { "leave" };
                self.exec_trace_failed(op, source, code == Some(Code::Error), c);
                outcome = Some(c);
                break;
            }
        }
        self.traces.borrow_mut().exec_firing -= 1;

        match outcome {
            Some(c) => {
                unsafe { obj::decr_ref_count(saved) };
                Some(c)
            }
            None => {
                unsafe {
                    obj::decr_ref_count(self.result.get());
                    self.result.set(saved);
                }
                self.restore_trace_completion(saved_state);
                None
            }
        }
    }

    /// The original resolve→invoke→unknown dispatch (trace-free).
    fn dispatch_inner(&mut self, argv: &[*mut TclObj]) -> Code {
        let name = obj_bytes(argv[0]);
        // The availability gate lives in `resolve_dispatchable`, so a builtin
        // the emulated release does not carry misses here and falls through to
        // the `unknown` machinery below like any other unresolved name.
        if let Some(cmd) = self.resolve_dispatchable(self.current_ns.get(), &name) {
            return self.invoke(cmd, argv);
        }
        let rewrites = self.rewrites.take();
        let code = self.dispatch_unknown(&name, argv);
        self.rewritten_answer(rewrites, code)
    }

    /// Offer the command `name`, which there is not, to what may stand in for it.
    fn dispatch_unknown(&mut self, name: &[u8], argv: &[*mut TclObj]) -> Code {
        // A custom unknown handler is a command *prefix* (a list), invoked as
        // `handler… name args…`. The current namespace's handler wins; a
        // namespace with none falls back to the global namespace's (which a
        // script can set to override `::unknown`), else the `unknown` command.
        let ns_handler = {
            let ns = self.namespaces.borrow();
            let cur = self.current_ns.get();
            ns.unknown_handler(cur).map(<[u8]>::to_vec).or_else(|| {
                (cur != GLOBAL)
                    .then(|| ns.unknown_handler(GLOBAL).map(<[u8]>::to_vec))
                    .flatten()
            })
        };
        if let Some(handler) = ns_handler {
            if let Ok(prefix) = crate::parse::split_list(&handler) {
                if !prefix.first().is_some_and(|head| {
                    self.resolve_dispatchable(self.current_ns.get(), head)
                        .is_some()
                }) {
                    return self.invalid_command(name);
                }
                let mut new_argv: Vec<*mut TclObj> = Vec::with_capacity(prefix.len() + argv.len());
                for w in &prefix {
                    let o = new_string(w);
                    unsafe { obj::incr_ref_count(o) };
                    new_argv.push(o);
                }
                for &a in argv {
                    unsafe { obj::incr_ref_count(a) };
                    new_argv.push(a);
                }
                let code = self.dispatch(&new_argv);
                release_all(&new_argv);
                return code;
            }
        }
        let unk = self.resolve_dispatchable(GLOBAL, b"::unknown");
        if let Some(unk) = unk {
            let mut new_argv: Vec<*mut TclObj> = Vec::with_capacity(argv.len() + 1);
            let head = new_string(b"::unknown");
            // SAFETY: fresh + live argv elements; take the owning +1.
            unsafe { obj::incr_ref_count(head) };
            new_argv.push(head);
            for &a in argv {
                unsafe { obj::incr_ref_count(a) };
                new_argv.push(a);
            }
            let code = if self.traces.borrow().cmd_traces.is_empty() {
                self.invoke(unk, &new_argv)
            } else {
                self.dispatch_traced(&new_argv, None)
            };
            release_all(&new_argv);
            return code;
        }
        if self.load_indexed_command(name) {
            return self.dispatch(argv);
        }
        self.invalid_command(name)
    }

    /// Without the Tcl library there is no `unknown` to read its `tclIndex`,
    /// so the entries that need no library file are made good here
    /// ([`tcl_cmd_core::script_library`]).
    fn load_indexed_command(&mut self, name: &[u8]) -> bool {
        if self.is_safe.get() {
            return false;
        }
        let bare = name.strip_prefix(b"::").unwrap_or(name);
        let script = core::str::from_utf8(bare).ok().and_then(|bare| {
            tcl_cmd_core::script_library::load_script(self.runtime_version(), bare)
        });
        script.is_some_and(|script| {
            self.eval_str(script.as_bytes()) == Code::Ok
                && self.resolve_dispatchable(GLOBAL, bare).is_some()
        })
    }

    /// Invoke an already-resolved command handle with `argv`.
    fn invoke(&mut self, cmd: Command, argv: &[*mut TclObj]) -> Code {
        let rewrites = self.rewrites.take();
        let code = match cmd {
            Command::Builtin(f) => {
                if let Some(token) = self.dispatched_ensemble(argv) {
                    return self.dispatch_ensemble(&token, argv, rewrites);
                }
                let code = f(self, argv);
                self.builtin_answer(argv, code)
            }
            Command::ObjCmd(command) => self.invoke_obj_cmd(&command, argv),
            Command::Alias { target, prefix, .. } => {
                return self.dispatch_alias(&target, &prefix, argv, rewrites);
            }
            Command::Imported {
                source,
                source_generation,
                ensemble,
                ..
            } => {
                if let Some(token) = ensemble {
                    if !token.is_deleted() {
                        return self.dispatch_ensemble(&token, argv, rewrites);
                    }
                }
                match self.resolve_import_source(&source, source_generation) {
                    // Transparent redirect: forward argv unchanged to the source.
                    Some(cmd) => {
                        self.rewrites.replace(rewrites);
                        return self.invoke(cmd, argv);
                    }
                    None => self.invalid_command(&source),
                }
            }
            Command::Ensemble(token) => return self.dispatch_ensemble(&token, argv, rewrites),
            Command::Proc(def) => self.call_proc(&def, argv),
            Command::ChildInterp(name) => self.dispatch_child(&name, argv),
            Command::OoObject(id) => self.oo_dispatch(id, argv),
            Command::OoMy(id) => crate::cmd_oo::my_cmd(self, id, argv),
            Command::OoMyClass(id) => crate::cmd_oo::myclass_cmd(self, id, argv),
            Command::InterpAlias {
                interp,
                target,
                prefix,
                ..
            } => self.dispatch_interp_alias(&interp, &target, &prefix, argv),
        };
        self.rewritten_answer(rewrites, code)
    }

    /// The ensemble that C has where this has the builtin called by `argv`,
    /// when the member command that it calls is another one now or has an
    /// execution trace to see the call.
    fn dispatched_ensemble(
        &self,
        argv: &[*mut TclObj],
    ) -> Option<Rc<crate::ensemble::EnsembleToken>> {
        use crate::cmd_trace::ops;
        let stepping = {
            let traces = self.traces.borrow();
            if traces.cmd_traces.is_empty() && !self.members_changed.get() {
                return None;
            }
            !traces.step_active.is_empty() && traces.exec_firing == 0
        };
        let token = self.ensemble_config_at(&obj_bytes(argv[0]))?;
        let config = token.config_for(self.runtime_version());
        let map = config.map.as_ref()?;
        let members: Vec<&[u8]> = map.iter().map(|(name, _)| name.as_slice()).collect();
        let index = tcl_cmd_core::ensemble::resolve_subcommand(
            &members,
            &obj_bytes(*argv.get(1)?),
            config.prefixes,
        )?;
        let target = map[index].1.first()?;
        // `info object` and `info class` have no member command here.
        if !target.starts_with(b"::tcl::") {
            return None;
        }
        let dispatched = stepping
            || self.shipped_builtin_generation(target).is_none()
            || self
                .traces
                .borrow()
                .cmd_traces
                .iter()
                .any(|trace| trace.name == *target && (trace.ops & ops::EXEC_ANY) != 0);
        dispatched.then_some(token)
    }

    /// Call an extension's `Tcl_ObjCmdProc` with `argv` as its `objv`, and
    /// take the completion code it answers. The result is whatever the
    /// procedure left in the interpreter through `Tcl_SetObjResult`, which
    /// dispatch emptied before the call.
    fn invoke_obj_cmd(&mut self, command: &ObjCommand, argv: &[*mut TclObj]) -> Code {
        let Ok(objc) = c_int::try_from(argv.len()) else {
            self.set_result_bytes(b"too many arguments for a C command");
            return Code::Error;
        };
        let stated = self.c_api_errors.get();
        // SAFETY: the extension registered this procedure and client data
        // together; `self` stays borrowed for the call, so the pointer is live
        // for as long as the procedure may use it, and `argv` holds `objc` live
        // objects.
        let code = unsafe {
            (command.proc_)(
                command.client_data,
                std::ptr::from_mut(self),
                objc,
                argv.as_ptr(),
            )
        };
        let code = Code::from_int(code);
        // C Tcl starts every command with no error in flight, so an error the
        // procedure returned without stating a code through the C API is
        // `NONE`, whatever error came before it.
        if code == Code::Error && self.c_api_errors.get() == stated {
            *self.exc.borrow_mut() = ExceptionState::default();
        }
        code
    }

    /// `Tcl_CreateObjCommand`: bind `name` (qualified or relative to the current
    /// namespace) to `command`, replacing and so deleting any command of that
    /// name. Answers the new binding's generation.
    pub(crate) fn create_obj_command(&mut self, name: &[u8], command: ObjCommand) -> Option<u64> {
        self.ns_register(name, Command::ObjCmd(Rc::new(command)));
        self.resolve_cmd_token(name)
    }

    /// Register `cmd` under the (possibly qualified) name `name` — for the OO
    /// object/class commands.
    pub(crate) fn ns_register(&mut self, name: &[u8], cmd: Command) {
        let ns = self
            .namespaces
            .borrow_mut()
            .command_home_ns(self.current_ns.get(), name);
        let tail = tcl_syntax::naming::written_command_tail(name).to_vec();
        self.bind_command_replacement(ns, &tail, cmd);
    }

    /// The fully-qualified name a (relative or absolute) command/object name
    /// resolves to, relative to the current namespace — used to name OO
    /// objects/classes consistently.
    pub(crate) fn fqn_for(&self, name: &[u8]) -> Vec<u8> {
        if name.starts_with(b"::") {
            return normalize_colons(name);
        }
        let qn = self
            .namespaces
            .borrow()
            .qualified_name(self.current_ns.get());
        let mut fqn = qn.clone();
        if qn != b"::" {
            fqn.extend_from_slice(b"::");
        }
        fqn.extend_from_slice(name);
        normalize_colons(&fqn)
    }

    /// Commands dispatched so far (`info cmdcount`).
    pub(crate) fn cmd_count(&self) -> u64 {
        self.cmd_count.get()
    }

    /// `expr srand(n)`: reset the PRNG seed to `n` (C's `ExprSrandFunc` — mask
    /// to 31 bits, avoid the LCG's two fixed points), then return the first
    /// `rand()` of the new sequence.
    #[cfg(have_tommath)]
    pub(crate) fn srand(&self, n: i64) -> f64 {
        self.rand_seed
            .set(Some(tcl_syntax::expr::rand::seed_from_wide(n)));
        self.rand_next()
    }

    /// `expr rand()`: advance the Park–Miller minimal-standard LCG and return a
    /// double in `(0, 1)` (C's `ExprRandFunc`). Seeds nondeterministically on
    /// first use if `srand` hasn't run.
    #[cfg(have_tommath)]
    pub(crate) fn rand_next(&self) -> f64 {
        // The generator itself — step, seed nudge and C's reciprocal-multiply
        // scaling — is the shared owner's (`tcl_syntax::expr::rand`), so this
        // engine and the VM cannot drift on a seeded stream. What stays here
        // is the seed *storage* and the nondeterministic first-seed policy.
        let mut seed = self.rand_seed.get().unwrap_or_else(|| {
            // Nondeterministic first seed, kept in [1, 2^31-2]. The wall clock
            // comes from the host (so the browser/WASI hosts seed it too).
            let t = self.host().clock().now_millis() as i64;
            tcl_syntax::expr::rand::seed_from_wide(t)
        });
        let draw = tcl_syntax::expr::rand::next_draw(&mut seed);
        self.rand_seed.set(Some(seed));
        draw
    }

    /// The `info cmdtype` classification of `name`, or `None` if no such command.
    pub(crate) fn cmdtype(&self, name: &[u8]) -> Option<&'static [u8]> {
        let cmd = self
            .namespaces
            .borrow()
            .resolve(self.current_ns.get(), name)?;
        Some(match cmd {
            Command::Builtin(_) if self.is_ensemble(name) => b"ensemble",
            // A coroutine resume command registers as a builtin but reports
            // its own cmdType (C's per-command registration).
            Command::Builtin(_) => {
                let fqn = self
                    .namespaces
                    .borrow()
                    .resolve_fqn(self.current_ns.get(), name);
                match fqn {
                    Some(fqn) if self.coros.borrow().contains_key(&fqn) => b"coroutine",
                    _ => b"native",
                }
            }
            Command::ObjCmd(_) => b"native",
            Command::Proc(_) => b"proc",
            Command::Alias { .. } | Command::InterpAlias { .. } => b"alias",
            Command::Imported { .. } => b"import",
            Command::Ensemble(_) => b"ensemble",
            Command::OoObject(_) => b"object",
            Command::OoMy(_) => b"privateObject",
            Command::OoMyClass(_) => b"privateClass",
            Command::ChildInterp(_) => b"interp",
        })
    }

    /// The `::tcl::mathfunc::*` function names (`info functions`).
    pub(crate) fn mathfunc_names(&self) -> Vec<Vec<u8>> {
        let surface =
            tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(self.runtime_version());
        if !surface.has_math_function_command_table() {
            return surface
                .builtin_math_function_names()
                .into_iter()
                .map(|name| name.as_bytes().to_vec())
                .collect();
        }
        let id = self
            .namespaces
            .borrow()
            .find_namespace(GLOBAL, b"::tcl::mathfunc");
        id.map_or_else(Vec::new, |id| self.visible_command_names_in(id))
    }

    /// The canonical FQN `name` resolves to (full resolution order), or `None`
    /// if no such command — for `trace add|remove|info command|execution`, which
    /// must address the same binding `dispatch` hits and error
    /// `invalid command name` on a miss.
    pub(crate) fn resolve_cmd_fqn(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.visible_command_location(self.current_ns.get(), name)
            .map(|(fqn, _)| fqn)
    }

    /// The child-as-command subcommand words, in C table order (`options[]` in
    /// `NRChildCmd`, `tclInterp.c`), resolved with
    /// `Tcl_GetIndexFromObj(…, "option", 0)` — so `ev` abbreviates `eval` and
    /// the empty word is `ambiguous option ""`. The child command object
    /// advertises a *shorter* list than `interp` does (no `children`, `create`,
    /// `delete`, or `exists`: those are only ever spelled `interp <op> path`),
    /// and this runtime dispatches all thirteen.
    pub(crate) const CHILD_OPTIONS: &[&[u8]] = &[
        b"alias",
        b"aliases",
        b"bgerror",
        b"debug",
        b"eval",
        b"expose",
        b"hide",
        b"hidden",
        b"issafe",
        b"invokehidden",
        b"limit",
        b"marktrusted",
        b"recursionlimit",
        b"set",
    ];

    /// The `wrong # args: should be "<child><tail>"` message for the `$child
    /// <sub>` shorthand. C's `NRChildCmd` builds every one of its arity errors
    /// with `Tcl_WrongNumArgs(interp, 1, objv, …)`, so the noun is **`objv[0]`
    /// — the word this call was written with**, never the `interp` ensemble and
    /// never the child's table key.
    ///
    /// The two spellings diverge whenever the command is not reached under the
    /// name it was created with: after `interp create kid; rename kid foo`,
    /// `foo hidden extra` reports `"foo hidden"`, and the qualified `::foo
    /// hidden extra` reports `"::foo hidden"` (tclsh 8.6.16 / 9.0.4-pinned).
    /// Only the child *lookup* keeps using the table key.
    ///
    /// One spelling this does not yet recover: reached through an `interp
    /// alias`, C reports the *alias*' name, because `AliasObjCmd` installs an
    /// ensemble rewrite (`TclInitRewriteEnsemble`, tclInterp.c) that
    /// `Tcl_WrongNumArgs` reads back. This runtime's alias trampoline records no
    /// such rewrite, so `bar hidden extra` reports the target's name rather than
    /// `bar` — a separate gap in alias dispatch, not in this seam.
    ///
    /// The *subcommand* half of the noun goes the other way: every `tail` here
    /// spells the table word in full, because `Tcl_WrongNumArgs` expands an
    /// index-typed argument back to its table entry (`tclIndexObj.c`) and
    /// `Tcl_GetIndexFromObj` has already retyped `objv[1]` by the time the
    /// arity check runs. So an abbreviated call reports the canonical word:
    /// `kid hidd extra` is `"kid hidden"`, not `"kid hidd"` (tclsh
    /// 8.6.16 / 9.0.4-pinned). Written word for the command, canonical word
    /// for the subcommand.
    fn dispatch_child_alias(&mut self, child: &[u8], argv: &[*mut TclObj]) -> Code {
        let usage = tcl_cmd_core::alias::child_alias_usage(self.runtime_version());
        let Some(alias) = argv.get(2).map(|&word| obj_bytes(word)) else {
            return self.child_wrong_args(argv, usage.as_bytes());
        };
        let path = [child.to_vec()];
        let [target, args @ ..] = &argv[3..] else {
            return crate::cmd_alias::alias_describe(self, &path, &alias);
        };
        let target = obj_bytes(*target);
        if target.is_empty() {
            return if args.is_empty() {
                crate::cmd_alias::alias_delete(self, &path, &alias)
            } else {
                self.child_wrong_args(argv, usage.as_bytes())
            };
        }
        crate::cmd_alias::alias_create(self, &path, &alias, &[], target, args)
    }

    fn child_wrong_args(&mut self, argv: &[*mut TclObj], tail: &[u8]) -> Code {
        let mut message = b"wrong # args: should be \"".to_vec();
        message.extend_from_slice(&invoked_word(argv));
        message.extend_from_slice(tail);
        message.push(b'"');
        self.error(&message)
    }

    /// Dispatch a child-interpreter command (`$child subcommand ?arg ...?`): the
    /// child is addressable like the `interp` ensemble restricted to it.
    ///
    /// The `hide` / `expose` / `invokehidden` arms hand off to
    /// [`crate::cmd_alias::hidectl_in`] / [`crate::cmd_alias::invokehidden_in`],
    /// the same owners `interp hide|expose|invokehidden path …` calls — C's
    /// `NRChildCmd` and `NRInterpCmd` share `ChildHide` / `ChildExpose` /
    /// `ChildInvokeHidden` the same way. Only the arity check and its noun
    /// differ between the two entry points.
    fn dispatch_child(&mut self, name: &[u8], argv: &[*mut TclObj]) -> Code {
        if argv.len() < 2 {
            return self.child_wrong_args(argv, b" cmd ?arg ...?");
        }
        let options = crate::cmd_alias::interp_options(self, Self::CHILD_OPTIONS);
        let word = obj_bytes(argv[1]);
        let sub = match crate::cmd_alias::resolve_interp_option(options, options, &word) {
            Ok(canonical) => canonical,
            Err(error) => return self.report_cmd_error(error),
        };
        match sub {
            b"eval" => {
                if argv.len() < 3 {
                    return self.child_wrong_args(argv, b" eval arg ?arg ...?");
                }
                let script = self.child_script(&argv[2..]);
                let code = self.eval_in_child(&[name.to_vec()], script);
                self.clear_error_logged();
                code
            }
            b"set" if matches!(argv.len(), 3 | 4) => {
                crate::cmd_alias::interp_set(self, &[name.to_vec()], &argv[1..])
            }
            b"set" => self.child_wrong_args(argv, b" set varName ?value?"),
            b"issafe" => {
                if argv.len() != 2 {
                    return self.child_wrong_args(argv, b" issafe");
                }
                let safe = self.with_child(name, |c| c.is_safe()).unwrap_or(false);
                self.set_result_bytes(if safe { b"1" } else { b"0" });
                Code::Ok
            }
            // Both forms are `$child hide|expose name ?other?`. The one-word
            // form spells source and destination the same, which is what makes
            // C's asymmetric checks visible here: `kid hide ::foo::bar` is a
            // qualified *token* and `kid expose ::foo::bar` a qualified
            // *destination*, so the two report different errors.
            b"hide" | b"expose" => {
                // The *resolved* word, so `kid ex foo` is an expose too.
                let hide = sub == b"hide";
                let op = if hide {
                    CommandVisibilityOp::Hide
                } else {
                    CommandVisibilityOp::Expose
                };
                if argv.len() != 3 && argv.len() != 4 {
                    return self.child_wrong_args(
                        argv,
                        if hide {
                            b" hide cmdName ?hiddenCmdName?"
                        } else {
                            b" expose hiddenCmdName ?cmdName?"
                        },
                    );
                }
                crate::cmd_alias::hidectl_in(self, &[name.to_vec()], op, &argv[2..])
            }
            b"invokehidden" => {
                let operands = tcl_cmd_core::interp::invokehidden_operands(self.runtime_version());
                let mut usage = invoked_word(argv);
                usage.extend_from_slice(b" invokehidden ");
                usage.extend_from_slice(operands.as_bytes());
                crate::cmd_alias::invokehidden_in(self, &argv[2..], &usage, |_| {
                    Ok(vec![name.to_vec()])
                })
            }
            b"hidden" => {
                if argv.len() != 2 {
                    return self.child_wrong_args(argv, b" hidden");
                }
                let names = self
                    .with_child(name, |c| c.hidden_names())
                    .unwrap_or_default();
                let elems: Vec<*mut TclObj> =
                    names.iter().map(|n| obj::new_string_bytes(n)).collect();
                self.set_result(crate::list::new_list_obj(&elems));
                Code::Ok
            }
            b"aliases" => {
                if argv.len() != 2 {
                    return self.child_wrong_args(argv, b" aliases");
                }
                crate::cmd_alias::alias_list(self, &[name.to_vec()])
            }
            b"alias" => self.dispatch_child_alias(name, argv),
            // `$child recursionlimit ?newlimit?` — the path-less child form.
            b"recursionlimit" => {
                if argv.len() > 3 {
                    return self.child_wrong_args(argv, b" recursionlimit ?newlimit?");
                }
                let newlimit = argv.get(2).copied();
                crate::cmd_alias::recursionlimit_in(self, &[name.to_vec()], newlimit)
            }
            // `$child bgerror ?cmdPrefix?` — get/set the child's background-error
            // handler.
            b"bgerror" => {
                if argv.len() > 3 {
                    return self.child_wrong_args(argv, b" bgerror ?cmdPrefix?");
                }
                crate::cmd_alias::bgerror_in(self, &[name.to_vec()], argv.get(2).copied())
            }
            b"marktrusted" => {
                if argv.len() != 2 {
                    return self.child_wrong_args(argv, b" marktrusted");
                }
                crate::cmd_alias::marktrusted_in(self, &[name.to_vec()])
            }
            b"debug" => {
                let mut usage = invoked_word(argv);
                usage.extend_from_slice(b" debug ?-frame ?bool??");
                crate::cmd_alias::debug_in(self, &[name.to_vec()], &argv[2..], &usage)
            }
            b"limit" => {
                if argv.len() < 3 {
                    let operands = tcl_cmd_core::interp::limit_operands(self.runtime_version());
                    let tail = [b" limit ", operands.as_bytes()].concat();
                    return self.child_wrong_args(argv, &tail);
                }
                crate::cmd_alias::limit_in(self, &[name.to_vec()], &argv[..2], &argv[2..])
            }
            // Unreachable: every name in `Self::CHILD_OPTIONS` has an arm above.
            other => {
                let mut m = b"bad option \"".to_vec();
                m.extend_from_slice(other);
                m.extend_from_slice(b"\": must be ");
                m.extend_from_slice(&tcl_cmd_core::prefix::choice_list_bytes(
                    Self::CHILD_OPTIONS,
                ));
                self.error(&m)
            }
        }
    }

    /// Create a child interpreter named `name` (auto-generated when empty),
    /// registering it as a command in this interp. Returns the name.
    pub(crate) fn create_child(&mut self, name: Option<Vec<u8>>) -> Vec<u8> {
        self.invalidate_interpreter_policy();
        self.on_namespace_event(NamespaceEvent::InterpreterTopologyChanged);
        let name = name.unwrap_or_else(|| {
            let n = format!("interp{}", self.interp_counter.get());
            self.interp_counter.set(self.interp_counter.get() + 1);
            n.into_bytes()
        });
        // The precision is the thread's, which a new interpreter leaves alone.
        let numbers = tcl_syntax::number::runtime_numbers();
        let mut child = Interp::with_host_and_events(self.host(), Rc::clone(&self.events));
        *child.parent.borrow_mut() = Rc::downgrade(&self.0);
        child.recursion_limit.set(self.recursion_limit.get());
        // A child interpreter is another interpreter of the *same* Tcl build,
        // not a different release — C compiles one library in, so every child
        // reports and behaves as its parent's release. Inherited before the
        // globals are written, so the child's `tcl_version`/`tcl_patchLevel`
        // and its namespace-scope variable resolution both agree with the
        // parent. Resolution still runs against the child's *own* global
        // namespace: the rule is shared, the variables are not. The whole
        // profile is inherited, not just the release, so a child's
        // command-surface availability gate agrees too, and so is the
        // context it is pinned to, so the identity it states is its parent's.
        let pin = self.0.pin.borrow().clone();
        child.install_pin(pin);
        tcl_syntax::number::restore_runtime_numbers(numbers);
        child
            .0
            .precision
            .replace(Rc::clone(&self.0.precision.borrow()));
        self.claim_print();
        child
            .channels
            .borrow_mut()
            .share_process_state_from(&self.channels.borrow());
        // `Interp::new` already gave the child its own predefined globals
        // (`tcl_platform`, `env`, argv, …); [`Self::start_child`] sources
        // `init.tcl`.
        // `interp debug -frame` is seeded from the creating interp's
        // `env(TCL_INTERP_DEBUG_FRAME)` (C's `Tcl_CreateChild`).
        if self
            .var_get_elem(b"env", b"TCL_INTERP_DEBUG_FRAME")
            .map(|o| crate::typed_value::boolean(o).unwrap_or(false))
            .unwrap_or(false)
        {
            child.0.debug_frame.set(true);
            child.invalidate_interpreter_policy();
        }
        self.children.borrow_mut().insert(&name, child);
        self.namespaces
            .borrow_mut()
            .register(&name, Command::ChildInterp(name.clone()));
        name
    }

    /// Finish creating the child `name` as C's `ChildCreate` does: hide the
    /// unsafe commands of a safe one, and source `init.tcl` in a trusted one
    /// where this interpreter has. A child that fails to start is deleted, and
    /// its error is this interpreter's. The limits apply from then on.
    pub(crate) fn start_child(&mut self, name: &[u8], safe: bool) -> Code {
        let library = self.initialised_library.borrow().clone();
        if safe || self.is_safe() {
            self.with_child(name, Self::make_safe);
        } else if let Some(library) = library {
            let started = self.with_child(name, |child| {
                // The child looks at `TCL_LIBRARY` itself, as `Tcl_Init` does.
                let own = child.host().env().get("TCL_LIBRARY").filter(|own| {
                    let init = format!("{own}/init.tcl");
                    let host = child.host();
                    !own.is_empty() && host.filesystem().is_some_and(|files| files.exists(&init))
                });
                let library = own.unwrap_or(library);
                child.set_global_raw(b"::tcl_library", library.as_bytes());
                child.init_library_from(library)
            });
            if let Some(Err(error)) = started {
                self.delete_child(name);
                self.adopt_error(*error);
                return Code::Error;
            }
        }
        let limits = self.limits.borrow().inherited();
        self.with_child(name, |child| *child.limits.borrow_mut() = limits);
        Code::Ok
    }

    /// Whether a child interpreter `name` exists.
    pub(crate) fn child_exists(&self, name: &[u8]) -> bool {
        self.children.borrow().get(name).is_some()
    }

    /// Run `f` on the child interpreter `name` (or `None` if it doesn't exist) —
    /// the mutable-access path for `interp <sub> childPath …`.
    ///
    /// The child's handle is **cloned out** of the table (an `Rc` bump) so the
    /// `children` borrow is released before `f` runs. `f` may therefore re-enter
    /// `self` — a child's aliased `source`/`invokehidden` calling back to the
    /// parent — and even re-enter the same child through a fresh handle: the
    /// shared `InterpState` is reached via the `Rc` plus per-field interior
    /// mutability, never an aliased `&mut`. The child's `parent` `Weak` is set for
    /// the call so re-entrancy can reach up, and restored after.
    ///
    /// The child is marked active for the call ([`eval_active`](InterpState)), so
    /// a delete requested *during* `f` (the self-deleting `exit` alias) is
    /// deferred to here and applied once no eval of it remains on the stack.
    pub(crate) fn with_child<R>(
        &mut self,
        name: &[u8],
        f: impl FnOnce(&mut Interp) -> R,
    ) -> Option<R> {
        let mut child = self.children.borrow().get(name)?.clone();
        // Parent association and active/deferred-delete lifecycle are part of
        // child-interpreter policy. A token minted before this entry must not
        // survive into a differently-associated child evaluation.
        child.invalidate_interpreter_policy();
        let saved_parent = child.parent.replace(Rc::downgrade(&self.0));
        child.eval_active.set(child.eval_active.get() + 1);
        let r = f(&mut child);
        child.eval_active.set(child.eval_active.get() - 1);
        *child.parent.borrow_mut() = saved_parent;
        child.invalidate_interpreter_policy();
        let teardown = child.pending_delete.get() && child.eval_active.get() == 0;
        drop(child); // release our handle clone before freeing the table's
        if teardown {
            self.invalidate_interpreter_policy();
            self.children.borrow_mut().remove(name);
            self.namespaces.borrow_mut().delete(GLOBAL, name);
            self.on_namespace_event(NamespaceEvent::InterpreterTopologyChanged);
        }
        Some(r)
    }

    /// Run `f` against the interpreter addressed by a (possibly multi-level)
    /// path — a list of child names descending from this interp. An empty path
    /// is this interp itself; otherwise each name is resolved through
    /// [`with_child`] in turn. Returns `None` if any name in the chain is not a
    /// child of its predecessor (`interp create {a b}`, `interp eval {a b} …`).
    pub(crate) fn with_child_path<R>(
        &mut self,
        path: &[Vec<u8>],
        f: impl FnOnce(&mut Interp) -> R,
    ) -> Option<R> {
        match path {
            [] => Some(f(self)),
            [name] => self.with_child(name, f),
            [name, rest @ ..] => self
                .with_child(name, |c| c.with_child_path(rest, f))
                .flatten(),
        }
    }

    /// `interp hide name`: move command `name` out of the command table into
    /// the hidden table under `hidden_name`. `Missing` when `name` does not
    /// resolve, `NonGlobal` when it resolves outside the global namespace,
    /// `Collision` when `hidden_name` is already hidden, `Moved` on success —
    /// never a bare success flag, because the caller has to word four
    /// different diagnostics, and C's order between them is observable.
    pub(crate) fn hide_command(
        &mut self,
        name: &[u8],
        hidden_name: &[u8],
    ) -> CommandVisibilityOutcome {
        // Gated: a builtin the emulated release does not carry is not there to
        // be hidden, so `interp hide` cannot park it in the hidden table where
        // `interp invokehidden` would reach it past the surface check.
        let resolved = self.resolve_dispatchable(GLOBAL, name);
        match resolved {
            Some(_) => {
                // C's order, and it is observable: `Tcl_HideCommand` resolves
                // the source before it rejects a non-global one, and rejects a
                // non-global one before it refuses an occupied token
                // (tclBasic.c:2325, :2339, :2365). `interp hide kid nosuch
                // taken` is therefore `unknown command "nosuch"`, not the
                // collision.
                //
                // The global test goes through the shared namespace owner, so a
                // run of colons collapses the way `TclGetNamespaceForQualName`
                // collapses it: `::::foo` names the global `foo` (tclsh-pinned).
                if !tcl_cmd_core::namespace::qualifiers(name).is_empty() {
                    return CommandVisibilityOutcome::NonGlobal;
                }
                if self.hidden.borrow().contains_key(hidden_name) {
                    return CommandVisibilityOutcome::Collision;
                }
                self.invalidate_interpreter_policy();
                let old_fqn = self.namespaces.borrow().resolve_fqn(GLOBAL, name);
                let Some(binding) = self.namespaces.borrow_mut().take(GLOBAL, name) else {
                    return CommandVisibilityOutcome::Missing;
                };
                let mut hidden_fqn = b"::".to_vec();
                hidden_fqn.extend_from_slice(hidden_name);
                if let Some(old_fqn) = &old_fqn {
                    self.move_cmd_traces(old_fqn, &hidden_fqn, binding.generation);
                    self.retarget_import_sources(binding.generation, &hidden_fqn);
                }
                if let Command::Ensemble(token) = &binding.command {
                    token.rename(hidden_fqn);
                }
                self.hidden
                    .borrow_mut()
                    .insert(hidden_name.to_vec(), binding);
                CommandVisibilityOutcome::Moved
            }
            None => CommandVisibilityOutcome::Missing,
        }
    }

    /// Hide a shipped ensemble's member command as `hidden_name`, `false` when
    /// this interpreter has no such command.
    pub(crate) fn hide_member_command(&mut self, name: &[u8], hidden_name: &[u8]) -> bool {
        if self.resolve_dispatchable(GLOBAL, name).is_none() {
            return false;
        }
        let Some(binding) = self.namespaces.borrow_mut().take(GLOBAL, name) else {
            return false;
        };
        self.hidden
            .borrow_mut()
            .insert(hidden_name.to_vec(), binding);
        true
    }

    /// Whether this safe interpreter hides `member` of `ensemble`, and the
    /// builtin was not called through that hidden name (`tcl:info:cmdtype`).
    pub(crate) fn refuses_member(&self, ensemble: &str, member: &[u8], called: &[u8]) -> bool {
        self.is_safe()
            && !(called.starts_with(b"tcl:") && !called.starts_with(b"tcl::"))
            && tcl_registry::shipped_ensembles::unsafe_ensemble_members(self.runtime_version())
                .any(|(row, name)| row == ensemble && name.as_bytes() == member)
    }

    /// `interp expose name`: move a hidden command back into the command table.
    pub(crate) fn expose_command(
        &mut self,
        hidden_name: &[u8],
        name: &[u8],
    ) -> CommandVisibilityOutcome {
        // C's order: `Tcl_ExposeCommand` looks the token up (tclBasic.c:2486)
        // before it examines the destination (:2525), so `interp expose kid
        // nosuchtok taken` is `unknown hidden command "nosuchtok"`, not the
        // collision.
        if !self.hidden.borrow().contains_key(hidden_name) {
            return CommandVisibilityOutcome::Missing;
        }
        if self.namespaces.borrow().resolve_fqn(GLOBAL, name).is_some() {
            return CommandVisibilityOutcome::Collision;
        }
        // Invalidate before removing from the hidden table. A missing entry may
        // over-invalidate, which is preferable to a re-entrant visibility gap.
        self.invalidate_interpreter_policy();
        let binding = self.hidden.borrow_mut().remove(hidden_name);
        match binding {
            Some(binding) => {
                let mut old_hidden_fqn = b"::".to_vec();
                old_hidden_fqn.extend_from_slice(hidden_name);
                let generation = binding.generation;
                let ensemble = match &binding.command {
                    Command::Ensemble(token) => Some(Rc::clone(token)),
                    _ => None,
                };
                self.namespaces.borrow_mut().restore(name, binding);
                let new_fqn = self
                    .namespaces
                    .borrow()
                    .resolve_fqn(GLOBAL, name)
                    .unwrap_or_else(|| self.fqn_for(name));
                self.move_cmd_traces(&old_hidden_fqn, &new_fqn, generation);
                self.retarget_import_sources(generation, &new_fqn);
                if let Some(token) = ensemble {
                    token.rename(new_fqn);
                }
                CommandVisibilityOutcome::Moved
            }
            None => CommandVisibilityOutcome::Missing,
        }
    }

    /// Convert the typed result of a hidden-table move into Tcl's public
    /// diagnostic. Both `interp hide/expose` and the child command shorthand
    /// use this seam so missing-source and occupied-destination cases cannot
    /// drift in message or structured error code.
    pub(crate) fn finish_command_visibility(
        &mut self,
        op: CommandVisibilityOp,
        source: &[u8],
        destination: &[u8],
        outcome: CommandVisibilityOutcome,
    ) -> Code {
        let (message, error_code) = match (op, outcome) {
            (_, CommandVisibilityOutcome::Moved) => {
                self.set_result_bytes(b"");
                return Code::Ok;
            }
            (CommandVisibilityOp::Hide, CommandVisibilityOutcome::Missing) => {
                return self.unknown_command(source);
            }
            (CommandVisibilityOp::Expose, CommandVisibilityOutcome::Missing) => {
                let mut message = b"unknown hidden command \"".to_vec();
                message.extend_from_slice(source);
                message.push(b'"');
                (
                    message,
                    error_code_list(&[b"TCL", b"LOOKUP", b"HIDDENTOKEN", source]),
                )
            }
            (CommandVisibilityOp::Hide, CommandVisibilityOutcome::NonGlobal) => (
                b"can only hide global namespace commands (use rename then hide)".to_vec(),
                b"TCL HIDE NON_GLOBAL".to_vec(),
            ),
            // C keeps this branch behind its own "theoretically impossible"
            // comment (tclBasic.c:2500): only `Tcl_HideCommand` fills the
            // hidden table, and it already refused a non-global source, so
            // `expose_command` never reports it either.
            (CommandVisibilityOp::Expose, CommandVisibilityOutcome::NonGlobal) => (
                b"trying to expose a non-global command namespace command".to_vec(),
                b"NONE".to_vec(),
            ),
            (CommandVisibilityOp::Hide, CommandVisibilityOutcome::Collision) => {
                let mut message = b"hidden command named \"".to_vec();
                message.extend_from_slice(destination);
                message.extend_from_slice(b"\" already exists");
                (message, b"TCL HIDE ALREADY_HIDDEN".to_vec())
            }
            (CommandVisibilityOp::Expose, CommandVisibilityOutcome::Collision) => {
                let mut message = b"exposed command \"".to_vec();
                message.extend_from_slice(destination);
                message.extend_from_slice(b"\" already exists");
                (message, b"TCL EXPOSE COMMAND_EXISTS".to_vec())
            }
        };
        self.error_with_code(&message, &error_code)
    }

    /// `interp invokehidden name ?arg ...?` — invoke a hidden command.
    pub(crate) fn invoke_hidden(&mut self, name: &[u8], argv: &[*mut TclObj]) -> Code {
        let binding = self.hidden.borrow().get(name).cloned();
        match binding {
            Some(binding) => {
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(name);
                // The command is an evaluation of its own, as an alias target.
                self.eval_depth.set(self.eval_depth.get() + 1);
                let code = self.dispatch_prebound(argv, Some((fqn, binding)));
                self.eval_depth.set(self.eval_depth.get() - 1);
                if code == Code::Error {
                    self.log_hidden_command(argv);
                }
                code
            }
            None => {
                let mut m = b"invalid hidden command name \"".to_vec();
                m.extend_from_slice(name);
                m.push(b'"');
                let code = error_code_list(&[b"TCL", b"LOOKUP", b"HIDDENTOKEN", name]);
                self.error_with_code(&m, &code)
            }
        }
    }

    /// Log the hidden command `argv`, which failed, and leave the command that
    /// invoked it to be logged next (C's `TclObjInvoke`).
    fn log_hidden_command(&mut self, argv: &[*mut TclObj]) {
        if !self.exc.borrow().already_logged {
            let words: Vec<Vec<u8>> = argv.iter().map(|&word| obj_bytes(word)).collect();
            if self.runtime_version() == tcl_dialect::TclVersion::V8_4 {
                let message = self.result_bytes();
                let mut exc = self.exc.borrow_mut();
                let frame =
                    tcl_cmd_core::interp::hidden_command_frame_8_4(&words, exc.info.is_some());
                exc.arity = None;
                exc.info.get_or_insert(message).extend_from_slice(&frame);
            } else {
                self.log_command_bytes(1, &crate::cmd_oo::build_list(&words));
            }
        }
        self.exc.borrow_mut().already_logged = false;
    }

    /// Set `errorInfo` and `errorCode` in this interpreter for the error that
    /// leaves it for another one, as C does while it logs the error, and return
    /// the error.
    pub(crate) fn publish_leaving_error(&mut self) -> ErrorTransfer {
        let transfer = self.error_transfer();
        let result = self.result_bytes();
        self.publish_error();
        self.set_result_bytes(&result);
        transfer
    }

    /// Sorted names of the hidden commands (`interp hidden`).
    pub(crate) fn hidden_names(&self) -> Vec<Vec<u8>> {
        self.hidden.borrow().keys().cloned().collect()
    }

    /// Move every import retaining one exact source command generation. Hidden
    /// imports carry the same metadata as visible ones and must move too.
    fn retarget_import_sources(&mut self, source_generation: u64, new_fqn: &[u8]) {
        self.namespaces
            .borrow_mut()
            .retarget_imports(source_generation, new_fqn);
        for binding in self.hidden.borrow_mut().values_mut() {
            if let Command::Imported {
                source,
                source_generation: candidate,
                ..
            } = &mut binding.command
            {
                if *candidate == source_generation {
                    *source = new_fqn.to_vec();
                }
            }
        }
    }

    /// Bind surviving by-name replacement redirects to a replacement's fresh
    /// generation. An import whose old generation still exists elsewhere was
    /// moved by a callback and remains attached to that exact token.
    fn reattach_missing_import_sources(&mut self, source_fqn: &[u8], new_generation: u64) {
        let mut live_generations = self.namespaces.borrow().command_generations();
        live_generations.extend(
            self.hidden
                .borrow()
                .values()
                .map(|binding| binding.generation),
        );
        self.namespaces.borrow_mut().reattach_missing_imports(
            source_fqn,
            new_generation,
            &live_generations,
        );
        for binding in self.hidden.borrow_mut().values_mut() {
            let Command::Imported {
                source,
                source_generation,
                ..
            } = &mut binding.command
            else {
                continue;
            };
            if source == source_fqn && !live_generations.contains(source_generation) {
                *source_generation = new_generation;
            }
        }
    }

    /// Retarget imports of one exact source generation to a newly-created
    /// ensemble token, across visible and hidden import bindings.
    fn retarget_imports_to_ensemble(
        &mut self,
        source_generation: u64,
        new: &Rc<crate::ensemble::EnsembleToken>,
    ) {
        self.namespaces
            .borrow_mut()
            .retarget_imports_to_ensemble(source_generation, new);
        for binding in self.hidden.borrow_mut().values_mut() {
            let Command::Imported {
                source_generation: candidate,
                ensemble,
                ..
            } = &mut binding.command
            else {
                continue;
            };
            if *candidate == source_generation {
                *ensemble = Some(Rc::clone(new));
            }
        }
    }

    /// Remove one imported command by stable identity wherever a delete-trace
    /// callback may have renamed or hidden it. A callback replacement/re-import
    /// has a new identity and is deliberately left alone.
    fn import_identity_location(&self, identity: &Rc<ImportToken>) -> Option<(Vec<u8>, u64)> {
        if let Some(location) = self.namespaces.borrow().import_identity_location(identity) {
            return Some(location);
        }
        self.hidden.borrow().iter().find_map(|(name, binding)| {
            matches!(
                &binding.command,
                Command::Imported { identity: current, .. }
                    if Rc::ptr_eq(current, identity)
            )
            .then(|| {
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(name);
                (fqn, binding.generation)
            })
        })
    }

    fn remove_import_identity(&mut self, identity: &Rc<ImportToken>) -> Option<(Vec<u8>, u64)> {
        if let Some(fqn) = self
            .namespaces
            .borrow_mut()
            .remove_import_identity(identity)
        {
            return Some(fqn);
        }
        let hidden_name = self.hidden.borrow().iter().find_map(|(name, binding)| {
            matches!(
                &binding.command,
                Command::Imported { identity: current, .. }
                    if Rc::ptr_eq(current, identity)
            )
            .then(|| name.clone())
        })?;
        let binding = self.hidden.borrow_mut().remove(&hidden_name)?;
        let mut fqn = b"::".to_vec();
        fqn.extend_from_slice(&hidden_name);
        Some((fqn, binding.generation))
    }

    fn ensemble_identity_location(
        &self,
        identity: &Rc<crate::ensemble::EnsembleToken>,
    ) -> Option<(Vec<u8>, u64)> {
        if let Some(location) = self
            .namespaces
            .borrow()
            .ensemble_identity_location(identity)
        {
            return Some(location);
        }
        self.hidden.borrow().iter().find_map(|(name, binding)| {
            matches!(
                &binding.command,
                Command::Ensemble(current) if Rc::ptr_eq(current, identity)
            )
            .then(|| {
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(name);
                (fqn, binding.generation)
            })
        })
    }

    /// Remove one ensemble by stable token identity after running the delete
    /// trace at the name where deletion began. The callback may rename, hide,
    /// expose, or replace the command; only the captured token is retired, and
    /// any trace sidecar moved with it is dropped without firing twice.
    fn retire_ensemble_identity(
        &mut self,
        identity: &Rc<crate::ensemble::EnsembleToken>,
    ) -> Option<(Vec<u8>, u64)> {
        if let Some((trace_fqn, generation)) = self.ensemble_identity_location(identity) {
            self.fire_delete_traces_of_token(&trace_fqn, Some(generation));
        }
        let removed_fqn = self
            .namespaces
            .borrow_mut()
            .remove_ensemble_identity(identity)
            .or_else(|| {
                let hidden_name = self.hidden.borrow().iter().find_map(|(name, binding)| {
                    matches!(
                        &binding.command,
                        Command::Ensemble(current) if Rc::ptr_eq(current, identity)
                    )
                    .then(|| name.clone())
                })?;
                let binding = self.hidden.borrow_mut().remove(&hidden_name)?;
                let mut fqn = b"::".to_vec();
                fqn.extend_from_slice(&hidden_name);
                Some((fqn, binding.generation))
            });
        if let Some((live_fqn, generation)) = removed_fqn.as_ref() {
            self.remove_cmd_traces_of_token(live_fqn, Some(*generation));
        }
        identity.mark_deleted();
        removed_fqn
    }

    /// Remove every visible or hidden import whose immediate origin was truly
    /// deleted. Delete traces fire while each visible imported command is still
    /// in its table; the stable import identity then prevents a callback's
    /// replacement command from being removed as if it were the old import.
    /// Removed aliases are fed back into the set until transitive chains reach a
    /// fixed point. A replacement never calls this seam, so recreating an old
    /// source name cannot resurrect aliases deleted here.
    fn remove_imports_for_deleted_origins(
        &mut self,
        origins: impl IntoIterator<Item = u64>,
        tokens: &[Rc<crate::ensemble::EnsembleToken>],
    ) {
        let mut origins: std::collections::HashSet<u64> = origins.into_iter().collect();
        loop {
            let visible = self
                .namespaces
                .borrow()
                .imports_for_origins(&origins, tokens);
            let hidden: Vec<(Vec<u8>, Rc<ImportToken>)> = self
                .hidden
                .borrow()
                .iter()
                .filter_map(|(name, binding)| {
                    let Command::Imported {
                        source_generation,
                        ensemble,
                        identity,
                        ..
                    } = &binding.command
                    else {
                        return None;
                    };
                    let retains_token = ensemble.as_ref().is_some_and(|imported| {
                        tokens.iter().any(|victim| Rc::ptr_eq(imported, victim))
                    });
                    if !origins.contains(source_generation) && !retains_token {
                        return None;
                    }
                    let mut fqn = b"::".to_vec();
                    fqn.extend_from_slice(name);
                    Some((fqn, Rc::clone(identity)))
                })
                .collect();

            let mut removed_any = false;
            for (_, identity) in visible {
                let Some((fqn, generation)) = self.import_identity_location(&identity) else {
                    continue;
                };
                self.fire_delete_traces_of_token(&fqn, Some(generation));
                if let Some((removed_fqn, removed_generation)) =
                    self.remove_import_identity(&identity)
                {
                    self.remove_cmd_traces_of_token(&removed_fqn, Some(removed_generation));
                    origins.insert(removed_generation);
                    removed_any = true;
                }
            }
            for (_, identity) in hidden {
                let Some((fqn, generation)) = self.import_identity_location(&identity) else {
                    continue;
                };
                self.fire_delete_traces_of_token(&fqn, Some(generation));
                if let Some((removed_fqn, removed_generation)) =
                    self.remove_import_identity(&identity)
                {
                    self.remove_cmd_traces_of_token(&removed_fqn, Some(removed_generation));
                    origins.insert(removed_generation);
                    removed_any = true;
                }
            }
            if !removed_any {
                break;
            }
        }
    }

    /// Make this interp "safe": hide the commands that touch the host
    /// (filesystem, processes, sockets, the interpreter itself) — the core of
    /// `interp create -safe`. This does not re-alias `source`/`load`/`file`
    /// through the Safe Base, which would need cross-interp aliases.
    pub(crate) fn make_safe(&mut self) {
        // Variable unsets below can fire callbacks. Stale existing tokens before
        // the first visibility/policy write, not after re-entrant code can run.
        self.invalidate_interpreter_policy();
        // The hide list is the registry's `Traits::SAFE_INTERP_HIDDEN` query,
        // not a name list this engine keeps: C's own set is the `CmdInfo`
        // rows lacking `CMD_IS_SAFE` plus the whole-command rows of
        // `unsafeEnsembleCommands`, and that is what the trait records.
        // `hide_command` returns `false` for a name this interpreter does not
        // carry, which is the per-release narrowing: `unload` (8.5+) and
        // `zipfs` (9.0+) are release-gated and simply are not there under an
        // older pin, so no second availability rule is needed.
        //
        // `after` / `vwait` are correctly absent from the trait — confirmed
        // present and callable inside a real safe child on tclsh 8.6.14
        // (`s eval {info commands after}` returns `after`). A hand-typed hide
        // list here would risk hiding them by mistake, breaking legitimate
        // safe-interp code that uses `after idle` / `after cancel`.
        for name in tcl_registry::safe_interp_hidden_commands() {
            self.hide_command(name.as_bytes(), name.as_bytes());
        }
        crate::cmd_ensemble::hide_unsafe_members(self);
        self.scrub_host_globals_for_safe();
        // Use the parent's clock for timezone data. Tcl 8.4 exposes it as
        // an ordinary command; later releases expose its alias token as well.
        if self.runtime_version() == tcl_dialect::TclVersion::V8_4 {
            let parent = self.parent.borrow().clone();
            self.ns_register(
                b"clock",
                Command::InterpAlias {
                    interp: AliasInterp(parent),
                    target: b"clock".to_vec(),
                    prefix: Vec::new(),
                    identity: Rc::new(()),
                },
            );
        } else if let Some(parent) = self.parent_interp() {
            self.install_alias_binding(b"clock", b"clock".to_vec(), Vec::new(), Some(&parent))
                .expect("the safe child clock alias targets its parent");
        }
        self.channels.borrow_mut().close_standard();
        self.is_safe.set(true);
        crate::cmd_registry::select(self);
    }

    fn scrub_host_globals_for_safe(&mut self) {
        // The shared schema owns the portable/host-revealing distinction too,
        // so installation and safe scrubbing cannot drift independently.
        for key in tcl_platform::bootstrap::safe_scrub_keys() {
            self.var_unset_elem(b"::tcl_platform", key.as_bytes());
        }
        // `Tcl_MakeSafe` unsets `env`: the host environment is not touched.
        self.disarm_env_trace();
        self.var_unset(b"::env");
        // A safe interp has no real library/package paths. The Safe Base may
        // re-virtualise `auto_path` after this scrub.
        for name in tcl_platform::bootstrap::HOST_PATH_GLOBALS {
            self.var_unset(format!("::{name}").as_bytes());
        }
    }

    /// Whether this interp is safe (`interp issafe`).
    pub(crate) fn is_safe(&self) -> bool {
        self.is_safe.get()
    }

    /// `interp marktrusted` — clear this interp's safe flag (a parent demoting a
    /// child from safe to trusted). Future children it creates are trusted too.
    pub(crate) fn mark_trusted(&self) {
        self.invalidate_interpreter_policy();
        self.is_safe.set(false);
    }

    /// `interp debug ?-frame ?bool??` on this interp. Returns the fresh result
    /// object (the `-frame N` dict, or the bool), or the error to raise.
    /// `-frame` is a one-way latch: setting it to false once true keeps it true.
    pub(crate) fn debug_apply(
        &self,
        opts: &[*mut TclObj],
    ) -> Result<*mut TclObj, tcl_cmd_core::CmdError> {
        let frame_byte: &[u8] = if self.debug_frame.get() { b"1" } else { b"0" };
        match opts.len() {
            0 => Ok(dict_obj(&[(b"-frame", frame_byte.to_vec())])),
            1 => {
                check_debug_opt(opts[0])?;
                Ok(obj::new_string_bytes(frame_byte))
            }
            _ => {
                check_debug_opt(opts[0])?;
                if crate::typed_value::boolean(opts[1])? {
                    self.invalidate_interpreter_policy();
                    self.debug_frame.set(true);
                }
                let frame_byte: &[u8] = if self.debug_frame.get() { b"1" } else { b"0" };
                Ok(obj::new_string_bytes(frame_byte))
            }
        }
    }

    /// `interp recursionlimit` get / set on this interp. `newlimit` is the
    /// optional new limit, a C `int` before 9.0 and a wide integer from it;
    /// returns the resulting limit, or the error the caller should raise (the
    /// typed read's, or `recursion limit must be > 0`). Each interp keeps its
    /// own limit, so a child raising its limit leaves the parent's untouched.
    pub(crate) fn recursion_limit_apply(
        &mut self,
        newlimit: Option<*mut TclObj>,
    ) -> Result<i64, tcl_cmd_core::CmdError> {
        match newlimit {
            None => Ok(self.recursion_limit.get() as i64),
            Some(word) => {
                let release = self.runtime_version();
                let n = interp_limit::read_recursion_limit(self, release, &word)?;
                self.invalidate_interpreter_policy();
                self.recursion_limit.set(n as usize);
                Ok(n)
            }
        }
    }

    /// This interpreter's `limit` as the interpreter `caller` sees it.
    pub(crate) fn limit_view(&self, caller: &EventOwner, limit: LimitType) -> LimitView<Owned> {
        self.limits.borrow().view(caller, limit, Clone::clone)
    }

    /// Make the settings the interpreter `caller` asked for.
    pub(crate) fn adopt_limits(
        &self,
        caller: &EventOwner,
        limit: LimitType,
        change: LimitChange<*mut TclObj>,
    ) {
        self.invalidate_interpreter_policy();
        self.cancellation.borrow_mut().lift_limit();
        self.limits
            .borrow_mut()
            .apply(caller, limit, change, Owned::share);
    }

    /// Count one loop iteration, and compare the clock with the `time` limit
    /// when that is due.
    #[cfg(have_tommath)]
    pub(crate) fn limit_check_tick(&mut self) -> Option<Code> {
        if let Some(code) = self.charge_tick() {
            return Some(code);
        }
        self.charge_script_limits()
    }

    /// Charge one command or loop iteration against this interpreter's
    /// `interp limit` settings.
    fn charge_script_limits(&mut self) -> Option<Code> {
        let count = self.cmd_count();
        let (commands, time) = {
            let mut limits = self.limits.borrow_mut();
            (limits.commands_exceeded(count), limits.time_check_due())
        };
        if commands {
            self.run_limit_handlers(LimitType::Commands);
            if self.limits.borrow().commands_exceeded(self.cmd_count()) {
                return Some(self.exceed_script_limit(LimitType::Commands));
            }
        }
        time.then(|| self.check_time_limit()).flatten()
    }

    fn time_limit_passed(&self, now: i128) -> bool {
        let deadline = self.limits.borrow().deadline_millis();
        deadline.is_some_and(|deadline| now >= deadline)
    }

    /// Compare the clock with the `time` limit now.
    pub(crate) fn check_time_limit(&mut self) -> Option<Code> {
        self.limits.borrow().deadline_millis()?;
        let now = self.host().clock().now_millis();
        if !self.time_limit_passed(now) {
            return None;
        }
        self.run_limit_handlers(LimitType::Time);
        self.time_limit_passed(now)
            .then(|| self.exceed_script_limit(LimitType::Time))
    }

    /// The time left before the `time` limit, if one is set.
    pub(crate) fn time_until_limit(&self) -> Option<Duration> {
        let deadline = self.limits.borrow().deadline_millis()?;
        let left = deadline - self.host().clock().now_millis();
        Some(Duration::from_millis(
            u64::try_from(left.max(0)).unwrap_or(u64::MAX),
        ))
    }

    /// Run the callbacks other interpreters set on `limit`, each in its own
    /// interpreter, where a failure becomes a background error.
    #[cold]
    fn run_limit_handlers(&mut self, limit: LimitType) {
        let mut after = None;
        loop {
            let handler = self.limits.borrow_mut().start_handler(limit, after);
            let Some((id, owner, script)) = handler else {
                return;
            };
            after = Some(id);
            self.run_event_for(owner, |owner| {
                crate::cmd_event::run_callback(owner, &obj_bytes(script.as_ptr()), None);
            });
            self.limits.borrow_mut().finish_handler(id);
        }
    }

    /// Fail the running evaluation past a `commands` or `time` limit. Nothing
    /// it runs can catch the error.
    #[cold]
    fn exceed_script_limit(&mut self, limit: LimitType) -> Code {
        let message = match limit {
            LimitType::Commands => crate::budget::LimitKind::Commands,
            LimitType::Time => crate::budget::LimitKind::WallClock,
        }
        .message();
        let code = limit.error_code(self.runtime_version());
        self.cancellation.borrow_mut().exceed_limit(message, code);
        self.error_with_code(message.as_bytes(), code.as_bytes())
    }

    /// The names of this interp's direct child interpreters (sorted).
    pub(crate) fn child_names(&self) -> Vec<Vec<u8>> {
        self.children.borrow().names()
    }

    /// Delete a child interpreter (and its command). Returns whether it existed.
    ///
    /// If the child is currently executing (a self-deleting `exit`/`interp
    /// delete` from inside its own eval), the actual teardown is **deferred**:
    /// the command binding is removed now so the name stops dispatching, but the
    /// interp handle is freed only when its last eval unwinds
    /// ([`with_child`]/[`eval_in_child`]) — never while a re-entrant eval of it is
    /// still on the stack. Mirrors C's deferred `Tcl_DeleteInterp`.
    ///
    /// [`with_child`]: Interp::with_child
    /// [`eval_in_child`]: Interp::eval_in_child
    pub(crate) fn delete_child(&mut self, name: &[u8]) -> bool {
        // Classify under a short `children` borrow, then act (re-borrowing) so we
        // never hold `children` across the `namespaces` mutation.
        let disposition = {
            let children = self.children.borrow();
            match children.get(name) {
                Some(child) if child.eval_active.get() > 0 => {
                    child.invalidate_interpreter_policy();
                    child.pending_delete.set(true);
                    Some(false) // busy: defer the removal
                }
                Some(_) => Some(true), // idle: remove now
                None => None,
            }
        };
        match disposition {
            None => false,
            Some(remove_now) => {
                self.invalidate_interpreter_policy();
                let child = self.children.borrow().get(name).cloned();
                if let Some(child) = child {
                    self.retire_aliases_into(&child);
                }
                if remove_now {
                    self.children.borrow_mut().remove(name);
                }
                self.namespaces.borrow_mut().delete(GLOBAL, name);
                self.on_namespace_event(NamespaceEvent::InterpreterTopologyChanged);
                true
            }
        }
    }

    pub(crate) fn request_cancellation(&self, unwind: bool, message: Vec<u8>) {
        self.cancellation.borrow_mut().request(unwind, message);
        self.update_descendant_cancellations(|state| state.cancellation.borrow_mut().mark(unwind));
    }

    fn update_descendant_cancellations(&self, update: impl Fn(&InterpState)) {
        let mut pending: Vec<_> = self.children.borrow().values().cloned().collect();
        while let Some(child) = pending.pop() {
            update(&child);
            pending.extend(child.children.borrow().values().cloned());
        }
    }

    fn poll_cancellation(&mut self) -> Option<Code> {
        let (message, code) = self
            .cancellation
            .borrow_mut()
            .error()
            .map(|(message, code)| (message.to_vec(), code))?;
        Some(self.error_with_code(&message, &code))
    }

    /// Evaluate `script` in the addressed interpreter, copying its completion
    /// back to the caller.
    ///
    /// Runs through [`with_child`](Self::with_child), so a parent command invoked
    /// *during* this eval — via a child→parent alias — can re-enter the same child
    /// (`interp invokehidden $child …`), which the Safe Base relies on.
    pub(crate) fn eval_in_child(&mut self, path: &[Vec<u8>], script: ChildScript) -> Code {
        YIELD_BARRIERS.with(|d| d.set(d.get() + 1));
        let code = self.eval_at_path(path, script);
        YIELD_BARRIERS.with(|d| d.set(d.get() - 1));
        code
    }

    fn eval_at_path(&mut self, path: &[Vec<u8>], script: ChildScript) -> Code {
        let ChildScript {
            text,
            origin,
            evaluation,
        } = script;
        let reset_descendants = |target: &Self| {
            target.update_descendant_cancellations(|state| {
                if state.eval_depth.get() == 0 {
                    state.cancellation.borrow_mut().reset();
                }
            });
        };
        if path.is_empty() {
            reset_descendants(self);
            let frame = Some(self.script_frame(origin));
            return self.eval_framed_boundary(&text, evaluation, frame, |_, code| code);
        }
        match self.with_child_path(path, |target| {
            reset_descendants(target);
            // With nothing else running in the interpreter, C settles the
            // completion as it leaves (`numLevels == 0`), though it lets an
            // exceptional one through (`Tcl_AllowExceptions`).
            let outermost = target.eval_depth.get() == 0;
            let frame = Some(target.script_frame(origin));
            target.eval_framed_boundary(&text, evaluation, frame, |target, code| {
                let code = if outermost {
                    target.settle_return(code)
                } else {
                    code
                };
                (
                    code,
                    target.result_bytes(),
                    (code == Code::Error).then(|| {
                        // The outermost evaluation publishes its error itself.
                        if outermost {
                            target.error_transfer()
                        } else {
                            target.publish_leaving_error()
                        }
                    }),
                )
            })
        }) {
            Some((code, _, Some(error))) => {
                self.adopt_error(error);
                code
            }
            Some((code, result, None)) => {
                self.set_result_bytes(&result);
                code
            }
            None => crate::cmd_alias::not_found_path(self, path),
        }
    }

    /// Run a cross-interp alias (`InterpAlias`): invoke `target` (+ `prefix` +
    /// the call args) in the interpreter it names, copying that one's result
    /// back. Re-entrancy (a parent calling `interp invokehidden $child …` back
    /// into this child) works via the shared interior-mutable state and is only
    /// **bounded** by `MAX_CROSS_INTERP_DEPTH` to cap native-stack growth.
    fn dispatch_interp_alias(
        &mut self,
        interp: &AliasInterp,
        target: &[u8],
        prefix: &[Vec<u8>],
        argv: &[*mut TclObj],
    ) -> Code {
        let policy = tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_FORWARDED;
        self.begin_control_options(policy);
        let Some(mut callee) = interp.0.upgrade().map(Interp) else {
            return self.error(b"interpreter no longer exists");
        };
        if CROSS_INTERP_DEPTH.with(|d| d.get()) >= MAX_CROSS_INTERP_DEPTH {
            return self.error(b"too many nested cross-interpreter calls");
        }
        // Build [target, *prefix, *argv[1..]] — each element owned (+1).
        let mut new_argv: Vec<*mut TclObj> = Vec::with_capacity(prefix.len() + argv.len());
        let push_owned = |v: &mut Vec<*mut TclObj>, o: *mut TclObj| {
            unsafe { obj::incr_ref_count(o) };
            v.push(o);
        };
        push_owned(&mut new_argv, new_string(target));
        for p in prefix {
            push_owned(&mut new_argv, new_string(p));
        }
        for &a in &argv[1..] {
            push_owned(&mut new_argv, a);
        }
        CROSS_INTERP_DEPTH.with(|d| d.set(d.get() + 1));
        callee.eval_active.set(callee.eval_active.get() + 1);
        callee.end_error_episode();
        callee.begin_control_options(policy);
        // The command is an evaluation of its own: an error leaving a body it
        // runs has not reached the top level.
        callee.eval_depth.set(callee.eval_depth.get() + 1);
        if callee.runtime_version().alias_usage_names_alias() {
            let rewrite = Rewrite::new(&[obj_bytes(argv[0])], prefix.len() + 1);
            callee.rewrites.replace(vec![rewrite]);
        }
        // The target is looked up from the global namespace.
        let caller_ns = callee.current_ns.replace(GLOBAL);
        let binding = callee
            .resolve_dispatchable(GLOBAL, target)
            .zip(callee.resolve_cmd_token(target))
            .zip(callee.resolve_cmd_fqn(target));
        let code = if let Some(((command, generation), fqn)) = binding {
            callee.current_ns.set(caller_ns);
            let binding = CommandBinding {
                generation,
                command,
            };
            callee.dispatch_prebound(&new_argv, Some((fqn, binding)))
        } else {
            let code = callee.dispatch(&new_argv);
            callee.current_ns.set(caller_ns);
            code
        };
        callee.eval_depth.set(callee.eval_depth.get() - 1);
        let res = callee.result_bytes();
        let mut options = callee.pending_return_options();
        let redact_trace = self.is_safe() && !callee.is_safe();
        if redact_trace {
            options.retain(|(key, _)| {
                !matches!(
                    key.as_slice(),
                    b"-errorinfo" | b"-errorstack" | b"-errorline"
                )
            });
        }
        if code == Code::Error {
            let transfer = callee.publish_leaving_error();
            if redact_trace {
                let mut error = transfer.error.exception;
                error.pass_procedure();
                error.info = None;
                self.error_line.set(1);
                self.mark_error_stack_reset();
                *self.exc.borrow_mut() = error;
            } else {
                self.adopt_error(transfer);
            }
        }
        callee.eval_active.set(callee.eval_active.get() - 1);
        if callee.pending_delete.get() && callee.eval_active.get() == 0 {
            if let Some(parent) = callee.parent_interp() {
                if let Some(name) = parent.child_name(&callee) {
                    parent.children.borrow_mut().remove(&name);
                }
            }
        }
        CROSS_INTERP_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        release_all(&new_argv);
        self.set_result_bytes(&res);
        self.set_return_options(options);
        code
    }

    /// Call a user proc (`TclObjInterpProc`): a thin wrapper over [`run_proc`]
    /// with the proc's `(params, body, ns)` and the call args (`argv[1..]`).
    ///
    /// [`run_proc`]: Interp::run_proc
    fn call_proc(&mut self, def: &ProcDef, argv: &[*mut TclObj]) -> Code {
        let name = obj_bytes(argv[0]);
        self.run_proc(
            &def.params,
            &def.body,
            def.ns,
            &argv[1..],
            &name,
            CallMeta {
                err: ProcFrame::Proc(&name),
                identity: Some(&def.identity),
                origin: def.origin.clone(),
                link_vars: &[],
                keep_loop_codes: false,
                usage_prefix: None,
                level_words: None,
                usage_words: UsageWords::Name,
                native: def.native,
            },
        )
    }

    /// The shared proc-call protocol (`TclObjInterpProc`), used by both `proc`
    /// dispatch and `apply`: arity-check `call_args` against `params`, push a call
    /// frame in namespace `ns`, bind the params (defaults; an `args` catch-all
    /// collects the rest), run `body`, then pop. A body-level `return` becomes
    /// `Ok`; an escaping `break`/`continue` is an error. `usage_called` is the
    /// prefix of the `wrong # args` message (`name` for a proc, `apply
    /// lambdaExpr` for `apply`). Conservative-first per
    /// `proc-call-and-stack-traces.md` PC-2 (the CmdFrame/stack-trace +
    /// `info level`/`info frame` bookkeeping land with PC-1/PC-4/PC-5).
    pub(crate) fn run_proc(
        &mut self,
        params: &[Param],
        body: &[u8],
        ns: NsId,
        call_args: &[*mut TclObj],
        usage_called: &[u8],
        mut meta: CallMeta,
    ) -> Code {
        // A release that compiles a body whole as its procedure is called
        // refuses it before binding a word or running a command
        // (`TclProcCompileProc`).
        if let ProcFrame::Proc(name) = meta.err {
            if let Some(failure) = self.compile_failure_84(body, true) {
                let frame = compiling_body_frame(name, failure.line);
                let code = self.raise_compile_failure(&failure, &frame);
                self.clear_error_logged();
                return code;
            }
        }
        let saved_ns = match self.enter_proc(params, body, ns, call_args, usage_called, &mut meta) {
            Ok(saved_ns) => saved_ns,
            Err(code) => return code,
        };
        let proc_frame = self.proc_cmd_frame(&mut meta);
        // Run the compiled body when there is one, else the source body. The
        // two are interchangeable here precisely because everything a body can
        // observe about its call — the variable frame, its namespace, `info
        // level`'s words, the bound formals, `wrong # args` — was decided
        // above, and everything about its completion is decided below.
        //
        // Two things force the source body even when a compiled one exists:
        //
        // - a live step trace. `dispatch_traced` installs this proc's own
        //   `enterstep`/`leavestep` into `step_active` *before* dispatching, so
        //   one read covers both "this proc is step-traced" and "an outer step
        //   trace is running". A natively lowered `set`/`incr`/`expr` never
        //   reaches `dispatch`, so it would fire no step trace and the
        //   transcript would silently lose lines. `enter`/`leave` traces need
        //   nothing: they fire around the whole call either way.
        // - the entry declining, which it may only do before any observable
        //   effect, so falling through to the source body is not a partial
        //   re-run.
        let native = meta
            .native
            .filter(|_| self.traces.borrow().step_active.is_empty());
        self.clear_return_options();
        let code = match native {
            Some(entry) => match self.run_native_body(entry, call_args, proc_frame) {
                Ok(code) => code,
                Err(frame) => self.eval_proc_body(body, *frame),
            },
            None => self.eval_proc_body(body, proc_frame),
        };
        let tailcall = self.frames.borrow_mut().take_tailcall();
        self.leave_proc(saved_ns);
        self.recursion_depth.set(self.recursion_depth.get() - 1);
        // Apply the return boundary (`return`/`return -code -level`), then a
        // bare `break`/`continue` that escaped the body (no enclosing loop) is an
        // error (C Tcl: `invoked "break" outside of a loop`).
        // A *bare* `break`/`continue` command escaping the body (no enclosing
        // loop) is the `invoked "break" outside of a loop` error; but `return
        // -code break` (the body completed with `Code::Return`) propagates the
        // raw completion code unchanged — C distinguishes these, e.g. an
        // ensemble `-unknown` handler that does `return -code break` yields code
        // 3, not the loop error (namespace-47.4).
        let from_return = code == Code::Return;
        let settled = match self.settle_return(code) {
            Code::Break if !meta.keep_loop_codes && !from_return => self.escaped_loop_code("break"),
            Code::Continue if !meta.keep_loop_codes && !from_return => {
                self.escaped_loop_code("continue")
            }
            other => other,
        };
        // On error, append the `(procedure "name" line N)` / `(lambda term ...)`
        // frame and clear `already_logged` so the proc-call command logs next.
        // Skipped when the error was produced by the return boundary itself
        // (`return -code error`, i.e. the body completed with `Code::Return`):
        // C only adds the procedure frame when the error unwinds *through* the
        // body, not when `return` synthesises it (error-6.7, result-6.2).
        if settled == Code::Error {
            if code != Code::Return {
                self.make_proc_error(meta.err);
            } else {
                // `return -code error`: no procedure frame, but the *caller* still
                // logs its own `invoked from within "<call>"` frame, so release
                // the already-logged flag that `process_return_error` may have set
                // for an explicit `-errorinfo` (error-6.7).
                self.exc.borrow_mut().pass_procedure();
            }
        }
        if settled == Code::Ok && tailcall.is_some() {
            *self.ready_tailcall.borrow_mut() = tailcall;
        }
        settled
    }

    /// Pop the current procedure frame. Its local variables, and any traces on
    /// them, die with it.
    fn leave_proc(&mut self, saved_ns: NsId) {
        let level = self.frames.borrow().current_level();
        // The locals' unset traces are collected while the frame — and its
        // arrays' elements — still exist, and fire once it is gone, as C's
        // `TclDeleteVars` runs over a frame that is on its way out.
        let teardown = if self.traces.borrow().traces.is_empty() {
            Vec::new()
        } else {
            self.frame_teardown_unset_traces(level)
        };
        let popped = self.frames.borrow_mut().pop();
        if !self.traces.borrow().traces.is_empty() {
            self.clear_frame_var_traces(level);
        }
        self.current_ns.set(saved_ns);
        self.fire_unset_callbacks(teardown);
        self.leave_namespace_activation(popped);
    }

    /// Pop the frames that a deleted coroutine leaves on its stack.
    pub(crate) fn retire_coroutine_frames(&mut self) {
        self.while_rewinding(|interp| {
            while interp.frames.borrow().current_level() > 0 {
                interp.leave_proc(GLOBAL);
            }
        });
    }

    /// Run `teardown` as C unwinds a deleted coroutine (its
    /// `execEnvPtr->rewind`).
    pub(crate) fn while_rewinding(&mut self, teardown: impl FnOnce(&mut Self)) {
        self.with_cancellation(tcl_cmd_core::interp::Cancellation::rewinding(), teardown);
    }

    /// Run `work` under a cancellation state of its own.
    fn with_cancellation(
        &mut self,
        state: tcl_cmd_core::interp::Cancellation,
        work: impl FnOnce(&mut Self),
    ) {
        let outer = self.cancellation.replace(state);
        work(self);
        self.cancellation.replace(outer);
    }

    /// The failure of the call `argv` in a deleted coroutine that unwinds,
    /// unless C compiles it to instructions.
    fn rewinding_stops(&mut self, argv: &[*mut TclObj]) -> Option<Code> {
        if !self.cancellation.borrow().is_rewinding() {
            return None;
        }
        let words: Vec<Vec<u8>> = argv.iter().map(|&word| obj_bytes(word)).collect();
        let words: Vec<_> = words
            .iter()
            .map(|word| String::from_utf8_lossy(word))
            .collect();
        let args: Vec<&str> = words[1..].iter().map(|word| &**word).collect();
        let builtin = matches!(
            self.namespaces
                .borrow()
                .resolve(self.current_ns.get(), words[0].as_bytes()),
            Some(Command::Builtin(_) | Command::Ensemble(_))
        );
        if builtin
            && tcl_registry::release_compilation::compiles_to_instructions(
                self.runtime_version(),
                &words[0],
                &args,
            )
        {
            return None;
        }
        self.cancellation.borrow_mut().stop_rewinding();
        self.poll_cancellation()
    }

    /// Push `run_proc`'s call frame and bind the parameters in it, or raise
    /// why the call cannot start. Gives the namespace to go back to.
    ///
    /// Out of line, as is `proc_cmd_frame`, so that what they need is not on
    /// the native stack for as long as the body runs.
    #[inline(never)]
    fn enter_proc(
        &mut self,
        params: &[Param],
        body: &[u8],
        ns: NsId,
        call_args: &[*mut TclObj],
        usage_called: &[u8],
        meta: &mut CallMeta,
    ) -> Result<NsId, Code> {
        let has_args = params.last().is_some_and(|p| p.name == b"args");
        let positional = if has_args {
            &params[..params.len() - 1]
        } else {
            params
        };
        // The `wrong # args` command prefix (an OO method passes the invoking
        // `obj method`; everything else uses the invoked name).
        let usage = meta.usage_prefix.as_deref().unwrap_or(usage_called);
        // Arity (defaults assumed trailing — the common shape): supplied must
        // cover the no-default params, and not exceed the positionals unless an
        // `args` catch-all soaks up the rest.
        let supplied = call_args.len();
        let required = positional.iter().filter(|p| p.default.is_none()).count();
        if supplied < required || (!has_args && supplied > positional.len()) {
            return Err(self.procedure_wrong_args(usage, params, &meta.usage_words));
        }
        // Recursion bound (catchable, not a stack overflow).
        if self.recursion_depth.get() >= self.recursion_limit.get() {
            return Err(self.error(b"too many nested evaluations (infinite loop?)"));
        }
        self.recursion_depth.set(self.recursion_depth.get() + 1);

        self.enter_namespace_activation(ns);
        self.frames.borrow_mut().push(ns);
        // Record the invocation words for `info level N`: an OO constructor
        // supplies the `create`/`new` invocation words verbatim; otherwise the
        // invoked name plus the supplied arguments.
        let words = meta.level_words.take().unwrap_or_else(|| {
            let mut w = Vec::with_capacity(call_args.len() + 1);
            w.push(Owned::fresh(new_string(usage_called)));
            w.extend(call_args.iter().map(|&a| Owned::share(a)));
            w
        });
        self.frames.borrow_mut().set_words(words.into());
        if tcl_registry::release_compilation::compile_procedures_modelled(self.runtime_version()) {
            let unit = crate::compiled_locals::ProcUnit::new(
                body,
                params.iter().map(|param| param.name.clone()).collect(),
            );
            self.frames.borrow_mut().set_unit(Rc::new(unit));
        }
        let saved_ns = self.current_ns.get();
        self.current_ns.set(ns);

        // Pre-link a TclOO method's declared instance variables: each name in
        // the frame becomes a link to the object's namespace variable (`ns`), so
        // the method sees instance state without an explicit `variable`.
        for (local, target) in meta.link_vars {
            self.make_tcloo_variable_mapped(ns, local, target);
        }

        // Bind positionals left-to-right: the supplied arg, else the default.
        // Binding is purely positional — a defaulted parameter does *not* yield
        // its slot to a later one, so a required parameter reached with no
        // supplied arg (a non-trailing default, e.g. `proc p {a {b 2} c}` called
        // with 2 args) is a `wrong # args` error, matching tclsh 9.0.
        for (i, p) in positional.iter().enumerate() {
            let stored = if i < call_args.len() {
                self.var_set(&p.name, call_args[i])
            } else if let Some(def) = &p.default {
                // A fresh rc-0 default; `var_set` retains it, so on the error
                // path it must be dropped.
                let o = new_string(def);
                match self.var_set(&p.name, o) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        drop_fresh(o);
                        Err(e)
                    }
                }
            } else {
                let popped = self.frames.borrow_mut().pop();
                self.current_ns.set(saved_ns);
                self.leave_namespace_activation(popped);
                self.recursion_depth.set(self.recursion_depth.get() - 1);
                return Err(self.procedure_wrong_args(usage, params, &meta.usage_words));
            };
            if stored.is_err() {
                let popped = self.frames.borrow_mut().pop();
                self.current_ns.set(saved_ns);
                self.leave_namespace_activation(popped);
                self.recursion_depth.set(self.recursion_depth.get() - 1);
                return Err(self.error(b"proc parameter binding failed"));
            }
        }
        // The `args` catch-all: a list of the remaining args. Clamp the split
        // point — when trailing positionals took their defaults, fewer args were
        // supplied than there are positionals, so `args` is simply empty.
        if has_args {
            let rest = &call_args[positional.len().min(call_args.len())..];
            let list = crate::list::new_list_obj(rest); // rc 0; var_set retains
            if self.var_set(b"args", list).is_err() {
                drop_fresh(list);
            }
        }
        Ok(saved_ns)
    }

    /// The `info frame` entry of the body `run_proc` is about to run.
    #[inline(never)]
    fn proc_cmd_frame(&self, meta: &mut CallMeta) -> CmdFrame {
        // The proc body runs as its own `info frame` level: `type proc` (or
        // `source` if defined in a sourced file), the proc FQN, and the new call
        // level (set after `frames.push`, so `current_level` is the proc's).
        // A TclOO method body carries its method context for `info frame`
        // (`method`/`class`|`object`), which displaces the `proc` key.
        let oo = match &meta.err {
            ProcFrame::Method {
                kind,
                declarer,
                what,
                ..
            } => {
                let method = match what {
                    MethodFrameWhat::Named(n) => n.to_vec(),
                    MethodFrameWhat::Constructor => b"<constructor>".to_vec(),
                    MethodFrameWhat::Destructor => b"<destructor>".to_vec(),
                };
                Some((method, kind.to_vec(), *declarer))
            }
            _ => None,
        };
        // An `apply` lambda reports `lambda <expr>` (not `proc`) in `info frame`.
        let lambda = match &meta.err {
            ProcFrame::Lambda(expr) => Some(expr.to_vec()),
            _ => None,
        };
        let (proc_lvl, proc_idx) = {
            let f = self.frames.borrow();
            (f.current_level(), f.current_frame_index())
        };
        CmdFrame {
            proc: meta.identity.cloned(),
            level: proc_lvl,
            frame_index: proc_idx,
            oo,
            lambda,
            ..CmdFrame::root()
        }
        .at(ScriptOrigin {
            in_procedure: true,
            ..std::mem::take(&mut meta.origin)
        })
    }

    /// Run a proc's **compiled** body in the call frame
    /// [`run_proc`](Self::run_proc) has already prepared — the native-tier
    /// mirror of [`eval_framed`](Self::eval_framed) +
    /// [`eval_script_mode`](Self::eval_script_mode), minus the parse and the
    /// command loop.
    ///
    /// Ownership, stated here because the emitted side has to match it
    /// exactly: `run_proc` owns the Tcl variable frame, `info level`'s words
    /// and the formal binding; this method owns the compiled activation and
    /// the body's `CmdFrame`; the entry owns **neither** (see
    /// [`NativeProcEntry`]).
    ///
    /// `Ok(code)` is the body's raw completion — `2` for a body-level
    /// `return`, exactly as the interpreted body reports it, so `run_proc`'s
    /// `settle_return` cannot tell the two apart. `Err(frame)` is a decline:
    /// nothing observable happened, and the untouched frame comes back so the
    /// source body can run in it. Handing the frame back rather than cloning
    /// it up front keeps the common path allocation-free; the box is what
    /// keeps a rarely-taken `Err` from widening every return of this function.
    fn run_native_body(
        &mut self,
        entry: NativeProcEntry,
        call_args: &[*mut TclObj],
        mut frame: CmdFrame,
    ) -> Result<Code, Box<CmdFrame>> {
        // A freshly pushed frame is its own `codePtr->source`, so `errorLine`
        // is measured from this body's base (`eval_framed`).
        frame.proc_line_base = frame.place.line_base;
        // The activation the eval loop would hold for this body. A refusal is
        // `eval_script_mode`'s: the error is already set, no activation is
        // held, and nothing has been pushed, so `run_proc`'s ordinary error
        // tail is exactly right — including the `(procedure "p" line N)` frame.
        if !self.codegen_activation_enter() {
            return Ok(Code::Error);
        }
        self.cmd_frames.borrow_mut().push(frame);
        // `Tcl_EvalEx` resets the result at entry; `eval_script_mode` can skip
        // that because its first command always sets one. A compiled body
        // cannot promise the same — `set`/`incr`/`puts` write no interpreter
        // result — so a completion that comes back with a null result means
        // "the body left the result alone", and that has to be the empty
        // string the eval loop would have produced, never the caller's.
        self.set_result_bytes(b"");
        let mut out = crate::codegen_abi::TclCompletionAbi {
            code: 0,
            result: core::ptr::null_mut(),
            options: core::ptr::null_mut(),
        };
        let argc = i32::try_from(call_args.len()).unwrap_or(i32::MAX);
        // SAFETY: `entry` was supplied by a generated module through
        // `tcl_codegen_proc_define_native`; `argv[..argc]` are the live bound
        // call arguments it borrows; `out` is live, zeroed completion storage.
        let status = unsafe { entry(call_args.as_ptr(), argc, core::ptr::from_mut(&mut out)) };
        let popped = self.cmd_frames.borrow_mut().pop();
        if status == NATIVE_PROC_STATUS_DECLINED {
            self.codegen_activation_leave(Code::Ok);
            return Err(Box::new(
                popped.expect("the CmdFrame this method just pushed"),
            ));
        }
        // Counted here, not before the call: a decline is not a native run.
        self.native_proc_dispatches
            .set(self.native_proc_dispatches.get().saturating_add(1));
        let code = Code::from_int(out.code);
        if !out.result.is_null() {
            // `set_result` takes the interpreter's own reference, so the
            // entry's is released after the store rather than transferred.
            self.set_result(out.result);
            // SAFETY: the entry transferred one owned reference on `result`.
            unsafe { obj::decr_ref_count(out.result) };
        }
        if !out.options.is_null() {
            // The options dict is a snapshot of state the runtime already
            // holds: `return`'s `-code`/`-level` were recorded by the `return`
            // command when the body invoked it, and `settle_return` below
            // reads those, not this dict. So it is released, never consulted.
            // SAFETY: the entry transferred one owned reference on `options`.
            unsafe { obj::decr_ref_count(out.options) };
        }
        self.codegen_activation_leave(code);
        Ok(code)
    }

    /// The number of proc bodies dispatched through a [`NativeProcEntry`].
    pub(crate) fn native_proc_dispatches(&self) -> u64 {
        self.native_proc_dispatches.get()
    }

    /// The ensemble trampoline: resolve `argv[1]` against the subcommand set
    /// (exact, then unambiguous prefix unless `-prefixes 0`), map it to a target
    /// command prefix (`-map`, else `<ns>::<sub>`), and re-dispatch
    /// `[target… , argv[2..]…]`. Mirrors C Tcl's `tclEnsemble.c` (the A3 contract).
    fn dispatch_ensemble(
        &mut self,
        token: &crate::ensemble::EnsembleToken,
        argv: &[*mut TclObj],
        mut rewrites: Vec<Rewrite>,
    ) -> Code {
        let mut current = token.config_for(self.runtime_version());
        let mut reparsed = false;
        loop {
            // Re-read every structural field after an empty `-unknown` result:
            // the callback can reconfigure the ensemble before asking Tcl to
            // parse the same invocation again.
            let cfg = &current;
            let Some(layout) =
                tcl_cmd_core::ensemble::invocation_layout(argv.len(), 1, cfg.parameters.len())
            else {
                let code = self.ensemble_wrong_args(argv[0], &cfg.parameters);
                return self.rewritten_answer(rewrites, code);
            };
            let sub = obj_bytes(argv[layout.subcommand]);
            let subs = self.ensemble_subcommands(cfg);
            if let Some(idx) = tcl_cmd_core::ensemble::resolve_subcommand(&subs, &sub, cfg.prefixes)
            {
                let resolved = &subs[idx];
                // The target command prefix: a `-map` entry, else `<ns>::<sub>`.
                let mapped = cfg.map.as_ref().and_then(|m| {
                    m.iter()
                        .find(|(k, _)| k == resolved)
                        .map(|(_, p)| p.clone())
                });
                let default_target = mapped.is_none();
                let accepts_compiled_target =
                    !default_target && token.shipped_name().is_some() && cfg.parameters.is_empty();
                let prefix: Vec<Vec<u8>> = mapped.unwrap_or_else(|| {
                    let mut t = self.namespaces.borrow().qualified_name(cfg.ns);
                    if cfg.ns != GLOBAL {
                        t.extend_from_slice(b"::");
                    }
                    t.extend_from_slice(resolved);
                    vec![t]
                });
                let rewrite = ensemble_rewrite(argv, &layout, prefix.len(), Some(resolved));
                crate::arity::spell_member(&mut rewrites, &rewrite);
                rewrites.push(rewrite);
                return self.dispatch_ensemble_target(
                    &prefix,
                    argv,
                    &layout,
                    rewrites,
                    default_target.then_some(resolved.as_slice()),
                    accepts_compiled_target,
                );
            }
            // Miss: try the `-unknown` handler once.
            if !cfg.unknown.is_empty() && !reparsed {
                reparsed = true;
                match self.ensemble_unknown(token, cfg, argv) {
                    EnsembleUnknown::Prefix(prefix) => {
                        let live = token.config_for(self.runtime_version());
                        let Some(live_layout) = tcl_cmd_core::ensemble::invocation_layout(
                            argv.len(),
                            1,
                            live.parameters.len(),
                        ) else {
                            let code = self.ensemble_wrong_args(argv[0], &live.parameters);
                            return self.rewritten_answer(rewrites, code);
                        };
                        rewrites.push(ensemble_rewrite(argv, &live_layout, prefix.len(), None));
                        return self.dispatch_ensemble_target(
                            &prefix,
                            argv,
                            &live_layout,
                            rewrites,
                            None,
                            false,
                        );
                    }
                    EnsembleUnknown::Reparse => {
                        current = token.config_for(self.runtime_version());
                        continue;
                    }
                    EnsembleUnknown::Failed(code) => return code,
                }
            }
            // A namespace ensemble with no subcommands at all gets a distinct
            // message; otherwise "unknown or ambiguous" (prefixes on) / "unknown"
            // (prefixes off) followed by the candidate list (C's
            // `NsEnsembleImplementationCmdNR`).
            let ecode = error_code_list(&[b"TCL", b"LOOKUP", b"SUBCOMMAND", &sub]);
            let ns_fqn = self.namespaces.borrow().qualified_name(cfg.ns);
            let m = tcl_cmd_core::ensemble::unknown_subcommand_message(
                &subs,
                &sub,
                cfg.prefixes,
                &ns_fqn,
            );
            return self.error_with_code(&m, &ecode);
        }
    }

    /// The ensemble's valid subcommand set (sorted, deduped): explicit
    /// `-subcommands`, else the `-map` keys, else the namespace's exports.
    fn ensemble_subcommands(&self, cfg: &crate::ensemble::EnsembleConfig) -> Vec<Vec<u8>> {
        let mut subs: Vec<Vec<u8>> = match (&cfg.subcommands, &cfg.map) {
            (Some(list), _) => list.clone(),
            (None, Some(map)) => map.iter().map(|(k, _)| k.clone()).collect(),
            (None, None) => self.namespaces.borrow().exported_commands(cfg.ns),
        };
        subs.sort();
        subs.dedup();
        subs
    }

    /// Dispatch a resolved ensemble subcommand: `[prefix…, params…, rest…]` (the
    /// `-parameters` values thread in right after the target prefix; the
    /// subcommand's own args follow). `layout` is always computed by the shared
    /// ensemble owner from the live token configuration.
    fn dispatch_ensemble_target(
        &mut self,
        prefix: &[Vec<u8>],
        argv: &[*mut TclObj],
        layout: &tcl_cmd_core::ensemble::InvocationLayout,
        rewrites: Vec<Rewrite>,
        default_name: Option<&[u8]>,
        accepts_compiled_target: bool,
    ) -> Code {
        let default_target_was_missing = default_name.is_some()
            && self
                .resolve_cmd_fqn(prefix.first().map_or(b"", Vec::as_slice))
                .is_none();
        let mut new_argv: Vec<*mut TclObj> = Vec::with_capacity(prefix.len() + argv.len() - 1);
        for w in prefix {
            let o = new_string(w);
            // SAFETY: fresh obj; take the owning +1 the new argv holds.
            unsafe { obj::incr_ref_count(o) };
            new_argv.push(o);
        }
        for &a in &argv[layout.parameters.clone()] {
            // SAFETY: live arg; take an owning +1.
            unsafe { obj::incr_ref_count(a) };
            new_argv.push(a);
        }
        for &a in &argv[layout.arguments..] {
            // SAFETY: live arg; take an owning +1.
            unsafe { obj::incr_ref_count(a) };
            new_argv.push(a);
        }
        let literals = match prefix {
            [target]
                if accepts_compiled_target && self.shipped_builtin_generation(target).is_some() =>
            {
                self.compiled_exception_words(argv)
                    .filter(|literals| literals[layout.subcommand])
            }
            _ => None,
        };
        self.rewrites.replace(rewrites);
        let code = if let Some(literals) = literals {
            // The source ensemble's compiler and its implementation command
            // share the callback rules. Carry the original literal arguments
            // through this stock one-command rewrite.
            let operand_literals = literals
                .into_iter()
                .skip(layout.arguments)
                .enumerate()
                .filter_map(|(index, literal)| {
                    literal.then_some(prefix.len() + layout.parameters.len() + index)
                });
            self.dispatch_with_literals(&new_argv, std::iter::once(0).chain(operand_literals))
        } else {
            self.dispatch(&new_argv)
        };
        if code == Code::Error && default_target_was_missing {
            if let Some(name) = default_name {
                let mut qualified = b"invalid command name \"".to_vec();
                qualified.extend_from_slice(&prefix[0]);
                qualified.push(b'"');
                if obj_bytes(self.get_obj_result()) == qualified {
                    let mut message = b"invalid command name \"".to_vec();
                    message.extend_from_slice(name);
                    message.push(b'"');
                    // This is a presentation rewrite only. `::unknown` may
                    // have supplied custom -errorcode/-errorinfo/-errorstack;
                    // replacing ExceptionState here would discard all three.
                    // The target miss was proven before dispatch, and the
                    // exact default-target message proves this is the miss we
                    // are allowed to spell in ensemble terms.
                    self.set_result_bytes(&message);
                }
            }
        }
        release_all(&new_argv);
        code
    }

    /// Invoke an ensemble's `-unknown` handler on a subcommand miss
    /// (`EnsembleUnknownCallback`): `handler… ensembleFQN argv[1..]…`. An empty
    /// `TCL_OK` result asks for a reparse (the handler defined the subcommand); a
    /// non-empty one is the replacement command prefix; anything else fails.
    fn ensemble_unknown(
        &mut self,
        token: &crate::ensemble::EnsembleToken,
        cfg: &crate::ensemble::EnsembleConfig,
        argv: &[*mut TclObj],
    ) -> EnsembleUnknown {
        let ens_fqn = token.name();
        let mut hv: Vec<*mut TclObj> = Vec::with_capacity(cfg.unknown.len() + argv.len());
        for w in &cfg.unknown {
            let o = new_string(w);
            unsafe { obj::incr_ref_count(o) };
            hv.push(o);
        }
        let fqo = new_string(&ens_fqn);
        unsafe { obj::incr_ref_count(fqo) };
        hv.push(fqo);
        for &a in &argv[1..] {
            unsafe { obj::incr_ref_count(a) };
            hv.push(a);
        }
        let mut handler_call = Vec::new();
        for (index, &word) in hv.iter().enumerate() {
            if index != 0 {
                handler_call.push(b' ');
            }
            crate::list::append_list_element(&mut handler_call, &obj_bytes(word), false);
        }
        let code = self.dispatch(&hv);
        release_all(&hv);
        match code {
            Code::Ok => {
                if token.is_deleted() {
                    let code = self.error_with_code(
                        tcl_cmd_core::ensemble::UNKNOWN_DELETED_MESSAGE.as_bytes(),
                        tcl_cmd_core::ensemble::UNKNOWN_DELETED_ERROR_CODE.as_bytes(),
                    );
                    self.append_frame_noline(b"ensemble unknown subcommand handler");
                    return EnsembleUnknown::Failed(code);
                }
                let res = obj_bytes(self.get_obj_result());
                match crate::parse::split_list(&res) {
                    Ok(prefix) if !prefix.is_empty() => EnsembleUnknown::Prefix(prefix),
                    Ok(_) => EnsembleUnknown::Reparse,
                    Err(e) => {
                        let message = crate::parse::list_error_message(&res, e);
                        let code = self.error_with_code(&message, e.error_code());
                        self.append_error_info_context(
                            b"while parsing result of ensemble unknown subcommand handler",
                        );
                        EnsembleUnknown::Failed(code)
                    }
                }
            }
            Code::Error => {
                if let Some(command) = parse::parse_script(&handler_call).first() {
                    self.log_command_info(&handler_call, command);
                }
                self.append_frame_noline(b"ensemble unknown subcommand handler");
                EnsembleUnknown::Failed(Code::Error)
            }
            other => {
                let mut m = b"unknown subcommand handler returned bad code: ".to_vec();
                match other {
                    Code::Return => m.extend_from_slice(b"return"),
                    Code::Break => m.extend_from_slice(b"break"),
                    Code::Continue => m.extend_from_slice(b"continue"),
                    Code::Other(value) => m.extend_from_slice(value.to_string().as_bytes()),
                    Code::Ok | Code::Error => unreachable!("handled above"),
                }
                let code = self.error_with_code(&m, b"TCL ENSEMBLE UNKNOWN_RESULT");
                let mut context = b"result of ensemble unknown subcommand handler: ".to_vec();
                context.extend_from_slice(&handler_call);
                self.append_error_info_context(&context);
                EnsembleUnknown::Failed(code)
            }
        }
    }

    /// Invoke `::tcl::mathfunc::<fname>` (resolved **absolutely**, so it works
    /// from any current namespace) with `args` as `objv` — the hook `expr`'s
    /// function-call path uses so a user-defined / overridden / renamed
    /// `::tcl::mathfunc::NAME` wins (the A3 contract). Leaves the result in the
    /// interp result; a missing command reports C's `invalid command name
    /// "tcl::mathfunc::NAME"` (no leading `::`, matching tclsh).
    #[cfg(have_tommath)]
    pub(crate) fn eval_math_call(&mut self, fname: &[u8], args: &[*mut TclObj]) -> Code {
        // C's expr emits the *relative* name `tcl::mathfunc::NAME`, resolved
        // from the CURRENT namespace by the ordinary command rule — so
        // `::ns::tcl::mathfunc::NAME` shadows the global function inside
        // `::ns` (tclsh 8.6.16/9.0.4-pinned; see the mathfunc rows in the
        // shared conformance vector table). The global `::tcl::mathfunc`
        // is simply the final fall-through base.
        let mut rel = b"tcl::mathfunc::".to_vec();
        rel.extend_from_slice(fname);
        let cmd = self.resolve_dispatchable(self.current_ns.get(), &rel);
        let Some(cmd) = cmd else {
            return self.invalid_command(&rel);
        };
        // Build [name, args…], each owned (+1), and invoke the resolved command
        // directly (already resolved above; no second resolution).
        let mut argv: Vec<*mut TclObj> = Vec::with_capacity(args.len() + 1);
        let name_obj = new_string(&rel);
        // SAFETY: name_obj is fresh; args are live; take the owning +1 the argv holds.
        unsafe { obj::incr_ref_count(name_obj) };
        argv.push(name_obj);
        for &a in args {
            unsafe { obj::incr_ref_count(a) };
            argv.push(a);
        }
        let code = self.invoke(cmd, &argv);
        let code = self.run_tailcalls(code);
        release_all(&argv);
        code
    }

    /// The alias trampoline (`docs/design/runtime/rename-alias.md` §4.2): resolve
    /// the stored `target` by name **anchored at the global namespace** (so a
    /// target deleted after the alias was created surfaces lazily here, but a
    /// *renamed* target is not followed), synthesise
    /// `[target, *prefix, *caller_tail]`, and invoke. Alias-of-alias chains fall
    /// out naturally (the resolved target may itself be an `Alias`) and are
    /// bounded by [`MAX_ALIAS_DISPATCH_DEPTH`], so a cycle that escaped the
    /// definition-time gate errors instead of exhausting the native stack. The
    /// wrapper begins a fresh completion-option scope before invoking its
    /// target, including across an interpreter boundary.
    fn dispatch_alias(
        &mut self,
        target: &[u8],
        prefix: &[Vec<u8>],
        argv: &[*mut TclObj],
        mut rewrites: Vec<Rewrite>,
    ) -> Code {
        self.begin_control_options(
            tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_FORWARDED,
        );
        if ALIAS_DISPATCH_DEPTH.with(|d| d.get()) >= MAX_ALIAS_DISPATCH_DEPTH {
            return self.error(b"too many nested alias invocations (infinite loop?)");
        }
        let target_cmd = self.resolve_dispatchable(GLOBAL, target);
        let caller_ns = self.current_ns.replace(GLOBAL);
        let target_binding = self
            .resolve_cmd_fqn(target)
            .zip(self.resolve_cmd_token(target));
        self.current_ns.set(caller_ns);
        // Build [target, *prefix, *argv[1..]] — each element owned (+1).
        let mut new_argv: Vec<*mut TclObj> = Vec::with_capacity(prefix.len() + argv.len());
        let push_owned = |v: &mut Vec<*mut TclObj>, o: *mut TclObj| {
            // SAFETY: `o` is a live object; take the owning +1 the new argv holds.
            unsafe { obj::incr_ref_count(o) };
            v.push(o);
        };
        push_owned(&mut new_argv, new_string(target));
        for p in prefix {
            push_owned(&mut new_argv, new_string(p));
        }
        for &a in &argv[1..] {
            push_owned(&mut new_argv, a);
        }
        let located = self.forward_arg_locations(argv, &new_argv);
        ALIAS_DISPATCH_DEPTH.with(|d| d.set(d.get() + 1));
        let code = match target_cmd {
            Some(command) => {
                if self.runtime_version().alias_usage_names_alias() {
                    rewrites.push(Rewrite::new(&[obj_bytes(argv[0])], prefix.len() + 1));
                }
                self.rewrites.replace(rewrites);
                match target_binding {
                    Some((fqn, generation)) => {
                        let binding = CommandBinding {
                            generation,
                            command,
                        };
                        self.dispatch_traced(&new_argv, Some((fqn, binding)))
                    }
                    None => self.invoke(command, &new_argv),
                }
            }
            None => {
                // Lazily bound: the target was deleted, never existed, or is
                // a builtin the emulated release does not carry. Feed the
                // synthesised target call back through ordinary dispatch so
                // the global `unknown` handler sees the target name, prefix,
                // and original arguments exactly as C's `TclInvokeAlias`
                // does (tclBasic.c / tclNamesp.c). Alias targets are resolved
                // in the global namespace, so do the fallback dispatch there
                // too; in particular, do not let a caller namespace's
                // `namespace unknown` intercept this path.
                let saved_ns = self.current_ns.replace(GLOBAL);
                self.rewrites.replace(rewrites);
                let code = self.dispatch(&new_argv);
                self.current_ns.set(saved_ns);
                code
            }
        };
        ALIAS_DISPATCH_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        self.arg_locs.borrow_mut().truncate(located);
        release_all(&new_argv);
        code
    }

    /// The `invalid command name "X"` error once resolution and `unknown` have
    /// both missed, with C's `TCL LOOKUP COMMAND X` from the releases that set it.
    pub(crate) fn invalid_command(&mut self, name: &[u8]) -> Code {
        let mut msg = b"invalid command name \"".to_vec();
        msg.extend_from_slice(name);
        msg.push(b'"');
        let error_code = error_code_list(&[b"TCL", b"LOOKUP", b"COMMAND", name]);
        self.error_with_code(&msg, &error_code)
    }

    /// C's `Tcl_FindCommand` + `TCL_LEAVE_ERR_MSG` miss (`unknown command "X"`,
    /// `tclNamesp.c`) — distinct from `invalid_command`'s `invalid command
    /// name`. Used by `trace add|remove|info command|execution`.
    pub(crate) fn unknown_command(&mut self, name: &[u8]) -> Code {
        let mut msg = b"unknown command \"".to_vec();
        msg.extend_from_slice(name);
        msg.push(b'"');
        self.find_command_error(&msg, name)
    }

    /// A lookup failure whose code
    /// [`tcl_dialect::TclVersion::tags_find_command_errors`] dates.
    pub(crate) fn find_command_error(&mut self, message: &[u8], name: &[u8]) -> Code {
        self.set_result_bytes(message);
        if self.runtime_version().tags_find_command_errors() {
            self.set_error_state(&error_code_list(&[b"TCL", b"LOOKUP", b"COMMAND", name]))
        } else {
            self.set_error_state(b"NONE")
        }
    }

    /// Substitute one word's body into an **owned** (`+1`) object.
    /// A `Variable` reference to an unset variable, or a `[cmd]` that errors,
    /// returns `Err(code)` with the interp result already set.
    fn substitute_word(&mut self, src: &[u8], body: &WordBody) -> Result<*mut TclObj, Code> {
        match body {
            WordBody::Literal(bytes) => {
                let obj = new_string(bytes);
                unsafe { obj::incr_ref_count(obj) };
                Ok(obj)
            }
            WordBody::Parts(parts) => {
                // Object-passthrough fast path: a word that is
                // *exactly one* substitution returns that value's **object**
                // (preserving its internal rep), not a stringified copy. This is
                // what keeps `$list`→`lindex`/`llength` etc. O(1) instead of
                // re-shimmering the string each access (the hidden-O(N²) seam).
                if parts.len() == 1 {
                    match &parts[0] {
                        WordPart::Variable(v) => {
                            let index = match &v.index {
                                Some(p) => Some(self.subst_index_value(p)?),
                                None => None,
                            };
                            let (name, index) = Self::substitution_target(v.name, index.as_deref());
                            if let Some(c) = self.fire_read_trace(name, index) {
                                return Err(c);
                            }
                            let obj = match index {
                                Some(key) => self.var_get_elem(name, key),
                                None => self.var_get(name),
                            };
                            return match obj {
                                Some(o) => {
                                    // SAFETY: `o` is a live store-owned object;
                                    // we take an owning +1 to hand to the caller.
                                    unsafe { obj::incr_ref_count(o) };
                                    Ok(o)
                                }
                                None => Err(self.no_such_variable(name, index)),
                            };
                        }
                        WordPart::Command(script) => {
                            // Command substitution propagates *any* non-OK
                            // completion code (`return`/`break`/`continue`, not
                            // just error) out of `[...]`, matching C Tcl.
                            let code = self.eval_command_subst(src, script);
                            if code != Code::Ok {
                                return Err(code);
                            }
                            let r = self.result.get();
                            // SAFETY: the interp result is live; take an owning +1.
                            unsafe { obj::incr_ref_count(r) };
                            return Ok(r);
                        }
                        // single Text/Backslash → fall through to the buffer path
                        _ => {}
                    }
                }
                let mut buf: Vec<u8> = Vec::new();
                for part in parts {
                    match part {
                        WordPart::Text(b) => buf.extend_from_slice(b),
                        WordPart::Variable(v) => {
                            let index = match &v.index {
                                Some(parts) => Some(self.subst_index_value(parts)?),
                                None => None,
                            };
                            let (name, index) = Self::substitution_target(v.name, index.as_deref());
                            if let Some(c) = self.fire_read_trace(name, index) {
                                return Err(c);
                            }
                            match self.read_var(name, index) {
                                Some(bytes) => buf.extend_from_slice(&bytes),
                                None => return Err(self.no_such_variable(name, index)),
                            }
                        }
                        WordPart::Command(script) => {
                            let code = self.eval_command_subst(src, script);
                            if code != Code::Ok {
                                return Err(code);
                            }
                            buf.extend_from_slice(&self.result_bytes());
                        }
                        WordPart::ParseError(msg) => return Err(self.error(msg.as_bytes())),
                    }
                }
                let obj = new_string(&buf);
                unsafe { obj::incr_ref_count(obj) };
                Ok(obj)
            }
        }
    }

    /// `subst` — substitute variables / commands / backslashes in `src` per
    /// `flags`, propagating errors (an unset variable or a failing `[...]`).
    #[cfg(have_tommath)]
    pub(crate) fn do_subst(
        &mut self,
        src: &[u8],
        flags: crate::subst::SubstFlags,
    ) -> Result<Vec<u8>, Code> {
        let version = self.runtime_version();
        let (body, _) = crate::subst::scan_template(src, flags, self.lexer_config(), version);
        self.substitute_body(src, &body, SubstPlace::Enclosing)
            .map_err(|stop| self.raise_stop(stop))
    }

    fn raise_stop(&mut self, stop: SubstStop) -> Code {
        match stop {
            SubstStop::Code(code) => code,
            SubstStop::Fault(message) | SubstStop::IndexFault(message) => {
                self.error(message.as_bytes())
            }
        }
    }

    /// The `subst` command: [`do_subst`](Self::do_subst) with where
    /// `info frame` places the commands of a `[...]` inside the string.
    ///
    /// From 8.6 on it compiles the string into code that raises its parse
    /// error (`TclCompileSyntaxError`), so `errorInfo` already holds the
    /// message when the command is logged. 8.4 logged the command it evaluated
    /// to find the end of the `[...]`.
    pub(crate) fn subst_command(
        &mut self,
        src: &[u8],
        flags: crate::subst::SubstFlags,
        place: SubstPlace,
    ) -> Result<Vec<u8>, Code> {
        let version = self.runtime_version();
        let (body, evaluated) =
            crate::subst::scan_template(src, flags, self.lexer_config(), version);
        self.substitute_body(src, &body, place).map_err(|stop| {
            let (message, evaluated) = match stop {
                SubstStop::Code(code) => {
                    if code == Code::Error && !version.compiles_subst() {
                        self.clear_error_logged();
                    }
                    return code;
                }
                SubstStop::Fault(message) => (message, evaluated),
                SubstStop::IndexFault(message) => (message, None),
            };
            let result = self.result_bytes();
            let code = self.error(message.as_bytes());
            if version.compiles_subst() {
                self.start_error_info_at_message();
            } else if let Some(fault) =
                evaluated.filter(|_| version == tcl_dialect::TclVersion::V8_4)
            {
                self.set_result_bytes(fault.message.map_or(&result, str::as_bytes));
                self.log_command_bytes(1, &fault.command);
                self.clear_error_logged();
                self.set_result_bytes(message.as_bytes());
            }
            code
        })
    }

    fn substitute_body(
        &mut self,
        src: &[u8],
        body: &WordBody<'_>,
        place: SubstPlace,
    ) -> Result<Vec<u8>, SubstStop> {
        let parts = match body {
            WordBody::Literal(b) => return Ok(b.to_vec()),
            WordBody::Parts(parts) => parts,
        };
        match place {
            SubstPlace::Enclosing => self.resolve_subst_parts(src, parts, false),
            SubstPlace::Inline(origin) => {
                // Align the enclosing frame to the argument word's place, so
                // each `[...]`'s line (computed by `eval_command_subst` against
                // `src`) is file-absolute. Saved/restored around the resolution.
                let saved = self.cmd_frames.borrow_mut().last_mut().map(|top| {
                    let file = top.file.clone();
                    if origin.file.is_some() {
                        top.file = origin.file;
                    }
                    (std::mem::replace(&mut top.place, origin.place), file)
                });
                let result = self.resolve_subst_parts(src, parts, false);
                if let Some((place, file)) = saved {
                    if let Some(top) = self.cmd_frames.borrow_mut().last_mut() {
                        top.place = place;
                        top.file = file;
                    }
                }
                result
            }
            SubstPlace::Own => {
                // Before 8.6 each `[...]` is a script of its own.
                let separate = self.runtime_version() < tcl_dialect::TclVersion::V8_6;
                let mut frame = self.unlocated_frame();
                frame.proc_line_base = 0;
                self.cmd_frames.borrow_mut().push(frame);
                let result = self.resolve_subst_parts(src, parts, separate);
                self.cmd_frames.borrow_mut().pop();
                result
            }
        }
    }

    /// Resolve substitution `parts` (scanned from `src`) to bytes, propagating
    /// any non-OK code (the `subst`-command path; cf. `substitute_word`, which
    /// builds an object). `src` lets a `[...]` part advance the `info frame`
    /// line to its own position via [`eval_command_subst`](Self::eval_command_subst),
    /// unless each is counted from its own start (`separate`).
    fn resolve_subst_parts(
        &mut self,
        src: &[u8],
        parts: &[WordPart],
        separate: bool,
    ) -> Result<Vec<u8>, SubstStop> {
        let mut out = Vec::new();
        for part in parts {
            match part {
                WordPart::Text(b) => out.extend_from_slice(b),
                WordPart::Variable(v) => {
                    // A `break`/`continue`/`return` from a `[...]` in the array
                    // index diverts the whole variable substitution (C's
                    // `TCL_TOKEN_VARIABLE` arm of `TclSubstTokens`): on `break`
                    // the subst ends, on `continue` this variable contributes
                    // nothing, on `return` the result is substituted in place of
                    // the variable's value (which is not looked up).
                    let (index, idx_code) = match &v.index {
                        Some(p) => {
                            let (val, code) = self.subst_index(p)?;
                            (Some(val), code)
                        }
                        None => (None, Code::Ok),
                    };
                    match idx_code {
                        Code::Ok => {
                            let (name, index) = Self::substitution_target(v.name, index.as_deref());
                            if let Some(c) = self.fire_read_trace(name, index) {
                                return Err(c.into());
                            }
                            match self.read_var(name, index) {
                                Some(bytes) => out.extend_from_slice(&bytes),
                                None => return Err(self.no_such_variable(name, index).into()),
                            }
                        }
                        Code::Break => break,
                        Code::Continue => {}
                        _ => out.extend_from_slice(&self.result_bytes()),
                    }
                }
                WordPart::Command(script) => {
                    // `subst`'s per-`[...]` completion-code rule (C's compiled
                    // subst / `TclSubstTokens`): `break` ends the whole
                    // substitution (returning what's accumulated), `continue`
                    // contributes nothing for this bracket, and any other
                    // non-error code (`return`, custom) substitutes its result.
                    // Only a genuine error propagates.
                    let whole = if separate { script } else { src };
                    match self.eval_command_subst(whole, script) {
                        Code::Ok | Code::Return | Code::Other(_) => {
                            out.extend_from_slice(&self.result_bytes())
                        }
                        Code::Break => break,
                        Code::Continue => {}
                        Code::Error => return Err(Code::Error.into()),
                    }
                }
                // Reached in evaluation order, so `[...]` parts before it have
                // already run and kept their side effects — C's behaviour.
                WordPart::ParseError(msg) => return Err(SubstStop::Fault(msg)),
            }
        }
        Ok(out)
    }

    /// [`subst_index`](Self::subst_index) for the word-substitution path, where a
    /// non-OK completion code in the index propagates as an error/code (rather
    /// than diverting an enclosing `subst`).
    fn subst_index_value(&mut self, parts: &[WordPart]) -> Result<Vec<u8>, Code> {
        match self
            .subst_index(parts)
            .map_err(|stop| self.raise_stop(stop))?
        {
            (val, Code::Ok) => Ok(val),
            (_, code) => Err(code),
        }
    }

    /// Resolve a `$arr(index)` index (itself substituted) to its bytes plus the
    /// completion code of the last `[...]` in it (`Ok` normally; `Break`/
    /// `Continue`/`Return` divert the enclosing variable substitution per C's
    /// `TclSubstTokens`). An error propagates as `Err`.
    fn subst_index(&mut self, parts: &[WordPart]) -> Result<(Vec<u8>, Code), SubstStop> {
        let mut buf = Vec::new();
        for part in parts {
            match part {
                WordPart::Text(b) => buf.extend_from_slice(b),
                WordPart::Variable(v) => {
                    let (idx, idx_code) = match &v.index {
                        Some(p) => {
                            let (val, code) = self.subst_index(p)?;
                            (Some(val), code)
                        }
                        None => (None, Code::Ok),
                    };
                    match idx_code {
                        Code::Ok => {
                            let (name, index) = Self::substitution_target(v.name, idx.as_deref());
                            match self.read_var(name, index) {
                                Some(bytes) => buf.extend_from_slice(&bytes),
                                None => return Err(self.no_such_variable(name, index).into()),
                            }
                        }
                        other => return Ok((buf, other)),
                    }
                }
                WordPart::Command(script) => match self.eval_str(script) {
                    Code::Ok => buf.extend_from_slice(&self.result_bytes()),
                    Code::Error => return Err(Code::Error.into()),
                    Code::Return => {
                        buf.extend_from_slice(&self.result_bytes());
                        return Ok((buf, Code::Return));
                    }
                    other => return Ok((buf, other)),
                },
                WordPart::ParseError(msg) => return Err(SubstStop::IndexFault(msg)),
            }
        }
        Ok((buf, Code::Ok))
    }

    /// Resolve a substitution's name to its lookup and trace target. `${a($k)}`
    /// carries the literal name `a($k)`, so its element is `$k` without an
    /// additional substitution. `$a($k)` already supplies its resolved index.
    fn substitution_target<'a>(
        name: &'a [u8],
        index: Option<&'a [u8]>,
    ) -> (&'a [u8], Option<&'a [u8]>) {
        if index.is_some() {
            return (name, index);
        }
        tcl_syntax::naming::split_element_ref_bytes(name)
            .map_or((name, None), |(base, key)| (base, Some(key)))
    }

    /// Read a variable's value bytes via the variable resolver.
    fn read_var(&self, name: &[u8], index: Option<&[u8]>) -> Option<Vec<u8>> {
        crate::vars::resolve_var_bytes(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            name,
            index,
        )
    }

    /// The value of the variable or array element `written`, its read traces
    /// run; its error otherwise.
    pub(crate) fn read_variable(&mut self, written: &[u8]) -> Result<*mut TclObj, Code> {
        let (name, element) = crate::frame::split_array_ref(written);
        if let Some(code) = self.fire_read_trace(&name, element.as_deref()) {
            return Err(code);
        }
        match element.as_deref() {
            Some(key) => self.var_get_elem(&name, key),
            None => self.var_get(&name),
        }
        .ok_or_else(|| self.no_such_variable(&name, element.as_deref()))
    }

    fn no_such_variable(&mut self, name: &[u8], index: Option<&[u8]>) -> Code {
        self.report_read_miss(name, index)
    }

    /// The message and `errorCode` of a failed variable read, distinguishing the
    /// cases `tclVar.c` reports: a scalar read of an array, a missing element of
    /// an *existing* array, an element of a scalar and a wholly missing
    /// variable. `base`/`index` are the split reference (`base(index)`).
    pub(crate) fn read_miss(&self, base: &[u8], index: Option<&[u8]>) -> (Vec<u8>, Vec<u8>) {
        let miss = match self.var_read_or_miss(base, index) {
            Ok(_) | Err(VarMiss::ParentNamespace) => VarMiss::NoSuchVariable,
            Err(miss) => miss,
        };
        tcl_cmd_core::CmdError::variable_bytes(VarOp::Read, base, index, miss, VarLookup::Name)
    }

    /// Raise [`Self::read_miss`].
    pub(crate) fn report_read_miss(&mut self, base: &[u8], index: Option<&[u8]>) -> Code {
        let (message, code) = self.read_miss(base, index);
        self.error_with_code(&message, &code)
    }

    /// How the release finds the variable `base` the word at `index` of `argv`
    /// names: by its slot where a procedure body, or a script compiled in its
    /// frame, names a compiled local.
    pub(crate) fn variable_lookup(
        &self,
        argv: &[*mut TclObj],
        index: usize,
        base: &[u8],
    ) -> VarLookup {
        let compiled = self
            .compiled_variable_words(argv)
            .is_some_and(|named| named[index]);
        if compiled
            && !crate::compiled_locals::is_qualified(base)
            && (self.compiles_locals() || self.frame_compiled_locals(&[base.to_vec()]))
        {
            VarLookup::Slot
        } else {
            VarLookup::Name
        }
    }

    fn var_read_or_miss(&self, base: &[u8], index: Option<&[u8]>) -> Result<*mut TclObj, VarMiss> {
        let read = crate::vars::read_or_miss(
            &self.frames.borrow(),
            &self.namespaces.borrow(),
            self.current_ns.get(),
            base,
            index,
        );
        // C keeps an unset compiled local, so the lookup finds it.
        match read {
            Err(VarMiss::NoSuchVariable)
                if index.is_none() && self.frame_compiled_locals(&[base.to_vec()]) =>
            {
                Err(VarMiss::Undefined)
            }
            read => read,
        }
    }

    /// Unset `base`, or say why there was nothing to unset: a link or compiled
    /// local without a value is still found.
    pub(crate) fn unset_miss(&mut self, base: &[u8]) -> Option<VarMiss> {
        if self.var_unset(base) {
            return None;
        }
        Some(match self.var_read_or_miss(base, None) {
            Err(VarMiss::Undefined) => VarMiss::Undefined,
            _ => VarMiss::NoSuchVariable,
        })
    }

    /// [`Self::var_read_or_miss`] once the read traces have run. C keeps what
    /// the read selected alive across them, so a callback that deletes or
    /// retypes the variable cannot turn the read into a lookup failure.
    pub(crate) fn var_read_traced_or_miss(
        &mut self,
        base: &[u8],
        index: Option<&[u8]>,
    ) -> Result<Result<*mut TclObj, VarMiss>, Code> {
        let selected = self.traces_may_observe(base)
            && match self.var_read_or_miss(base, index) {
                Ok(_) => true,
                Err(VarMiss::NoSuchElement | VarMiss::UndefinedElement) => index.is_some(),
                Err(VarMiss::Undefined | VarMiss::IsArray) => index.is_none(),
                Err(_) => false,
            };
        if let Some(code) = self.fire_read_trace(base, index) {
            return Err(code);
        }
        Ok(self
            .var_read_or_miss(base, index)
            .map_err(|miss| match miss {
                VarMiss::ParentNamespace if !selected => VarMiss::NoSuchVariable,
                VarMiss::NoSuchVariable | VarMiss::ParentNamespace if selected => {
                    VarMiss::Undefined
                }
                VarMiss::NotArray if selected => VarMiss::NoSuchElement,
                miss => miss,
            }))
    }

    /// Read the variable `set` names in `argv`, already split, after its trace
    /// and publish the result.
    pub(crate) fn read_variable_result(
        &mut self,
        argv: &[*mut TclObj],
        base: &[u8],
        index: Option<&[u8]>,
    ) -> Code {
        let read = match self.var_read_traced_or_miss(base, index) {
            Ok(read) => read,
            Err(code) => return code,
        };
        match read {
            Ok(value) => {
                self.set_result(value);
                Code::Ok
            }
            Err(miss) => {
                let lookup = self.variable_lookup(argv, 1, base);
                self.report_variable_miss_as(VarOp::Read, base, index, miss, lookup)
            }
        }
    }

    pub(crate) fn report_variable_miss(
        &mut self,
        op: VarOp,
        base: &[u8],
        index: Option<&[u8]>,
        miss: VarMiss,
    ) -> Code {
        self.report_variable_miss_as(op, base, index, miss, VarLookup::Name)
    }

    /// [`Self::report_variable_miss`] for a variable found by `lookup`.
    pub(crate) fn report_variable_miss_as(
        &mut self,
        op: VarOp,
        base: &[u8],
        index: Option<&[u8]>,
        miss: VarMiss,
        lookup: VarLookup,
    ) -> Code {
        let (message, code) = tcl_cmd_core::CmdError::variable_bytes(op, base, index, miss, lookup);
        self.error_with_code(&message, &code)
    }

    /// Set an error result and return [`Code::Error`] — for builtins.
    pub(crate) fn set_error(&mut self, msg: &[u8]) -> Code {
        self.error(msg)
    }

    /// Set the canonical `wrong # args: should be "usage"` arity error and
    /// return [`Code::Error`] (`Tcl_WrongNumArgs` with a literal usage) — the
    /// one home for the builtins' arity message, formerly a per-`cmd_*.rs`
    /// copy.
    pub(crate) fn wrong_args(&mut self, usage: &[u8]) -> Code {
        let mut m = b"wrong # args: should be \"".to_vec();
        m.extend_from_slice(usage);
        m.push(b'"');
        self.set_error(&m)
    }
}

/// The word a call was written with — `argv[0]`, C's `objv[0]`.
///
/// This is what `Tcl_WrongNumArgs` prints, and it is deliberately *not* the
/// name a command is filed under: the two differ after a `rename`, under a
/// qualified spelling, and through an alias. Empty for an argv with no words,
/// which no dispatch path produces.
fn invoked_word(argv: &[*mut TclObj]) -> Vec<u8> {
    argv.first().map_or_else(Vec::new, |&word| obj_bytes(word))
}

/// Marks a word index of `Interp::compiled_literals` as
/// [`parse::Word::is_computed_element`].
const COMPUTED_ELEMENT: usize = 1 << (usize::BITS - 1);

/// Discard a freshly created (`rc 0`) object that is not going to be stored
/// (the error path of a builtin that already minted its result object).
pub(crate) fn drop_fresh(obj: *mut TclObj) {
    // SAFETY: `obj` is a live rc-0 object; retain-then-release frees it without
    // tripping the double-free guard (which fires on releasing at rc 0).
    unsafe {
        obj::incr_ref_count(obj);
        obj::decr_ref_count(obj);
    }
}

impl Default for Interp {
    fn default() -> Self {
        Interp::new()
    }
}

impl Drop for InterpState {
    fn drop(&mut self) {
        // Runs when the last `Interp` handle to this state is dropped. Release
        // the result; the `FrameStack` field drops afterwards, releasing all
        // variable refs. The command table holds no object refs. Children are
        // `Interp` handles (their own `Rc`s); the parent link is `Weak`, so the
        // tree has no reference cycle to leak.
        // SAFETY: `result` is the interp's owned reference, dropped once.
        unsafe { obj::decr_ref_count(self.result.get()) };
        self.result.set(core::ptr::null_mut());
        // Release any pending `-during` chain link the interp still owns.
        if let Some(d) = self.during.take() {
            // SAFETY: `during` held an owning reference; drop it once.
            unsafe { obj::decr_ref_count(d) };
        }
    }
}

// Object byte helpers.

/// A fresh (`rc 0`) string object holding `bytes`.
pub(crate) fn new_string(bytes: &[u8]) -> *mut TclObj {
    obj::new_string_bytes(bytes)
}

/// Collapse every run of two-or-more `:` to a single `::` separator, matching
/// Tcl's namespace-name normalisation (empty namespace components are ignored):
/// `::::classinstance` → `::classinstance`, `::a:::b` → `::a::b`. A lone `:` is
/// a legal identifier character and is left untouched.
fn normalize_colons(name: &[u8]) -> Vec<u8> {
    if !name.windows(3).any(|w| w == b":::") {
        return name.to_vec();
    }
    let mut out = Vec::with_capacity(name.len());
    let mut i = 0;
    while i < name.len() {
        if name[i] == b':' {
            let mut j = i;
            while j < name.len() && name[j] == b':' {
                j += 1;
            }
            let run = j - i;
            if run >= 2 {
                out.extend_from_slice(b"::");
            } else {
                out.push(b':');
            }
            i = j;
        } else {
            out.push(name[i]);
            i += 1;
        }
    }
    out
}

/// Copy an object's value (shimmering if needed) into owned bytes.
pub(crate) fn obj_bytes(obj: *mut TclObj) -> Vec<u8> {
    obj::bytes_of(obj)
}

/// Build a Tcl error-code value from byte-valued list elements using the
/// runtime list codec. Error codes are Tcl lists, not space-concatenated text:
/// a command or subcommand containing whitespace must remain one fourth
/// element (`TCL LOOKUP COMMAND {not here}`).
pub(crate) fn error_code_list(elements: &[&[u8]]) -> Vec<u8> {
    let mut code = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        if index != 0 {
            code.push(b' ');
        }
        crate::list::append_list_element(&mut code, element, false);
    }
    code
}

/// A command's words with index words respelt as the release compiles them
/// ([`Interp::compiled_index_argv`]); the respelt words are released with it.
pub(crate) struct CompiledArgv {
    pub(crate) argv: Vec<*mut TclObj>,
    fresh: Vec<*mut TclObj>,
}

impl Drop for CompiledArgv {
    fn drop(&mut self) {
        release_all(&self.fresh);
    }
}

/// How the member command that an ensemble runs for `argv` stands for its
/// words, up to the member's name in full.
fn ensemble_rewrite(
    argv: &[*mut TclObj],
    layout: &tcl_cmd_core::ensemble::InvocationLayout,
    prefix: usize,
    member: Option<&[u8]>,
) -> Rewrite {
    let mut source: Vec<Vec<u8>> = argv[..layout.arguments]
        .iter()
        .map(|&word| obj_bytes(word))
        .collect();
    if let Some(member) = member {
        source[layout.subcommand] = member.to_vec();
    }
    Rewrite::new(&source, prefix + layout.parameters.len())
}

/// Release each object in `objs` (each holds a `+1` taken by `eval_command`).
fn release_all(objs: &[*mut TclObj]) {
    for &o in objs {
        // SAFETY: every argv element was retained when pushed; this balances it.
        unsafe { obj::decr_ref_count(o) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::counters;

    struct SyntheticHost {
        clock: SyntheticClock,
        stdio: SyntheticStdIo,
        env: SyntheticEnv,
    }

    impl SyntheticHost {
        fn new(entries: &[(&str, &str)]) -> Self {
            Self {
                clock: SyntheticClock,
                stdio: SyntheticStdIo,
                env: SyntheticEnv(RefCell::new(
                    entries
                        .iter()
                        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                        .collect(),
                )),
            }
        }
    }

    struct SyntheticClock;

    impl tcl_platform::Clock for SyntheticClock {
        fn now_secs(&self) -> i64 {
            0
        }

        fn now_millis(&self) -> i128 {
            0
        }
    }

    struct SyntheticStdIo;

    impl tcl_platform::StdIo for SyntheticStdIo {
        fn write_stdout(&self, _bytes: &[u8]) {}

        fn write_stderr(&self, _bytes: &[u8]) {}
    }

    struct SyntheticEnv(RefCell<std::collections::BTreeMap<String, String>>);

    impl tcl_platform::Env for SyntheticEnv {
        fn get(&self, key: &str) -> Option<String> {
            self.0.borrow().get(key).cloned()
        }

        fn set(&self, key: &str, value: &str) {
            self.0
                .borrow_mut()
                .insert(key.to_string(), value.to_string());
        }
        fn unset(&self, key: &str) {
            self.0.borrow_mut().remove(key);
        }

        fn vars(&self) -> Vec<(String, String)> {
            self.0
                .borrow()
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        }

        fn cwd(&self) -> Result<String, tcl_platform::HostError> {
            Ok("/synthetic".to_string())
        }

        fn chdir(&self, _path: &str) -> Result<(), tcl_platform::HostError> {
            Ok(())
        }
    }

    impl tcl_platform::Host for SyntheticHost {
        fn capabilities(&self) -> tcl_platform::Capabilities {
            tcl_platform::Capabilities::empty()
        }

        fn clock(&self) -> &dyn tcl_platform::Clock {
            &self.clock
        }

        fn stdio(&self) -> &dyn tcl_platform::StdIo {
            &self.stdio
        }

        fn env(&self) -> &dyn tcl_platform::Env {
            &self.env
        }
    }

    const GUARDED_IDENTITY: GuardIdentity = GuardIdentity::new(1, 71);

    fn guarded_builtin(interp: &mut Interp, _argv: &[*mut TclObj]) -> Code {
        interp.set_result_bytes(b"");
        Code::Ok
    }

    fn resultless_builtin(_interp: &mut Interp, _argv: &[*mut TclObj]) -> Code {
        Code::Ok
    }

    fn prepare_interpreter_guard(interp: &mut Interp) -> GuardToken {
        interp.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
        interp
            .prepare_command_guard(
                b"guarded",
                GUARDED_IDENTITY,
                GuardDomains::one(GuardDomain::Interpreter),
            )
            .expect("interpreter domain should be guardable")
    }

    fn assert_interpreter_guard_stale(interp: &mut Interp, token: GuardToken) {
        // The command stays attested through every mutation below, so a failed
        // check proves the Interpreter epoch changed.
        assert!(interp.attested_identities(b"guarded").is_some());
        assert!(!interp.check_command_guard(token, b"guarded"));
    }

    fn leak_free(body: impl FnOnce(&mut Interp)) {
        counters::reset();
        {
            let mut interp = Interp::new();
            body(&mut interp);
        }
        assert_eq!(
            counters::finalize(),
            0,
            "residual: {} objs, {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
    }

    /// Evaluate `src`, requiring success, and return the result bytes.
    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?} -> {:?}",
            String::from_utf8_lossy(src),
            String::from_utf8_lossy(&i.result_bytes())
        );
        i.result_bytes()
    }

    #[test]
    fn line_cursor_agrees_with_a_count_from_the_start() {
        let src = b"a\n\nb; c\n\\\nd\n";
        let mut lines = super::LineCursor::new(src);
        for offset in [0, 0, 3, 6, 11, 12, src.len(), 3, 99] {
            assert_eq!(
                lines.line_at(offset),
                super::line_of(src, offset),
                "{offset}"
            );
        }
    }

    #[test]
    fn fresh_interp_installs_the_shared_platform_schema_before_init() {
        leak_free(|i| {
            let mut expected = tcl_platform::bootstrap::entries()
                .iter()
                .map(|entry| entry.name())
                .collect::<Vec<_>>();
            expected.sort_unstable();
            assert_eq!(
                ok(i, b"lsort [array names ::tcl_platform]"),
                expected.join(" ").as_bytes()
            );
            assert_eq!(
                ok(i, b"set ::tcl_platform(osVersion)").is_empty(),
                cfg!(target_arch = "wasm32")
            );
            assert!(!ok(i, b"set ::tcl_platform(machine)").is_empty());
            assert_eq!(
                ok(
                    i,
                    b"list [info exists ::env] [info exists ::argv] \
                      [info exists ::argv0] [info exists ::argc] \
                      [info exists ::auto_path] [info exists ::tcl_library]"
                ),
                b"1 1 1 1 1 1"
            );
        });
    }

    #[test]
    fn selected_host_bootstrap_and_rebind_replace_all_host_globals() {
        counters::reset();
        {
            let first = Rc::new(SyntheticHost::new(&[
                ("USER", "first-user"),
                ("TCL_LIBRARY", "/first/lib"),
                ("TCL_WASM_SPEC", "first-wasm"),
                ("FIRST_ONLY", "stale"),
            ]));
            let mut interp = Interp::with_host(first);
            assert_eq!(
                interp.host().capabilities(),
                tcl_platform::Capabilities::empty()
            );
            assert_eq!(
                ok(
                    &mut interp,
                    b"list $::tcl_platform(user) $::tcl_platform(wasm) \
                      $::tcl_library $::env(FIRST_ONLY)"
                ),
                b"first-user first-wasm /first/lib stale"
            );
            ok(
                &mut interp,
                b"set ::env(EMBEDDER_STALE) old; \
                  set ::tcl_platform(user) old; \
                  set ::auto_path /old/auto; \
                  set ::tclDefaultLibrary /old/default; \
                  set ::tcl_pkgPath /old/pkg",
            );

            interp.set_host(Rc::new(SyntheticHost::new(&[
                ("USER", "second-user"),
                ("TCL_LIBRARY", "/second/lib"),
                ("TCL_WASM_SPEC", "second-wasm"),
                ("SECOND_ONLY", "fresh"),
            ])));
            assert_eq!(
                ok(
                    &mut interp,
                    b"list $::tcl_platform(user) $::tcl_platform(wasm) \
                      $::tcl_library $::env(SECOND_ONLY) \
                      [info exists ::env(FIRST_ONLY)] \
                      [info exists ::env(EMBEDDER_STALE)] \
                      [info exists ::tclDefaultLibrary] \
                      [info exists ::tcl_pkgPath] [llength $::auto_path]"
                ),
                b"second-user second-wasm /second/lib fresh 0 0 0 0 0"
            );
            assert_eq!(
                ok(
                    &mut interp,
                    b"interp create child; child eval {list $::tcl_platform(user) \
                      $::tcl_library $::env(SECOND_ONLY)}"
                ),
                b"second-user /second/lib fresh"
            );
        }
        assert_eq!(counters::finalize(), 0);
        assert_eq!(counters::double_free_count(), 0);
    }

    #[test]
    fn child_and_safe_platform_schemas_come_from_the_shared_owner() {
        leak_free(|i| {
            let mut child_keys = tcl_platform::bootstrap::entries()
                .iter()
                .map(|entry| entry.name())
                .collect::<Vec<_>>();
            child_keys.sort_unstable();
            assert_eq!(
                ok(
                    i,
                    b"interp create child; child eval {lsort [array names ::tcl_platform]}"
                ),
                child_keys.join(" ").as_bytes()
            );

            let scrubbed = tcl_platform::bootstrap::safe_scrub_keys().collect::<Vec<_>>();
            let mut safe_keys = tcl_platform::bootstrap::entries()
                .iter()
                .map(|entry| entry.name())
                .filter(|name| !scrubbed.contains(name))
                .collect::<Vec<_>>();
            safe_keys.sort_unstable();
            assert_eq!(
                ok(
                    i,
                    b"interp create -safe safe; safe eval {lsort [array names ::tcl_platform]}"
                ),
                safe_keys.join(" ").as_bytes()
            );
            assert!(safe_keys.contains(&"threaded"));
            assert_eq!(
                ok(
                    i,
                    b"safe eval {list [info exists ::env] \
                      [info exists ::tcl_library] [info exists ::auto_path] \
                      [info exists ::tclDefaultLibrary] [info exists ::tcl_pkgPath]}"
                ),
                b"0 0 0 0 0"
            );
        });
    }

    /// A safe parent's children are safe with or without `-safe`, at every
    /// level, including a child addressed by path; a `marktrusted` parent's are
    /// not (tclsh 8.6.18 / 9.0.4 agree).
    #[test]
    fn children_of_a_safe_interp_inherit_safety() {
        leak_free(|i| {
            assert_eq!(
                ok(
                    i,
                    b"interp create -safe s; interp create n; list \
                      [s eval {interp issafe [interp create]}] \
                      [s eval {interp issafe [interp create -safe]}] \
                      [s eval {interp create t; t eval {interp issafe [interp create]}}] \
                      [n eval {interp issafe [interp create]}] \
                      [s eval {interp issafe t}] \
                      [interp issafe [interp create {s p}]]"
                ),
                b"1 1 1 0 1 1"
            );
            assert_eq!(
                ok(
                    i,
                    b"interp marktrusted s; s eval {interp issafe [interp create]}"
                ),
                b"0"
            );
        });
    }

    #[test]
    fn command_guard_checks_identity_and_exact_lifecycle() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            assert_eq!(
                i.prepare_command_guard(b"guarded", GuardIdentity::new(1, 72), domains),
                Err(GuardError::IdentityMismatch)
            );
            let token = i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .unwrap();
            assert!(i.check_command_guard(token, b"guarded"));
            assert!(i.release_command_guard(token));
            assert!(!i.release_command_guard(token));
            assert!(!i.check_command_guard(token, b"guarded"));
        });
    }

    /// A request for a Family-B intrinsic covers the variable-trace domain or
    /// is refused, whatever the caller asked for, and a Value member needs no
    /// such domain. Covered, the guard is refused while a variable trace
    /// exists and goes stale when one is added.
    #[test]
    fn a_family_b_guard_request_must_cover_the_variable_trace_domain() {
        use tcl_registry::IntrinsicId;
        leak_free(|i| {
            let version = i.runtime_version();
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
            i.register_guarded_builtin(b"stores", guarded_builtin, stores);
            i.register_guarded_builtin(b"pure", guarded_builtin, value);
            let command = GuardDomains::one(GuardDomain::CommandEnvironment);
            let traced = command.with(GuardDomain::VariableTrace);

            assert_eq!(
                i.prepare_command_guard(b"stores", stores, command),
                Err(GuardError::DomainsInsufficient)
            );
            let token = i
                .prepare_command_guard(b"pure", value, command)
                .expect("a Value member requires no variable-trace domain");
            assert!(i.release_command_guard(token));

            let token = i
                .prepare_command_guard(b"stores", stores, traced)
                .expect("a request covering the family's domain");
            assert!(i.check_command_guard_identity(token, b"stores", stores));
            assert_eq!(
                i.eval_str(b"trace add variable watched write callback"),
                Code::Ok
            );
            assert!(!i.check_command_guard_identity(token, b"stores", stores));
            assert_eq!(
                i.prepare_command_guard(b"stores", stores, traced),
                Err(GuardError::PrerequisiteUnsatisfied)
            );
            assert!(i.prepare_command_guard(b"pure", value, command).is_ok());
        });
    }

    /// A guard is bound to its command's token. A definition, rename or alias
    /// of another command leaves it and its attestation alone; replacing,
    /// renaming away or hiding the command drops it, and restoring the same
    /// token brings it back; a profile pin keeps the attestation.
    #[test]
    fn an_unrelated_mutation_keeps_the_guard_and_a_rebinding_drops_it() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            let token = i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .unwrap();

            i.register_builtin(b"unrelated", guarded_builtin);
            ok(i, b"proc foo {} {return 1}");
            ok(i, b"rename foo bar");
            ok(i, b"interp alias {} baz {} bar");
            ok(i, b"rename baz {}");
            assert!(i.check_command_guard(token, b"guarded"));
            assert!(i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .is_ok());

            // A change to the lookup environment itself stales the token over
            // it, and the attestation stays.
            ok(i, b"namespace eval other {namespace path ::}");
            assert!(!i.check_command_guard(token, b"guarded"));
            let token = i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .expect("still attested");

            // The profile pin keeps the attestation and a token that does not
            // depend on interpreter policy.
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            assert!(i.check_command_guard(token, b"guarded"));
            assert!(i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .is_ok());

            // Renaming the command away drops the guard at its name, and the
            // attestation goes with the command; restoring the name restores it.
            ok(i, b"rename guarded moved");
            assert!(!i.check_command_guard(token, b"guarded"));
            assert_eq!(
                i.prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains),
                Err(GuardError::IdentityUnavailable)
            );
            assert!(i
                .prepare_command_guard(b"moved", GUARDED_IDENTITY, domains)
                .is_ok());
            ok(i, b"rename moved guarded");
            assert!(i.check_command_guard(token, b"guarded"));

            // Hiding it drops the guard, exposing it restores it.
            assert_eq!(
                i.hide_command(b"guarded", b"guarded"),
                CommandVisibilityOutcome::Moved
            );
            assert!(!i.check_command_guard(token, b"guarded"));
            assert_eq!(
                i.expose_command(b"guarded", b"guarded"),
                CommandVisibilityOutcome::Moved
            );
            assert!(i.check_command_guard(token, b"guarded"));

            // A different command at the name is never attested.
            ok(i, b"proc guarded {} {return 1}");
            assert!(!i.check_command_guard(token, b"guarded"));
            assert_eq!(
                i.prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains),
                Err(GuardError::IdentityUnavailable)
            );
        });
    }

    /// The attestation belongs to the token the name reaches, so a definition
    /// in a namespace that shadows the command drops the guard for calls made
    /// from that namespace and only from it.
    #[test]
    fn a_shadowing_definition_drops_the_guard_only_for_calls_from_its_namespace() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            // Creating the namespace moves the lookup domains; defining in it
            // does not.
            ok(i, b"namespace eval ns {}");
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            let token = i
                .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                .unwrap();

            ok(i, b"namespace eval ns {proc guarded {} {return shadow}}");
            let ns = i
                .namespaces
                .borrow()
                .find_namespace(GLOBAL, b"ns")
                .expect("the namespace exists");
            assert!(i.check_command_guard(token, b"guarded"));
            i.current_ns.set(ns);
            assert!(!i.check_command_guard(token, b"guarded"));
            assert_eq!(
                i.prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains),
                Err(GuardError::IdentityUnavailable)
            );
            i.current_ns.set(GLOBAL);
            assert!(i.check_command_guard(token, b"guarded"));
        });
    }

    /// The three lookup domains move together on a hidden invocation into a
    /// namespace, whether the namespace is named, is the global one, or does not
    /// exist yet, and on `oo::copy`: events the guard domain's docs list beside
    /// `namespace path` and the rest, which a command-table mutation is not.
    #[test]
    fn the_lookup_domains_move_on_a_hidden_invocation_into_a_namespace_and_on_oo_copy() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment)
                .with(GuardDomain::Namespace)
                .with(GuardDomain::UnknownHandling);
            let moves = |i: &mut Interp, script: &[u8]| {
                let token = i
                    .prepare_command_guard(b"guarded", GUARDED_IDENTITY, domains)
                    .expect("the lookup domains are guardable");
                ok(i, script);
                assert!(i.attested_identities(b"guarded").is_some());
                !i.check_command_guard(token, b"guarded")
            };

            ok(i, b"interp hide {} lindex");
            assert!(
                moves(i, b"interp invokehidden {} -namespace fresh lindex {a b} 0"),
                "a namespace it creates"
            );
            assert!(
                moves(i, b"interp invokehidden {} -namespace fresh lindex {a b} 0"),
                "a namespace that exists"
            );
            assert!(
                moves(i, b"interp invokehidden {} -global lindex {a b} 0"),
                "the global namespace"
            );
            assert!(
                !moves(i, b"interp invokehidden {} lindex {a b} 0"),
                "a hidden invocation that names no namespace moves nothing"
            );

            ok(
                i,
                b"oo::class create C {variable v; constructor {} {set v 1}}",
            );
            ok(i, b"set o [C new]");
            assert!(moves(i, b"oo::copy $o"), "oo::copy");
        });
    }

    /// The three lookup domains move together on each namespace event the VM
    /// moves them on, and `UnknownHandling` alone when the `::unknown` command
    /// is defined, renamed or deleted (#2292). The same rows run in `tcl-vm`.
    #[test]
    fn lookup_events_move_the_namespace_and_unknown_handling_domains() {
        const LOOKUP: [GuardDomain; 3] = [
            GuardDomain::CommandEnvironment,
            GuardDomain::Namespace,
            GuardDomain::UnknownHandling,
        ];
        const UNKNOWN: &[GuardDomain] = &[GuardDomain::UnknownHandling];
        const NONE: &[GuardDomain] = &[];
        let rows: [(&[u8], &[u8], &[GuardDomain]); 11] = [
            (b"", b"namespace eval created {}", &LOOKUP),
            (b"", b"namespace eval src {}", NONE),
            (b"", b"namespace delete src", &LOOKUP),
            (b"", b"namespace export guarded", &LOOKUP),
            (b"", b"namespace path ::src", &LOOKUP),
            (b"", b"namespace import src::p", &LOOKUP),
            (
                b"namespace import src::p",
                b"namespace forget src::p",
                &LOOKUP,
            ),
            (b"", b"namespace unknown handler", &LOOKUP),
            (b"", b"proc unknown args {return 0}", UNKNOWN),
            (b"proc unknown args {}", b"rename unknown {}", UNKNOWN),
            (b"proc unknown args {}", b"rename unknown moved", UNKNOWN),
        ];
        let mut wrong = Vec::new();
        for (prepare, event, moved) in rows {
            leak_free(|i| {
                i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
                ok(i, b"namespace eval src {proc p {} {}; namespace export p}");
                ok(i, prepare);
                let tokens = LOOKUP.map(|domain| {
                    i.prepare_command_guard(b"guarded", GUARDED_IDENTITY, GuardDomains::one(domain))
                        .expect("the lookup domains are guardable")
                });
                ok(i, event);
                let event = String::from_utf8_lossy(event);
                assert!(i.attested_identities(b"guarded").is_some(), "{event}");
                for (domain, token) in LOOKUP.into_iter().zip(tokens) {
                    let kept = i.check_command_guard(token, b"guarded");
                    if kept == moved.contains(&domain) {
                        let verb = if kept { "kept" } else { "moved" };
                        wrong.push(format!("{domain:?} {verb} across {event}"));
                    }
                }
            });
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The sweep reads the generation the interpreter is pinned to and nothing
    /// an overlay installed: a pack's command is no runtime implementation, and
    /// only the runtime may attest.
    #[test]
    fn identities_come_from_the_pinned_generation_never_an_overlay() {
        use tcl_registry::{CommandSpec, IntrinsicId, SemanticOperationId};
        leak_free(|i| {
            // A generation an overlay installed under this interpreter's own
            // profile, holding a spec that declares an intrinsic, and a builtin
            // of that name in the interpreter.
            let overlaid = tcl_registry::registry_for_profile_with_overlay(
                i.dialect_profile(),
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
            i.register_builtin(b"overlay_length", guarded_builtin);

            i.attach_identities();
            assert!(
                i.attested_identities(b"overlay_length").is_none(),
                "the sweep of the pinned generation attests nothing an overlay declares"
            );
            assert!(
                i.attested_identities(b"string").is_some(),
                "and still attests the shipped command"
            );

            // Control: the fixture is sound, a sweep over the overlay's own
            // store would attest the builtin.
            i.attach_identities_from(&overlaid);
            assert!(i.attested_identities(b"overlay_length").is_some());
        });
    }

    /// A name is attested only while the command bound at it is the builtin
    /// the runtime registered there: a procedure defined over it, or another
    /// builtin renamed into it, gains nothing, and the original, put back,
    /// has what it had.
    #[test]
    fn the_sweep_attests_only_the_builtin_it_registered() {
        leak_free(|i| {
            use tcl_registry::IntrinsicId;
            let length = GuardIdentity::registry_intrinsic_with_semantics(
                IntrinsicId::StringLength.stable_id(),
                IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let attested = |i: &Interp| {
                i.attested_identities(b"string")
                    .is_some_and(|identities| identities.contains(&length))
            };
            assert!(attested(i));

            ok(i, b"rename string original");
            assert!(!attested(i), "moved away, the name reaches nothing");
            ok(i, b"proc string args {return x}");
            i.attach_identities();
            assert!(!attested(i), "a procedure at the name gains no attestation");

            ok(i, b"rename string {}");
            ok(i, b"rename puts string");
            i.attach_identities();
            assert!(
                !attested(i),
                "another builtin renamed into the name gains none"
            );

            ok(i, b"rename string puts");
            ok(i, b"rename original string");
            assert!(attested(i), "the original, restored, is attested as it was");
        });
    }

    /// Every builtin this runtime registers at the name of a spec that
    /// declares an intrinsic is attested for every identity the spec's
    /// intrinsics have, and no other command is attested at all.
    #[test]
    fn every_registered_builtin_with_an_intrinsic_is_attested_for_all_of_them() {
        leak_free(|i| {
            let registry = crate::environment::store_for_profile(i.dialect_profile());
            let report = tcl_runtime_api::BackingReport::from_entries(i.backing_report());
            let mut attested_names = 0;
            for name in registry.command_names() {
                let spec = registry.get_exact(name).expect("a named spec");
                let expected: std::collections::BTreeSet<GuardIdentity> = spec
                    .intrinsic_ids()
                    .into_iter()
                    .flat_map(|id| {
                        id.guard_semantics_variants().iter().map(move |semantics| {
                            GuardIdentity::registry_intrinsic_with_semantics(
                                id.stable_id(),
                                *semantics,
                            )
                        })
                    })
                    .collect();
                let actual = i.attested_identities(name.as_bytes());
                if expected.is_empty() || report.of(name) != RegisteredBacking::Builtin {
                    assert!(actual.is_none(), "{name} has nothing to attest");
                } else {
                    assert_eq!(actual.as_ref(), Some(&expected), "{name}");
                    attested_names += 1;
                }
            }
            assert!(attested_names >= 10, "{attested_names}");
        });
    }

    #[test]
    fn dict_attestation_follows_the_live_ensemble_and_its_targets() {
        leak_free(|i| {
            let attested = |i: &Interp| i.attested_identities(b"dict").is_some();
            assert!(attested(i));
            ok(i, b"rename ::tcl::dict::size ::saved_size");
            ok(i, b"proc ::tcl::dict::size args {return replaced}");
            assert!(!attested(i));
            ok(
                i,
                b"rename ::tcl::dict::size {}; rename ::saved_size ::tcl::dict::size",
            );
            assert!(attested(i));
            ok(
                i,
                b"namespace ensemble configure ::dict -map {size ::tcl::dict::size}",
            );
            assert!(!attested(i));
        });
    }

    /// The backing report says what the handler table holds: handlers, the
    /// engine's `TclOO` roots and the commands the object system binds in every
    /// object, handlers that only refuse, and absences; and nothing a script
    /// defines.
    #[test]
    fn the_backing_report_says_what_the_handler_table_holds() {
        leak_free(|i| {
            let report =
                |i: &Interp| tcl_runtime_api::BackingReport::from_entries(i.backing_report());
            let before = report(i);
            assert_eq!(before.of("set"), RegisteredBacking::Builtin);
            assert_eq!(
                before.of("::tcl::string::insert"),
                RegisteredBacking::Builtin
            );
            assert_eq!(before.of("exec"), RegisteredBacking::Unsupported);
            assert_eq!(before.of("oo::class"), RegisteredBacking::Object);
            assert_eq!(before.of("oo::object"), RegisteredBacking::Object);
            assert_eq!(before.of("my"), RegisteredBacking::Object);
            assert_eq!(before.of("zipfs"), RegisteredBacking::Absent);
            assert_eq!(before.of("tcl::dict::get"), RegisteredBacking::Builtin);
            #[cfg(have_tommath)]
            assert_eq!(before.of("expr"), RegisteredBacking::Builtin);
            #[cfg(not(have_tommath))]
            assert_eq!(before.of("expr"), RegisteredBacking::NeedsNumericTower);

            ok(i, b"proc mine {} {}");
            ok(i, b"oo::class create Mine");
            ok(i, b"interp alias {} aliased {} set");
            let after = report(i);
            for name in ["mine", "Mine", "aliased"] {
                assert_eq!(after.of(name), RegisteredBacking::Absent, "{name}");
            }
            assert_eq!(after, before, "a script adds nothing to the report");
        });
    }

    /// The commands a build without the numeric tower reports as needing it
    /// are the ones a build with it registers as handlers.
    #[cfg(have_tommath)]
    #[test]
    fn the_tower_commands_a_build_without_it_names_are_registered_with_it() {
        leak_free(|i| {
            let report = tcl_runtime_api::BackingReport::from_entries(i.backing_report());
            let names = crate::builtins::tower_command_names();
            assert!(names.len() > 60, "{}", names.len());
            for name in names {
                assert_eq!(report.of(&name), RegisteredBacking::Builtin, "{name}");
            }
        });
    }

    /// A build without the tower reports each of those commands as needing it,
    /// and registers none of them.
    #[cfg(not(have_tommath))]
    #[test]
    fn a_build_without_the_tower_reports_the_commands_it_lacks_as_needing_it() {
        leak_free(|i| {
            let report = tcl_runtime_api::BackingReport::from_entries(i.backing_report());
            for name in crate::builtins::tower_command_names() {
                assert_eq!(
                    report.of(&name),
                    RegisteredBacking::NeedsNumericTower,
                    "{name}"
                );
            }
            assert_eq!(ok(i, b"info commands expr"), b"");
        });
    }

    #[test]
    fn trace_registration_invalidates_matching_guard_domains() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            let command_token = i
                .prepare_command_guard(
                    b"guarded",
                    GUARDED_IDENTITY,
                    GuardDomains::one(GuardDomain::CommandTrace),
                )
                .unwrap();
            assert_eq!(
                i.eval_str(b"trace add command guarded rename callback"),
                Code::Ok
            );
            assert!(!i.check_command_guard(command_token, b"guarded"));

            let variable_token = i
                .prepare_command_guard(
                    b"guarded",
                    GUARDED_IDENTITY,
                    GuardDomains::one(GuardDomain::VariableTrace),
                )
                .unwrap();
            assert_eq!(
                i.eval_str(b"trace add variable watched write callback"),
                Code::Ok
            );
            assert!(!i.check_command_guard(variable_token, b"guarded"));
        });
    }

    #[test]
    fn object_dispatch_remains_poisoned_but_interpreter_is_guardable() {
        leak_free(|i| {
            i.register_guarded_builtin(b"guarded", guarded_builtin, GUARDED_IDENTITY);
            assert_eq!(
                i.prepare_command_guard(
                    b"guarded",
                    GUARDED_IDENTITY,
                    GuardDomains::one(GuardDomain::ObjectDispatch)
                ),
                Err(GuardError::Poisoned)
            );
            let token = prepare_interpreter_guard(i);
            assert!(i.check_command_guard(token, b"guarded"));
        });
    }

    #[test]
    fn string_length_guard_accepts_irreducible_base_domains() {
        leak_free(|i| {
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                tcl_registry::IntrinsicId::StringLength.stable_id(),
                tcl_registry::IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment)
                .with(GuardDomain::Namespace)
                .with(GuardDomain::CommandTrace)
                .with(GuardDomain::Interpreter);
            let token = i
                .prepare_command_guard(b"string", identity, domains)
                .expect("the registry BASE domains should be live");
            assert!(i.check_command_guard_identity(token, b"string", identity));
            assert!(i.release_command_guard(token));
        });
    }

    #[test]
    fn visibility_safety_and_topology_mutations_stale_interpreter_guards() {
        leak_free(|i| {
            let token = prepare_interpreter_guard(i);
            assert_eq!(
                i.hide_command(b"set", b"set"),
                CommandVisibilityOutcome::Moved
            );
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            assert_eq!(
                i.expose_command(b"set", b"set"),
                CommandVisibilityOutcome::Moved
            );
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            assert_eq!(i.create_child(Some(b"child".to_vec())), b"child");
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            assert!(i.delete_child(b"child"));
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            i.make_safe();
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            i.mark_trusted();
            assert_interpreter_guard_stale(i, token);
        });
    }

    /// A child is another interpreter of the same build, so it states the
    /// world its parent is pinned to, the overlay included.
    #[test]
    fn a_child_states_the_context_its_parent_is_pinned_to() {
        const OVERLAY: u64 = 0x0C0_1705;
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile");
        tcl_registry::registry_for_profile_with_overlay(profile, OVERLAY, |_| {});
        leak_free(|parent| {
            let mut context = tcl_registry::model::runtime_context_for_profile(profile);
            context.overlay_generation = OVERLAY;
            context.packages = vec![("vendor".to_owned(), "2.1".to_owned())];
            parent.pin_context(&context).expect("installed, so it pins");
            parent.create_child(Some(b"child".to_vec()));
            let child = parent
                .children
                .borrow()
                .get(b"child".as_slice())
                .expect("child")
                .clone();
            assert_eq!(child.runtime_context(), context);
            assert_eq!(child.held_identity(), parent.held_identity());
        });
    }

    #[test]
    fn child_parent_association_stales_interpreter_guard() {
        leak_free(|parent| {
            parent.create_child(Some(b"child".to_vec()));
            let mut child = parent
                .children
                .borrow()
                .get(b"child".as_slice())
                .expect("child")
                .clone();
            let token = prepare_interpreter_guard(&mut child);
            assert!(child.check_command_guard(token, b"guarded"));

            parent.with_child(b"child", |_| ());
            assert_interpreter_guard_stale(&mut child, token);
        });
    }

    #[test]
    fn execution_policy_and_runtime_version_mutations_stale_interpreter_guards() {
        leak_free(|i| {
            let token = prepare_interpreter_guard(i);
            i.set_host(i.host());
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            i.set_bgerror_handler(b"handler");
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            let frame = new_string(b"-frame");
            let enabled = new_string(b"1");
            let result = i.debug_apply(&[frame, enabled]).expect("debug policy");
            drop_fresh(frame);
            drop_fresh(enabled);
            drop_fresh(result);
            assert_interpreter_guard_stale(i, token);

            let token = prepare_interpreter_guard(i);
            let limit = new_string(b"250");
            assert_eq!(i.recursion_limit_apply(Some(limit)), Ok(250));
            drop_fresh(limit);
            assert_interpreter_guard_stale(i, token);

            i.create_child(Some(b"child".to_vec()));
            let mut child = i
                .children
                .borrow()
                .get(b"child".as_slice())
                .expect("child")
                .clone();
            let token = prepare_interpreter_guard(&mut child);
            assert_eq!(
                i.eval_str(b"interp limit child commands -value 100"),
                Code::Ok
            );
            assert_interpreter_guard_stale(&mut child, token);
            drop(child);

            let token = prepare_interpreter_guard(i);
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            assert_interpreter_guard_stale(i, token);
        });
    }

    #[test]
    fn string_length_intrinsic_uses_the_selected_runtime_character_model() {
        leak_free(|i| {
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            for intrinsic in [
                tcl_registry::IntrinsicId::StringLength,
                tcl_registry::IntrinsicId::StringIndex,
            ] {
                let identity = GuardIdentity::registry_intrinsic_with_semantics(
                    intrinsic.stable_id(),
                    intrinsic.guard_semantics_key(i.runtime_version()),
                );
                let token = i
                    .prepare_command_guard(b"string", identity, domains)
                    .unwrap();
                assert!(i.check_command_guard(token, b"string"));
            }

            let value = new_string("é🙂".as_bytes());
            assert_eq!(
                i.execute_intrinsic(tcl_registry::IntrinsicId::StringLength, &[value]),
                Some(Code::Ok)
            );
            assert_eq!(i.result_bytes(), b"2");

            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                tcl_registry::IntrinsicId::StringLength.stable_id(),
                tcl_registry::IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let live_domains = GuardDomains::one(GuardDomain::CommandEnvironment)
                .with(GuardDomain::Namespace)
                .with(GuardDomain::CommandTrace)
                .with(GuardDomain::Interpreter);
            let token = i
                .prepare_command_guard(b"string", identity, live_domains)
                .expect("registry BASE domains are guardable");
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            assert!(!i.check_command_guard_identity(token, b"string", identity));
            assert!(i.release_command_guard(token));
            assert_eq!(
                i.execute_intrinsic(tcl_registry::IntrinsicId::StringLength, &[value]),
                Some(Code::Ok)
            );
            assert_eq!(i.result_bytes(), b"3");
            assert_eq!(i.eval_str("string length é🙂".as_bytes()), Code::Ok);
            assert_eq!(i.result_bytes(), b"3");

            i.set_runtime_version(tcl_dialect::TclVersion::V9_0);
            assert_eq!(i.eval_str("string length é🙂".as_bytes()), Code::Ok);
            assert_eq!(i.result_bytes(), b"2");
            drop_fresh(value);
            assert_eq!(
                i.execute_intrinsic(tcl_registry::IntrinsicId::ListLength, &[]),
                None
            );
        });
    }

    #[test]
    fn renaming_spec_registered_string_stales_its_intrinsic_guard() {
        leak_free(|i| {
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                tcl_registry::IntrinsicId::StringLength.stable_id(),
                tcl_registry::IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let token = i
                .prepare_command_guard(
                    b"string",
                    identity,
                    GuardDomains::one(GuardDomain::CommandEnvironment),
                )
                .unwrap();
            assert_eq!(i.eval_str(b"rename string moved"), Code::Ok);
            assert!(!i.check_command_guard(token, b"string"));
            assert_eq!(
                i.prepare_command_guard(
                    b"string",
                    identity,
                    GuardDomains::one(GuardDomain::CommandEnvironment)
                ),
                Err(GuardError::IdentityUnavailable)
            );
        });
    }

    /// The real runtime's `string length` guard, over the registry's base
    /// domains, survives the definition, rename and alias of unrelated commands
    /// and falls back once `string` itself is rebound.
    #[test]
    fn an_unrelated_mutation_keeps_the_string_length_guard() {
        leak_free(|i| {
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                tcl_registry::IntrinsicId::StringLength.stable_id(),
                tcl_registry::IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment)
                .with(GuardDomain::Namespace)
                .with(GuardDomain::CommandTrace)
                .with(GuardDomain::Interpreter);
            let token = i
                .prepare_command_guard(b"string", identity, domains)
                .expect("the registry BASE domains are guardable");

            ok(i, b"proc foo {x} {return $x}");
            ok(i, b"rename foo bar");
            ok(i, b"interp alias {} baz {} bar");
            assert!(i.check_command_guard_identity(token, b"string", identity));

            ok(i, b"rename string moved");
            assert!(!i.check_command_guard_identity(token, b"string", identity));
            ok(i, b"rename moved string");
            assert!(i.check_command_guard_identity(token, b"string", identity));
            ok(i, b"proc string args {return shadow}");
            assert!(!i.check_command_guard_identity(token, b"string", identity));
        });
    }

    /// The pin keeps every attestation and the pinned surface decides which of
    /// them a guard reaches: a command the release lacks has none, and answers
    /// again under a release that has it.
    #[test]
    fn a_pin_to_a_release_without_the_command_leaves_it_unattested() {
        leak_free(|i| {
            // `lassign` is a command Tcl 8.4 does not have.
            i.register_guarded_builtin(b"lassign", guarded_builtin, GUARDED_IDENTITY);
            let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
            let token = i
                .prepare_command_guard(b"lassign", GUARDED_IDENTITY, domains)
                .expect("attested in the default release");
            assert!(i.check_command_guard(token, b"lassign"));

            i.set_runtime_version(tcl_dialect::TclVersion::V8_4);
            assert!(!i.check_command_guard(token, b"lassign"));
            assert_eq!(
                i.prepare_command_guard(b"lassign", GUARDED_IDENTITY, domains),
                Err(GuardError::IdentityUnavailable)
            );

            i.set_runtime_version(tcl_dialect::TclVersion::V9_0);
            assert!(i
                .prepare_command_guard(b"lassign", GUARDED_IDENTITY, domains)
                .is_ok());
        });
    }

    #[test]
    fn command_trace_stales_the_string_intrinsic_guard() {
        leak_free(|i| {
            let identity = GuardIdentity::registry_intrinsic_with_semantics(
                tcl_registry::IntrinsicId::StringLength.stable_id(),
                tcl_registry::IntrinsicId::StringLength.guard_semantics_key(i.runtime_version()),
            );
            let token = i
                .prepare_command_guard(
                    b"string",
                    identity,
                    GuardDomains::one(GuardDomain::CommandTrace),
                )
                .unwrap();
            assert_eq!(
                i.eval_str(b"trace add command string rename callback"),
                Code::Ok
            );
            assert!(!i.check_command_guard(token, b"string"));
        });
    }

    /// Regression coverage for the native-stack recursion hazard this
    /// runtime is exposed to: a tree-walking interpreter recurses natively
    /// (`eval_command` → command
    /// dispatch → `eval_control_body`/`run_proc` → `eval_script_mode`,
    /// recursively) for every nested control-flow body or proc call, unlike
    /// C Tcl's bytecode-compiled control structures. Empirically, on this
    /// crate's native build under `cargo test`'s ~2 MiB per-test stack:
    /// unguarded nested `foreach` bodies overflowed (SIGABRT) between depth
    /// 200 and 250, and unbounded recursive proc calls overflowed *before
    /// ever reaching* the pre-existing `RECURSION_LIMIT` of 1000 — i.e. that
    /// cap was never actually a safe backstop against a native crash. See
    /// `NATIVE_EVAL_DEPTH_LIMIT`'s doc comment for the full rationale.
    #[test]
    fn deeply_nested_foreach_errors_instead_of_crashing() {
        leak_free(|i| {
            // 300 is comfortably past the measured 200-250 crash range and
            // past NATIVE_EVAL_DEPTH_LIMIT (128); the assertion is that this
            // *returns* a catchable error rather than aborting the process.
            let mut src = String::new();
            for _ in 0..300 {
                src.push_str("foreach x {1} {\n");
            }
            src.push_str("set done 1\n");
            for _ in 0..300 {
                src.push_str("}\n");
            }
            assert_eq!(i.eval_str(src.as_bytes()), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"too many nested evaluations (infinite loop?)"
            );
        });
    }

    /// Defence in depth for the alias trampoline. `interp alias`
    /// and `rename` both refuse a cycle at definition time, so plant one
    /// straight into the command table — bypassing that gate the way only a
    /// bug could — and confirm the dispatch bound turns what would otherwise be
    /// unbounded native recursion (`invoke` → `dispatch_alias` → `invoke`, i.e.
    /// stack exhaustion / a WASM trap) into a catchable Tcl error.
    #[test]
    fn a_planted_alias_cycle_errors_instead_of_exhausting_the_stack() {
        leak_free(|i| {
            let alias = |target: &[u8]| Command::Alias {
                target: target.to_vec(),
                prefix: Vec::new(),
                identity: Rc::new(()),
            };
            {
                let mut namespaces = i.namespaces.borrow_mut();
                namespaces.register(b"loop_a", alias(b"loop_b"));
                namespaces.register(b"loop_b", alias(b"loop_a"));
            }
            assert_eq!(i.eval_str(b"loop_a"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"too many nested alias invocations (infinite loop?)"
            );
            // The counter unwinds with the failed call, so a later alias call
            // is unaffected.
            assert_eq!(i.eval_str(b"interp alias {} = {} set"), Code::Ok);
            assert_eq!(i.eval_str(b"= v 1"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
        });
    }

    /// A moderately nested `foreach` (well under `NATIVE_EVAL_DEPTH_LIMIT`)
    /// still runs to completion — the safety net must not fire on realistic
    /// nesting depths.
    #[test]
    fn moderately_nested_foreach_still_runs() {
        leak_free(|i| {
            let mut src = String::new();
            for _ in 0..50 {
                src.push_str("foreach x {1} {\n");
            }
            src.push_str("set done 1\n");
            for _ in 0..50 {
                src.push_str("}\n");
            }
            assert_eq!(i.eval_str(src.as_bytes()), Code::Ok);
            assert_eq!(i.eval_str(b"set done"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
        });
    }

    /// A recursive proc with no base case relies purely on a recursion cap
    /// to terminate. Before `NATIVE_EVAL_DEPTH_LIMIT`, this overflowed the
    /// native stack well before the pre-existing `RECURSION_LIMIT` (1000)
    /// was ever reached — a real, unguarded crash on ordinary recursive Tcl
    /// code, not just pathological control-flow nesting.
    #[test]
    fn unbounded_proc_recursion_errors_instead_of_crashing() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"proc r {} { r }"), Code::Ok);
            assert_eq!(i.eval_str(b"r"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"too many nested evaluations (infinite loop?)"
            );
        });
    }

    #[test]
    fn set_and_read_back() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set x 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            assert_eq!(i.eval_str(b"set y $x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
        });
    }

    #[test]
    fn command_substitution_closes_the_seam() {
        // [set y 42] evaluates the inner command; x becomes its result.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set x [set y 42]"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            assert_eq!(i.eval_str(b"set x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
        });
    }

    #[test]
    fn incr_arithmetic() {
        leak_free(|i| {
            i.eval_str(b"set n 10");
            assert_eq!(i.eval_str(b"incr n"), Code::Ok);
            assert_eq!(i.result_bytes(), b"11");
            assert_eq!(i.eval_str(b"incr n 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"16");
            // incr of an unset var starts from 0
            assert_eq!(i.eval_str(b"incr fresh"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
        });
    }

    #[test]
    fn undefined_variable_is_an_error() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set y $nope"), Code::Error);
            assert_eq!(i.result_bytes(), b"can't read \"nope\": no such variable");
        });
    }

    #[test]
    fn unknown_command_is_an_error() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"frobnicate a b"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"frobnicate\"");
        });
    }

    #[test]
    fn missing_alias_target_uses_custom_unknown_with_target_and_args() {
        leak_free(|i| {
            assert_eq!(
                i.eval_str(b"proc unknown {cmd args} {list unknown $cmd $args}"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"interp alias {} la {} nosuch"), Code::Ok);
            assert_eq!(i.eval_str(b"la a b"), Code::Ok);
            assert_eq!(i.result_bytes(), b"unknown nosuch {a b}");
        });
    }

    #[test]
    fn missing_alias_target_without_unknown_preserves_target_error_identity() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} la {} nosuch"), Code::Ok);
            assert_eq!(i.eval_str(b"la a b"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"nosuch\"");
        });
    }

    #[test]
    fn missing_alias_target_preserves_prefix_arguments_for_unknown() {
        leak_free(|i| {
            assert_eq!(
                i.eval_str(b"proc unknown {cmd args} {list $cmd $args}"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"interp alias {} la {} nosuch prefix"), Code::Ok);
            assert_eq!(i.eval_str(b"la one two"), Code::Ok);
            assert_eq!(i.result_bytes(), b"nosuch {prefix one two}");
        });
    }

    #[test]
    fn missing_alias_target_uses_global_unknown_not_caller_namespace_unknown() {
        leak_free(|i| {
            assert_eq!(
                i.eval_str(b"proc unknown {cmd args} {list global $cmd $args}"),
                Code::Ok
            );
            assert_eq!(
                i.eval_str(
                    b"namespace eval n {proc u {cmd args} {list ns $cmd $args}; namespace unknown u; interp alias {} la {} nosuch; la x}"
                ),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"global nosuch x");
        });
    }

    #[test]
    fn missing_alias_unknown_cycle_is_bounded() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"interp alias {} la {} nosuch"), Code::Ok);
            assert_eq!(i.eval_str(b"proc unknown {cmd args} {la}"), Code::Ok);
            assert_eq!(i.eval_str(b"la"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"too many nested evaluations (infinite loop?)"
            );
        });
    }

    #[test]
    fn release_hidden_alias_target_uses_unknown_under_tcl84() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(
                i.eval_str(b"proc unknown {cmd args} {list hidden $cmd $args}"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"interp alias {} la {} lassign"), Code::Ok);
            assert_eq!(i.eval_str(b"la {a b} x y"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hidden lassign {{a b} x y}");
        });
    }

    #[test]
    fn absolute_qualified_command_resolves() {
        leak_free(|i| {
            // `::set` is the global `set`, reached via the namespace resolver.
            assert_eq!(i.eval_str(b"::set x 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            assert_eq!(i.eval_str(b"set y $x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            // an unknown namespace qualifier is an error
            assert_eq!(i.eval_str(b"::nosuch::cmd a"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"::nosuch::cmd\"");
        });
    }

    #[cfg(have_tommath)]
    #[test]
    fn expr_command_end_to_end() {
        leak_free(|i| {
            // braced arithmetic with precedence
            assert_eq!(i.eval_str(b"expr {2 + 3 * 4}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"14");
            // a variable resolved through the frame store (object-preserving)
            assert_eq!(i.eval_str(b"set x 20"), Code::Ok);
            assert_eq!(i.eval_str(b"expr {$x * 2 + 2}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"42");
            // overflow promotes to a bignum, then a command substitution feeds back in
            assert_eq!(i.eval_str(b"expr {2 ** 64}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"18446744073709551616");
            assert_eq!(i.eval_str(b"expr {[set x] < 100}"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // divide by zero surfaces the verbatim error
            assert_eq!(i.eval_str(b"expr {1 / 0}"), Code::Error);
            assert_eq!(i.result_bytes(), b"divide by zero");
        });
    }

    #[cfg(have_tommath)]
    #[test]
    fn incr_promotes_to_bignum() {
        leak_free(|i| {
            // incr starts at 0 for an unset var
            assert_eq!(i.eval_str(b"incr n"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // incr past a wide promotes to a bignum (never wraps)
            assert_eq!(i.eval_str(b"set big 9223372036854775807"), Code::Ok); // i64::MAX
            assert_eq!(i.eval_str(b"incr big"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9223372036854775808");
            // incrementing a bignum cell keeps working, and demotes when it fits
            assert_eq!(i.eval_str(b"incr big -1"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9223372036854775807");
            // a non-integer value is rejected verbatim
            assert_eq!(i.eval_str(b"set f 1.5"), Code::Ok);
            assert_eq!(i.eval_str(b"incr f"), Code::Error);
            assert_eq!(i.result_bytes(), b"expected integer but got \"1.5\"");
        });
    }

    /// The `incr` adapter's element + const paths, exercised through the shared
    /// `ValueOps::int_add` seam: array elements increment (and widen) correctly,
    /// an unset element starts at 0, and a `const` scalar is rejected before the
    /// read-modify-write (the const check stays runtime-side).
    #[cfg(have_tommath)]
    #[test]
    fn incr_element_and_const_via_seam() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set a(k) 10"), Code::Ok);
            assert_eq!(i.eval_str(b"incr a(k) 5"), Code::Ok);
            assert_eq!(i.result_bytes(), b"15");
            // an unset element starts at 0
            assert_eq!(i.eval_str(b"incr a(fresh)"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // an element past a wide promotes to a bignum (never wraps)
            assert_eq!(i.eval_str(b"set a(big) 9223372036854775807"), Code::Ok);
            assert_eq!(i.eval_str(b"incr a(big)"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9223372036854775808");
            // a const scalar cannot be incremented
            assert_eq!(i.eval_str(b"const c 7"), Code::Ok);
            assert_eq!(i.eval_str(b"incr c"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't incr \"c\": variable is a constant"
            );
        });
    }

    #[test]
    fn qualified_global_aliases_plain_at_top_level() {
        // `::pinged` and `pinged` resolve to the SAME global.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set ::pinged 1"), Code::Ok);
            assert_eq!(i.eval_str(b"set pinged"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            assert_eq!(i.eval_str(b"set pinged 2"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::pinged"), Code::Ok);
            assert_eq!(i.result_bytes(), b"2");
            assert_eq!(i.eval_str(b"unset ::pinged"), Code::Ok);
        });
    }

    #[test]
    fn qualified_var_resolves_through_namespace_table() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"namespace eval a {}"), Code::Ok);
            // qualified write lands in ::a's var table …
            assert_eq!(i.eval_str(b"set ::a::x 5"), Code::Ok);
            // … visible as the unqualified `x` from inside ::a …
            assert_eq!(i.eval_str(b"namespace eval a { set x }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            // … and through `$::a::x` substitution.
            assert_eq!(i.eval_str(b"set y $::a::x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            assert_eq!(i.eval_str(b"unset ::a::x"), Code::Ok);
        });
    }

    #[test]
    fn qualified_set_into_missing_namespace_errors() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set ::nosuch::x 1"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't set \"::nosuch::x\": parent namespace doesn't exist"
            );
            // a read of the same name reports the ordinary no-such-variable.
            assert_eq!(i.eval_str(b"set ::nosuch::x"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't read \"::nosuch::x\": no such variable"
            );
        });
    }

    #[test]
    fn namespace_eval_body_set_is_a_namespace_var() {
        // `set x` inside `namespace eval` (a non-proc context) creates a ns var,
        // not a global.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"namespace eval b { set v 10 }"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::b::v"), Code::Ok);
            assert_eq!(i.result_bytes(), b"10");
            assert_eq!(i.eval_str(b"set v"), Code::Error); // not a global
            assert_eq!(i.eval_str(b"unset ::b::v"), Code::Ok);
        });
    }

    #[test]
    fn array_element_via_set_and_subst() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set a(k) hello"), Code::Ok);
            assert_eq!(i.eval_str(b"set out $a(k)"), Code::Ok);
            assert_eq!(i.result_bytes(), b"hello");
        });
    }

    #[test]
    fn expand_marker_splits_arguments() {
        // A recording builtin proves {*} produced the right argv.
        leak_free(|i| {
            fn record(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
                let joined: Vec<Vec<u8>> = argv[1..].iter().map(|&o| obj_bytes(o)).collect();
                interp.set_result_bytes(&joined.join(&b'|'));
                Code::Ok
            }
            i.register_builtin(b"record", record);
            i.eval_str(b"set lst {a b c}");
            assert_eq!(i.eval_str(b"record {*}$lst tail"), Code::Ok);
            assert_eq!(i.result_bytes(), b"a|b|c|tail");
        });
    }

    #[test]
    fn return_sets_code() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"return done"), Code::Return);
            assert_eq!(i.result_bytes(), b"done");
        });
    }

    #[test]
    fn multi_command_script() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set a 1; set b 2\nset c $a$b"), Code::Ok);
            assert_eq!(i.result_bytes(), b"12");
        });
    }

    #[test]
    fn direct_dispatch_resets_the_prior_result_at_the_central_boundary() {
        leak_free(|i| {
            i.register_builtin(b"resultless", resultless_builtin);
            assert_eq!(i.eval_str(b"set stale prior"), Code::Ok);
            assert_eq!(i.result_bytes(), b"prior");

            let command = new_string(b"resultless");
            // `dispatch` borrows argv whose owners retain each object.
            unsafe { obj::incr_ref_count(command) };
            assert_eq!(i.dispatch(&[command]), Code::Ok);
            assert_eq!(i.result_bytes(), b"");
            unsafe { obj::decr_ref_count(command) };
        });
    }

    #[test]
    fn command_substitution_propagates_non_error_codes() {
        // A non-OK code other than `Error` (here `[return]`) propagates out of
        // `[...]` rather than being treated as an ordinary value (C Tcl). The
        // path is uniform (`code != Ok → Err(code)`), so this also covers
        // `break`/`continue` once those commands land.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set x [return foo]"), Code::Return);
            assert_eq!(i.result_bytes(), b"foo");
        });
    }

    #[test]
    fn scalar_read_of_array_reports_variable_is_array() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set a(k) v"), Code::Ok);
            assert_eq!(i.eval_str(b"set a"), Code::Error);
            assert_eq!(i.result_bytes(), b"can't read \"a\": variable is array");
        });
    }

    #[test]
    fn expand_split_error_names_the_right_failure() {
        // `{*}` over a value whose list form has an unmatched quote reports the
        // quote failure, not a hardcoded brace message.
        leak_free(|i| {
            assert_eq!(i.eval_str(b"set s {\"abc}"), Code::Ok); // s = "abc
            assert_eq!(i.eval_str(b"list {*}$s"), Code::Error);
            assert_eq!(i.result_bytes(), b"unmatched open quote in list");
        });
    }

    /// Selecting the release selects the *numeral grammar* the whole runtime
    /// reads with, because every numeral goes through one facility
    /// (`tcl_syntax::number`) whose ambient dialect `set_runtime_version`
    /// installs. Tcl 9.0 defines `KILL_OCTAL` in `tclStrToD.c`, so a bare
    /// leading zero is decimal there (`0755` == 755) while 8.4/8.6 read it as
    /// octal (`0755` == 493); `0b`/`0o` only exist from 8.5 and `0d` from 9.0.
    /// Exercised through `expr`, which reads operands with
    /// `ParseFlags::default()` — i.e. exactly the ambient this installs.
    #[cfg(have_tommath)]
    #[test]
    fn expr_numerals_follow_the_release_selected_number_grammar() {
        use tcl_dialect::TclVersion;

        // TP: octal-by-leading-zero holds up to 8.6 …
        for version in [TclVersion::V8_4, TclVersion::V8_6] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(ok(i, b"expr {0755}"), b"493", "{version:?}");
                assert_eq!(ok(i, b"expr {010 + 1}"), b"9", "{version:?}");
                // TN: without a leading zero the release cannot matter.
                assert_eq!(ok(i, b"expr {755}"), b"755", "{version:?}");
                // A leading-zero run before `.`/`e` stays a decimal float in
                // every release (C backtracks out of its octal state).
                assert_eq!(ok(i, b"expr {07.5}"), b"7.5", "{version:?}");
            });
        }

        // FN: 9.0 must not keep reading it as octal — the direction of this
        // change is easy to invert, so pin both sides.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(ok(i, b"expr {0755}"), b"755");
            assert_eq!(ok(i, b"expr {010 + 1}"), b"11");
            assert_eq!(ok(i, b"expr {755}"), b"755");
            assert_eq!(ok(i, b"expr {07.5}"), b"7.5");
        });

        // FP: a prefix its release does not have is not a numeral at all, so
        // the word is a bareword rather than a silently-different number.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"expr {0o17}"), Code::Error);
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(ok(i, b"expr {0o17}"), b"15");
            assert_eq!(i.eval_str(b"expr {1_0}"), Code::Error);
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(ok(i, b"expr {0o17}"), b"15");
            assert_eq!(ok(i, b"expr {1_0}"), b"10");
        });
    }

    /// Selecting the release selects the *lexing grammar* scripts parse
    /// under and the builtin command surface: under an 8.4 pin `{*}` does
    /// not expand and the first-close `${…}`
    /// rule applies, and `lassign` (8.5+) resolves to `invalid command
    /// name` — while a user-defined proc of the same name stays callable
    /// (the compat-polyfill pattern).
    #[test]
    fn grammar_and_command_surface_follow_the_selected_release() {
        use tcl_dialect::TclVersion;

        // The `{*}` expansion grammar (TIP 157, 8.5+).
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(ok(i, b"llength [list {*}{a b}]"), b"2");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            // No expansion under 8.4 (TIP 157 is 8.5+), so `{*}{a b}` is a
            // braced word `{*}` with `{a b}` welded onto its close-brace —
            // which C rejects. Measured on tclsh8.4.20: `llength [list
            // {*}{a b}]` reports `extra characters after close-brace`, where
            // 8.5.19/8.6.16/9.0.4/9.1b0 all answer `2`. The boundary owner's
            // `welded_after_close` enforces this: a braced word directly
            // followed by another brace-delimited word is rejected rather
            // than merged into one word.
            assert_eq!(i.eval_str(b"llength [list {*}{a b}]"), Code::Error);
            assert_eq!(i.result_bytes(), b"extra characters after close-brace");
        });

        // The `${…}` delimiting rule: 8.x stops at the first `}`
        // (its `Tcl_ParseVarName` counts no braces), 9.x nests. Verified
        // against tclsh8.4.20 / tclsh9.0.4.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"set \"a{b\" 5"), Code::Ok);
            assert_eq!(i.eval_str(b"set \"a{b}c\" 9"), Code::Ok);
            assert_eq!(ok(i, b"set r ${a{b}c}"), b"5c}");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"set \"a{b\" 5"), Code::Ok);
            assert_eq!(i.eval_str(b"set \"a{b}c\" 9"), Code::Ok);
            assert_eq!(ok(i, b"set r ${a{b}c}"), b"9");
        });

        // The builtin surface: lassign is 8.5+, lpop is 9.0+.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"lassign {a b} x"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lassign\"");
            assert_eq!(ok(i, b"llength [info commands lassign]"), b"0");
            // The polyfill pattern: a user proc wins over the hidden builtin.
            assert_eq!(
                i.eval_str(b"proc lassign {l args} { return polyfill }"),
                Code::Ok
            );
            assert_eq!(ok(i, b"lassign {a b} x"), b"polyfill");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(ok(i, b"lassign {a b} x"), b"b");
            assert_eq!(i.eval_str(b"set l {a b c}"), Code::Ok);
            assert_eq!(i.eval_str(b"lpop l"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lpop\"");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"set l {a b c}"), Code::Ok);
            assert_eq!(ok(i, b"lpop l"), b"c");
        });
    }

    /// The availability gate is a property of the **final resolved
    /// builtin**, not of the spelling the caller wrote. Without that, the
    /// two resolve-then-`invoke` shapes — the alias trampoline and the
    /// `namespace import` redirect — could reach the builtin through a
    /// second, ungated resolution and make an 8.4-hidden `lassign` callable
    /// as `interp alias {} la {} lassign; la {a b} x y`.
    ///
    /// Error identity is oracled against real tclsh 8.6.16 / 9.0.4:
    /// `interp alias {} la {} nosuchcmd; la a b` reports `invalid command
    /// name "nosuchcmd"` — the *target* name, not the alias — so a
    /// release-hidden target reports the same way a deleted one does.
    #[test]
    fn the_release_command_surface_gates_alias_and_import_dispatch() {
        use tcl_dialect::TclVersion;

        // The reviewer's reproducer: an 8.4 alias to the 8.5+ `lassign`.
        // (Creating the alias still succeeds — real Tcl binds alias targets
        // lazily, so an alias to a nonexistent command is legal.)
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"interp alias {} la {} lassign"), Code::Ok);
            assert_eq!(i.eval_str(b"la {a b} x y"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lassign\"");
            // …and nothing was assigned through the alias.
            assert_eq!(i.eval_str(b"set x"), Code::Error);
            // An alias *chain* is gated at the final builtin too, not merely
            // at the first hop.
            assert_eq!(i.eval_str(b"interp alias {} lb {} la"), Code::Ok);
            assert_eq!(i.eval_str(b"lb {a b} x y"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lassign\"");
        });
        // The same alias is a working `lassign` on a release that carries it.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"interp alias {} la {} lassign"), Code::Ok);
            assert_eq!(ok(i, b"la {a b} x y; list $x $y"), b"a b");
        });

        // The `namespace import` redirect.  A leading `::` with no separator
        // before the command (`::lassign`) must retain its absolute-global
        // meaning while resolving the import source (the public `namespace
        // qualifiers` result intentionally returns an empty string here).
        // First pin the exact issue reproducer, then explicitly export the
        // builtin so the redirect and release-hidden dispatch halves remain
        // observable in the same test.
        const IMPORT: &[u8] = b"namespace eval n {namespace import ::lassign}";
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(IMPORT), Code::Ok);
            // This reproducer succeeds without an explicit export.  Global
            // builtins are not exported by default, so this
            // records no alias; the important contract is that it does not
            // resolve the absolute root as the destination namespace.
            assert_eq!(i.eval_str(b"namespace export lassign"), Code::Ok);
            assert_eq!(i.eval_str(IMPORT), Code::Ok);
            assert_eq!(ok(i, b"n::lassign {a b} x y; list $x $y"), b"a b");
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"n::lassign {a b} x y"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"::lassign\"");
        });

        // Direct dispatch is unchanged by moving the gate into the shared
        // resolver — both the hidden and the carried release.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"lassign {a b} x y"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lassign\"");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(ok(i, b"lassign {a b} x y; list $x $y"), b"a b");
        });
    }

    /// An import keeps the final builtin's registry identity when that source
    /// moves into the hidden table. Repinning the runtime surface must gate the
    /// visible import, while an explicit `invokehidden` remains the privileged
    /// path that deliberately bypasses ordinary command visibility.
    #[test]
    fn an_imported_hidden_builtin_keeps_its_release_gate() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(
                i.eval_str(
                    b"namespace export lpop
                      namespace eval n {namespace import ::lpop}
                      set l {a b c}
                      interp hide {} lpop hp
                      n::lpop l",
                ),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"c");

            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(i.eval_str(b"n::lpop l"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"::hp\"");
            assert_eq!(ok(i, b"set l"), b"a b");

            assert_eq!(i.eval_str(b"interp invokehidden {} hp l"), Code::Ok);
            assert_eq!(i.result_bytes(), b"b");

            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"interp expose {} hp lz"), Code::Ok);
            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(i.eval_str(b"lz l"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lz\"");
            assert_eq!(ok(i, b"info commands lz"), b"");
            i.set_runtime_version(TclVersion::V9_0);
        });
    }

    /// The same gate on the two *non*-dispatch shapes that would hand a
    /// release-hidden builtin back ungated: `rename`, which would rebind it
    /// under a name the registry has no spec for, and `interp hide`, which
    /// would park it where `interp invokehidden` reaches it.
    ///
    /// `rename`'s refusal is oracled against tclsh 8.6.16 / 9.0.4:
    /// `rename nosuchcmd zz` → `can't rename "nosuchcmd": command doesn't
    /// exist`; an empty destination uses `can't delete`. Hiding a command that
    /// does not exist raises `unknown command`, matching Tcl_HideCommand and
    /// avoiding a swallowed typo in a security-sensitive path.
    #[test]
    fn the_release_command_surface_gates_rename_and_hide() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(i.eval_str(b"rename lassign lz"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't rename \"lassign\": command doesn't exist"
            );
            assert_eq!(i.eval_str(b"lz {a b} x y"), Code::Error);
            assert_eq!(i.result_bytes(), b"invalid command name \"lz\"");

            assert_eq!(i.eval_str(b"interp hide {} lassign"), Code::Error);
            assert_eq!(i.result_bytes(), b"unknown command \"lassign\"");
            assert_eq!(
                i.eval_str(b"interp invokehidden {} lassign {a b} x y"),
                Code::Error
            );
            assert_eq!(i.result_bytes(), b"invalid hidden command name \"lassign\"");
            assert_eq!(i.eval_str(b"interp hide {} lassign"), Code::Error);
            assert_eq!(i.result_bytes(), b"unknown command \"lassign\"");
        });
        // Both stay ordinary operations on a release that carries `lassign`.
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"rename lassign lz"), Code::Ok);
            assert_eq!(ok(i, b"lz {a b} x y; list $x $y"), b"a b");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(i.eval_str(b"interp hide {} lassign"), Code::Ok);
            assert_eq!(
                ok(i, b"interp invokehidden {} lassign {a b} x y; list $x $y"),
                b"a b"
            );
        });
    }

    /// A fresh interpreter installs *its own* grammar rather than inheriting
    /// whatever an earlier interpreter left in the thread-ambient slot — the
    /// unchanged-version short-circuit in `set_runtime_version` would otherwise
    /// leave a default-release interp reading numerals as 8.6.
    #[cfg(have_tommath)]
    #[test]
    fn a_fresh_interp_reinstalls_the_number_grammar_after_an_8_6_interp() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(ok(i, b"expr {0755}"), b"493");
        });
        // Same thread, ambient left at 8.6 by the interp above.
        leak_free(|i| {
            assert_eq!(i.runtime_version(), DEFAULT_RUNTIME_VERSION);
            assert_eq!(ok(i, b"expr {0755}"), b"755");
            // …and re-pinning the release it already reports still installs it.
            i.set_runtime_version(DEFAULT_RUNTIME_VERSION);
            assert_eq!(ok(i, b"expr {0755}"), b"755");
        });
    }

    /// `return -code` / `try on` read their integer through the same one
    /// facility, so the spellings they accept track the emulated release
    /// (C reads it with `Tcl_GetIntFromObj`, whose grammar is the release's).
    /// The ambient is thread-local, so each dialect is installed explicitly
    /// here rather than inherited from another test.
    #[test]
    fn completion_code_integers_follow_the_release_selected_number_grammar() {
        use tcl_syntax::number::{set_runtime_syntax, NumberSyntax};

        // Release-independent: decimal, hex, the full signed *and* unsigned
        // 32-bit window, and its reduction to an `int`.
        for syntax in [
            NumberSyntax::Tcl84,
            NumberSyntax::Tcl85,
            NumberSyntax::Tcl90,
        ] {
            set_runtime_syntax(syntax);
            assert_eq!(parse_completion_int(b"42"), Some(42), "{syntax:?}");
            assert_eq!(parse_completion_int(b"+42"), Some(42), "{syntax:?}");
            assert_eq!(parse_completion_int(b"-7"), Some(-7), "{syntax:?}");
            assert_eq!(parse_completion_int(b" 7 "), Some(7), "{syntax:?}");
            assert_eq!(parse_completion_int(b"0x1f"), Some(31), "{syntax:?}");
            assert_eq!(
                parse_completion_int(b"-2147483648"),
                Some(i32::MIN),
                "{syntax:?}"
            );
            // The unsigned half is reachable and wraps to an `int`.
            assert_eq!(parse_completion_int(b"0xFFFFFFFF"), Some(-1), "{syntax:?}");
            assert_eq!(
                parse_completion_int(b"2147483648"),
                Some(i32::MIN),
                "{syntax:?}"
            );
            // Outside the window, a bare prefix, junk, a float, and a magnitude
            // past a wide are all rejected.
            assert_eq!(parse_completion_int(b"4294967296"), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b"-2147483649"), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b"0x"), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b""), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b"abc"), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b"1.5"), None, "{syntax:?}");
            assert_eq!(parse_completion_int(b"12x"), None, "{syntax:?}");
            assert_eq!(
                parse_completion_int(b"99999999999999999999"),
                None,
                "{syntax:?}"
            );
            // One sign only — the facility consumes it, so `--5` is not 5.
            assert_eq!(parse_completion_int(b"--5"), None, "{syntax:?}");
        }

        // Octal-by-leading-zero up to 8.6, decimal from 9.0.
        for syntax in [NumberSyntax::Tcl84, NumberSyntax::Tcl85] {
            set_runtime_syntax(syntax);
            assert_eq!(parse_completion_int(b"010"), Some(8), "{syntax:?}");
            assert_eq!(parse_completion_int(b"-010"), Some(-8), "{syntax:?}");
            // An invalid octal digit stops the scan, so the whole word is not a
            // number (C's "bad octal" report).
            assert_eq!(parse_completion_int(b"08"), None, "{syntax:?}");
        }
        set_runtime_syntax(NumberSyntax::Tcl90);
        assert_eq!(parse_completion_int(b"010"), Some(10));
        assert_eq!(parse_completion_int(b"-010"), Some(-10));
        assert_eq!(parse_completion_int(b"08"), Some(8));

        // `0o`/`0b` arrive in 8.5, `0d` and `_` separators in 9.0 — an
        // unavailable prefix is not a prefix, so the word is not an integer.
        set_runtime_syntax(NumberSyntax::Tcl84);
        assert_eq!(parse_completion_int(b"0o17"), None);
        assert_eq!(parse_completion_int(b"0b101"), None);
        assert_eq!(parse_completion_int(b"0d99"), None);
        assert_eq!(parse_completion_int(b"1_0"), None);
        set_runtime_syntax(NumberSyntax::Tcl85);
        assert_eq!(parse_completion_int(b"0o17"), Some(15));
        assert_eq!(parse_completion_int(b"0b101"), Some(5));
        assert_eq!(parse_completion_int(b"0d99"), None);
        assert_eq!(parse_completion_int(b"1_0"), None);
        set_runtime_syntax(NumberSyntax::Tcl90);
        assert_eq!(parse_completion_int(b"0o17"), Some(15));
        assert_eq!(parse_completion_int(b"0b101"), Some(5));
        assert_eq!(parse_completion_int(b"0d99"), Some(99));
        assert_eq!(parse_completion_int(b"1_0"), Some(10));
    }

    /// The same release gate reached through the script surface: `return -level
    /// 0 -code 010` completes with code 8 up to 8.6 and 10 from 9.0.
    #[test]
    fn return_code_word_reads_its_integer_in_the_emulated_release() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_6);
            assert_eq!(ok(i, b"catch {return -level 0 -code 010}"), b"8");
        });
        leak_free(|i| {
            i.set_runtime_version(TclVersion::V9_0);
            assert_eq!(ok(i, b"catch {return -level 0 -code 010}"), b"10");
        });
    }
    /// An empty operand (and a whitespace-only or sign-only one) must report a
    /// Tcl error on **every** release rather than abort the process. Regression:
    /// the shared parser's octal-by-leading-zero branch read its first byte
    /// unguarded, so with a pre-9.0 grammar installed — which is exactly what
    /// `set_runtime_version` now does — `expr {$empty + 1}` panicked in
    /// `tcl_syntax::number::parse` instead of failing the expression.
    #[cfg(have_tommath)]
    #[test]
    fn an_empty_numeral_errors_instead_of_panicking_on_every_release() {
        use tcl_dialect::TclVersion;

        for version in [TclVersion::V8_4, TclVersion::V8_6, TclVersion::V9_0] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(
                    i.eval_str(b"set x {}; expr {$x + 1}"),
                    Code::Error,
                    "{version:?}"
                );
                assert_eq!(
                    i.eval_str(b"set x { }; expr {$x + 1}"),
                    Code::Error,
                    "{version:?}"
                );
                assert_eq!(
                    i.eval_str(b"set x -; expr {$x + 1}"),
                    Code::Error,
                    "{version:?}"
                );
            });
        }
    }

    /// Every command `interp create -safe` hides, per release, measured on
    /// the reference interpreters with
    /// `interp create -safe s; lsort [interp hidden s]` — top-level command
    /// names only. The `tcl:file:*` / `tcl:zipfs:*` / `tcl:clock:*` entries a
    /// real 8.6+ interpreter also lists are C's internal rewrite names for
    /// the *unsafe subcommands* of an ensemble, not commands a script can
    /// name; this runtime does not model ensembles that way.
    ///
    /// Patch levels measured: 8.4.20, 8.5.19, 8.6.14, 9.0.4, 9.1b0.
    #[cfg(all(test, have_tommath))]
    const MEASURED_SAFE_HIDDEN: &[(tcl_dialect::TclVersion, &[&str])] = &[
        (
            tcl_dialect::TclVersion::V8_4,
            &[
                "cd",
                "encoding",
                "exec",
                "exit",
                "fconfigure",
                "file",
                "glob",
                "load",
                "open",
                "pwd",
                "socket",
                "source",
            ],
        ),
        // 8.5 adds `unload` (TIP 100); 8.6 is the same set.
        (
            tcl_dialect::TclVersion::V8_5,
            &[
                "cd",
                "encoding",
                "exec",
                "exit",
                "fconfigure",
                "file",
                "glob",
                "load",
                "open",
                "pwd",
                "socket",
                "source",
                "unload",
            ],
        ),
        (
            tcl_dialect::TclVersion::V8_6,
            &[
                "cd",
                "encoding",
                "exec",
                "exit",
                "fconfigure",
                "file",
                "glob",
                "load",
                "open",
                "pwd",
                "socket",
                "source",
                "unload",
            ],
        ),
        // 9.0 adds `zipfs`.
        (
            tcl_dialect::TclVersion::V9_0,
            &[
                "cd",
                "encoding",
                "exec",
                "exit",
                "fconfigure",
                "file",
                "glob",
                "load",
                "open",
                "pwd",
                "socket",
                "source",
                "unload",
                "zipfs",
            ],
        ),
        // 9.1 additionally lists `clock` — an artefact of the safe base
        // hiding the C `clock` and immediately re-providing a safe one, not
        // an unsafety fact, so it is deliberately absent from the registry
        // trait (`clock format 0 -gmt 1` works inside a 9.1 safe child).
        (
            tcl_dialect::TclVersion::V9_1,
            &[
                "cd",
                "clock",
                "encoding",
                "exec",
                "exit",
                "fconfigure",
                "file",
                "glob",
                "load",
                "open",
                "pwd",
                "socket",
                "source",
                "unload",
                "zipfs",
            ],
        ),
    ];

    /// The hidden set under each pinned release is exactly the measured
    /// tclsh set, narrowed to the commands this runtime carries — `make_safe`
    /// reads that set from the registry's `Traits::SAFE_INTERP_HIDDEN` query
    /// rather than a hand-kept name list.
    ///
    /// The narrowing *is* the per-release mechanism, not a fudge: `unload`
    /// (8.5+) and `zipfs` (9.0+) are release-gated commands, so "hide what
    /// the trait names, if this interpreter carries it" reproduces the
    /// differences between the rows with no second availability rule. Any
    /// residue is asserted to be genuinely absent from `info commands`, so
    /// implementing one of them forces this test to be revisited.
    #[cfg(have_tommath)]
    #[test]
    fn safe_interp_hidden_set_matches_the_measured_tclsh_sets() {
        for &(version, measured) in MEASURED_SAFE_HIDDEN {
            leak_free(|i| {
                i.set_runtime_version(version);
                // `clock` is implemented and stays *visible*, which is what a
                // real 9.1 safe child does behaviourally; only its appearance
                // in `interp hidden` differs.
                let carried: Vec<&str> = measured
                    .iter()
                    .copied()
                    .filter(|name| {
                        *name != "clock" && {
                            let script = format!("llength [info commands {name}]");
                            ok(i, script.as_bytes()) == b"1"
                        }
                    })
                    .collect();
                assert_eq!(i.eval_str(b"set s [interp create -safe]"), Code::Ok);
                let hidden = ok(i, b"lsort [$s hidden]");
                let hidden = String::from_utf8_lossy(&hidden);
                // The unsafe members of ensembles are `cmd_ensemble`'s test.
                let actual: Vec<&str> = hidden
                    .split_whitespace()
                    .filter(|name| !name.starts_with("tcl:"))
                    .collect();
                assert_eq!(actual, carried, "{version:?} hidden set");
                i.eval_str(b"interp delete $s");
            });
        }
    }

    /// TP: `clock` stays callable inside a safe child on every release —
    /// measured on tclsh 8.6.14, 9.0.4 and 9.1b0, where
    /// `s eval {clock format 0 -gmt 1}` succeeds even though 9.1 lists
    /// `clock` in `interp hidden`.
    #[cfg(have_tommath)]
    #[test]
    fn clock_remains_callable_in_a_safe_child() {
        for &(version, _) in MEASURED_SAFE_HIDDEN {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(i.eval_str(b"set s [interp create -safe]"), Code::Ok);
                assert_eq!(
                    ok(i, b"$s eval {clock format 0 -gmt 1 -format %Y}"),
                    b"1970",
                    "{version:?}"
                );
                i.eval_str(b"interp delete $s");
            });
        }
    }

    /// The core packages a bare interpreter pre-provides follow the pinned
    /// release, so `package require Tcl 8.5` fails under a 9.x pin exactly as
    /// `tclsh9.0` fails it, rather than succeeding the way it would if both
    /// engines hardcoded `9.0.4`/`Tcl`+`tcl` regardless of the pin.
    ///
    /// Measured (`package provide <name>` in a fresh `tclsh`):
    /// 8.4.20 → `Tcl` = `8.4`, no `tcl`; 8.5.19 → `Tcl` = `8.5.19`;
    /// 8.6.14 → `Tcl` = `8.6.14`, `TclOO` = `1.1.0`; 9.0.4 and 9.1b0 → all
    /// four names, at the patch level / `1.3.1`.
    #[cfg(have_tommath)]
    #[test]
    fn core_package_provides_follow_the_pinned_release() {
        use tcl_dialect::TclVersion;

        for version in TclVersion::ALL {
            leak_free(|i| {
                i.set_runtime_version(version);
                for core in version.core_provided_packages() {
                    let script = format!("package provide {}", core.name);
                    assert_eq!(
                        ok(i, script.as_bytes()),
                        core.version.as_bytes(),
                        "{version:?} provides {}",
                        core.name
                    );
                }
                // FN guard: a name this release does not pre-provide answers
                // with the empty string, not a stale earlier pin's version.
                if version < TclVersion::V9_0 {
                    assert_eq!(ok(i, b"package provide tcl"), b"", "{version:?}");
                }
                if version < TclVersion::V8_6 {
                    assert_eq!(ok(i, b"package provide TclOO"), b"", "{version:?}");
                }
                // `package require Tcl 8.5` means [8.5, 9) — satisfied on
                // 8.5/8.6, a version conflict on 8.4 and on every 9.x.
                let wanted = matches!(version, TclVersion::V8_5 | TclVersion::V8_6);
                assert_eq!(
                    i.eval_str(b"package require Tcl 8.5") == Code::Ok,
                    wanted,
                    "{version:?}: package require Tcl 8.5"
                );
            });
        }
    }

    /// `::tcl::build-info` reports the pinned release's build identity, and
    /// splits its fields the way C does — `patchlevel` up to the `+`,
    /// `version` up to the second `.`. Measured: `tclsh9.0` answers
    /// `9.0.4` / `9.0`, and `tclsh9.1` answers `9.1.0` / `9.1`.
    #[cfg(have_tommath)]
    #[test]
    fn build_info_follows_the_pinned_release() {
        use tcl_dialect::TclVersion;

        for (version, patchlevel, short) in [
            (TclVersion::V9_0, &b"9.0.5"[..], &b"9.0"[..]),
            (TclVersion::V9_1, &b"9.1.0"[..], &b"9.1"[..]),
        ] {
            leak_free(|i| {
                i.set_runtime_version(version);
                assert_eq!(ok(i, b"::tcl::build-info patchlevel"), patchlevel);
                assert_eq!(ok(i, b"::tcl::build-info version"), short);
                // An unset build flag reports 0 rather than erroring.
                assert_eq!(ok(i, b"::tcl::build-info memdebug"), b"0");
            });
        }
    }

    /// `set_dialect_profile` is the profile form of `pin_context`: the context a
    /// profile names, resolved through the ingress, pins the same profile, the
    /// same release and the same identity.
    #[test]
    fn the_profile_form_of_a_pin_is_the_context_the_profile_names() {
        for profile in tcl_dialect::DialectProfile::all().iter().chain([
            tcl_dialect::DialectProfile::plain_tcl(),
            tcl_dialect::DialectProfile::tk(),
        ]) {
            let mut by_profile = Interp::new();
            by_profile.set_dialect_profile(profile);
            let mut by_context = Interp::new();
            by_context
                .pin_context(&tcl_registry::model::runtime_context_for_profile(profile))
                .unwrap_or_else(|error| panic!("{}: {error}", profile.name));

            assert!(
                std::ptr::eq(by_context.dialect_profile(), by_profile.dialect_profile()),
                "{}",
                profile.name
            );
            assert_eq!(by_context.runtime_version(), by_profile.runtime_version());
            assert_eq!(by_context.runtime_context(), by_profile.runtime_context());
            assert_eq!(by_context.held_identity(), by_profile.held_identity());
        }
    }

    /// The runtime states the identity of the world it is pinned to: the
    /// context's fields, this build's ABI, intrinsic table and embedded library,
    /// and no pack facts.
    #[test]
    fn an_interp_states_the_identity_of_the_world_it_is_pinned_to() {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile");
        let mut interp = Interp::new();
        interp.set_dialect_profile(profile);
        let expected = tcl_registry::model::runtime_context_for_profile(profile)
            .identity(&[], tcl_registry::intrinsic_table_hash());
        assert_eq!(interp.held_identity(), expected);
        assert_eq!(expected.environment, "tcl8.6");
        assert_eq!(expected.release, "8.6");
        assert_eq!(
            expected.abi_version,
            tcl_runtime_api::codegen_abi::CODEGEN_ABI_VERSION
        );
        assert!(expected.packs.is_empty());

        interp.set_dialect_profile(tcl_dialect::DialectProfile::plain_tcl());
        assert_eq!(interp.held_identity().environment, "tcl");
    }

    /// A context the ingress does not agree with is an error and leaves the pin
    /// as it was; an overlay nothing has installed is one of them, and is never
    /// the un-overlaid generation under another name.
    #[test]
    fn a_context_the_ingress_refuses_leaves_the_pin_unchanged() {
        use tcl_registry::model::PinError;

        const OVERLAY: u64 = 0x0C0_1704;
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile");
        let context = tcl_registry::model::runtime_context_for_profile(profile);
        let mut interp = Interp::new();
        interp
            .pin_context(&context)
            .expect("the profile's own context");

        let mut unknown = context.clone();
        unknown.environment = "no-such-environment".to_owned();
        let mut wrong_build = context.clone();
        wrong_build.build = tcl_dialect::model::BuildProfileId::JimFull;
        let mut missing_overlay = context.clone();
        missing_overlay.overlay_generation = OVERLAY;
        for (what, refused) in [
            ("unknown", unknown),
            ("build", wrong_build),
            ("overlay", missing_overlay.clone()),
        ] {
            assert!(interp.pin_context(&refused).is_err(), "{what}");
            assert!(std::ptr::eq(interp.dialect_profile(), profile), "{what}");
            assert_eq!(interp.runtime_context(), context, "{what}");
        }
        assert!(matches!(
            interp.pin_context(&missing_overlay),
            Err(PinError::OverlayMiss(miss)) if miss.overlay == OVERLAY
        ));

        tcl_registry::registry_for_profile_with_overlay(profile, OVERLAY, |_| {});
        interp
            .pin_context(&missing_overlay)
            .expect("installed, so it pins");
        assert_eq!(interp.runtime_context().overlay_generation, OVERLAY);
        assert!(std::ptr::eq(interp.dialect_profile(), profile));
    }
}
