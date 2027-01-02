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

//! Family-B runtime contract — the state-mutation protocol shared across Tcl
//! runtimes.
//!
//! The emitter↔runtime contract is a *state-mutation protocol*, not a
//! value-passing interface: the runtime is a reified, mutable store (namespace
//! tree, frame stack, variable tables, traces, command table) that compiled or
//! interpreted code reaches into. This crate is the published contract for that
//! store — the completion type, opaque handles, the `CompileService` injection
//! point, and a set of small **role traits** generic over an associated
//! `Value`. It deliberately contains no implementations; a runtime such as the
//! bytecode VM (`tcl-vm`) satisfies it over its own value/storage model.
//!
//! See `docs/design/runtime/family-b-routing.md` §1.

// The value-less vocabulary (the completion `Code`, the generic `Completion<V>`,
// and the opaque arena handles) lives in the dependency-free `tcl-core-types`
// leaf crate. This crate's own only dependency is that leaf — the concrete
// bytecode artifact is kept out of [`CompileService`] (an associated `Module`
// type) precisely so a shared command-core crate (`tcl-cmd-core`) can depend on
// these role traits without pulling in `tcl-bytecode`. Re-exported here so
// existing `tcl_runtime_api::{Code, Completion, NsId, …}` consumers are unaffected.
pub use tcl_core_types::{
    Code, CommandId, CommandSlot, Completion, FrameId, GLOBAL_FRAME, NsId, OoId, ROOT_NS, VarId,
};

/// Shared structured identities and one-way static display projections.
pub mod command_identity;

/// Standard Tcl return-option construction policy.
pub mod completion_options;

/// Shared TIP 348 structured error-stack state and validation.
pub mod error_stack;

/// An owned, byte-preserving script completion for host and embedding
/// boundaries.
///
/// `result` is the Tcl result (the error message for [`Code::Error`]) and
/// `options` is its return-options dict, both projected as their exact Tcl
/// string-representation bytes. Runtime engines must construct this before a
/// host adapter chooses any text encoding; a terminal, JavaScript bridge, or
/// other explicitly textual consumer may decode the byte fields afterwards.
pub type ScriptCompletion = Completion<Vec<u8>>;

/// A command-level variable removal rejected by the store.
///
/// Storage-only consumers use [`VarStore::unset`] when they have already
/// performed the Tcl command's policy checks. Command implementations use
/// [`VarStore::unset_command`] so runtimes preserve structured failures such
/// as Tcl 9's immutable-variable rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarUnsetError {
    /// The resolved variable cell is a Tcl 9 `const`.
    IsConstant,
}

/// Why a call-frame link exists.
///
/// Tcl's `info consts` excludes ordinary `global`/`upvar`/`variable` aliases,
/// but includes the automatic instance-variable projections installed for a
/// `TclOO` method when their target is constant. Keeping this on the binding
/// makes that distinction available to every runtime without teaching the
/// shared `info` command core about `TclOO` command names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameLinkOrigin {
    /// An ordinary Tcl variable alias.
    #[default]
    Ordinary,
    /// An automatic `TclOO` method-frame instance-variable projection, in a
    /// method whose compiled body has **no** local slot for the name.
    TclOoInstance,
    /// The same projection, in a method whose body *did* compile a local slot
    /// for the name — because it references it (`$pub`, `info exists pub`).
    ///
    /// The link behaves identically; the distinction exists only for
    /// enumeration. C lists a projection the body never mentions and stops
    /// listing one it reads, so `info consts` reports [`Self::TclOoInstance`]
    /// and not this (#2173). A *dynamic* read (`set $n`) compiles no slot and
    /// therefore stays the plain variant.
    TclOoInstanceCompiled,
}

/// One array name located for the duration of an `array` ensemble operation.
///
/// Tcl's `LocateArray` resolves the spelling once before firing an `array`
/// trace. Enumeration continues against that exact cell even when the callback
/// retargets an `upvar` alias; runtimes without stable variable identities use
/// the name-addressed form until they acquire that capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayTarget {
    frame: FrameId,
    name: String,
    cell: Option<VarId>,
}

/// Result of one trace-aware element read performed for `array get`.
///
/// The command snapshots keys from [`ArrayTarget`] but reads each candidate
/// through the source spelling. A callback can therefore make the element
/// disappear without invalidating the walk, or destroy/retype the captured
/// array, which is a command error. Keeping that distinction in the runtime
/// contract prevents the shared command core from guessing storage identity.
#[derive(Debug, Clone)]
pub enum ArrayElementRead<V> {
    /// The selected element still has a value after its read traces. Pointer
    /// runtimes return this with one transient ownership hold already acquired;
    /// the shared command core releases it after list materialisation.
    Value(V),
    /// The element is absent, or its read trace errored. Tcl skips it while the
    /// captured base remains an array; the runtime retains any swallowed trace
    /// completion in its interpreter error state.
    Missing(ArrayReadMiss),
    /// A read trace failed and invalidated the captured base in the same
    /// callback. Unlike an ordinary trace miss, Tcl propagates the callback's
    /// contextual variable-read error rather than replacing it with a generic
    /// array invalidation diagnostic.
    TraceError(ArrayReadFailure),
    /// The array cell captured for the operation is no longer an array.
    ArrayInvalidated(ArrayInvalidation),
}

/// A variable-read trace failure which an `array get` candidate must
/// propagate because that same callback invalidated the captured array.
///
/// The message is already the variable subsystem's contextual `can't read
/// "a(k)": reason` result. The remaining fields preserve the callback's
/// accumulated error trace across the shared command/runtime boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayReadFailure {
    message: String,
    code: Vec<u8>,
    info: Option<Vec<u8>>,
    line: Option<i64>,
}

impl ArrayReadFailure {
    /// Construct a hard traced-read failure.
    #[must_use]
    pub fn new(
        message: impl Into<String>,
        code: Vec<u8>,
        info: Option<Vec<u8>>,
        line: Option<i64>,
    ) -> Self {
        Self {
            message: message.into(),
            code,
            info,
            line,
        }
    }

    /// Consume the failure into its command-error parts.
    #[must_use]
    pub fn into_parts(self) -> (String, Vec<u8>, Option<Vec<u8>>, Option<i64>) {
        (self.message, self.code, self.info, self.line)
    }
}

/// Completion metadata retained when `array get` swallows one candidate's
/// failed variable read.
///
/// Tcl exposes the variable subsystem's read classification on the surrounding
/// successful completion (`TCL READ VARNAME`, or `TCL LOOKUP VARNAME name`
/// when an operation trace retargeted the source alias away from an array). A
/// callback error also contributes its accumulated trace and source line; a
/// callback that merely removes the element contributes no error trace and
/// does not publish the error globals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayReadMiss {
    code: Vec<u8>,
    info: Option<Vec<u8>>,
    line: Option<i64>,
}

