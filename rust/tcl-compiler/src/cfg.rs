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

//! Control-flow graph (CFG) representation for Tcl procedures.
//!
//! A CFG represents a procedure as a set of *basic blocks* —
//! straight-line sequences of IR statements with no internal
//! branching. Each block ends with a *terminator* that transfers
//! control:
//!
//! - [`Terminator::Goto`] — unconditional jump to one successor.
//! - [`Terminator::Branch`] — conditional jump to one of two successors.
//! - [`Terminator::Return`] — procedure exit.
//!
//! Structured IR constructs ([`Statement::If`], [`Statement::For`],
//! [`Statement::Switch`], etc.) are flattened into this graph form so
//! that SSA and dataflow analyses can reason about all possible
//! execution paths.
//!
//! **Architectural note:** terminators and blocks carry [`Span`]s (not
//! inline position pairs), matching the span-first architecture
//! established in the lexer and IR crates. The [`ExprNode`] in a
//! [`Terminator::Branch`] condition is the same type produced by the
//! expression parser.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::Span;

use crate::dynamic_names::DynamicNameBarrier;
use crate::expr_ast::ExprNode;
use crate::ir::{CommandBindingSite, Statement, WordExpr};

// Block identity

/// Interned identifier for a CFG basic block.
///
/// Block names (`"entry_1"`, `"if_then_2"`, …) are interned per
/// [`Function`] into a dense `u32` index so the hot dataflow maps
/// (predecessors, dominators, phi incoming, …) key on a cheap copyable
/// id instead of hashing and cloning the name string. The `u32`
/// reflects block-*creation* order, so [`BlockId`]'s `Ord` is creation
/// order: a deterministic, source-top-to-bottom ordering that earlier
/// code approximated by sorting block-name strings.
///
/// Resolve an id back to its display name with [`Function::block_name`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

// Terminators

/// The condition text of a `foreach` header or latch: whether an element is
/// left. It is no Tcl expression, and its span is the whole command.
pub(crate) const FOREACH_HAS_NEXT: &str = "<foreach_has_next>";

/// How control leaves a basic block.
#[derive(Debug, Clone, PartialEq)]
pub enum Terminator {
    /// Unconditional jump to a single successor.
    Goto {
        /// Target block.
        target: BlockId,
        /// Source span of the jump (e.g. closing brace of a body).
        span: Option<Span>,
    },

    /// Conditional jump: evaluate `condition`, then jump to
    /// `true_target` or `false_target`.
    Branch {
        /// The condition expression.
        condition: ExprNode,
        /// Block when condition is true.
        true_target: BlockId,
        /// Block when condition is false.
        false_target: BlockId,
        /// Source span of the condition.
        span: Option<Span>,
        /// Absolute source offset of the condition *text*'s first byte,
        /// when it is a verbatim source slice — see
        /// [`crate::ir::IfClause::condition_base`].  Lets consumers map
        /// expression-AST leaf offsets to absolute operand spans.
        condition_base: Option<u32>,
    },

    /// Procedure exit.
    Return {
        /// Return value text, if any.
        value: Option<String>,
        /// Canonical source word for the return value, when lowering retained
        /// one for a simple return form.
        value_word: Option<WordExpr>,
        /// Source span of the return statement.
        span: Option<Span>,
        /// Parsed return expression, if any.
        expr: Option<ExprNode>,
        /// Whether the return value was braced.
        braced: bool,
    },
}

impl Terminator {
    /// The condition of a branch that stands for a jump code cannot be seen to
    /// make: the `break` or `continue` of a script inside a loop.
    pub(crate) const UNSEEN_JUMP: &'static str = "<switch_jump>";

    /// Whether this leads to `target` only where the script of the statement
    /// jumps out of its loop. Such a branch tries the normal way on first;
    /// `in_chain` says that it is a later one of the statement.
    pub(crate) fn jumps_unseen(&self, target: BlockId, in_chain: bool) -> bool {
        let Self::Branch {
            condition: ExprNode::Raw { text },
            true_target,
            ..
        } = self
        else {
            return false;
        };
        text == Self::UNSEEN_JUMP && (in_chain || *true_target != target)
    }

    /// Return the ids of all successor blocks.
    #[must_use]
    pub fn successors(&self) -> Vec<BlockId> {
        match self {
            Self::Goto { target, .. } => vec![*target],
            Self::Branch {
                true_target,
                false_target,
                ..
            } => vec![*true_target, *false_target],
            Self::Return { .. } => vec![],
        }
    }

    /// Return the source span, if any.
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Goto { span, .. } | Self::Branch { span, .. } | Self::Return { span, .. } => {
                *span
            }
        }
    }
}

// Basic block

/// A basic block: a named sequence of IR statements ending with
/// an optional terminator.
///
/// Blocks are the fundamental unit of the control-flow graph.
/// Statements within a block execute sequentially; control flow
/// between blocks is explicit via terminators.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Unique block name (e.g. `"entry_1"`, `"if_then_2"`).
    pub name: String,
    /// Statements in execution order.
    pub statements: Vec<Statement>,
    /// How control leaves this block (`None` for unreachable/incomplete blocks).
    pub terminator: Option<Terminator>,
}

impl Block {
    /// Create a new empty block with the given name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            statements: Vec::new(),
            terminator: None,
        }
    }

    /// Return the ids of all successor blocks.
    #[must_use]
    pub fn successors(&self) -> Vec<BlockId> {
        match &self.terminator {
            Some(t) => t.successors(),
            None => vec![],
        }
    }
}

// Function-level CFG

/// Metadata about a loop in the CFG.
///
/// Maps from the loop's exit block to the block it starts in and the
/// original loop statement. Used by loop analyses: the solver enumerates a
/// bounded loop from it and publishes the state the loop leaves on the edges
/// into its exit block.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopNode {
    /// Id of the block the loop statement starts in: the block before its
    /// header, which holds a `for`'s start script.
    pub entry_block: BlockId,
    /// Id of the block whose exit state the loop's passes start from: where
    /// a `for`'s start script ends, the entry block for any other loop.
    pub start: BlockId,
    /// Id of the block a `for`'s step script starts in; `None` for any other
    /// loop.
    pub step: Option<BlockId>,
    /// Source span of the original loop statement.
    pub span: Span,
    /// The original loop statement ([`Statement::For`], [`Statement::While`]
    /// or [`Statement::Foreach`]), retained so the solver can run the loop
    /// over the state it starts from and fold a branch that reads a
    /// loop-carried variable *after* the loop.
    pub statement: Statement,
}

