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

//! Elimination optimiser pass.
//!
//! Emits:
//!
//! - **O107** — unreachable dead code (blocks SCCP proved
//!   unreachable).
//! - **O108** — transitively dead code. A side-effect-free def
//!   whose every consumer was already eliminated (the ADCE
//!   fixpoint on top of O109 / O126).
//! - **O109** — dead stores (an SSA def with no use that can run and
//!   whose variable has at least one later definition — the
//!   write is overwritten before any read; a φ's read over the edge
//!   from the block before a `catch` or `try` body counts only where
//!   the solver opens that edge, [`has_running_use`]).
//! - **O126** — unused variable assignments (an SSA def whose
//!   chain is empty and is the only / last def of that variable
//!   — the value is never read). Skipped at the top level (the
//!   last command's result may be the script return value) and
//!   for scope-alias commands (`global` / `variable` / `upvar`).
//!
//! A store is removable only when no value read and no existence read of
//! its version remains: `[info exists x]`,
//! `[array exists x]` and an unbind — `unset x`, `array unset x` — read the
//! version they observe as an SSA use wherever they run, a statement, a
//! condition, a nested word or a `return` word, so the store they observe
//! stays. An unbind statement is never removed: the error on an absent
//! place and the binding's disappearance are its effects. O109, O126 and
//! O108 delete through one proof (`RaiseProof::permits_deletion`). A store
//! whose value or store can raise stays: deleting it would drop the error,
//! so a value reading a variable the existence rung does not hold bound as a
//! scalar where it reads it, an `expr` that does not fold, a command
//! substitution that does not fold — but a call to a procedure the summary
//! proves pure and completing whatever its arguments hold — and an `incr`
//! that may find its place absent under a release the profile spans, or
//! holding something other than an integer, are kept, and so is a store the
//! existence rung does not hold unbound, or bound as the kind it writes,
//! where it runs (an element write raises on a scalar, a scalar write on an
//! array). A command whose result its body leaves stays as well: the last
//! command of a procedure body or of the load, and of an `if` or `switch`
//! arm, a `try` body or handler, or a `catch` body with a result variable,
//! in that position.
//!
//! Emission order is the deterministic CFG `cfg_order` (reverse
//! post-order from the entry, unreachable blocks appended).

mod dead_stores;
mod source_purity;

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;
use tcl_lexer::TokenType;
use tcl_registry::facts::FactView;

use tcl_registry::value_transfer::{BindingKind, Existence, NumericValue};

use tcl_analysis::sccp::{SccpResult, cfg_order};
use tcl_binding::command_binding::cfg::{Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::Statement;
use tcl_expr::ast::ExprNode;
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

use super::helpers::spans::{is_bare_script_word, original_statement_rewrite_span};
use super::{Optimisation, PassContext};
pub use dead_stores::DeadStore;
pub(crate) use dead_stores::store_is_seen_elsewhere;
use dead_stores::{emit_adce, emit_dead_stores_and_unused};
use tcl_binding::command_binding::ModuleInvocationSource;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;

/// Actual source input for the substitution effect gate. Interprocedural
/// names assist only a Logical target joined to its original declaration.
#[derive(Clone, Copy)]
pub(crate) struct PurityCtx<'a> {
    pub(crate) registry: Option<FactView<'a>>,
    pub(crate) interproc_pure: &'a HashSet<tcl_binding::command_binding::ir::ProcedureId>,
    /// The document's lexer configuration.  The purity walk re-lexes an
    /// already-extracted word only to recognise command substitution syntax;
    /// original child receipts supply dispatch and arguments. It reads under
    /// the grammar the document was lexed with — an iRules `}{`, a Jim
    /// `$(…)` or an 8.4 `{*}` puts the head in a different place.
    pub(crate) config: tcl_lexer::LexerConfig,
    pub(crate) metadata: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
    pub(crate) module: Option<&'a tcl_binding::command_binding::ir::Module>,
}

#[derive(Clone, Copy)]
struct EffectCtx<'a> {
    purity: PurityCtx<'a>,
    source_tokens: Option<&'a tcl_binding::command_binding::ir::CommandTokens>,
}

fn word_has_observable_side_effect(text: &str, effect: EffectCtx<'_>) -> bool {
    if !text.contains('[') {
        return false;
    }
    let Ok(tokens) = tcl_lexer::Lexer::with_config(text, effect.purity.config)
        .as_quoted_body()
        .tokenise_all()
    else {
        return true;
    };
    if !tokens.iter().any(|token| token.kind == TokenType::Cmd) {
        return false;
    }
    !source_purity::substitutions_are_pure(effect)
}

/// Whether dropping the condition `text` that ends `block` drops no effect:
/// `if [set i 5] …` writes `i` however the test turns out.
pub(crate) fn condition_is_free_of_effects(
    ctx: &PassContext<'_>,
    unit: &CompilationUnit,
    function: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    text: &str,
) -> bool {
    let interproc_pure = pure_call_targets(ctx);
    let effect = EffectCtx {
        purity: PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            config: function.source_lexer_config(),
            metadata: ctx.registry.and_then(|registry| {
                function.invocation_metadata_context_for_module(registry, &unit.ir_module)
            }),
            module: Some(&unit.ir_module),
        },
        source_tokens: function.cfg.source_tokens_at(block, usize::MAX),
    };
    !text.contains('[') || source_purity::substitutions_write_nothing(effect)
}