impl Default for ArrayReadMiss {
    fn default() -> Self {
        Self::missing()
    }
}

impl ArrayReadMiss {
    /// A read that found no value after otherwise-successful callbacks.
    #[must_use]
    pub fn missing() -> Self {
        Self {
            code: b"TCL READ VARNAME".to_vec(),
            info: None,
            line: None,
        }
    }

    /// A source-spelling lookup that no longer resolves to an array.
    #[must_use]
    pub fn lookup(error_code: Vec<u8>) -> Self {
        Self {
            code: error_code,
            info: None,
            line: None,
        }
    }

    /// A read whose trace callback errored before `array get` swallowed it.
    #[must_use]
    pub fn trace_error(error_info: Option<Vec<u8>>, error_line: i64) -> Self {
        Self {
            code: b"TCL READ VARNAME".to_vec(),
            info: error_info,
            line: Some(error_line),
        }
    }

    /// Merge a later candidate miss into this operation's retained metadata.
    ///
    /// Tcl exposes the most recent read classification, but an ordinary later
    /// miss has no callback trace of its own and must not erase the earlier
    /// callback's `errorInfo` or source line.
    #[must_use]
    pub fn followed_by(self, later: Self) -> Self {
        Self {
            code: later.code,
            info: later.info.or(self.info),
            line: later.line.or(self.line),
        }
    }
}

/// Why a captured array can no longer supply a candidate element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayInvalidation {
    /// The captured variable is now undefined.
    Unset,
    /// The captured variable is now a defined non-array.
    Retyped,
}

impl ArrayTarget {
    /// Construct a name-addressed target.
    #[must_use]
    pub fn named(frame: FrameId, name: impl Into<String>) -> Self {
        Self {
            frame,
            name: name.into(),
            cell: None,
        }
    }

    /// Construct a target backed by one stable variable cell.
    #[must_use]
    pub fn cell(frame: FrameId, name: impl Into<String>, cell: VarId) -> Self {
        Self {
            frame,
            name: name.into(),
            cell: Some(cell),
        }
    }

    /// The frame in which the source spelling was resolved.
    #[must_use]
    pub const fn frame(&self) -> FrameId {
        self.frame
    }

    /// The source spelling used for paths that Tcl deliberately re-resolves.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The stable reached cell, when the runtime provides one.
    #[must_use]
    pub const fn cell_id(&self) -> Option<VarId> {
        self.cell
    }
}

/// A compiler assumption about one runtime command binding.
///
/// `resolution_namespace` is the unrooted constructed namespace key at the
/// source binding site; `name` is the spelling whose live resolution must be
/// checked there (and may be an alias); `identity` is the registry command
/// implementation the specialised operation was compiled for. Keeping all
/// three parts makes aliases and inlined cross-namespace bodies first-class
/// without teaching a runtime which source names happen to compile specially.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct CommandBindingIdentity {
    /// Constructed namespace key in which the source binding resolved.
    ///
    /// This uses the runtime ABI's unrooted representation: `""` is global,
    /// `"n"` is `::n`, and every byte of a literal-colon namespace segment is
    /// otherwise preserved.
    pub resolution_namespace: String,
    /// Source binding to resolve in [`Self::resolution_namespace`].
    pub name: String,
    /// Stable registry identity expected at that binding.
    pub identity: String,
    /// The literal subcommand word the operation was compiled for, where the
    /// identity is an ensemble. The rest of its map can then change without
    /// touching the operation. `None` relies on the whole map.
    #[serde(default)]
    pub member: Option<Box<str>>,
}

impl CommandBindingIdentity {
    /// Construct a binding requirement in the global namespace.
    #[must_use]
    pub fn new(name: impl Into<String>, identity: impl Into<String>) -> Self {
        Self {
            resolution_namespace: String::new(),
            name: name.into(),
            identity: identity.into(),
            member: None,
        }
    }

    /// Construct a binding requirement in an unrooted constructed namespace.
    #[must_use]
    pub fn in_namespace(
        resolution_namespace: impl Into<String>,
        name: impl Into<String>,
        identity: impl Into<String>,
    ) -> Self {
        Self {
            resolution_namespace: resolution_namespace.into(),
            name: name.into(),
            identity: identity.into(),
            member: None,
        }
    }

    /// The same requirement for one literal subcommand word of an ensemble.
    #[must_use]
    pub fn with_member(mut self, member: Option<&str>) -> Self {
        self.member = member.map(Into::into);
        self
    }

    /// Construct a binding requirement from the compiler's rooted constructed
    /// namespace representation.
    ///
    /// Exactly one global-root marker is removed. This must not use written
    /// Tcl name canonicalisation: an unrooted key may itself begin with colons
    /// because they can be literal namespace-segment bytes.
    #[must_use]
    pub fn in_rooted_namespace(
        resolution_namespace: &str,
        name: impl Into<String>,
        identity: impl Into<String>,
    ) -> Self {
        Self::in_namespace(
            resolution_namespace
                .strip_prefix("::")
                .unwrap_or(resolution_namespace),
            name,
            identity,
        )
    }
}

#[cfg(test)]
mod command_binding_tests {
    use super::CommandBindingIdentity;

    #[test]
    fn rooted_constructed_namespace_loses_exactly_one_root_marker() {
        assert_eq!(
            CommandBindingIdentity::in_rooted_namespace("::n", "expr", "expr").resolution_namespace,
            "n",
        );
        assert_eq!(
            CommandBindingIdentity::in_rooted_namespace(":::", "expr", "expr").resolution_namespace,
            ":",
            "a literal-colon namespace segment must not be canonicalised as Tcl source",
        );
    }
}

/// A compiler assumption about one exact user-procedure binding.
///
/// Unlike [`CommandBindingIdentity`], this is not a registry implementation:
/// `resolution_namespace` and `invocation_name` identify the source binding
/// whose call the compiler erased, while `name` is the canonical rooted
/// constructed command key selected there. `parameters` and `body` identify
/// the source definition copied into the caller. A runtime may execute that
/// caller only while the source binding still resolves to that exact command
/// key and it still holds an equivalent user procedure.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct ProcedureBindingIdentity {
    /// Constructed namespace key in which the source invocation resolved.
    ///
    /// This uses the runtime ABI's unrooted representation: `""` is global,
    /// `"n"` is `::n`, and literal namespace-segment bytes are preserved.
    pub resolution_namespace: String,
    /// Source invocation to resolve in [`Self::resolution_namespace`].
    pub invocation_name: String,
    /// Canonical rooted constructed procedure name (for example `::ns::p`).
    pub name: String,
    /// Raw formal-parameter list value, including defaults.
    pub parameters: String,
    /// Raw procedure body value copied by the inliner.
    pub body: String,
}

