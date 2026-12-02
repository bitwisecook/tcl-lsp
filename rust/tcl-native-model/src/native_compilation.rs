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

//! The native compile vocabulary: compilation modes, frames, guards, contexts,
//! failures and compiled-body traversal. A spec holds it and an engine
//! executes it; the selection over specs stays in the registry core.

mod expression_compilation;
pub use expression_compilation::*;

pub use crate::native_compiler_words::NativeCompilationWordShape;

use crate::InvocationDialect;
use tcl_dialect::TclVersion;
use tcl_dialect::model::Family;

/// How the native interpreter evaluates this script object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NativeCompilationMode {
    /// Parse/evaluate commands directly, selecting their targets after argv.
    Direct,
    /// Compile a Tcl script object, retaining native operation selection.
    BytecodeObject,
    /// Entry does not prove either execution protocol.
    #[default]
    Unknown,
}

/// Compilation capability, independently of the script's physical variable frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NativeCompilationFrame {
    /// A procedure compiler owns a local-variable table.
    ProcedureCode,
    /// A script compiler has no procedure local-variable table.
    ScriptCode,
    /// Compilation environment has not been proved.
    #[default]
    Unknown,
}

/// Point at which an interpreter validates the command implementing an opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeCompilationGuard {
    /// C Tcl 8.4 selects hooks against the compilation chunk entry table.
    ChunkEntry,
    /// Later C cores validate the command before this command's argv evaluation.
    BeforeArguments,
}

impl NativeCompilationGuard {
    /// Actual native C command-entry ordering. A profile-only or foreign engine
    /// supplies no guard, and the guard itself authenticates no captured opcode.
    #[must_use]
    pub fn for_native_dialect(dialect: crate::InvocationDialect) -> Option<Self> {
        let tcl_syntax::naming::NativeNameProtocol::C(version) = dialect.native_name_protocol()?
        else {
            return None;
        };
        Some(Self::for_c_version(version))
    }

    /// Original C release's compiler currency boundary, separate from command
    /// identity, metadata selection and any argument execution.
    #[must_use]
    pub const fn for_c_version(version: TclVersion) -> Self {
        match version {
            TclVersion::V8_4 => Self::ChunkEntry,
            _ => Self::BeforeArguments,
        }
    }

    /// Whether this command boundary consumes current compiler/resolver epochs.
    /// Chunk-entry selection remains captured while its operands run; it needs
    /// no newly available epoch from mutations reached during those operands.
    #[must_use]
    pub const fn requires_current_epochs(self) -> bool {
        matches!(self, Self::BeforeArguments)
    }

    /// A retained command must reacquire current source dispatch before its
    /// operands when the actual compiler or namespace resolver epoch changed.
    #[must_use]
    pub const fn revalidate_source(self, captured: (u64, u64), current: (u64, u64)) -> bool {
        self.requires_current_epochs() && (captured.0 != current.0 || captured.1 != current.1)
    }
}

/// Syntax validation boundary of an actual selected Direct script entry.
/// This supplies no command lookup, frame, naming or successful entry proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeDirectScriptParseEntry {
    /// Supported C Tcl entries validate each command before its effects.
    CommandAtTime,
    /// Jim 0.84 validates the complete script before its first command.
    WholeScript,
}

impl NativeDirectScriptParseEntry {
    fn for_point(point: tcl_dialect::model::DialectPoint) -> Option<Self> {
        use tcl_dialect::model::Release;
        match point.release() {
            Release::TCL_8_4
            | Release::TCL_8_5
            | Release::TCL_8_6
            | Release::TCL_9_0
            | Release::TCL_9_1 => Some(Self::CommandAtTime),
            Release::JIM_0_84 => Some(Self::WholeScript),
            _ => None,
        }
    }
}

/// Native compiler context supplied by the script-entry owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NativeCompilationContext {
    /// Entry evaluation protocol.
    pub mode: NativeCompilationMode,
    /// Whether compiler-local variable slots are available.
    pub frame: NativeCompilationFrame,
    /// Enclosing native loop depth, independent of runtime command nesting.
    pub loop_depth: u32,
    /// Enclosing inline catch exception ranges; absent compiler evidence abstains.
    pub catch_depth: Option<u32>,
}