/// Expr-tree analogue of [`word_has_observable_side_effect`] — `true`
/// if any embedded command substitution in the expression has an
/// observable side effect.
fn expr_has_observable_side_effect(node: &ExprNode, effect: EffectCtx<'_>, depth: u32) -> bool {
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, assume an observable side effect
    // — the conservative direction, so an expression assignment nested deeper
    // than we can walk is never wrongly deleted. (Calls into
    // `word_has_observable_side_effect` only recognises a leaf's selected
    // lexical substitution syntax; it does not recursively parse commands.)
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match node {
        // Command nodes retain the inner script, without bracket delimiters.
        // The AST itself proves evaluation syntax; dispatch still requires
        // the original nested receipts rather than re-lexing that script.
        ExprNode::Command { .. } => !source_purity::substitutions_are_pure(effect),
        ExprNode::Raw { text } => word_has_observable_side_effect(text, effect),
        ExprNode::Binary { left, right, .. } => {
            expr_has_observable_side_effect(left, effect, depth + 1)
                || expr_has_observable_side_effect(right, effect, depth + 1)
        }
        ExprNode::Unary { operand, .. } => {
            expr_has_observable_side_effect(operand, effect, depth + 1)
        }
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            expr_has_observable_side_effect(condition, effect, depth + 1)
                || expr_has_observable_side_effect(true_branch, effect, depth + 1)
                || expr_has_observable_side_effect(false_branch, effect, depth + 1)
        }
        ExprNode::Call { args, .. } => args
            .iter()
            .any(|a| expr_has_observable_side_effect(a, effect, depth + 1)),
        // A `"…"` operand substitutes, so its `[cmd]` runs: O126 deleted
        // `set y [expr {"[incr x]"}]` and lost the `incr` (#2227, found in
        // review).
        ExprNode::String { text, .. } => tcl_binding::word_subst::quoted_operand_body(text)
            .is_some_and(|body| word_has_observable_side_effect(body, effect)),
        _ => false,
    }
}

/// `true` when `stmt` is an assignment whose RHS can be discarded
/// without losing observable behaviour. A literal (`AssignConst`) is
/// always safe; value / expr forms require every embedded command
/// substitution to be provably side-effect-free; `incr v` is safe
/// unless its optional amount word has a side effect. Any other
/// statement form is conservatively unsafe.
pub(crate) fn assignment_safe_to_delete_at(
    function: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    purity: PurityCtx<'_>,
) -> bool {
    let Some(statement) = function
        .cfg
        .blocks
        .get(&block)
        .and_then(|block| block.statements.get(index))
    else {
        return false;
    };
    assignment_safe_to_delete_with_effect(
        statement,
        EffectCtx {
            purity,
            source_tokens: function.cfg.source_tokens_at(block, index),
        },
    )
}

fn assignment_safe_to_delete_with_effect(stmt: &Statement, effect: EffectCtx<'_>) -> bool {
    match stmt {
        Statement::AssignConst { .. } => true,
        Statement::AssignValue { value, .. } => !word_has_observable_side_effect(value, effect),
        Statement::AssignExpr { expr, .. } => !expr_has_observable_side_effect(expr, effect, 0),
        // `incr v` reads + writes v — the assignment itself is the
        // observable effect, so deleting it is OK when v is dead and the
        // optional amount word is side-effect-free.
        Statement::Incr { amount, .. } => match amount {
            None => true,
            Some(a) => !word_has_observable_side_effect(a, effect),
        },
        // Unknown statement form — conservative.
        _ => false,
    }
}

/// Whether evaluating a dead assignment's value provably cannot raise, so
/// deleting the statement cannot remove an error the program would stop on.
///
/// Reading an unset variable, an array as a scalar, or a variable a read trace
/// guards raises; so does `expr` arithmetic on a bad operand (`1/0`, `abc + 1`),
/// and `incr` of a value that is no integer, of an array, or of an absent
/// place under 8.4. O109, O126 and O108 deleted those statements and let the
/// program run on (#2249). The proof:
///
/// * a statement the solver proved raises where a handler is thrown to
///   ([`tcl_analysis::sccp::SccpResult::raised`]) never qualifies: its effect is
///   the raise, and the handler runs on without its later statements;
/// * a literal (`AssignConst`) cannot raise;
/// * a value SCCP folds to a constant evaluated cleanly qualifies: SCCP reads
///   an undefined, traced or escaping name as overdefined, and a definition
///   a raise left holding the value before it is preserved
///   ([`tcl_analysis::sccp::SccpResult::preserved`]), which is no clean evaluation;
/// * otherwise a word value (`AssignValue`) qualifies when the existence rung
///   holds every variable it reads bound as a scalar where the statement
///   reads it ([`tcl_analysis::sccp::SccpResult::existence_before`]) and it has no
///   command substitution, or only calls the summary proves complete
///   ([`RaiseProof::calls_complete`]). A command substitution may raise on
///   its own words whatever they read (`[lindex {a b} 1.5]`), and purity
///   says a call changes nothing, not that it completes, so a call needs the
///   clean fold or a procedure that completes whatever its arguments
///   hold; an `expr` value's operators may raise on a bound operand, so it
///   needs the clean fold;
/// * an `incr` qualifies when its amount is an integer literal and its place
///   is a scalar that holds an integer wherever it is bound, and is bound
///   where the statement reads it unless every release the profile names
///   creates an absent cell.
pub(crate) struct RaiseProof<'a> {
    fu: &'a FunctionUnit,
    source_unit: Option<&'a CompilationUnit>,
    source: &'a str,
    source_config: Option<tcl_lexer::LexerConfig>,
    /// Names a scope alias binds, which another frame may unset.
    scope_aliases: HashSet<String>,
    /// Names a module-wide trace guards; a read trace may raise.
    module_traced: Option<&'a std::collections::BTreeSet<String>>,
    /// Alias/effect availability belongs to this exact supplied source input.
    metadata_available: bool,
    /// Ordinary source SSA names can assist only the retained Logical model.
    logical_source_assistance: bool,
    /// Whether every release the profile names creates the cell an `incr`
    /// of an absent place reads (8.5 onwards); 8.4 raises `can't read`.
    incr_creates_absent: bool,
    /// What proves a value's calls complete ([`Self::calls_complete`]).
    calls: CallCompletion<'a>,
    /// The spans of the commands whose result the next command replaces or
    /// the enclosing command discards ([`discarded_results`]).
    discarded: HashSet<tcl_lexer::Span>,
}