impl ProcedureBindingIdentity {
    /// Construct an exact user-procedure binding requirement in the global
    /// namespace.
    #[must_use]
    pub fn new(
        invocation_name: impl Into<String>,
        name: impl Into<String>,
        parameters: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self::in_namespace("", invocation_name, name, parameters, body)
    }

    /// Construct an exact user-procedure binding requirement in an unrooted
    /// constructed namespace.
    #[must_use]
    pub fn in_namespace(
        resolution_namespace: impl Into<String>,
        invocation_name: impl Into<String>,
        name: impl Into<String>,
        parameters: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            resolution_namespace: resolution_namespace.into(),
            invocation_name: invocation_name.into(),
            name: name.into(),
            parameters: parameters.into(),
            body: body.into(),
        }
    }

    /// Construct a requirement from the compiler's rooted constructed
    /// namespace representation.
    ///
    /// Exactly one global-root marker is removed. Written Tcl name
    /// canonicalisation must not be applied to a constructed namespace key.
    #[must_use]
    pub fn in_rooted_namespace(
        resolution_namespace: &str,
        invocation_name: impl Into<String>,
        name: impl Into<String>,
        parameters: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self::in_namespace(
            resolution_namespace
                .strip_prefix("::")
                .unwrap_or(resolution_namespace),
            invocation_name,
            name,
            parameters,
            body,
        )
    }
}

#[cfg(test)]
mod procedure_binding_tests {
    use super::ProcedureBindingIdentity;

    #[test]
    fn rooted_constructed_namespace_loses_exactly_one_root_marker() {
        let binding =
            ProcedureBindingIdentity::in_rooted_namespace("::n", "p", "::n::p", "", "return ok");
        assert_eq!(binding.resolution_namespace, "n");
        assert_eq!(binding.invocation_name, "p");
        assert_eq!(binding.name, "::n::p");

        assert_eq!(
            ProcedureBindingIdentity::in_rooted_namespace(":::", "p", ":::::p", "", "return ok",)
                .resolution_namespace,
            ":",
            "a literal-colon namespace segment must not be canonicalised as Tcl source",
        );
    }
}

/// Target-neutral compiler/runtime code-generation ABI descriptors and wasm32
/// transport layout constants.
pub mod codegen_abi;

/// Runtime-issued guards for speculative compiler fast paths.
pub mod guard;

/// What a runtime reports it backs, by command name.
mod backing;
pub use backing::{BackingReport, RegisteredBacking};

/// What a specialised site claims about the spec-pack facts it rests on.
mod site_claim;
pub use site_claim::{BackingKind, PackFactStamp, SiteClaim};

/// What an artefact says about the world it was compiled for, and the
/// runtime's counterpart to compare it against.
pub mod manifest;
pub use manifest::{
    ArtefactIdentityManifest, ManifestDecodeError, ManifestField, Rung, RungSet, RuntimeContext,
};

// -- Compile service (the EVAL_STK / dynamic-code injection point) --

/// A compilation failure surfaced by [`CompileService`].
#[derive(Debug, Clone)]
pub struct CompileError(pub String);

/// The source-level context required to compile a Tcl procedure body.
///
/// Procedure bodies are not scripts: unqualified variables live in a local
/// variable table seeded by the formal parameter names, `return` terminates a
/// procedure activation, and command resolution starts in the procedure's
/// namespace. Keeping this target typed prevents a runtime compiler from
/// accidentally compiling a body through the top-level script entry point.
#[derive(Debug, Clone, Copy)]
pub struct ProcedureCompileTarget<'a> {
    /// Body source, with offsets relative to the body itself.
    pub source: &'a str,
    /// Formal parameter names in declaration order (defaults are a runtime
    /// binding concern and do not affect bytecode generation).
    pub parameters: &'a [String],
    /// Canonical unrooted constructed namespace key in which the procedure
    /// body resolves commands. The empty string denotes the global namespace;
    /// this is an identity, not a written Tcl name, so a literal `:` segment is
    /// retained verbatim.
    pub namespace: &'a str,
}

/// A runtime script together with the namespace in which its command words
/// resolve.
///
/// Dynamic `eval`/command-substitution bodies are script frames, not procedure
/// frames, but their compiler provenance still needs the exact constructed
/// namespace. Keeping this target typed prevents a compiler from silently
/// stamping global binding assumptions onto a namespaced evaluation.
#[derive(Debug, Clone, Copy)]
pub struct ScriptCompileTarget<'a> {
    /// Script source, with offsets relative to this string.
    pub source: &'a str,
    /// Canonical unrooted constructed namespace key. Empty denotes global.
    pub namespace: &'a str,
    /// How the emulated release evaluates the script's own commands.
    pub evaluation: CommandEvaluation,
    /// When the procedures the script defines are compiled.
    pub procedures: ProcedureCompilation,
}

/// When the procedures a script defines are compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcedureCompilation {
    /// With the script, whose module then holds them all.
    #[default]
    WithScript,
    /// The caller compiles a procedure at its first call, as C does, so the
    /// service may leave out any of them. What such a body does is unknown to
    /// the rest of the script.
    AtFirstCall,
}

/// Original host file behind a runtime `source` invocation.
#[derive(Clone, Copy)]
pub struct FileCompileInput<'a> {
    /// Original path passed to the filesystem host.
    pub path: &'a str,
    /// Raw bytes before the runtime's selected source encoding was applied.
    pub bytes: &'a [u8],
}

/// How the emulated release evaluates a command.
///
/// `tclsh` compiles every body a command evaluates, every script `source`
/// reads and every command its stdin feeds it, but evaluates the commands of
/// the script file it is given as `Tcl_EvalEx` does, one at a time without
/// compiling them. A release whose compiler reads a literal word apart from
/// its command (8.6's `TclIndexEncode`) reads such a command's words as the
/// command does.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum CommandEvaluation {
    /// Compiled.
    #[default]
    Compiled,
    /// Parsed and invoked without compiling it.
    Direct,
}

/// Whether the emulated release binds a command when it compiles the
/// enclosing script (its `compileProc` emits the command inline) or looks it
/// up when the command runs. Observable only in a release whose running
/// bytecode keeps the commands it compiled
/// (`TclVersion::revalidates_running_bytecode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ReleaseBinding {
    /// Looked up each time the command runs.
    Invoked,
    /// Compiled inline wherever it appears.
    Compiled,
    /// Compiled inline only in a procedure body, whose local variable table
    /// its `compileProc` needs; looked up elsewhere.
    CompiledInProcedure,
    /// Compiled inline only in a procedure body and outside the script body
    /// of a `catch` compiled into it (8.4's `return`).
    CompiledInProcedureOutsideCatch,
}

/// What a release's compile of a unit can see where a command stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct UnitKind {
    /// The unit is a procedure body.
    pub in_procedure: bool,
    /// The command stands in the script body of a `catch` the release
    /// compiled into the unit.
    pub in_catch_body: bool,
}