/// The command a branch condition belongs to ([`Function::condition_owners`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionOwner {
    /// The command's source span.
    pub command: Span,
    /// Whether the command's compile procedure leaves uncompiled the script a
    /// condition that is one literal constant never runs (`TclCompileIfCmd`,
    /// `TclCompileWhileCmd`); `TclCompileForCmd` compiles every clause.
    pub skips_constant_dead_script: bool,
    /// Whether the lowering proved the condition true on entry to a `for`
    /// and rotated the loop: the entry test is then a synthetic guard with
    /// no span, and the branch bearing this condition's span is the test
    /// after the step, so a fact decided there holds only after a pass.
    pub true_at_entry: bool,
}

/// Source site and Tcl error context for a command body flattened into a CFG.
///
/// The semantic context comes from registry resolution or the structured
/// command lowered.  It is retained separately from source text so code
/// generators never need to recover command identity by parsing the original
/// script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineBodyErrorSite {
    /// Source span of the enclosing command whose body was inlined.
    pub span: Span,
    /// The frame an error leaving the body adds before the command is logged.
    pub context: BodyErrorContext,
    /// The body or clause the frame covers.
    pub region: Span,
    /// Where the release compiles the command, its bodies then code of the
    /// script holding it with no frame of their own.
    pub compiled: CompiledAt,
}

/// The `errorInfo` frame an error leaving an inlined body adds as the command
/// holding the body runs it ([`InlineBodyErrorSite`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyErrorContext {
    /// A registry-described body ([`tcl_registry::InlineBodyErrorContext`]).
    Registry(tcl_registry::InlineBodyErrorContext),
    /// A loop body: `("LABEL" body line N)`.
    LoopBody(&'static str),
    /// A clause of a command that names it with no line:
    /// `("for" initial command)`.
    Clause(&'static str),
    /// A `switch` arm body: `("PATTERN" arm line N)`, the pattern the source
    /// text at the span.
    Arm(Span),
    /// A script the command runs with no frame of its own (`if`).
    Script,
}

/// Where the release compiles a command with its compile procedure
/// ([`tcl_registry::release_compilation::compiles_control`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledAt {
    /// In a procedure body.
    pub in_procedure: bool,
    /// In any other script.
    pub outside_procedure: bool,
}

impl CompiledAt {
    /// Compiled nowhere: the command always runs.
    pub const NEVER: Self = Self {
        in_procedure: false,
        outside_procedure: false,
    };
    /// Compiled everywhere.
    pub const ALWAYS: Self = Self {
        in_procedure: true,
        outside_procedure: true,
    };
}

/// The exception edge from the block before a flattened `catch` or `try`
/// body to its handler: the body's way out at its first command, before any
/// store of that command ([`Function::region_entries`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionEntry {
    /// The block before the body.
    pub source: BlockId,
    /// The handler the edge reaches.
    pub handler: BlockId,
    /// The block that holds the body's first command.
    pub first: BlockId,
}

/// A flattened `finally` clause, which every way out of its `try` enters and
/// only a normal completion leaves for the code after it
/// ([`Function::finally_exits`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinallyExit {
    /// The block where the ways into the clause meet.
    pub entry: BlockId,
    /// The block of the code after the `try`.
    pub after: BlockId,
    /// The predecessors of `entry` that complete normally.
    pub completing: Vec<BlockId>,
}

/// The `catch` a flattened body stands for, kept beside the marker that
/// defines its result and options variables where the region ends
/// ([`Function::catch_ends`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CatchEnd {
    /// The block before the body: what its exit holds is the state the script
    /// runs over.
    pub entry: BlockId,
    /// The block that ends the region, whose first statement is the marker.
    pub end: BlockId,
    /// The `catch` as a call, with the words it was written with and the
    /// variables it defines: the form the same statement takes when it is not
    /// flattened.
    pub call: Statement,
}

/// A script body a structured command evaluates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyScript {
    /// The command that owns the body.
    pub owner: CommandBindingSite,
    /// The block the body starts in.
    pub entry: BlockId,
    /// The blocks created while lowering the body, which run nothing else.
    pub nested: std::ops::Range<u32>,
}

impl BodyScript {
    /// Whether `block` runs part of this body.
    #[must_use]
    pub fn contains(&self, block: BlockId) -> bool {
        block == self.entry || self.nested.contains(&block.0)
    }
}

/// Display label of the top-level script's function. A label only: test the
/// role with [`Function::top_level`].
pub const TOP_LEVEL_NAME: &str = "::top";

/// The key the top-level script takes in a map otherwise keyed by qualified
/// procedure name. No qualified name is empty, so a procedure named `::top`
/// never shares it and no call resolves to it: the script has no procedure, as
/// in C Tcl, where it compiles with `procPtr == NULL`.
pub const TOP_LEVEL_KEY: &str = "";

/// Variable observations that do not appear as reads in the CFG.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasObservations {
    /// Names reachable through an alias, a callee's frame access, or the
    /// last store that provides the result of a flattened `catch`.
    /// Dead-store passes preserve these names. A synthetic read at a call
    /// would raise a false W210 for a parameter the callee only writes.
    pub names: std::collections::BTreeSet<String>,
    /// A computed alias operand can expose an unnameable cell of this frame,
    /// as can a callee given a computed name for its `upvar`.
    pub has_opaque_scope_alias: bool,
}

/// Which frame a literal callee may write without enumerating its places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiagnosticCallFrame {
    Global,
    Caller,
}

/// What a script that is run-time data may write ([`Function::opaque_scripts`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ScriptWrites {
    /// Any variable.
    Any,
    /// Any variable, as code the module cannot see in the global frame: a read
    /// counts it only where it always runs first.
    Unseen,
    /// These alone: `[list set x $v]` spells its command.
    Names(std::collections::BTreeSet<String>),
}

impl Default for ScriptWrites {
    fn default() -> Self {
        Self::Names(std::collections::BTreeSet::new())
    }
}

impl ScriptWrites {
    pub(crate) fn is_none(&self) -> bool {
        matches!(self, Self::Names(names) if names.is_empty())
    }