/// What [`RaiseProof::calls_complete`] reads of the module: the procedures'
/// summaries and how their names stand.
struct CallCompletion<'a> {
    /// Each procedure's summary, by qualified name.
    procedures: &'a HashMap<
        tcl_binding::command_binding::ir::ProcedureId,
        tcl_unit::interprocedural::ProcSummary,
    >,
    /// The procedures the module defines more than once.
    redefined: Option<&'a HashSet<String>>,
    /// The module's command bindings: a renamed or aliased procedure's name
    /// denotes another command.
    mutations: &'a tcl_binding::command_binding::ModuleCommandMutations,
    /// Whether the module traces a command, whose callback may raise.
    traces_commands: bool,
    /// Same original Module/registry required by conditional call receipts.
    module: Option<&'a tcl_binding::command_binding::ir::Module>,
    registry: FactView<'a>,
    /// Which procedures are surely defined where the function's calls run.
    defined: Defined<'a>,
}

/// Which procedures are surely defined where a function's calls run.
enum Defined<'a> {
    /// A procedure's body: the callees its summary proves defined before the
    /// load may first run it.
    Callees(&'a [tcl_binding::command_binding::ir::ProcedureId]),
    /// The load's own statements: a callee whose `proc` statement surely ran
    /// before the call's.
    Before,
    /// Nothing is proved: a method body, or a body a procedure runs.
    Nothing,
}

impl<'a> Defined<'a> {
    /// What `fu` can take as defined, read from the module and the summaries.
    fn of(
        ctx: &'a PassContext<'_>,
        fu: &FunctionUnit,
        runtime_namespace: bool,
        is_top_level: bool,
    ) -> Self {
        if runtime_namespace {
            return Self::Nothing;
        }
        if is_top_level {
            return Self::Before;
        }
        if let Some(module) = ctx.ir_module
            && let Some(id) = fu.body_id
            && let Some(unit) = module.body_lowering(&id)
        {
            let run_by_a_procedure = module.procedures.values().any(|procedure| {
                procedure.span.start() <= unit.span.start()
                    && unit.span.end() <= procedure.span.end()
            });
            return if run_by_a_procedure {
                Self::Nothing
            } else {
                Self::Before
            };
        }
        fu.body_id
            .and_then(|id| ctx.interproc.procedures.get(&id))
            .map_or(Self::Nothing, |summary| {
                Self::Callees(&summary.defined_callees)
            })
    }

    /// Whether `summary`'s procedure is surely defined where a call at
    /// `site` runs.
    fn admits(
        &self,
        id: &tcl_binding::command_binding::ir::ProcedureId,
        summary: &tcl_unit::interprocedural::ProcSummary,
        site: u32,
    ) -> bool {
        match self {
            Self::Callees(callees) => callees.contains(id),
            Self::Before => summary.defined_at.is_some_and(|at| at < site),
            Self::Nothing => false,
        }
    }
}

impl CallCompletion<'_> {
    /// Whether a call to `qname` with `words` words after its head, made by
    /// the statement at `site`, cannot raise: the summary proves the
    /// procedure pure and completing, its parameters accept the count, its
    /// definition surely ran, and its name stands for it.
    fn completes(
        &self,
        qname: &tcl_binding::command_binding::ir::ProcedureId,
        words: usize,
        site: u32,
    ) -> bool {
        self.procedures.get(qname).is_some_and(|summary| {
            summary.pure
                && summary.completes
                && self.defined.admits(qname, summary, site)
                && self
                    .module
                    .and_then(|module| {
                        tcl_binding::native::original_procedure_formal_count_shape(
                            module,
                            module.procedures.get(qname)?,
                            self.registry,
                        )
                    })
                    .is_some_and(|shape| shape.accepts(words))
        }) && self.procedures.get(qname).is_some_and(|summary| {
            !self
                .redefined
                .is_some_and(|redefined| redefined.contains(&summary.qualified_name))
                && self.mutations.trusts_proc_binding(&summary.qualified_name)
        })
    }
}