impl NativeCompilationContext {
    /// Select parse ordering from this actual Direct entry's physical engine.
    /// Assistance, handler simulation and lexical grammar cannot supply it.
    /// Unsupported or missing physical points remain unavailable; bytecode
    /// entry keeps its independent compiler traversal protocol.
    #[must_use]
    pub fn direct_script_parse_entry(
        self,
        entry: &tcl_runtime_api::NativeCompilationEntry,
    ) -> Option<NativeDirectScriptParseEntry> {
        if self.mode != NativeCompilationMode::Direct {
            return None;
        }
        NativeDirectScriptParseEntry::for_point(entry.execution_point?)
    }

    /// Enter one inline exception range without inventing an unknown depth.
    /// Overflow retains unknown exception nesting instead of wrapping.
    #[must_use]
    pub fn with_inline_exception_range(self) -> Self {
        Self {
            catch_depth: self.catch_depth.and_then(|depth| depth.checked_add(1)),
            ..self
        }
    }
}

/// Stack and usage protocol of a compiler-selected command name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeNamedInvocationProtocol {
    /// Invoke the private name with its ordinary operand vector.
    Direct,
    /// Retain original ensemble words and rewrite them at invocation.
    EnsembleRewrite,
}

/// Operand positions selected by an actual native compiler registration.
/// This does not select an executable operation or prove successful completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeCompilationOperandLayout {
    /// Pattern operand of the compiled regexp matching protocol.
    Pattern {
        /// Zero-based post-head position in the original effective argv.
        argument_index: usize,
        /// Registration must remain valid at this independent selection boundary.
        guard: NativeCompilationGuard,
    },
}

/// A compiler rejection at a proved native selection boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NativeCompilationFailure {
    /// Exact native result when authored operand presentation proves it.
    /// Absence retains a definite error without inventing its result bytes.
    pub message: Option<String>,
    /// Exact native error-code list when the selected compiler grammar proves it.
    pub error_code: Option<String>,
    /// Complete contextual error-info bytes, if independently established.
    /// Missing presentation must not be replaced by the message alone.
    pub error_info: Option<String>,
}

/// How an inline child's compiler failure affects the enclosing chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCompilationFailureScope {
    /// The failure rejects the enclosing compilation chunk before its effects.
    EnclosingChunk,
    /// The wrapper declines inline compilation, then catches the separately
    /// compiled script's error when runtime execution reaches the invocation.
    FallbackToGeneric,
}

/// Specialized native array compiler family. C8.6 introduced these private
/// workers; earlier C releases use their monolithic generic array handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeArrayCommand {
    /// Test the selected root's array kind.
    Exists,
    /// Ensure a root or populate its elements from a list.
    Set,
    /// Delete an entire array, or invoke the pattern-aware worker.
    Unset,
}

/// Registered native clock reading compiler, independent of command spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeClockReading {
    /// Clicks and its microseconds / milliseconds options.
    Clicks,
    /// Microsecond wall clock.
    Microseconds,
    /// Millisecond wall clock.
    Milliseconds,
    /// Second wall clock.
    Seconds,
}

/// Namespace and argument-stack protocol of the selected C tailcall compiler.
/// This projection describes emission after the hook has been admitted; it
/// grants neither procedure-frame eligibility nor command identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeTailcallStack {
    /// C8.6/9.0 evaluate argv before capturing the live namespace.
    NamespaceAfterArguments,
    /// C9.1 captures the namespace before evaluating a bounded argv stack.
    NamespaceBeforeArguments,
    /// C9.1 captures namespace then builds an expanded or unbounded argv list.
    NamespacePrefixedList,
}

impl NativeTailcallStack {
    /// Native C9.1 builders flush a pending segment after this many words.
    /// Intermediate list construction preserves the engine's sharing lifetime.
    pub const LIST_SEGMENT_LIMIT: usize = 1 << 15;