    /// What this script and another one may write.
    pub(crate) fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Names(mut names), Self::Names(more)) => {
                names.extend(more);
                Self::Names(names)
            }
            (Self::Unseen, other) | (other, Self::Unseen)
                if other.is_none() || other == Self::Unseen =>
            {
                Self::Unseen
            }
            _ => Self::Any,
        }
    }

    /// Whether it may write `name`, or an element of it, in some namespace.
    pub(crate) fn may_write(&self, name: &str) -> bool {
        let variable = |name: &str| {
            let base = crate::naming::split_array_name(name).0;
            tcl_syntax::naming::key_tail(base).to_owned()
        };
        match self {
            Self::Any | Self::Unseen => true,
            Self::Names(names) => {
                let name = variable(name);
                names.iter().any(|written| variable(written) == name)
            }
        }
    }
}

/// One step of a script kept opaque ([`Function::caught_steps`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CaughtStep {
    /// A call, with its [`Function::callee_writes`].
    Call(
        Box<crate::ir::Statement>,
        std::collections::BTreeSet<String>,
    ),
    /// The script destroys these names.
    Destroy(Vec<String>),
    /// One of these scripts runs, or, unless `exhaustive`, none.
    Arms {
        /// What each script does.
        arms: Vec<Vec<CaughtStep>>,
        /// Whether one is certain to run.
        exhaustive: bool,
    },
    /// The script leaves here.
    Leave,
}

impl CaughtStep {
    /// Make every way out of `steps` lead past them, as a loop or a nested
    /// `catch` does.
    pub(crate) fn stay(steps: &mut Vec<Self>) {
        steps.retain(|step| *step != Self::Leave);
        for step in steps {
            if let Self::Arms { arms, .. } = step {
                arms.iter_mut().for_each(Self::stay);
            }
        }
    }
}

/// The frame a body runs in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum BodyFrame {
    /// A procedure's own, or one the build does not know.
    #[default]
    Procedure,
    /// The global frame with `::` current, where a bare `x` and `::x` name
    /// one variable: a top-level script in the root namespace, not a
    /// procedure body analysed as one (#2305).
    Root,
    /// That of a `namespace eval`.
    Namespace,
}

/// What the code a function calls or runs in another frame may do to a name
/// that nothing in the function spells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CalleeNames {
    /// [`Self::caller_frame_barrier`]'s `writes` less those of a callee whose
    /// caller-frame script spells every name it writes and runs only the
    /// registry's commands as far as the module can tell
    /// ([`crate::cfg_builder::upvar_info::UpvarInfo::caller_frame_spelled_writes`]):
    /// such a call may set another name only through code the module cannot
    /// see, which [`crate::unseen_effects::Policy::Lenient`] does not assume.
    /// Leaves out the writes of [`Function::opaque_scripts`].
    pub unspelled_writes: bool,
    /// Code this function runs in another frame may read a global only a value
    /// spells (`proc r a {expr $a}`, `uplevel #0 {if $c {…}}`), so no store of
    /// a global frame is dead to a rewrite. A diagnostic does not assume it
    /// ([`crate::unseen_effects::Policy::Lenient`]).
    pub reads_by_value: bool,
}