/// The spans of the commands in `fu` whose result nothing observes: a command
/// the next command of its script follows, and the last command of a body
/// whose result its command discards (a loop body, a `for` start or step, a
/// `finally` body, a `catch` body without a result variable). The last
/// command of a procedure body, of the load, or of a body whose command
/// returns its result (an `if` or `switch` arm, a `try` body or handler)
/// leaves the result the caller sees, so it is not listed unless its
/// command's own result is discarded. Without the function's script, only a
/// command another command of its block follows is listed.
fn discarded_results(
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    is_top_level: bool,
) -> HashSet<tcl_lexer::Span> {
    let script = ctx.ir_module.and_then(|module| {
        if is_top_level {
            return Some(&module.top_level);
        }
        let id = fu.body_id?;
        module
            .procedures
            .get(&id)
            .or_else(|| module.body_lowering(&id))
            .map(|procedure| &procedure.body)
    });
    let mut discarded = HashSet::new();
    if let Some(script) = script {
        collect_discarded_results(script, true, &mut discarded, 0);
    } else {
        for block in fu.cfg.blocks.values() {
            for (index, stmt) in block.statements.iter().enumerate() {
                let end = stmt.span().end();
                if block.statements[index + 1..]
                    .iter()
                    .any(|later| later.span().start() >= end)
                {
                    discarded.insert(stmt.span());
                }
            }
        }
    }
    discarded
}

fn collect_discarded_results(
    script: &tcl_binding::command_binding::ir::Script,
    observed: bool,
    discarded: &mut HashSet<tcl_lexer::Span>,
    depth: u32,
) {
    if tcl_source::limits::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return;
    }
    for (index, stmt) in script.statements.iter().enumerate() {
        let observed = observed && index + 1 == script.statements.len();
        let mut body = |body: &tcl_binding::command_binding::ir::Script, observed: bool| {
            collect_discarded_results(body, observed, discarded, depth + 1);
        };
        match stmt {
            Statement::While { body: inner, .. } | Statement::Foreach { body: inner, .. } => {
                body(inner, false);
            }
            Statement::For {
                init,
                next,
                body: inner,
                ..
            } => {
                body(init, false);
                body(next, false);
                body(inner, false);
            }
            Statement::Catch {
                body: inner,
                result_var,
                ..
            } => body(inner, result_var.is_some()),
            Statement::Try {
                body: inner,
                handlers,
                finally_body,
                ..
            } => {
                body(inner, observed);
                for handler in handlers {
                    body(&handler.body, observed);
                }
                if let Some(finally) = finally_body {
                    body(finally, false);
                }
            }
            Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Block { .. }
            | Statement::UpFrame { .. } => {
                for inner in stmt.child_scripts() {
                    body(inner, observed);
                }
            }
            _ => {
                let children = stmt.child_scripts();
                if children.is_empty() {
                    if !observed {
                        discarded.insert(stmt.span());
                    }
                } else {
                    for inner in children {
                        body(inner, true);
                    }
                }
            }
        }
    }
}

impl<'a> RaiseProof<'a> {
    pub(crate) fn new(
        ctx: &'a PassContext<'_>,
        fu: &'a FunctionUnit,
        execution_namespace: Option<&tcl_binding::command_binding::ir::ExecutionNamespace>,
        is_top_level: bool,
    ) -> Self {
        // Alias recognition is registry-driven; a registry-less context (unit
        // tests) falls back to the cached default.
        let registry = ctx.registry.unwrap_or_else(|| {
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .commands()
                .facts()
        });
        let metadata = ctx.ir_module.map_or_else(
            || fu.invocation_metadata_context(registry),
            |module| fu.invocation_metadata_context_for_module(registry, module),
        );
        let logical_source_assistance = metadata.is_some()
            && ctx.ir_module.is_some_and(|module| {
                tcl_binding::registry_invocation::InvocationMetadataContext::for_module(
                    registry, module,
                )
                .and_then(|metadata| module.original_invocation_source_purpose(registry, metadata))
                    == Some(tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
            });
        Self {
            fu,
            source_unit: None,
            source: ctx.source,
            source_config: ctx.source_lexer_config,
            metadata_available: metadata.is_some(),
            logical_source_assistance,
            scope_aliases: tcl_analysis::scope_aliases::scan_scope_aliases_with_metadata_context(
                &fu.cfg, registry, metadata,
            ),
            module_traced: ctx.ir_module.map(|m| &m.traced_variables),
            incr_creates_absent: ctx
                .registry
                .is_some_and(tcl_analysis::value_transfer::typed_incr_creates_absent),
            calls: CallCompletion {
                procedures: &ctx.interproc.procedures,
                redefined: ctx.ir_module.map(|m| &m.redefined_procedures),
                mutations: &ctx.command_mutations,
                traces_commands: ctx
                    .ir_module
                    .is_some_and(|m| !m.traced_commands.is_empty() || m.has_dynamic_trace),
                module: ctx.ir_module,
                registry,
                defined: Defined::of(ctx, fu, execution_namespace.is_some(), is_top_level),
            },
            discarded: discarded_results(ctx, fu, is_top_level),
        }
    }

    /// Whether the statement at `idx` of `block`, whose def is `def`, can be
    /// deleted: its value and its store cannot raise, and its result is not
    /// the one its body leaves. An `incr`'s value proof already reads the
    /// place it writes ([`Self::incr_cannot_raise`]).
    fn permits_deletion(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
        stmt: &Statement,
        def: &(tcl_names::variable::VariableCellKey, u32),
    ) -> bool {
        self.discarded.contains(&stmt.span()) && self.completes(block, idx, stmt, def)
    }

    /// Whether the statement at `idx` of `block`, whose def is `def`, runs to
    /// its end: neither its value nor its store can raise.
    pub(crate) fn completes(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
        stmt: &Statement,
        def: &(tcl_names::variable::VariableCellKey, u32),
    ) -> bool {
        self.value_cannot_raise(block, idx, stmt, def)
            && (matches!(stmt, Statement::Incr { .. })
                || self.store_cannot_raise(block, idx, &def.0))
    }

    /// Whether the store to `cell` the statement at `idx` of `block` makes
    /// completes: unseen code cannot rebind the place, which holds nothing
    /// where the statement runs or a binding of the kind the statement
    /// writes. An element write raises on a scalar and a scalar write on an
    /// array, so an element write needs its array unbound or an array, a
    /// scalar write its place unbound or a scalar.
    fn store_cannot_raise(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
        cell: &tcl_names::variable::VariableCellKey,
    ) -> bool {
        use tcl_names::variable::VariableCellKey;
        let place_cell = match cell {
            VariableCellKey::Element { cell, .. } => cell.as_ref(),
            cell => cell,
        };
        let (Some(statement), Some(place)) = (
            self.statement(block, idx),
            self.fu.ssa.cell_symbol(place_cell),
        ) else {
            return false;
        };
        let observed = |key: &VariableCellKey| match key {
            VariableCellKey::Activation { simple, .. } => {
                simple.try_utf8().map_or(true, |name| self.observed(name))
            }
            key => self
                .fu
                .ssa
                .cell_symbol(key)
                .is_none_or(|symbol| self.observed(self.fu.ssa.var_name(symbol))),
        };
        if observed(cell) || observed(place_cell) {
            return false;
        }
        let element_write = statement.defs.keys().any(|&def| {
            matches!(
                self.fu.ssa.cell_key(def),
                Some(VariableCellKey::Element { cell, .. }) if cell.as_ref() == place_cell
            )
        });
        let kind = if element_write {
            BindingKind::Array
        } else {
            BindingKind::Scalar
        };
        match self.fu.sccp.existence_before(block, idx, place) {
            Some(Existence::Unbound) => true,
            Some(Existence::Bound(bound)) => bound == kind,
            Some(Existence::MayBound) => self.only_ever_binds(place, kind),
            _ => false,
        }
    }

    /// Whether `place` holds nothing or a binding of `kind` throughout the
    /// function: every version of it but a φ, which only joins the others, is
    /// proven to. A store in a loop body finds its own binding from the pass
    /// before, or none on the first.
    fn only_ever_binds(&self, place: tcl_lowering::ssa::Symbol, kind: BindingKind) -> bool {
        let joins: HashSet<tcl_lowering::ssa::Version> = self
            .fu
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.phis)
            .filter(|phi| phi.name == place)
            .map(|phi| phi.version)
            .collect();
        self.fu
            .sccp
            .existence
            .iter()
            .filter(|((symbol, version), _)| *symbol == place && !joins.contains(version))
            .all(|(_, fact)| match fact {
                Existence::Unbound => true,
                Existence::Bound(bound) => *bound == kind,
                Existence::MayBound | Existence::Pending => false,
            })
    }