impl ReleaseBinding {
    /// Whether the command is bound at compile time where a unit of `kind`
    /// holds it.
    #[must_use]
    pub fn binds(self, kind: UnitKind) -> bool {
        match self {
            Self::Invoked => false,
            Self::Compiled => true,
            Self::CompiledInProcedure => kind.in_procedure,
            Self::CompiledInProcedureOutsideCatch => kind.in_procedure && !kind.in_catch_body,
        }
    }

    /// The binding that holds where both `self` and `other` hold. Each
    /// binding holds wherever the next one in `Invoked`,
    /// `CompiledInProcedureOutsideCatch`, `CompiledInProcedure`, `Compiled`
    /// does.
    #[must_use]
    pub fn meet(self, other: Self) -> Self {
        let rank = |binding: Self| match binding {
            Self::Invoked => 0,
            Self::CompiledInProcedureOutsideCatch => 1,
            Self::CompiledInProcedure => 2,
            Self::Compiled => 3,
        };
        if rank(self) <= rank(other) {
            self
        } else {
            other
        }
    }
}

/// Command-dispatch form requested for a procedure-body compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcedureDispatch {
    /// Registry-specialised bytecode guarded by its command-binding summary.
    Optimised,
    /// Ordinary runtime dispatch for every command.
    Plain,
}

/// Compiler-owned command-at-a-time parse plan for a runtime script.
///
/// Tcl parses scripts one command at a time.  A malformed command therefore
/// does not prevent earlier complete commands from running; after that prefix
/// completes normally, the malformed tail raises its parse error without
/// performing substitutions.  The compiler owns the lexer grammar needed to
/// find that boundary, while runtimes own execution, so this small value is
/// the seam between them.
#[derive(Debug, Clone)]
pub struct ScriptCommandPlan {
    /// Byte length of the complete-command prefix.  This is always a UTF-8
    /// boundary in the supplied source.
    pub complete_prefix_len: usize,
    /// How many complete commands that prefix holds.
    ///
    /// Not derivable from `complete_prefix_len`: the prefix of a script whose
    /// *first* command is malformed still spans any leading whitespace and
    /// comments, so a nonzero length can carry **no** command at all.  A
    /// runtime distinguishing "ran nothing" from "ran something" must test
    /// this rather than the byte length.
    pub complete_prefix_commands: usize,
    /// Parse error raised if the complete prefix finishes normally.
    pub fatal_tail: Option<FatalTail>,
}

/// The parse error a [`ScriptCommandPlan`]'s malformed tail raises, with the
/// context C logs the `while executing` frame from.
///
/// The message alone is not enough: C's `TclCompileScript` reports a parse
/// failure through `Tcl_LogCommandInfo`, so the frame naming the offending
/// command is part of the error's `-errorinfo`, exactly as it is for an
/// ordinary runtime error in the same position (#2172).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatalTail {
    /// The Tcl parse message (`missing "`, `missing close-brace`, …).
    pub message: String,
    /// Source text of the malformed command, as C quotes it.
    ///
    /// C slices `source[commandStart ..= parsePtr->term]` — through the
    /// character that opened the unterminated construct, **not** to the end
    /// of the source. Truncation to 150 bytes is the logger's job, not this
    /// value's.
    pub command_text: String,
    /// One-based line of the malformed command's first byte, for the
    /// enclosing `(procedure …)` / `("eval" body line N)` frames.
    pub line: u32,
    /// The `while compiling` frames of a script the release refused to
    /// compile whole ([`CompileFailure`]), which run nothing at all and
    /// replace the `while executing` frame `command_text` would log.
    pub compile_info: Option<String>,
    /// The `-errorcode` the error carries, where it carries one.
    pub error_code: Option<String>,
}

/// A failed command as a `while executing` frame quotes it
/// (`Tcl_LogCommandInfo`): 150 bytes at most, and `...` for the rest.
#[must_use]
pub fn logged_command_text(text: &str) -> std::borrow::Cow<'_, str> {
    const LIMIT: usize = 150;
    if text.len() <= LIMIT {
        return text.into();
    }
    format!("{}...", &text[..text.floor_char_boundary(LIMIT)]).into()
}

/// What a release that compiles a script whole compiles at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompileUnit {
    /// A procedure body, compiled when the procedure is first called.
    ProcedureBody,
    /// A script a command evaluates, or a chunk of commands `tclsh` reads
    /// from its stdin, compiled whole.
    Script,
}

/// Why a release that compiles a script whole refused it: the error, the
/// `-errorinfo` frames after the message (a `while compiling` frame per
/// script the failure is nested in, and the context line each compile
/// procedure adds), and the line of the failing command in the script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileFailure {
    /// The error message.
    pub message: String,
    /// The `-errorinfo` text that follows the message.
    pub error_info: String,
    /// One-based line of the outermost failing command (C's
    /// `iPtr->errorLine`).
    pub line: u32,
    /// The `-errorcode` the error carries, where it carries one (a numeral
    /// 8.4's expression parser cannot read).
    pub error_code: Option<String>,
}

impl FatalTail {
    /// A tail carrying only its message, for a caller with no source context.
    ///
    /// The frame is omitted rather than guessed: an empty quoted command is a
    /// visible wrong answer, where a plausible one would not be.
    #[must_use]
    pub fn message_only(message: String) -> Self {
        Self {
            message,
            command_text: String::new(),
            line: 0,
            compile_info: None,
            error_code: None,
        }
    }

    /// The tail a refused compile raises before anything runs.
    #[must_use]
    pub fn compile_failure(failure: CompileFailure) -> Self {
        Self {
            message: failure.message,
            command_text: String::new(),
            line: failure.line,
            compile_info: Some(failure.error_info),
            error_code: failure.error_code,
        }
    }
}

impl ScriptCommandPlan {
    /// A clean script whose whole source is executable.
    ///
    /// `commands` is left unset (`usize::MAX` would be a lie and zero would
    /// claim nothing runs), so this constructor takes it explicitly where the
    /// count is known; [`Self::complete`] is for the no-cut case, where the
    /// distinction the count exists for cannot arise.
    #[must_use]
    pub fn complete(source_len: usize) -> Self {
        Self {
            complete_prefix_len: source_len,
            // No cut, so every command in the source is in the prefix. The
            // exact count is not needed: callers consult it only to tell an
            // empty prefix from a non-empty one before a fatal tail, and
            // there is no fatal tail here.
            complete_prefix_commands: usize::from(source_len > 0),
            fatal_tail: None,
        }
    }
}