/// A complete control-flow graph for a single procedure or top-level script.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// Display name: the procedure's qualified name (`"::ns::proc"`), or
    /// the label `"::top"` for the document's top-level script. Never a
    /// role test: a procedure may be called `top` (#2417).
    pub name: String,
    /// Whether this is the document's top-level script rather than a
    /// procedure body. Like C Tcl's `CompileEnv.procPtr == NULL`, the role is
    /// structural, so a procedure named `::top` keeps its procedure role.
    pub top_level: bool,
    pub(crate) frame: BodyFrame,
    /// The namespace a bare `variable x` in this body names, from the body's
    /// [`crate::ir::ExecutionNamespace`]; `None` where it is selected at run
    /// time (a method's object namespace).
    pub(crate) variable_namespace: Option<String>,
    /// Id of the entry block.
    pub entry: BlockId,
    /// All blocks in the function, keyed by block id.
    pub blocks: HashMap<BlockId, Block>,
    /// Loop metadata: exit block → loop info.
    pub loop_nodes: HashMap<BlockId, LoopNode>,
    /// The body of each opaque `catch`, by its call's span: the script the
    /// solver runs over exact state where it can, so each name the body
    /// writes takes what the body leaves it holding.
    pub opaque_catch_bodies: HashMap<Span, crate::ir::Script>,
    /// `try` body→handler exception edges for control flow the single-
    /// successor terminator can't express.  Consumed by SSA (as extra phi
    /// predecessors so a handler sees the body's versions) and SCCP (as
    /// extra reachability edges so handler bodies aren't false-unreachable
    /// → O107).  `(from_block, handler_block)` pairs; empty in codegen
    /// builds so the default bytecode is unchanged.
    pub exception_edges: Vec<(BlockId, BlockId)>,
    /// The edges control takes only if a statement makes a loop jump that is
    /// not written as one (`set r [step]`, where `step` may do `return -code
    /// break`). What they carry is live, but a read is not reported as unset
    /// for a path that takes one.
    pub possible_jumps: FxHashSet<(BlockId, BlockId)>,
    /// The exception edges that run from the block before a flattened `catch`
    /// or `try` body, each with the block that holds the body's first
    /// command. The body may fail at that command before it has stored
    /// anything, so what holds before the body reaches the handler; where the
    /// command is known to raise only after a store, the solver leaves the
    /// edge out. These edges are also in [`Self::exception_edges`].
    pub region_entries: Vec<RegionEntry>,
    /// The flattened `finally` clauses that code after the `try` may follow.
    /// A failure or a jump runs the clause too, and then goes on to where it
    /// was going, so what it leaves unset is not what that code reads.
    /// Empty in codegen builds.
    pub finally_exits: Vec<FinallyExit>,
    /// The flattened `catch` regions of the function. The statement that ends
    /// each defines the result and options variables and carries no words of
    /// its own, which the code generator skips, so the words wait here for the
    /// solver, which evaluates the `catch` over the state before its body.
    /// Empty in codegen builds.
    pub catch_ends: Vec<CatchEnd>,
    /// Registry-described error contexts for inlined command bodies flattened
    /// into this function's statement stream. Codegen turns each into a
    /// [`tcl_bytecode::ErrorRegion`] without re-parsing command text. Empty
    /// when no inlined body contributes an error frame.
    pub inline_body_error_sites: Vec<InlineBodyErrorSite>,
    /// Registry-resolved structured command heads consumed while building this
    /// CFG. Codegen records these dependencies directly rather than attempting
    /// to reconstruct them from flattened blocks.
    pub command_binding_sites: Vec<CommandBindingSite>,
    /// Typed source commands whose known bindings may differ from the lowered builtin.
    pub(crate) rebound_command_bindings: FxHashSet<Span>,
    /// Whether [`Self::rebound_command_bindings`] comes from the module's own
    /// bindings. A body built alone has none, so it lists every command.
    pub(crate) knows_module_bindings: bool,
    /// Post-dispatch effects of literal calls for the read-before-set verdict.
    pub(crate) diagnostic_call_frames: FxHashMap<Span, DiagnosticCallFrame>,
    /// The calls marked as reaching code the module cannot see only for a
    /// script the callee hands on
    /// ([`crate::cfg_builder::upvar_info::ComputedCommand::Handed`]).
    pub(crate) handed_script_calls: FxHashSet<Span>,
    /// The calls whose procedure computes a command that its text states, and
    /// that stays in the procedure's own frame
    /// ([`crate::cfg_builder::global_write_info::GlobalWriteInfo::stated`]).
    pub(crate) own_frame_calls: FxHashSet<Span>,
    /// The names of this frame that a procedure each statement reaches writes
    /// through `upvar`.
    pub(crate) callee_writes: FxHashMap<Span, std::collections::BTreeSet<String>>,
    /// For each `catch` or `try` kept opaque whose scripts reach such a
    /// procedure, what they do to those names, in order.
    pub(crate) caught_steps: FxHashMap<Span, Vec<CaughtStep>>,
    /// The names an opaque statement's scripts may unset, or that a procedure
    /// they reach may, by the statement's span.
    pub(crate) arm_unbinds: FxHashMap<Span, std::collections::BTreeSet<String>>,
    /// The words of each condition or dispatch, by the span of its definition
    /// point, whose substitutions write a name (`if {[gets $f line] >= 0}`).
    pub(crate) script_words: FxHashMap<Span, Vec<crate::ir_helpers::WordStep>>,
    /// Those of [`Self::script_words`] that write one in a body
    /// (`if {[if $c {set l 4}] ne ""}`), or through a procedure.
    pub(crate) body_script_words: FxHashSet<Span>,
    /// The names each statement or condition reads only because its write of
    /// them may not happen (`$c && [set k 2]`), by the span of its definition
    /// point. Such a read keeps the store before it, and uses the value only
    /// where something reads what the write leaves.
    pub(crate) kept_reads: FxHashMap<Span, std::collections::BTreeSet<String>>,
    /// The names each statement or condition defines only because code that
    /// its substitutions run in another frame may touch them (`[namespace eval
    /// q {set a 1}]`), by the span of its definition point. Such code may
    /// change a value; it need not bind a name that was unset.
    pub(crate) elsewhere_writes: FxHashMap<Span, std::collections::BTreeSet<String>>,
    /// The statements and conditions marked as running code the module cannot
    /// see only for what such code in another frame may do.
    pub(crate) elsewhere_unseen: FxHashSet<Span>,
    /// A build for rewrites reads some call otherwise than a build for reports
    /// ([`crate::ir::ComputedDefinitions::HaveNewNames`]). A statement or
    /// condition may run code the module cannot see only for text a callee
    /// evaluates (`if $c`), or a computed word may be the name of a variable
    /// (#3675). A report counts neither.
    pub(crate) rewrites_read_otherwise: bool,
    /// What the words of a loop or a `try` that name its variables, or select
    /// a handler, may do through a computed name, by the statement's span.
    pub(crate) computed_binders: FxHashMap<Span, DynamicNameBarrier>,
    /// Exact user-procedure definitions whose bodies were inlined into this
    /// function and therefore no longer have a surviving call instruction.
    pub procedure_binding_requirements: Vec<tcl_runtime_api::ProcedureBindingIdentity>,
    /// Retained procedure target shared by all observed invocations of a
    /// written head. An ambiguous, absent, or replaced target has no proof.
    pub(crate) procedure_calls: std::sync::Arc<std::collections::BTreeMap<String, Option<String>>>,
    /// [`Self::procedure_calls`] where code the module only runs as data
    /// (`eval $script`) is taken to rebind no command.
    pub(crate) observed_procedure_calls:
        std::sync::Arc<std::collections::BTreeMap<String, Option<String>>>,
    /// Exact owning Tcl command for synthetic runtime boundaries emitted at a
    /// block. Absence means compiler-generated control, not a replay point.
    pub command_boundary_sites: HashMap<BlockId, CommandBindingSite>,
    /// The `if`, `while` or `for` command each branch condition, keyed by its
    /// span, belongs to: an error its evaluation raises logs that command.
    pub condition_owners: HashMap<Span, ConditionOwner>,
    /// Continuation block for a structured command whose inline CFG occupies a
    /// region rather than one statement or a recognised loop shape. Codegen
    /// wraps that region in one replayable `START_CMD` boundary.
    pub command_boundary_continuations: HashMap<BlockId, BlockId>,
    /// Head dispatch block to join block for a structured `if` or exact
    /// `switch` lowered into branch terminators. Codegen opens the command's
    /// replayable `START_CMD` before the head's first test and ends it at the
    /// join's result pop, as Tcl's bytecode does.
    pub branch_command_joins: HashMap<BlockId, BlockId>,
    /// The script bodies structured commands evaluate (a loop body or `for`
    /// step, an `if`/`switch` arm, a `catch` body), each with the command that
    /// owns it and the blocks that run it. A release that does not compile the
    /// owner into the enclosing unit compiles the body as a unit of its own.
    pub body_scripts: Vec<BodyScript>,
    /// Caller-frame injection this function is *subject to*: a callee whose
    /// [frame-effect summary](crate::cfg_builder::upvar_info::UpvarInfo)
    /// says it writes or reads names in **this** frame that no static
    /// analysis can enumerate (`helper $x` where `helper` runs
    /// `uplevel 1 $body`, or `argparse`'s definition-list injection).
    ///
    /// Recorded here, on the CFG, because it is the CFG builder — the one
    /// stage holding the module-wide proc summaries — that can see it, while
    /// the consumers ([`crate::dynamic_names::dynamic_name_barrier`] and
    /// everything downstream of it) run per function with only the CFG in
    /// hand.  Cleared for any CFG built without an upvar context.
    pub caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier,
    /// [`Self::caller_frame_barrier`] without the dynamic writes raised only
    /// because an embedded command's head is computed (`set r [$o m]`).
    /// Such a call may be any command, so the full barrier keeps the write;
    /// the #2607 instance-variable proof ([`crate::unwritten_instance_vars`])
    /// reads this one and decides computed-head calls by its own rule, the
    /// same for `$o m` as a statement as for `[$o m]` in a word.
    pub caller_frame_barrier_except_computed_heads: crate::dynamic_names::DynamicNameBarrier,
    /// What code in other frames does to names nothing here spells.
    pub callee_names: CalleeNames,
    /// The blocks whose commands raise the writes and destroys of
    /// [`Self::caller_frame_barrier`], or `None` when one of them has no block
    /// of its own to name.
    pub caller_frame_barrier_blocks: Option<BTreeSet<BlockId>>,
    /// The spans of the statements and conditions that run a script that is
    /// run-time data (`puts [if 1 $script]`, `catch $script`), with what it may
    /// write, from there on. [`CalleeNames::unspelled_writes`] leaves these out.
    /// Where such a command stands by itself or in a condition, a barrier states
    /// its effects, and [`Self::caller_frame_barrier`] doesn't.
    pub(crate) opaque_scripts: rustc_hash::FxHashMap<Span, ScriptWrites>,
    /// The spans of the statements and conditions whose scripts for this frame
    /// all spell their commands, one that `list` builds included
    /// (`eval [list puts $x]`): [`Self::opaque_scripts`] has what they write.
    pub(crate) spelled_scripts: rustc_hash::FxHashSet<Span>,
    /// The spans of the global statements that run one in a frame they select
    /// (`namespace eval :: [list puts $x]`).
    pub(crate) built_elsewhere: rustc_hash::FxHashSet<Span>,
    /// The spans of the statements that keep such a script inside a body of
    /// their own (`catch {eval $script; puts $x}`), where it may come before
    /// other commands, each with the names it unsets after them.
    pub(crate) opaque_scripts_inside: FxHashMap<Span, std::collections::BTreeSet<String>>,
    /// The commands the document declares as plain calls, with the frame
    /// effect each declaration states ([`crate::ir::DeclaredFrameEffects`]),
    /// as the module's command table holds them: the per-function
    /// computed-name walk ([`crate::dynamic_names`]) reads a call's frame
    /// effect here where the catalogue holds no command of that name. Empty
    /// for a CFG built without a module's command table.
    pub declared_frame_effects: std::sync::Arc<crate::ir::DeclaredFrameEffects>,
    /// The builtins that the module may replace.
    pub(crate) rebound_builtins: std::sync::Arc<crate::command_binding::ReboundBuiltins>,
    /// Variable stores that aliasing or a flattened `catch` can observe.
    pub alias_observations: AliasObservations,
    /// Block-name interner: names indexed by [`BlockId`]`.0`, in creation order.
    block_names: Vec<String>,
    /// Reverse interner index: block name → its [`BlockId`].
    name_to_id: FxHashMap<String, BlockId>,
}