    /// Shared native argument-list segment limit after a list-building compiler
    /// operation has been admitted. No limit grants an opcode or engine proof.
    #[must_use]
    pub fn argument_list_segment_limit(dialect: InvocationDialect) -> Option<usize> {
        (dialect.family() == Some(Family::Tcl) && dialect.tcl_version == Some(TclVersion::V9_1))
            .then_some(Self::LIST_SEGMENT_LIMIT)
    }

    /// Project the actual compiler's stack protocol without consulting a
    /// catalogue profile or reinterpreting already evaluated argument values.
    #[must_use]
    pub fn for_invocation(
        dialect: InvocationDialect,
        argument_count: usize,
        expanded: bool,
    ) -> Option<Self> {
        if dialect.family() != Some(Family::Tcl) {
            return None;
        }
        match dialect.tcl_version? {
            TclVersion::V8_6 | TclVersion::V9_0
                if !expanded && (1..255).contains(&argument_count) =>
            {
                Some(Self::NamespaceAfterArguments)
            }
            TclVersion::V8_4 | TclVersion::V8_5 | TclVersion::V8_6 | TclVersion::V9_0 => None,
            TclVersion::V9_1
                if expanded
                    || argument_count == 0
                    || argument_count >= Self::LIST_SEGMENT_LIMIT =>
            {
                Some(Self::NamespacePrefixedList)
            }
            TclVersion::V9_1 => Some(Self::NamespaceBeforeArguments),
        }
    }
}

/// Distinct native string and list append compiler protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeAppendKind {
    /// One-value string append; modern multiple values require a local scalar.
    String,
    /// List append; modern stack/array forms also accept multiple values.
    List,
}

impl NativeAppendKind {
    /// Whether the native no-value handler validates its existing value as a
    /// list. This runtime coercion policy grants no compiler operation.
    #[must_use]
    pub fn validates_empty_result(self, dialect: InvocationDialect) -> Option<bool> {
        match dialect.family()? {
            Family::Tcl | Family::F5Irules => Some(self == Self::List),
            Family::Jim
                if dialect.core_point.is_some_and(|point| {
                    point.release() == tcl_dialect::model::Release::JIM_0_84
                }) =>
            {
                Some(false)
            }
            _ => None,
        }
    }
}

/// Compilation boundary when the selected native command enters a script body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeBodyCompilation {
    /// Inline script bodies retain their enclosing compiler environment.
    Inherit,
    /// A separately compiled script object has no procedure-local compiler table.
    ScriptObject,
    /// A procedure body owns a fresh procedure compiler environment.
    ProcedureObject,
    /// Native direct evaluation does not select bytecode operations.
    Direct,
    /// C 8.4's uplevel evaluates directly; later C cores compile script objects.
    Uplevel,
}

/// Original argv layout of a selected C9.1 frame-evaluation operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeUplevelOperands {
    /// Original explicit level operand; absent means the native default `1`.
    pub level: Option<usize>,
    /// First script operand, concatenated with every following original word.
    pub script_from: usize,
}

/// Lexical compiler environment entered for one inline script operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeCompiledBodyContext {
    /// Retain the environment already selected by the wrapper descriptor.
    Inherit,
    /// Enter the native compiler's loop exception range.
    Loop,
    /// Enter a protected native try body, handler or finally script.
    ExceptionRange,
    /// Enter a loop range nested inside the compiler's own catch range
    /// (`dict for`/`dict map`).
    ProtectedLoop,
}

impl NativeCompiledBodyContext {
    /// Retain the selected compiler environment while entering one body.
    /// Loop-depth overflow and unknown catch depth cannot invent nesting.
    #[must_use]
    pub fn entered_context(
        self,
        enclosing: NativeCompilationContext,
    ) -> Option<NativeCompilationContext> {
        Some(match self {
            Self::Inherit => enclosing,
            Self::ExceptionRange => enclosing.with_inline_exception_range(),
            Self::Loop => NativeCompilationContext {
                loop_depth: enclosing.loop_depth.checked_add(1)?,
                ..enclosing
            },
            Self::ProtectedLoop => NativeCompilationContext {
                loop_depth: enclosing.loop_depth.checked_add(1)?,
                ..enclosing.with_inline_exception_range()
            },
        })
    }
}