/// Compiles a Tcl source string to a runtime-executable module at runtime.
///
/// `eval`/`uplevel`/dynamic command names compile a string while the program
/// runs, so a VM that supports them needs a compiler available during
/// execution. Injecting it as a trait keeps the VM crate lean and
/// compiler-optional: the embedder wires a real (`tcl-compiler`-backed)
/// implementation; a program that never hits `eval` can use a stub. Mirrors C
/// Tcl always carrying its bytecode compiler.
///
/// The produced module is an associated type (e.g. the VM sets it to
/// `tcl_bytecode::ModuleAsm`) so this contract crate stays free of any concrete
/// bytecode dependency — see the crate-level note.
pub trait CompileService {
    /// The runtime-executable artifact produced (the bytecode VM's `ModuleAsm`).
    type Module;

    /// Compile `src` to a [`Module`](Self::Module), or report why it could not.
    fn compile(&self, src: &str) -> Result<Self::Module, CompileError>;

    /// Compile `src` for the dialect profile currently selected by the
    /// interpreter. A VM may change profile after it has cached dynamic
    /// bodies, so reusing a compiler constructed for an older registry/grammar
    /// is not sound: an unavailable command could already have been lowered to
    /// bytecode and bypass normal command dispatch.
    ///
    /// Profile-aware services must override this and select the profile's
    /// registry, lexer grammar, and expression dialect for this invocation.
    /// A fixed-profile compiler is permitted only for the permissive fallback;
    /// named-profile dynamic compilation is rejected rather than silently
    /// stamping older bytecode as current.
    fn compile_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        if profile.is_fallback() {
            self.compile(src)
        } else {
            Err(CompileError(format!(
                "CompileService does not support dialect profile {}",
                profile.name
            )))
        }
    }

    /// Compile a runtime script in its exact command-resolution namespace.
    ///
    /// The root-namespace default preserves existing compiler services. A
    /// non-root target fails closed because delegating to
    /// [`Self::compile_for_profile`] would attach incorrect global binding
    /// provenance to namespaced bytecode.
    fn compile_script_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        if target.namespace.is_empty() {
            self.compile_for_profile(target.source, profile)
        } else {
            Err(CompileError(
                "CompileService does not support namespaced script compilation".to_string(),
            ))
        }
    }

    /// Compile a sourced file. Consumers may use the host file identity to
    /// select a persistent cache. The default retains ordinary compilation.
    fn compile_file_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        file: FileCompileInput<'_>,
        profile: &'static tcl_dialect::DialectProfile,
        plain: bool,
    ) -> Result<Self::Module, CompileError> {
        let _ = file;
        if plain {
            self.compile_plain_script_for_profile(target, profile)
        } else {
            self.compile_script_for_profile(target, profile)
        }
    }

    /// Recover a previously compiled, complete sourced script. Callers must
    /// still verify the returned module against their active runtime.
    fn restore_file_for_profile(
        &self,
        _target: ScriptCompileTarget<'_>,
        _file: FileCompileInput<'_>,
        _profile: &'static tcl_dialect::DialectProfile,
        _plain: bool,
    ) -> Option<Self::Module> {
        None
    }

    /// Compile `src` with every registry-driven inline/structured lowering
    /// hook suppressed: every command compiles to a plain dispatch, so
    /// execution traces — including `enterstep`/`leavestep` step traces —
    /// observe it (C Tcl's `DONT_COMPILE_CMDS_INLINE`, `tclTrace.c`; a step
    /// trace forces the traced proc "out of bytecode" so no inner command,
    /// including `set`/`incr`/`if`/`while`, is invisible to the trace).
    ///
    /// Used to recompile a proc's (or any dynamically-evaluated script's)
    /// body once a step-capable execution trace targets it, and reverted the
    /// same way once the last such trace is removed — the VM never leaves a
    /// proc permanently de-optimised. The default fails closed: a compiler
    /// service must explicitly implement plain dispatch before the runtime can
    /// safely recover from command mutation or expose step-visible execution.
    fn compile_traced(&self, src: &str) -> Result<Self::Module, CompileError> {
        let _ = src;
        Err(CompileError(
            "CompileService does not support plain command dispatch".to_string(),
        ))
    }

    /// Profile-aware counterpart of [`Self::compile_traced`]. See
    /// [`Self::compile_for_profile`] for why dynamic recompilation must select
    /// the VM's current profile rather than a compiler's construction-time
    /// profile. The default follows the same fixed-profile rejection rule.
    fn compile_traced_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        if profile.is_fallback() {
            self.compile_traced(src)
        } else {
            Err(CompileError(format!(
                "CompileService does not support dialect profile {}",
                profile.name
            )))
        }
    }

    /// Compile `src` with command invocations preserved as ordinary runtime
    /// dispatches for `profile`.
    ///
    /// This is the semantic name for the de-optimised form shared by two
    /// runtime conditions: step-capable execution traces must observe every
    /// command, and a command-table mutation may have replaced a builtin that
    /// an optimised unit would otherwise bypass. Both require exactly the
    /// same compiler contract, so the runtime selects one path rather than
    /// maintaining parallel trace and mutation compilers.
    ///
    /// The existing trace-aware method remains the implementation seam for
    /// compile services that already override it. Its default is deliberately
    /// fail-closed: an optimising compiler must explicitly provide this
    /// capability before the runtime may use it for invalidation recovery.
    fn compile_plain_dispatch_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.compile_traced_for_profile(src, profile)
    }

    /// Plain-dispatch counterpart of [`Self::compile_script_for_profile`].
    /// The same fail-closed namespace rule applies even though the returned
    /// artifact must have no specialised command dependencies: structured
    /// body lowering and nested definitions still consume the script context.
    fn compile_plain_script_for_profile(
        &self,
        target: ScriptCompileTarget<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        if target.namespace.is_empty() {
            self.compile_plain_dispatch_for_profile(target.source, profile)
        } else {
            Err(CompileError(
                "CompileService does not support namespaced plain script compilation".to_string(),
            ))
        }
    }

    /// Locate the complete-command prefix and optional fatal parse tail of a
    /// runtime script under `profile`'s exact lexer grammar.
    ///
    /// The default preserves compatibility with compile services that do not
    /// expose their parser: the later whole-script compile remains their error
    /// boundary. Compiler-backed services should override this so `catch` and
    /// `try` can execute a valid prefix before observing a malformed tail.
    fn script_command_plan_for_profile(
        &self,
        src: &str,
        _profile: &'static tcl_dialect::DialectProfile,
    ) -> ScriptCommandPlan {
        ScriptCommandPlan::complete(src.len())
    }

    /// Why a release that compiles a script whole
    /// (`TclVersion::compile_errors_fail_scripts`) refuses `src`, compiled as
    /// `unit`; `None` when it compiles. The default knows of no refusal.
    fn compile_failure_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
        unit: CompileUnit,
    ) -> Option<CompileFailure> {
        let _ = (src, profile, unit);
        None
    }

    /// Compile a procedure body for an exact dialect profile and dispatch
    /// mode. The default deliberately fails closed: silently delegating to
    /// [`Self::compile_for_profile`] would create script-context bytecode with
    /// no parameter LVT and incorrect `return`/local-variable semantics.
    fn compile_procedure_for_profile(
        &self,
        target: ProcedureCompileTarget<'_>,
        profile: &'static tcl_dialect::DialectProfile,
        dispatch: ProcedureDispatch,
    ) -> Result<Self::Module, CompileError> {
        let _ = (target, profile, dispatch);
        Err(CompileError(
            "CompileService does not support procedure-body compilation".to_string(),
        ))
    }
}