impl Function {
    /// Whether the body runs in the root frame ([`BodyFrame::Root`]).
    pub(crate) fn in_root_frame(&self) -> bool {
        self.frame == BodyFrame::Root
    }

    /// The same retained procedure is called everywhere this head dispatches.
    pub(crate) fn calls_procedure(&self, head: &str, procedure: &str) -> bool {
        self.procedure_calls.get(head).and_then(Option::as_deref) == Some(procedure)
    }

    /// Create a new function with a single empty entry block.
    #[must_use]
    pub fn new(name: impl Into<String>, entry: impl Into<String>) -> Self {
        let mut f = Self {
            name: name.into(),
            top_level: false,
            frame: BodyFrame::default(),
            variable_namespace: None,
            entry: BlockId(0),
            blocks: HashMap::new(),
            loop_nodes: HashMap::new(),
            opaque_catch_bodies: HashMap::new(),
            exception_edges: Vec::new(),
            possible_jumps: FxHashSet::default(),
            region_entries: Vec::new(),
            finally_exits: Vec::new(),
            catch_ends: Vec::new(),
            inline_body_error_sites: Vec::new(),
            command_binding_sites: Vec::new(),
            rebound_command_bindings: FxHashSet::default(),
            knows_module_bindings: false,
            diagnostic_call_frames: FxHashMap::default(),
            handed_script_calls: FxHashSet::default(),
            own_frame_calls: FxHashSet::default(),
            callee_writes: FxHashMap::default(),
            caught_steps: FxHashMap::default(),
            arm_unbinds: FxHashMap::default(),
            script_words: FxHashMap::default(),
            body_script_words: FxHashSet::default(),
            kept_reads: FxHashMap::default(),
            elsewhere_writes: FxHashMap::default(),
            elsewhere_unseen: FxHashSet::default(),
            rewrites_read_otherwise: false,
            computed_binders: FxHashMap::default(),
            procedure_binding_requirements: Vec::new(),
            procedure_calls: std::sync::Arc::default(),
            observed_procedure_calls: std::sync::Arc::default(),
            command_boundary_sites: HashMap::new(),
            condition_owners: HashMap::new(),
            command_boundary_continuations: HashMap::new(),
            branch_command_joins: HashMap::new(),
            body_scripts: Vec::new(),
            caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier::default(),
            caller_frame_barrier_except_computed_heads:
                crate::dynamic_names::DynamicNameBarrier::default(),
            callee_names: CalleeNames::default(),
            caller_frame_barrier_blocks: Some(BTreeSet::new()),
            opaque_scripts: rustc_hash::FxHashMap::default(),
            spelled_scripts: rustc_hash::FxHashSet::default(),
            built_elsewhere: rustc_hash::FxHashSet::default(),
            opaque_scripts_inside: FxHashMap::default(),
            declared_frame_effects: std::sync::Arc::default(),
            rebound_builtins: std::sync::Arc::default(),
            alias_observations: AliasObservations::default(),
            block_names: Vec::new(),
            name_to_id: FxHashMap::default(),
        };
        let entry = entry.into();
        let id = f.intern_block(entry.clone());
        f.entry = id;
        f.blocks.insert(id, Block::new(entry));
        f
    }

    /// The key this function takes in a map keyed by procedure name: its
    /// qualified name, or [`TOP_LEVEL_KEY`] for the top-level script.
    #[must_use]
    pub fn scope_key(&self) -> &str {
        if self.top_level {
            TOP_LEVEL_KEY
        } else {
            &self.name
        }
    }