    pub(crate) fn with_source_unit(mut self, unit: &'a CompilationUnit) -> Self {
        if self.source == unit.source
            && self
                .source_config
                .is_none_or(|config| config == unit.ir_module.lexer_config)
            && self
                .calls
                .module
                .is_none_or(|module| std::ptr::eq(module, &raw const unit.ir_module))
        {
            self.source_unit = Some(unit);
        }
        self
    }

    /// Whether a trace, a scope alias or an alias-observed link may unset or
    /// guard `name` where this function cannot see it. Element names check
    /// their base too.
    fn observed(&self, name: &str) -> bool {
        let base = tcl_syntax::naming::split_element_ref(name).map_or(name, |(base, _)| base);
        self.scope_aliases.contains(name)
            || self.scope_aliases.contains(base)
            || self.fu.cfg.alias_observed_vars.contains(name)
            || self.fu.cfg.alias_observed_vars.contains(base)
            || self.module_traced.is_some_and(|t| {
                tcl_binding::command_binding::trace_registrations::name_may_be_observed(
                    t,
                    base,
                    false,
                    tcl_binding::command_binding::trace_registrations::ObservationPolicy::Module,
                )
            })
    }

    /// Whether the statement at `idx` of `block`, whose def is `def`, can be
    /// deleted without losing an error its value would raise.
    fn value_cannot_raise(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
        stmt: &Statement,
        def: &(tcl_names::variable::VariableCellKey, u32),
    ) -> bool {
        if !self.metadata_available {
            return false;
        }
        if self.fu.sccp.raised.contains(&(block, idx)) {
            return false;
        }
        let folded = || {
            self.fu.ssa.cell_symbol(&def.0).is_some_and(|sym| {
                !self.fu.sccp.preserved.contains_key(&(sym, def.1))
                    && matches!(
                        self.fu.sccp.values.get(&(sym, def.1)),
                        Some(
                            tcl_values::lattice::LatticeValue::Const(_)
                                | tcl_values::lattice::LatticeValue::ConstSet(_)
                        )
                    )
            })
        };
        match stmt {
            Statement::AssignConst { .. } => true,
            // An element read (`$a(k)`, `$a($i)`) raises when its base is a
            // scalar or lacks the element, and a command substitution on its
            // own words, neither of which the reads' existence can show.
            Statement::AssignValue { .. } => {
                folded()
                    || stmt.tokens().is_some_and(|tokens| {
                        tokens.source_binding().is_some_and(|binding| {
                            binding.original_arguments_complete_normally(tokens)
                        })
                    })
                    || (self.logical_source_assistance
                        && self.calls_complete(stmt)
                        && self.reads_are_set(block, idx))
            }
            Statement::Incr { amount, .. } => {
                folded() || self.incr_cannot_raise(block, idx, amount.as_deref())
            }
            _ => folded(),
        }
    }