/// The storage capability for executable compiler artifacts. Implementations
/// authenticate local compiler output before returning it and treat every
/// storage failure as a miss. The runtime still performs normal admission
/// and resolves session-specific handles after decoding.
pub trait ExecutableArtifactStore: Send + Sync {
    /// Whether this compile runs within the owner's enabled cache scope.
    fn enabled(&self) -> bool {
        true
    }

    /// Fetch one executable artifact in this source and trust scope.
    fn restore(&self, key: u128) -> Option<Vec<u8>>;

    /// Submit encoding and storage, with the time spent compiling in milliseconds.
    fn queue(
        &self,
        key: u128,
        rebuild_ms: u64,
        encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>,
    );
}

// -- Family-B role traits --
//
// Small, composable traits over an associated `Value`, each mirroring a
// `runtime/rust` storage module. A consumer depends only on the subset it
// needs; do not collapse them into one umbrella `Interp` trait. Impls grow
// over time; the trait surface is the contract.

/// Variable storage: scalars, arrays, and `upvar`/`global`/`variable` links,
/// addressed by call frame. Corresponds to `frame.rs`'s `Var`/`VarTable`.
pub trait VarStore {
    /// The runtime's value type.
    type Value;

    /// Read a scalar variable in `frame`, following links.
    fn get(&self, frame: FrameId, name: &str) -> Option<Self::Value>;
    /// Write a scalar variable in `frame` (firing write traces).
    fn set(&mut self, frame: FrameId, name: &str, value: Self::Value);
    /// Remove a variable in `frame`; returns whether it existed.
    fn unset(&mut self, frame: FrameId, name: &str) -> bool;
    /// Remove a variable as a Tcl command operation, preserving policy errors.
    ///
    /// An absent variable is not an error and returns `Ok(false)`. The default
    /// keeps storage implementations source-compatible; runtimes with
    /// immutable bindings override it to reject them before mutation.
    fn unset_command(&mut self, frame: FrameId, name: &str) -> Result<bool, VarUnsetError> {
        Ok(self.unset(frame, name))
    }
    /// Whether removing `name`, resolved from `frame`, is refused because
    /// the engine confines stores to the running procedure's own frame and
    /// the variable lives outside it — asked by a command before it removes
    /// anything. An engine that confines nothing refuses nothing.
    fn unset_confined(&self, frame: FrameId, name: &str) -> bool {
        let _ = (frame, name);
        false
    }
    /// Whether a variable exists in `frame`.
    fn exists(&self, frame: FrameId, name: &str) -> bool;

    // Array-element access. The `name` is the array *base* and `key` the element,
    // already split from `base(key)` — runtimes differ on whether the by-name
    // accessors parse `a(k)`, so element ops are explicit. Implementations must
    // preserve this pair through storage resolution: recomposing `base(key)` and
    // parsing it again is ambiguous when the base itself contains `(`. Mirror
    // the scalar ops.

    /// Read array element `name(key)` in `frame`, following links.
    fn get_elem(&self, frame: FrameId, name: &str, key: &str) -> Option<Self::Value>;
    /// Write array element `name(key)` in `frame` (firing write traces).
    fn set_elem(&mut self, frame: FrameId, name: &str, key: &str, value: Self::Value);
    /// Remove array element `name(key)`; returns whether it existed.
    fn unset_elem(&mut self, frame: FrameId, name: &str, key: &str) -> bool;
    /// Whether array element `name(key)` exists.
    fn exists_elem(&self, frame: FrameId, name: &str, key: &str) -> bool;

    /// The element keys of array `name` in `frame`, in the runtime's storage
    /// order, or `None` if `name` is not an array (a scalar, or unset). An array
    /// with no elements yields `Some(vec![])` — the existence signal `array
    /// exists`/`info exists` need. This is the **enumeration** surface the
    /// otherwise-deliberately-listing-free state traits expose for the `array`
    /// family (`names`/`get`/`size`/`exists`/`unset`).
    fn array_keys(&self, frame: FrameId, name: &str) -> Option<Vec<String>>;

    /// Locate an array spelling before its operation trace fires. The default
    /// remains name-addressed; a stable-cell runtime overrides this and the
    /// `*_at` methods below so callbacks cannot steer enumeration elsewhere.
    fn array_target(&self, frame: FrameId, name: &str) -> ArrayTarget {
        ArrayTarget::named(frame, name)
    }

    /// Enumerate the cell captured by [`array_target`](Self::array_target).
    fn array_keys_at(&self, target: &ArrayTarget) -> Option<Vec<String>> {
        self.array_keys(target.frame(), target.name())
    }

    /// Physical element-table keys captured for an active array search.
    /// Unlike [`array_keys_at`](Self::array_keys_at), this includes attached
    /// undefined cells created by traces or links: Tcl's hash iterator sees
    /// those entries and skips them only when each candidate is reached.
    fn array_search_keys_at(&self, target: &ArrayTarget) -> Option<Vec<String>> {
        self.array_keys_at(target)
    }

    /// Whether one candidate in the captured array currently has a value,
    /// without firing its read trace.
    fn array_elem_exists_at(&self, target: &ArrayTarget, key: &str) -> bool {
        self.exists_elem(target.frame(), target.name(), key)
    }

    /// Structural revision of the captured array cell, when the runtime can
    /// distinguish invalidation of an active Tcl array search. The value
    /// changes on Tcl-level key insertion/removal or an explicit element
    /// unset; defining or replacing an attached element does not invalidate
    /// the search, nor does garbage-collecting an undefined trace shell.
    fn array_revision_at(&self, _target: &ArrayTarget) -> Option<u64> {
        None
    }

    /// Remove an element from the cell captured by
    /// [`array_target`](Self::array_target).
    fn unset_elem_at(&mut self, target: &ArrayTarget, key: &str) -> bool {
        self.unset_elem(target.frame(), target.name(), key)
    }