    /// Create the document's top-level script function, labelled `"::top"`.
    #[must_use]
    pub fn new_top_level(entry: impl Into<String>) -> Self {
        let mut f = Self::new(TOP_LEVEL_NAME, entry);
        f.top_level = true;
        f
    }

    /// Intern a block name, returning its [`BlockId`].
    ///
    /// Assigns the next dense id (block-creation order) the first time a
    /// name is seen and returns the existing id on re-interning, so an id
    /// is stable for the life of the function.
    pub fn intern_block(&mut self, name: impl Into<String>) -> BlockId {
        let name = name.into();
        if let Some(&id) = self.name_to_id.get(&name) {
            return id;
        }
        let id =
            BlockId(u32::try_from(self.block_names.len()).expect("CFG block count fits in u32"));
        self.block_names.push(name.clone());
        self.name_to_id.insert(name, id);
        id
    }

    /// The display name of block `id`.
    ///
    /// # Panics
    /// Panics if `id` was not produced by this function's interner.
    #[must_use]
    pub fn block_name(&self, id: BlockId) -> &str {
        &self.block_names[id.0 as usize]
    }

    /// The [`BlockId`] a name was interned to, if any.
    #[must_use]
    pub fn block_id(&self, name: &str) -> Option<BlockId> {
        self.name_to_id.get(name).copied()
    }

    /// The interned block names, indexed by [`BlockId`]`.0` (creation order).
    #[must_use]
    pub fn block_names(&self) -> &[String] {
        &self.block_names
    }

    /// Borrow a block by its display name, if present.
    #[must_use]
    pub fn block_by_name(&self, name: &str) -> Option<&Block> {
        self.block_id(name).and_then(|id| self.blocks.get(&id))
    }

    /// Mutably borrow a block by its display name, if present.
    pub fn block_by_name_mut(&mut self, name: &str) -> Option<&mut Block> {
        self.block_id(name).and_then(|id| self.blocks.get_mut(&id))
    }

    /// All successor ids of block `id`: the terminator's successors plus
    /// any `try` exception-edge handler targets sourced at `id`.
    #[must_use]
    pub fn block_successors(&self, id: BlockId) -> Vec<BlockId> {
        let mut out: Vec<BlockId> = self.blocks.get(&id).map_or_default(Block::successors);
        for (from, to) in &self.exception_edges {
            if *from == id && !out.contains(to) {
                out.push(*to);
            }
        }
        out
    }

    /// Whether this function can be **ahead-of-time compiled in full** — its CFG
    /// contains no executable [`Statement::Barrier`], the marker for a
    /// construct that must defer to the interpreter (`eval $dynamic`,
    /// `uplevel $level`, `upvar`, …). Analysis-only markers do not affect this
    /// runtime capability check.
    ///
    /// This is the per-procedure AOT gate for the WASM backend (option A,
    /// everything in-instance WASM): a clean function lowers entirely to native
    /// WASM and can be exported as a directly-callable function, whereas one
    /// containing a barrier needs an interpreter trampoline for the dynamic part.
    /// Statically-bodied control flow (`if`/`while`/`for`/`foreach`) and a static
    /// `uplevel`/`eval` body ([`Statement::Block`]/[`Statement::UpFrame`]) are
    /// *already flattened* into the CFG by the builder, so they never appear here
    /// and do not block AOT — only a residual barrier does. (A finer gate that
    /// also accounts for computed command dispatch is a later refinement.)
    #[must_use]
    pub fn is_aot_clean(&self) -> bool {
        !self
            .blocks
            .values()
            .flat_map(|b| b.statements.iter())
            .any(|s| matches!(s, Statement::Barrier { .. }) && s.is_executable_invocation())
    }

    /// Compute the predecessor map: block → set of predecessor blocks.
    ///
    /// O(V+E), and it allocates — a caller that needs the map more than once
    /// should build it once and pass it down rather than re-deriving it.
    #[must_use]
    pub fn predecessors(&self) -> HashMap<BlockId, HashSet<BlockId>> {
        self.predecessor_map()
    }

    /// [`Self::predecessors`] keyed with `rustc-hash`, for the CFG-derived
    /// indices that are built per analysis run: a [`BlockId`] is a dense `u32`
    /// and needs no randomised hashing.
    #[must_use]
    pub fn predecessors_fx(&self) -> FxHashMap<BlockId, FxHashSet<BlockId>> {
        self.predecessor_map()
    }

    /// The shared predecessor-map build, generic over the hasher so
    /// [`Self::predecessors`] and [`Self::predecessors_fx`] stay one
    /// implementation.
    fn predecessor_map<S: std::hash::BuildHasher + Default>(
        &self,
    ) -> HashMap<BlockId, HashSet<BlockId, S>, S> {
        let mut preds: HashMap<BlockId, HashSet<BlockId, S>, S> = HashMap::default();
        for id in self.blocks.keys() {
            preds.entry(*id).or_default();
        }
        for id in self.blocks.keys() {
            for succ in self.block_successors(*id) {
                preds.entry(succ).or_default().insert(*id);
            }
        }
        preds
    }

    /// Return the set of blocks reachable from the entry block.
    #[must_use]
    pub fn reachable_blocks(&self) -> HashSet<BlockId> {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(self.entry);
        while let Some(id) = queue.pop_front() {
            if !visited.insert(id) {
                continue;
            }
            if self.blocks.contains_key(&id) {
                for succ in self.block_successors(id) {
                    if !visited.contains(&succ) {
                        queue.push_back(succ);
                    }
                }
            }
        }
        visited
    }