    /// The original value word's lexical reads and authentic child calls.
    /// Procedure targets join the same Logical Module's original allocation,
    /// header and effective argument vector. Supplied summaries, definition reach,
    /// purity and observer guards remain independent; variable existence is
    /// checked by `reads_are_set` before any deletion proof consumes this result.
    fn calls_complete(&self, stmt: &Statement) -> bool {
        let Statement::AssignValue {
            tokens: Some(tokens),
            ..
        } = stmt
        else {
            return false;
        };
        let [_, _, value] = tokens.word_exprs.as_slice() else {
            return false;
        };
        let calls = &self.calls;
        if calls.traces_commands {
            return false;
        }
        let Some(module) = calls.module else {
            return false;
        };
        let Some(mut walk) =
            tcl_unit::interprocedural::CompletionWalk::for_module(module, calls.registry, false)
        else {
            return false;
        };
        let site = stmt.span().start();
        walk.word_in(tokens, value)
            && walk
                .calls()
                .iter()
                .all(|(qname, words)| calls.completes(qname, *words, site))
    }

    /// Whether every variable the statement substitutes is bound as a scalar
    /// where it reads it.
    fn reads_are_set(&self, block: tcl_binding::command_binding::cfg::BlockId, idx: usize) -> bool {
        let Some(ssa_stmt) = self.statement(block, idx) else {
            return false;
        };
        ssa_stmt
            .uses
            .keys()
            .filter(|sym| !ssa_stmt.quoted_uses.contains(sym))
            .all(|&sym| {
                !self.observed(self.fu.ssa.var_name(sym))
                    && self.fu.sccp.existence_before(block, idx, sym)
                        == Some(Existence::Bound(BindingKind::Scalar))
            })
    }

    /// Whether `incr place ?amount?` at `idx` of `block` completes: an
    /// integer literal amount, a scalar place unseen code cannot guard, which
    /// holds an integer wherever it is bound, and a place bound where the
    /// statement reads it unless the profile's releases all create an absent
    /// one. An element's base may be a scalar, which the element's fact cannot
    /// show, so an element is never proved.
    fn incr_cannot_raise(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
        amount: Option<&str>,
    ) -> bool {
        let Some((sym, source_name)) = self.original_incr_target(block, idx) else {
            return false;
        };
        // Tcl literal receiver values have no substitution sigil to strip.
        // Elements remain excluded independently of their root's scalar facts.
        if tcl_syntax::naming::split_element_ref_bytes(&source_name).is_some() {
            return false;
        }
        let Ok(place) = std::str::from_utf8(&source_name) else {
            return false;
        };
        if self.observed(place) {
            return false;
        }
        if amount.is_some_and(|amount| {
            tcl_registry::value_transfer::ExactValue::from_literal(amount)
                .as_int()
                .is_none()
        }) {
            return false;
        }
        let holds_integer = || {
            self.statement(block, idx)
                .and_then(|ssa_stmt| ssa_stmt.uses.get(&sym))
                .is_some_and(|&ver| self.integer_where_bound(sym, ver, &mut HashSet::new()))
        };
        match self.fu.sccp.existence_before(block, idx, sym) {
            Some(Existence::Unbound) => self.incr_creates_absent,
            Some(Existence::MayBound) => self.incr_creates_absent && holds_integer(),
            Some(Existence::Bound(BindingKind::Scalar)) => holds_integer(),
            _ => false,
        }
    }

    /// Select the literal receiver from the current source-definition facade,
    /// not a reference-normalised name or displayed SSA label.
    fn original_incr_target(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        index: usize,
    ) -> Option<(tcl_lowering::ssa::Symbol, Vec<u8>)> {
        let unit = self.source_unit?;
        let statement = self.statement(block, index)?;
        let tokens = tcl_lowering::ssa::SsaSourceView::at_statement(&self.fu.ssa, block, index)
            .source_tokens()?;
        let mut original = tokens.clone();
        tcl_ir::rebase::rebase_command_tokens(&mut original, self.fu.base_offset);
        let mut selected = None;
        for word in original.words() {
            let Some(span) = word.original_written_span(unit.ir_module.source.bytes()) else {
                continue;
            };
            let Some(definition) = tcl_unit::ssa_source_view::original_analysis_definition_at_unit(
                unit,
                span,
                self.calls.registry,
            ) else {
                continue;
            };
            if !std::ptr::eq(definition.function(), self.fu)
                || statement.defs.get(&definition.symbol()) != Some(&definition.version())
                || statement.may_defs.contains(&definition.symbol())
            {
                continue;
            }
            let candidate = (definition.symbol(), definition.source_name_bytes().to_vec());
            if selected.as_ref().is_some_and(|old| old != &candidate) {
                return None;
            }
            selected = Some(candidate);
        }
        selected
    }