    /// Read one `array get` candidate through variable-read traces.
    ///
    /// The default preserves storage-only implementations. Tcl runtimes
    /// override this to pin the live element before callbacks, retain a
    /// swallowed callback error in interpreter metadata, and distinguish a
    /// missing element from destruction of `target`.
    fn array_read_elem_at(
        &mut self,
        target: &ArrayTarget,
        key: &str,
    ) -> ArrayElementRead<Self::Value> {
        let value = self.get_elem(target.frame(), target.name(), key);
        if self.array_keys_at(target).is_none() {
            let invalidation = if self.exists(target.frame(), target.name()) {
                ArrayInvalidation::Retyped
            } else {
                ArrayInvalidation::Unset
            };
            ArrayElementRead::ArrayInvalidated(invalidation)
        } else {
            value.map_or_else(
                || ArrayElementRead::Missing(ArrayReadMiss::missing()),
                ArrayElementRead::Value,
            )
        }
    }
}

/// The call-frame stack: proc-call frames and the `uplevel` active-level dance.
/// Mirrors `runtime/rust`'s `frame.rs` `FrameStack` (`framePtr`/`varFramePtr`).
pub trait Frames {
    /// Push a new call frame whose namespace context is `ns`; returns its id.
    fn push(&mut self, ns: NsId) -> FrameId;
    /// Pop the current call frame.
    fn pop(&mut self);
    /// The current (top) frame.
    fn current(&self) -> FrameId;
    /// Install a link (`upvar`/`global`/`variable`) in `here` to `target`'s
    /// variable `target_name`.
    fn link(&mut self, here: FrameId, target: FrameId, local: &str, target_name: &str);

    // -- active-frame variable enumeration (backs the *frame-local* half of `info
    // vars`/`info locals`, the namespace-free counterpart to `Namespaces::vars_in`).

    /// Whether the active frame is a **procedure** activation (vs the global or a
    /// `namespace eval` frame) — `info vars` lists the frame's own variables in a
    /// proc, the current namespace's variables otherwise (C's `InfoVarsCmd`).
    fn in_proc(&self) -> bool;
    /// The variable names of the **active** frame. Genuine locals (scalars,
    /// arrays) are always included; `upvar`/`global`/`variable` **links** are
    /// included iff `include_links` — `info vars` lists links (by their local
    /// alias), `info locals` does not.
    fn var_names(&self, include_links: bool) -> Vec<String>;

    /// The active frame's `info consts` bindings: direct constants plus typed
    /// `TclOO` instance projections whose target is constant. Ordinary link
    /// aliases are excluded even though `info constant alias` follows them.
    fn const_names(&self) -> Vec<String>;

    /// [`const_names`](Self::const_names) without a lossy UTF-8 round trip.
    fn const_names_bytes(&self) -> Vec<Vec<u8>> {
        self.const_names()
            .into_iter()
            .map(String::into_bytes)
            .collect()
    }
}

/// The command table and dispatch: builtins, procs, aliases, imports,
/// ensembles, child interps.'s `interp.rs` `Command`.
pub trait Commands {
    /// The runtime's value type.
    type Value;

    /// Dispatch a command by name with its argv, resolving the name in the
    /// current context.
    fn dispatch(&mut self, name: &str, argv: &[Self::Value]) -> Completion<Self::Value>;

    /// Dispatch a command already resolved to a [`CommandId`] (by
    /// [`Namespaces::find_command`]) with its argv — the resolve-then-invoke
    /// pairing (mirrors Tcl's `Tcl_GetCommandFromObj` + `Tcl_NRCallObjProc`). A
    /// stale or fabricated id yields an error completion. This is what makes a
    /// `CommandId` *do* something: resolve once via `find_command`, invoke here.
    fn dispatch_id(&mut self, cmd: CommandId, argv: &[Self::Value]) -> Completion<Self::Value>;
}

/// The namespace tree and name resolution. (Contract surface; not yet
/// implemented.)
pub trait Namespaces {
    /// Resolve `name` (qualified or unqualified) from context `cxt` to the
    /// command it names, following the `cxt → namespace path → root` order. The
    /// returned handle is invoked via [`Commands::dispatch_id`].
    fn find_command(&self, cxt: NsId, name: &str) -> Option<CommandId>;
    /// The current namespace.
    fn current(&self) -> NsId;
    /// The fully-qualified name of namespace `ns` (`"::"` for the global root) —
    /// what `namespace current` reports.
    fn name(&self, ns: NsId) -> String;
    /// The fully-qualified name a [`CommandId`] names (the inverse of
    /// [`find_command`](Self::find_command)), or `None` for a stale/unknown id —
    /// backs `namespace which`.
    fn command_name(&self, cmd: CommandId) -> Option<String>;

    // -- namespace-tree navigation (mirrors C's `Namespace` struct: `nsId`
    // identity, `parentPtr`, `childTable`). A namespace *is* a handle; its
    // FQN/parent/children are queried from it. `name(ns)` (above) is its
    // `fullName`. These back `namespace exists`/`parent`/`children`.

    /// Resolve namespace `name` (qualified or unqualified) from context `cxt` to
    /// its table handle, or `None` if no such namespace table exists. During
    /// namespace teardown Tcl can retain that table for command enumeration
    /// after the public namespace token is dead; consumers requiring a public
    /// token must also consult [`Namespaces::namespace_is_live`].
    fn find_namespace(&self, cxt: NsId, name: &str) -> Option<NsId>;
    /// Whether a namespace table handle still denotes a public namespace token.
    /// Runtimes without a distinct teardown interval use the default.
    fn namespace_is_live(&self, ns: NsId) -> bool {
        let _ = ns;
        true
    }
    /// The handle of `ns`'s parent (`parentPtr`), or `None` for the global root.
    fn parent(&self, ns: NsId) -> Option<NsId>;
    /// The handles of `ns`'s direct child namespaces (`childTable`) in creation
    /// order.
    fn children(&self, ns: NsId) -> Vec<NsId>;
    /// The same live children in the observable `Tcl_FirstHashEntry` order of
    /// Tcl's retained string-key hash table. Adapters that model only a tree may
    /// use the creation-order default; `TclVM` adapters override this with the
    /// shared hash-table owner so resize and deletion history is preserved.
    fn children_hash_order(&self, ns: NsId) -> Vec<NsId> {
        self.children(ns)
    }

    // -- command enumeration (a namespace's `cmdTable`; backs `info commands`/
    // `info procs`). Direct members only — one level, not descendants — returned
    // as **unqualified** tail names. This is the command-listing **enumeration**
    // surface, the namespace analogue of `VarStore::array_keys`.