    /// Return block names in reverse post-order (RPO) from the entry.
    ///
    /// RPO is the standard traversal order for forward dataflow
    /// analyses: every block is visited after all its non-back-edge
    /// predecessors.
    ///
    /// Implemented with an explicit work stack rather than recursion so
    /// it cannot overflow the thread stack on a degenerate CFG — a
    /// single huge proc (e.g. a machine-generated multi-thousand-branch
    /// dispatch table) lowers to a block chain tens of thousands deep,
    /// which a recursive DFS overflows at the common 2 MB worker-thread
    /// stack size. This is the one shared RPO used by every CFG/SSA
    /// pass (dominators, SCCP, type / taint / rendered-property
    /// propagation, GVN, `cfg_order`), so keeping it iterative keeps
    /// all of them bounded.
    #[must_use]
    pub fn reverse_postorder(&self) -> Vec<BlockId> {
        // Each frame caches the block's successor list — computed once
        // when the frame is pushed — alongside the index of the next
        // successor to visit, so advancing through them doesn't
        // recompute/reallocate the list on every loop iteration (which
        // matters on the large CFGs this iterative form exists to make
        // safe). A frame moves to `postorder` once all its successors
        // have been pushed — the recursive post-order DFS order,
        // reversed.
        struct Frame {
            id: BlockId,
            succs: Vec<BlockId>,
            idx: usize,
        }
        let succs_of = |id: BlockId| -> Vec<BlockId> { self.block_successors(id) };

        let mut visited: HashSet<BlockId> = HashSet::new();
        let mut postorder: Vec<BlockId> = Vec::new();
        let mut stack: Vec<Frame> = Vec::new();
        if self.blocks.contains_key(&self.entry) {
            visited.insert(self.entry);
            stack.push(Frame {
                id: self.entry,
                succs: succs_of(self.entry),
                idx: 0,
            });
        }
        while let Some(frame) = stack.last_mut() {
            if frame.idx < frame.succs.len() {
                let next = frame.succs[frame.idx];
                frame.idx += 1;
                if visited.insert(next) {
                    let succs = succs_of(next);
                    stack.push(Frame {
                        id: next,
                        succs,
                        idx: 0,
                    });
                }
            } else {
                let id = frame.id;
                stack.pop();
                postorder.push(id);
            }
        }
        postorder.reverse();
        postorder
    }
}

// Module-level CFG

/// A complete CFG for a module: top-level script + all procedures.
#[derive(Debug, Clone, PartialEq)]
pub struct CfgModule {
    /// CFG for the top-level script.
    pub top_level: Function,
    /// CFGs for named procedures, keyed by qualified name.
    pub procedures: HashMap<String, Function>,
}