    /// Whether the version `(sym, ver)` holds an integer wherever the place
    /// is bound: a constant integer, a φ every incoming value of which does,
    /// or the entry value of a place nothing binds on entry. A φ cycle adds no
    /// value of its own, so a revisited value counts; any other value reaches
    /// the cycle through another φ operand.
    fn integer_where_bound(
        &self,
        sym: tcl_lowering::ssa::Symbol,
        ver: tcl_lowering::ssa::Version,
        visiting: &mut HashSet<tcl_lowering::ssa::ValueKey>,
    ) -> bool {
        use tcl_values::lattice::{ConstValue, LatticeValue};
        if !visiting.insert((sym, ver)) {
            return true;
        }
        match self.fu.sccp.values.get(&(sym, ver)) {
            Some(LatticeValue::Const(value)) => {
                return matches!(value, ConstValue::Number(NumericValue::Int(_)));
            }
            Some(LatticeValue::ConstSet(values)) => {
                return values
                    .iter()
                    .all(|value| matches!(value, ConstValue::Number(NumericValue::Int(_))));
            }
            _ => {}
        }
        if ver == 0 {
            return self.fu.sccp.existence.get(&(sym, 0)) == Some(&Existence::Unbound);
        }
        let incoming: Option<Vec<tcl_lowering::ssa::Version>> =
            self.fu.ssa.blocks.values().find_map(|b| {
                b.phis
                    .iter()
                    .find(|phi| phi.name == sym && phi.version == ver)
                    .map(|phi| phi.incoming.values().copied().collect())
            });
        incoming.is_some_and(|incoming| {
            incoming
                .into_iter()
                .all(|v| self.integer_where_bound(sym, v, visiting))
        })
    }

    /// The SSA statement at `idx` of `block`.
    fn statement(
        &self,
        block: tcl_binding::command_binding::cfg::BlockId,
        idx: usize,
    ) -> Option<&'a tcl_lowering::ssa::SsaStatement> {
        self.fu
            .ssa
            .blocks
            .get(&block)
            .and_then(|b| b.statements.get(idx))
    }
}

/// Whether a word runs a command substitution: an unescaped `[`. A bracket
/// inside a braced part of the word is text, which a false positive only
/// treats as a command and so keeps a store.
/// Collect the qualified names of procs / methods that interprocedural
/// analysis has proven pure — threaded into the O109 / O126 RHS-purity
/// gates so `set unused [pureProc]` / `set unused [my pureMethod]` can
/// fold.
fn pure_call_targets(
    ctx: &PassContext<'_>,
) -> HashSet<tcl_binding::command_binding::ir::ProcedureId> {
    ctx.interproc
        .procedures
        .iter()
        .filter(|(_, summary)| summary.pure)
        .map(|(name, _)| *name)
        .collect()
}

/// Run the elimination pass — emits O107, O108, O109, O126
/// across every function in `cu`.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    let is_top_level = |fu: &FunctionUnit| std::ptr::eq(fu, &raw const cu.top_level);
    // O109/O126 closure: the user-proc / TclOO-method purity sets
    // that gate RHS-side-effect-safe deletion (owned so the `&mut ctx`
    // calls below don't alias `ctx.interproc`).
    let interproc_pure = pure_call_targets(ctx);
    let proc_index = tcl_unit::interprocedural::build_proc_index_from_summaries(&ctx.interproc);

    if deep_analysis_available(&cu.top_level) {
        emit_unreachable(ctx, &cu.top_level);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            config: cu.top_level.source_lexer_config(),
            metadata: ctx.registry.and_then(|registry| {
                cu.top_level
                    .invocation_metadata_context_for_module(registry, &cu.ir_module)
            }),
            module: Some(&cu.ir_module),
        };
        let baseline = emit_dead_stores_and_unused(
            cu,
            ctx,
            &cu.top_level,
            is_top_level(&cu.top_level),
            purity,
            None,
            &proc_index,
        );
        emit_adce(cu, ctx, &cu.top_level, &baseline, purity, true, None);
    }

    // `manager::build_pass_context` populates this shared safety fact once,
    // before every pass runs. Retain the event-only projection here so plain
    // procedures with an equal local spelling are not needlessly suppressed.
    let saved_proc_cross = std::mem::take(&mut ctx.cross_event_vars);
    for (qname, fu) in &cu.procedures {
        if !deep_analysis_available(fu) {
            continue;
        }
        ctx.cross_event_vars = if ctx.registry.is_some_and(|registry| {
            cu.ir_module.procedures.get(qname).is_some_and(|procedure| {
                tcl_unit::source_graph::event_body_for_procedure(
                    &cu.ir_module,
                    qname,
                    procedure,
                    registry,
                )
                .is_some()
            })
        }) {
            cu.connection_scope
                .as_ref()
                .map_or_default(|scope| scope.handler_source_names(qname, false))
        } else {
            std::collections::HashSet::new()
        };
        emit_unreachable(ctx, fu);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            config: fu.source_lexer_config(),
            metadata: ctx.registry.and_then(|registry| {
                fu.invocation_metadata_context_for_module(registry, &cu.ir_module)
            }),
            module: Some(&cu.ir_module),
        };
        let baseline = emit_dead_stores_and_unused(cu, ctx, fu, false, purity, None, &proc_index);
        emit_adce(cu, ctx, fu, &baseline, purity, false, None);
    }
    ctx.cross_event_vars = saved_proc_cross;

    // Method functions retain the same original nested dispatch requirements.
    // The owning class selects parameter metadata, not receiver-method purity.
    // Instance variables
    // escape the method frame (they are object state), so they are fed
    // through the same escaping channel iRules cross-event state uses —
    // the dead-store / unused-assignment passes must not delete a
    // state-mutating `set ivar ...` inside the method body.
    let saved_cross = std::mem::take(&mut ctx.cross_event_vars);
    for (mqname, fu) in &cu.methods {
        if !deep_analysis_available(fu) {
            continue;
        }
        let ir_method = cu.ir_module.methods.get(mqname);
        let execution_namespace = ir_method.map(|m| &m.execution_namespace);
        ctx.cross_event_vars = ir_method.map_or_default(|m| m.instance_vars.clone());
        emit_unreachable(ctx, fu);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            config: fu.source_lexer_config(),
            metadata: ctx.registry.and_then(|registry| {
                fu.invocation_metadata_context_for_module(registry, &cu.ir_module)
            }),
            module: Some(&cu.ir_module),
        };
        let baseline = emit_dead_stores_and_unused(
            cu,
            ctx,
            fu,
            false,
            purity,
            execution_namespace,
            &proc_index,
        );
        emit_adce(cu, ctx, fu, &baseline, purity, false, execution_namespace);
    }
    ctx.cross_event_vars = saved_cross;
}