    /// The unqualified names of commands defined **directly** in `ns`. Mirrors a
    /// walk of `Namespace.cmdTable`; backs `info commands`.
    fn commands_in(&self, ns: NsId) -> Vec<String>;
    /// The namespaces of `ns`'s `namespace path`, in order.
    fn path_of(&self, ns: NsId) -> Vec<NsId>;
    /// The unqualified names of **user procedures** defined directly in `ns` (the
    /// `TclIsProc` subset of [`commands_in`](Self::commands_in)); backs `info procs`.
    fn procs_in(&self, ns: NsId) -> Vec<String>;
    /// The unqualified names of **variables** defined directly in `ns` (a walk of
    /// `Namespace.varTable`); backs `info vars ::ns::*` and `info globals` (the
    /// global namespace's variables). The variable analogue of
    /// [`commands_in`](Self::commands_in).
    fn vars_in(&self, ns: NsId) -> Vec<String>;
    /// The direct `const` bindings in `ns`; link aliases are excluded.
    fn consts_in(&self, ns: NsId) -> Vec<String>;

    // -- resolution accessors the shared `namespace which -variable` / `origin`
    // cores need beyond navigation (`tcl_cmd_core::namespace`).

    /// Does namespace `ns`'s **own** variable table hold an entry named
    /// `simple` (an unqualified name)? This is `Tcl_FindNamespaceVar`'s single
    /// probe: the namespace's `varTable` only — never the call frame, so a
    /// proc local of the same name is invisible here. Backs
    /// [`which_variable`](../tcl_cmd_core/namespace/fn.which_variable.html).
    fn namespace_var_exists(&self, ns: NsId, simple: &str) -> bool;

    /// The command `cmd` was ultimately imported from — C's
    /// `TclGetOriginalCommand`, which is itself the whole walk (`while
    /// (cmdPtr->deleteProc == DeleteImportedCmd) cmdPtr = realCmdPtr`), not a
    /// single hop. `None` when `cmd` is not an imported command.
    ///
    /// The walk stays with the runtime because an import link is a command
    /// *token*, and a runtime whose tokens are name-keyed needs its own
    /// disambiguation (the VM's hidden/visible domains: `interp hide {} a b`
    /// leaves a hidden token `b` whose provenance must not be confused with an
    /// unrelated visible command also called `b`). Backs
    /// [`origin`](../tcl_cmd_core/namespace/fn.origin.html).
    fn command_origin(&self, cmd: CommandId) -> Option<CommandId>;

    // -- byte-valued spellings ------------------------------------------------
    //
    // A Tcl name is a byte string, not text: `set [binary format c 255] 1`
    // names a variable no `&str` can hold without a lossy round trip. The
    // `&str` methods above stay the ergonomic form for the UTF-8-keyed VM,
    // whose own tables cannot hold anything else, while a byte-native runtime
    // overrides these so a name reaches its table verbatim. The defaults
    // preserve today's behaviour exactly (`from_utf8_lossy`), so an
    // implementation that is already UTF-8-keyed need not do anything.

    /// [`find_command`](Self::find_command) over a byte-valued name.
    fn find_command_bytes(&self, cxt: NsId, name: &[u8]) -> Option<CommandId> {
        self.find_command(cxt, &String::from_utf8_lossy(name))
    }

    /// [`find_namespace`](Self::find_namespace) over a byte-valued name.
    fn find_namespace_bytes(&self, cxt: NsId, name: &[u8]) -> Option<NsId> {
        self.find_namespace(cxt, &String::from_utf8_lossy(name))
    }

    /// [`namespace_var_exists`](Self::namespace_var_exists) over a
    /// byte-valued simple name.
    fn namespace_var_exists_bytes(&self, ns: NsId, simple: &[u8]) -> bool {
        self.namespace_var_exists(ns, &String::from_utf8_lossy(simple))
    }

    /// [`name`](Self::name) as the bytes the namespace is actually keyed by.
    fn name_bytes(&self, ns: NsId) -> Vec<u8> {
        self.name(ns).into_bytes()
    }

    /// [`command_name`](Self::command_name) as the bytes the command is
    /// actually keyed by.
    fn command_name_bytes(&self, cmd: CommandId) -> Option<Vec<u8>> {
        self.command_name(cmd).map(String::into_bytes)
    }

    /// [`vars_in`](Self::vars_in) without a lossy UTF-8 round trip.
    fn vars_in_bytes(&self, ns: NsId) -> Vec<Vec<u8>> {
        self.vars_in(ns)
            .into_iter()
            .map(String::into_bytes)
            .collect()
    }

    /// [`consts_in`](Self::consts_in) without a lossy UTF-8 round trip.
    fn consts_in_bytes(&self, ns: NsId) -> Vec<Vec<u8>> {
        self.consts_in(ns)
            .into_iter()
            .map(String::into_bytes)
            .collect()
    }
}

/// Variable traces (read/write/unset). (Contract surface; not yet
/// implemented.)
pub trait Traces {
    /// The runtime's value type.
    type Value;

    /// Fire any traces registered for `var` on operation `op`
    /// (`"read"`/`"write"`/`"unset"`); a trace error aborts the access.
    fn fire(&mut self, var: &str, op: &str) -> Result<(), Self::Value>;
}

/// Runtime introspection backing the `info` family: retained proc bodies, the
/// per-frame argv, and the command-frame stack (`errorInfo`/`info frame`).
/// (Contract surface; not yet implemented.)
pub trait Introspect {
    /// The runtime's value type.
    type Value;

    /// The current call-stack depth (`info level`).
    fn level(&self) -> usize;
    /// The argv of the call at `level` (`info level N`), if retained.
    fn level_argv(&self, level: usize) -> Option<Self::Value>;
}

/// Procedure introspection backing `info body`/`args`/`default`: the retained
/// formal parameters (name + optional default) and source body of a user
/// procedure. Mirrors the `Proc`/`CompiledLocal` chain C's `InfoBodyCmd`/
/// `InfoArgsCmd`/`InfoDefaultCmd` walk.
///
/// The answer is plain owned bytes, **not** the runtime's `Value`: the contract
/// stays value-agnostic, and the byte-oriented runtime avoids minting fresh
/// refcounted result objects inside a `&self` query — the shared `info` core
/// builds the result value from these bytes through `ValueOps`.
pub trait Procs {
    /// The formals + body of the user procedure `name` resolves to (following
    /// `namespace import` redirects, exactly as a call would), or `None` if
    /// `name` is not a user procedure (a builtin, alias, or unknown command).
    fn proc_info(&self, name: &str) -> Option<ProcInfo>;
}

/// A user procedure's introspectable definition — the [`Procs::proc_info`] answer.
#[derive(Debug, Clone)]
pub struct ProcInfo {
    /// The procedure body source (`info body`), byte-exact.
    pub body: Vec<u8>,
    /// The formal parameters, in declaration order (`info args`/`default`).
    pub params: Vec<ProcParam>,
}

/// One formal parameter of a [`ProcInfo`]: a name with an optional default value.
#[derive(Debug, Clone)]
pub struct ProcParam {
    /// The parameter name.
    pub name: Vec<u8>,
    /// The declared default value, if the parameter has one.
    pub default: Option<Vec<u8>>,
}