impl CfgModule {
    /// `(aot_clean, total)` — how many of this module's functions (the top-level
    /// script plus every procedure) are fully AOT-compilable per
    /// [`Function::is_aot_clean`]. The coverage signal for "as much AOT as
    /// possible": the residual `total - aot_clean` functions are the ones that
    /// still need an interpreter trampoline for a dynamic barrier.
    #[must_use]
    pub fn aot_clean_count(&self) -> (usize, usize) {
        let total = 1 + self.procedures.len();
        let clean = usize::from(self.top_level.is_aot_clean())
            + self
                .procedures
                .values()
                .filter(|f| f.is_aot_clean())
                .count();
        (clean, total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Intern `name` into `func` and insert a fresh block for it, returning
    /// the [`BlockId`]. The shared test idiom for building a CFG by hand.
    fn block(func: &mut Function, name: &str) -> BlockId {
        let id = func.intern_block(name);
        func.blocks.insert(id, Block::new(name));
        id
    }

    fn make_goto(target: BlockId) -> Terminator {
        Terminator::Goto { target, span: None }
    }

    fn make_branch(cond_text: &str, t: BlockId, f: BlockId) -> Terminator {
        Terminator::Branch {
            condition: ExprNode::Raw {
                text: cond_text.into(),
            },
            true_target: t,
            false_target: f,
            span: None,
            condition_base: None,
        }
    }

    fn make_return(value: Option<&str>) -> Terminator {
        Terminator::Return {
            value: value.map(String::from),
            value_word: None,
            span: None,
            expr: None,
            braced: false,
        }
    }

    // Terminator tests

    #[test]
    fn goto_successors() {
        let t = make_goto(BlockId(2));
        assert_eq!(t.successors(), vec![BlockId(2)]);
    }

    #[test]
    fn branch_successors() {
        let t = make_branch("$x", BlockId(1), BlockId(2));
        let mut succs = t.successors();
        succs.sort_unstable();
        assert_eq!(succs, vec![BlockId(1), BlockId(2)]);
    }

    #[test]
    fn return_successors() {
        let t = make_return(Some("1"));
        assert!(t.successors().is_empty());
    }

    #[test]
    fn terminator_span_none() {
        let t = make_goto(BlockId(0));
        assert!(t.span().is_none());
    }

    #[test]
    fn terminator_span_some() {
        let t = Terminator::Goto {
            target: BlockId(0),
            span: Some(Span::new(0, 5)),
        };
        assert_eq!(t.span(), Some(Span::new(0, 5)));
    }

    // Interner tests

    #[test]
    fn intern_assigns_creation_order_ids() {
        let mut func = Function::new("::test", "entry");
        assert_eq!(func.entry, BlockId(0));
        assert_eq!(func.block_name(BlockId(0)), "entry");
        let a = func.intern_block("a");
        let b = func.intern_block("b");
        assert_eq!(a, BlockId(1));
        assert_eq!(b, BlockId(2));
        // Re-interning a known name returns the existing id.
        assert_eq!(func.intern_block("a"), a);
        assert_eq!(func.block_id("b"), Some(b));
        assert_eq!(func.block_id("missing"), None);
    }

    // AOT-clean classifier tests

    /// A dynamic barrier (`eval $x`) — the marker that blocks full AOT.
    fn barrier_stmt() -> Statement {
        Statement::Barrier {
            span: Span::new(0, 0),
            reason: "eval with dynamic body".into(),
            command: "eval".into(),
            canonical_command: None,
            args: vec!["$x".into()],
            tokens: None,
        }
    }

    #[test]
    fn aot_clean_when_no_barrier() {
        // A barrier-free function (here: just an empty entry block) is AOT-clean.
        let f = Function::new("::p", "entry");
        assert!(f.is_aot_clean());
    }

    #[test]
    fn not_aot_clean_with_barrier() {
        let mut f = Function::new("::p", "entry");
        let entry = f.entry;
        f.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(barrier_stmt());
        assert!(!f.is_aot_clean());
    }

    #[test]
    fn the_unseen_call_marker_does_not_block_aot() {
        let mut f = Function::new("::p", "entry");
        let entry = f.entry;
        f.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::unseen_call_marker(Span::new(0, 0)));
        assert!(f.is_aot_clean());
    }

    #[test]
    fn module_aot_coverage_counts_clean_functions() {
        // top-level clean, `::p` has a barrier, `::q` clean → 2 of 3.
        let mut p = Function::new("::p", "entry");
        let p_entry = p.entry;
        p.blocks
            .get_mut(&p_entry)
            .unwrap()
            .statements
            .push(barrier_stmt());
        let mut procedures = HashMap::new();
        procedures.insert("::p".to_string(), p);
        procedures.insert("::q".to_string(), Function::new("::q", "entry"));
        let m = CfgModule {
            top_level: Function::new("::top", "entry"),
            procedures,
        };
        assert_eq!(m.aot_clean_count(), (2, 3));
    }

    // Block tests

    #[test]
    fn empty_block() {
        let block = Block::new("entry");
        assert_eq!(block.name, "entry");
        assert!(block.statements.is_empty());
        assert!(block.terminator.is_none());
        assert!(block.successors().is_empty());
    }

    #[test]
    fn block_with_goto() {
        let mut block = Block::new("b1");
        block.terminator = Some(make_goto(BlockId(2)));
        assert_eq!(block.successors(), vec![BlockId(2)]);
    }

    #[test]
    fn block_with_statements() {
        let mut block = Block::new("b1");
        block.statements.push(Statement::AssignConst {
            span: Span::new(0, 10),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        });
        block.terminator = Some(make_return(None));
        assert_eq!(block.statements.len(), 1);
        assert!(block.successors().is_empty());
    }

    // Function tests

    #[test]
    fn new_function_has_entry() {
        let func = Function::new("::test", "entry_1");
        assert_eq!(func.name, "::test");
        assert_eq!(func.block_name(func.entry), "entry_1");
        assert!(func.blocks.contains_key(&func.entry));
    }

    #[test]
    fn predecessors_simple() {
        // entry → b1 → b2
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let b1 = block(&mut func, "b1");
        let b2 = block(&mut func, "b2");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
        func.blocks.get_mut(&b1).unwrap().terminator = Some(make_goto(b2));
        func.blocks.get_mut(&b2).unwrap().terminator = Some(make_return(None));

        let preds = func.predecessors();
        assert!(preds[&entry].is_empty());
        assert_eq!(preds[&b1], HashSet::from([entry]));
        assert_eq!(preds[&b2], HashSet::from([b1]));
    }

    #[test]
    fn predecessors_branch() {
        // entry → (branch) → then / else → end
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let then = block(&mut func, "then");
        let els = block(&mut func, "else");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
        func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

        let preds = func.predecessors();
        assert!(preds[&entry].is_empty());
        assert_eq!(preds[&then], HashSet::from([entry]));
        assert_eq!(preds[&els], HashSet::from([entry]));
        assert_eq!(preds[&end], HashSet::from([then, els]));
    }

    #[test]
    fn reachable_blocks_simple() {
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let b1 = block(&mut func, "b1");
        let unreachable = block(&mut func, "unreachable");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
        func.blocks.get_mut(&b1).unwrap().terminator = Some(make_return(None));

        let reachable = func.reachable_blocks();
        assert!(reachable.contains(&entry));
        assert!(reachable.contains(&b1));
        assert!(!reachable.contains(&unreachable));
    }

    #[test]
    fn reachable_blocks_with_loop() {
        // entry → header → (branch) → body → header / end
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let header = block(&mut func, "header");
        let body = block(&mut func, "body");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
        func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

        let reachable = func.reachable_blocks();
        assert_eq!(reachable.len(), 4);
        assert!(reachable.contains(&entry));
        assert!(reachable.contains(&header));
        assert!(reachable.contains(&body));
        assert!(reachable.contains(&end));
    }

    #[test]
    fn reverse_postorder_diamond() {
        // entry → (branch) → then / else → end
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let then = block(&mut func, "then");
        let els = block(&mut func, "else");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
        func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

        let rpo = func.reverse_postorder();
        // entry comes first, end comes last
        assert_eq!(rpo[0], entry);
        assert_eq!(*rpo.last().unwrap(), end);
        // then and else are between entry and end
        let then_pos = rpo.iter().position(|n| *n == then).unwrap();
        let else_pos = rpo.iter().position(|n| *n == els).unwrap();
        let end_pos = rpo.iter().position(|n| *n == end).unwrap();
        assert!(then_pos < end_pos);
        assert!(else_pos < end_pos);
    }

    #[test]
    fn reverse_postorder_loop() {
        // entry → header → (branch) → body → header / end
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let header = block(&mut func, "header");
        let body = block(&mut func, "body");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
        func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

        let rpo = func.reverse_postorder();
        assert_eq!(rpo[0], entry);
        // header before body (non-back-edge predecessor)
        let header_pos = rpo.iter().position(|n| *n == header).unwrap();
        let body_pos = rpo.iter().position(|n| *n == body).unwrap();
        assert!(header_pos < body_pos);
    }

    // Module tests

    #[test]
    fn module_construction() {
        let top = Function::new("::top", "entry_1");
        let proc = Function::new("::greet", "entry_2");
        let module = CfgModule {
            top_level: top,
            procedures: HashMap::from([("::greet".into(), proc)]),
        };
        assert_eq!(module.top_level.name, "::top");
        assert!(module.procedures.contains_key("::greet"));
    }

    // Clone and equality

    #[test]
    fn clone_preserves_equality() {
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return(Some("0")));
        let cloned = func.clone();
        assert_eq!(func, cloned);
    }

    // LoopNode

    #[test]
    fn loop_node_metadata() {
        let mut func = Function::new("::test", "entry");
        let for_header = func.intern_block("for_header_1");
        let for_end = func.intern_block("for_end_1");
        func.loop_nodes.insert(
            for_end,
            LoopNode {
                entry_block: for_header,
                start: for_header,
                step: None,
                span: Span::new(0, 30),
                statement: Statement::For {
                    span: Span::new(0, 30),
                    init: crate::ir::Script::new(),
                    init_span: Span::new(0, 0),
                    condition: crate::expr_ast::ExprNode::Literal {
                        text: "1".into(),
                        start: 0,
                        end: 0,
                    },
                    condition_span: Span::new(0, 0),
                    next: crate::ir::Script::new(),
                    next_span: Span::new(0, 0),
                    body: crate::ir::Script::new(),
                    body_span: Span::new(0, 0),
                    raw_args: Vec::new(),
                    raw_tokens: None,
                    condition_base: None,
                },
            },
        );
        assert!(func.loop_nodes.contains_key(&for_end));
        assert_eq!(func.loop_nodes[&for_end].entry_block, for_header);
    }
}