/// Whether `fu`'s lattices are real facts this pass may read.
///
/// A unit the complexity guard excludes from deep analysis
/// ([`FunctionUnit::trivial_guarded`]) carries trivial SSA, empty def-use
/// chains, and a `SccpResult::default()` whose executable-block set is empty
/// because nothing computed one — an absence of facts, not the fact that SCCP
/// proved every block dead. O107 is the one report in this pass that reads a
/// *missing* block as a positive fact, so it must not run over such a unit:
/// every statement in the body would answer "unreachable" and the whole body
/// would be offered for deletion.
///
/// Guarded units are common rather than exotic. `TclOO` method bodies reach
/// the guard through `ir_helpers::requires_runtime_command_namespace`: a
/// method runs in the receiver's namespace, chosen at run time, which can
/// shadow any relative command name, so one unqualified head anywhere in the
/// body (`return [self class]`, `puts hi`) is enough.
///
/// The remaining reports (O108 ADCE, O109 dead stores, O126 unused
/// assignments) walk def-use chains and so find nothing in a guarded unit
/// either way. They are skipped alongside O107 so the whole pass honours one
/// rule rather than three: a guarded unit's lattices are never read as facts.
fn deep_analysis_available(fu: &FunctionUnit) -> bool {
    !fu.complexity_guarded
}

fn emit_unreachable(ctx: &mut PassContext<'_>, fu: &FunctionUnit) {
    let unreachable = unreachable_blocks(&fu.cfg, &fu.sccp);
    let live = live_spans(&fu.cfg, &unreachable);
    // cfg_order is deterministic (RPO + trailing unreachables).
    for block_id in cfg_order(&fu.cfg) {
        if !unreachable.contains(&block_id) {
            continue;
        }
        let Some(block) = fu.cfg.blocks.get(&block_id) else {
            continue;
        };
        for (index, statement) in block.statements.iter().enumerate() {
            let Some(command_span) = fu.cfg.statement_source_edit_span(block_id, index) else {
                continue;
            };
            // CFG statement spans are relative to the unit's `base_offset`;
            // absolutise before slicing `ctx.source` / emitting.
            let span = fu.abs_span(command_span);
            // Skip zero-length spans — those are synthesised IR
            // (e.g. implicit barriers) with no user-visible
            // source text to delete.
            if span.is_empty() {
                continue;
            }
            // A statement whose span holds code that runs is not dead code
            // of its own: the binding of a `try` handler's variables carries
            // the span of the whole `try`, and a handler that never runs —
            // one an earlier handler pre-empts, or a `-` handler — leaves the
            // `try` that does.
            if encloses_live_code(statement.span(), &live) {
                continue;
            }
            let Some(rewrite_span) = original_statement_rewrite_span(ctx, span) else {
                continue;
            };
            // An unbraced body is the enclosing command's own word, which has
            // to stay a word.
            let replacement = if is_bare_script_word(ctx.source, rewrite_span) {
                "{}"
            } else {
                ""
            };
            ctx.report(Optimisation::new(
                DiagCode::O107,
                "Eliminate unreachable dead code",
                rewrite_span,
                replacement,
            ));
        }
    }
}

/// The spans of what the reachable blocks run — their statements and their
/// terminators — sorted by where they start.
fn live_spans(
    cfg: &CfgFunction,
    unreachable: &HashSet<tcl_binding::command_binding::cfg::BlockId>,
) -> Vec<tcl_lexer::Span> {
    let mut spans: Vec<tcl_lexer::Span> = cfg
        .blocks
        .iter()
        .filter(|(id, _)| !unreachable.contains(*id))
        .flat_map(|(_, block)| {
            block
                .statements
                .iter()
                .map(Statement::span)
                .chain(block.terminator.as_ref().and_then(Terminator::span))
        })
        .filter(|span| !span.is_empty())
        .collect();
    spans.sort_unstable_by_key(|span| (span.start(), span.end()));
    spans
}

/// Whether `span` holds the whole of one of the `live` spans (sorted by
/// start).
fn encloses_live_code(span: tcl_lexer::Span, live: &[tcl_lexer::Span]) -> bool {
    let first = live.partition_point(|other| other.start() < span.start());
    live[first..]
        .iter()
        .take_while(|other| other.start() < span.end())
        .any(|other| other.end() <= span.end())
}

/// Return the set of block ids SCCP determined unreachable
/// from the CFG entry.
fn unreachable_blocks(
    cfg: &CfgFunction,
    sccp: &SccpResult,
) -> HashSet<tcl_binding::command_binding::cfg::BlockId> {
    cfg.blocks
        .keys()
        .filter(|id| !sccp.executable_blocks.contains(*id))
        .copied()
        .collect()
}