/// Authored context appended after a rejected inline child script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCompiledBodyErrorContext {
    /// The compiler appends no child-specific annotation.
    None,
    /// An if/elseif branch's then script.
    IfThen,
    /// The conditional's else script.
    IfElse,
    /// The initial command of a for loop.
    ForInitial,
    /// The repeated body of a for loop.
    ForBody,
    /// The loop-end command of a for loop.
    ForNext,
    /// A foreach loop's repeated body.
    ForeachBody,
    /// A while loop's repeated body.
    WhileBody,
}

impl NativeCompiledBodyErrorContext {
    /// Render the selected C Tcl compiler annotation with the child error line.
    /// Missing required line evidence abstains instead of inventing a line.
    #[must_use]
    pub fn note(self, line: Option<u32>) -> Option<String> {
        match self {
            Self::None => Some(String::new()),
            Self::ForInitial => Some("\n    (\"for\" initial command)".into()),
            Self::ForNext => Some("\n    (\"for\" loop-end command)".into()),
            context => {
                let line = line.filter(|line| *line != 0)?;
                let label = match context {
                    Self::IfThen => "\"if\" then script",
                    Self::IfElse => "\"if\" else script",
                    Self::ForBody => "\"for\" body",
                    Self::ForeachBody => "\"foreach\" body",
                    Self::WhileBody => "\"while\" body",
                    _ => unreachable!("fixed annotations already handled"),
                };
                Some(format!("\n    ({label} line {line})"))
            }
        }
    }
}

/// An authored inline script operand, independently of runtime reachability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeCompiledBodyOperand {
    /// Post-head source operand index.
    pub argument: usize,
    /// Child-specific native compiler environment transition.
    pub context: NativeCompiledBodyContext,
    /// Boundary that receives a rejected child compilation.
    pub failure_scope: NativeCompilationFailureScope,
    /// Child-specific compiler error context, independently of runtime frames.
    pub error_context: NativeCompiledBodyErrorContext,
}

impl NativeCompiledBodyOperand {
    /// Apply this operand's lexical compiler transition after the wrapper's
    /// selected body boundary. Overflow cannot invent a loop nesting depth.
    #[must_use]
    pub fn entered_context(
        self,
        enclosing: NativeCompilationContext,
    ) -> Option<NativeCompilationContext> {
        self.context.entered_context(enclosing)
    }
}

/// Compiler traversal selected by a proved native opcode grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeCompiledBodies {
    /// Exactly these literal bodies are compiled, in native compiler order.
    Known(Vec<NativeCompiledBodyOperand>),
    /// Retained grammar/proof cannot close the native compiler traversal.
    Unknown,
}

/// One compiler visit, ordered independently of runtime control flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCompilationStep {
    /// Recursively compile a literal script operand.
    Body(NativeCompiledBodyOperand),
    /// Compile a literal expression operand.
    Expression(NativeCompiledExpressionOperand),
}

/// Closed native compiler traversal, or a retained uncertainty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeCompilationSteps {
    /// Native compiler visits in their exact order.
    Known(Vec<NativeCompilationStep>),
    /// Available syntax or context does not close compiler traversal.
    Unknown,
}

/// Original private command used by an ensemble compiler.
/// Admission of this slot is an entry-table fact; the descriptor cannot prove
/// that a live interpreter still contains its original implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeCompilerImplementationLookup {
    /// Original ensemble whose dispatch mapping must select this member slot.
    pub ensemble: &'static str,
    /// Literal ensemble member in the original mapping.
    pub member: &'static str,
    /// Fully qualified original implementation slot.
    pub slot: &'static str,
    /// Catalogue command carrying the implementation's semantic descriptors.
    pub command: &'static str,
    /// Semantic argument prefix, excluding the catalogue command head.
    pub prepended: &'static [&'static str],
}
