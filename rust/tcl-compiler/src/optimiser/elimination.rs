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
//! place and the binding's disappearance are its effects. A store whose
//! value can raise stays as well (`RaiseProof`): deleting it would drop
//! the error, so a value reading a variable the existence rung does not hold
//! bound as a scalar where it reads it, an `expr` that does not fold, a
//! command substitution that does not fold — but a call to a procedure the
//! summary proves pure and completing whatever its arguments hold — and an
//! `incr` that may find its place absent under a release the profile spans,
//! or holding something other than an integer, are kept.
//!
//! Emission order is the deterministic CFG `cfg_order` (reverse
//! post-order from the entry, unreachable blocks appended).

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;
use tcl_lexer::TokenType;

use tcl_registry::CommandRegistry;
use tcl_registry::value_transfer::{BindingKind, Existence};

use crate::cfg::{Function as CfgFunction, Terminator};
use crate::compilation_unit::{CompilationUnit, FunctionUnit, FunctionUnitIdentity};
use crate::def_use::DefKind;
use crate::depth_guard::{MAX_BRACKET_TEXT_DEPTH, MAX_EXPR_NODE_DEPTH};
use crate::expr_ast::ExprNode;
use crate::ir::Statement;
use crate::sccp::{SccpResult, cfg_order};
use crate::side_effects::classify_side_effects;
use crate::unseen_effects::Policy;

use super::helpers::spans::{comment_above, full_rewrite_span, line_delete_span};
use super::{Optimisation, PassContext};

/// True when `text` (a Tcl word body) contains a command substitution
/// that has an observable side effect — writes a variable, prints to
/// stdout, mutates global state, runs a dynamic barrier, etc. Used to
/// gate elimination of unused / dead assignments: `set v [puts X]`
/// discards the result but still prints, so the assignment is NOT safe
/// to delete.
///
/// `interproc_pure` is the set of qualified user-proc names proven pure
/// by interprocedural analysis; a cmd-sub of such a proc is treated as
/// side-effect-free even though [`classify_side_effects`] is
/// conservative for user commands. `pure_methods` + `enclosing_class`
/// recognise a pure `my <method>` self-dispatch. Conservative:
/// anything we can't classify (unknown proc, dynamic dispatch,
/// unparseable / no registry) is treated as having a side effect.
/// Read-only purity context for the dead-code side-effect gates: the command
/// registry plus the interprocedurally-proven pure procs / methods and the
/// enclosing class for `my`-dispatch resolution. Bundled so the recursive
/// side-effect checks stay within the argument limit.
#[derive(Clone, Copy)]
pub(crate) struct PurityCtx<'a> {
    pub(crate) registry: Option<&'a CommandRegistry>,
    pub(crate) interproc_pure: &'a HashSet<String>,
    pub(crate) pure_methods: &'a HashSet<String>,
    pub(crate) enclosing_class: Option<&'a str>,
    /// The document's lexer configuration.  The purity walk re-lexes an
    /// already-extracted word to find its `[…]` substitutions and segments
    /// each one into a head plus arguments, so it must read the bytes under
    /// the grammar the document was lexed with — an iRules `}{`, a Jim
    /// `$(…)` or an 8.4 `{*}` puts the head in a different place.
    pub(crate) config: tcl_lexer::LexerConfig,
}

#[derive(Clone, Copy)]
struct EffectCtx<'a> {
    purity: PurityCtx<'a>,
    execution_namespace: Option<&'a crate::ir::ExecutionNamespace>,
}

fn word_has_observable_side_effect(text: &str, effect: EffectCtx<'_>, depth: u32) -> bool {
    // Native-stack safety net: this recurses into nested `[cmd
    // …]` substitutions inside a single word's raw text, a genuinely
    // unbounded axis. Past the cap, assume an observable side effect — the
    // conservative direction, so an assignment whose RHS nests deeper than we
    // can scan is never wrongly deleted.
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return true;
    }
    let purity = effect.purity;
    let PurityCtx {
        interproc_pure,
        pure_methods,
        enclosing_class,
        ..
    } = purity;
    if !text.contains('[') {
        return false;
    }
    // No registry to classify embedded commands → conservative.
    let Some(registry) = purity.registry else {
        return true;
    };
    let sm = tcl_lexer::SourceMap::new(text);
    let lexer = crate::word_subst::substituted_text_lexer(text, purity.config);
    let Ok(tokens) = lexer.tokenise_all() else {
        return true; // unparseable → conservative
    };
    for tok in &tokens {
        if tok.kind == tcl_lexer::TokenType::Var
            && let Some(index) = crate::word_subst::var_index(text, *tok, purity.config)
            && word_has_observable_side_effect(&text[index], effect, depth + 1)
        {
            return true;
        }
        if tok.kind != tcl_lexer::TokenType::Cmd {
            continue;
        }
        // `token_text` yields the command substitution's inner text
        // (brackets stripped); segment it to get name + args.
        let cmds = crate::segmenter::segment_commands_with_offset_and_config(
            sm.token_text(*tok),
            0,
            purity.config,
        );
        if cmds.len() != 1 || cmds[0].texts.is_empty() {
            // Multi-command substitution or empty → conservative.
            return true;
        }
        let cmd_name = cmds[0].texts[0].as_str();
        let cmd_args: &[String] = &cmds[0].texts[1..];
        if effect
            .execution_namespace
            .is_some_and(|namespace| namespace.for_head(cmd_name).is_none())
        {
            // TclOO selects the receiver namespace at invocation time. A
            // relative command there can be shadowed by an object-local
            // command, including `my` / `next`; a registry spelling is not an
            // exact binding proof.
            return true;
        }
        let se = classify_side_effects(registry, cmd_name, cmd_args, None, None);
        if !se.pure {
            // A user proc / method that the registry can't classify may
            // have been interprocedurally proven pure — consult those.
            let proc_pure = interproc_pure.contains(cmd_name)
                || interproc_pure.contains(format!("::{cmd_name}").as_str())
                || interproc_pure.contains(cmd_name.trim_start_matches(':'));
            // The contextual self-dispatch keyword is registry data, not a
            // name literal. Runtime-selected spellings already returned
            // conservatively above.
            let self_dispatch_pure = registry.method_dispatch_keyword(cmd_name)
                == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
                && !cmd_args.is_empty()
                && enclosing_class.is_some_and(|cls| method_pure(cls, &cmd_args[0], pure_methods));
            if !proc_pure && !self_dispatch_pure {
                return true;
            }
        }
        // Recurse into nested substitutions inside the args.
        for arg in cmd_args {
            if word_has_observable_side_effect(arg, effect, depth + 1) {
                return true;
            }
        }
    }
    false
}

/// Return `true` iff `class_qname::method_name` (or a common qualifier
/// spelling) is in `pure_methods`.
fn method_pure(class_qname: &str, method_name: &str, pure_methods: &HashSet<String>) -> bool {
    if method_name.is_empty() {
        return false;
    }
    let cls = class_qname.trim_start_matches(':');
    [
        format!("{class_qname}::{method_name}"),
        format!("::{cls}::{method_name}"),
        format!("{cls}::{method_name}"),
    ]
    .iter()
    .any(|k| pure_methods.contains(k))
}

/// Expr-tree analogue of [`word_has_observable_side_effect`] — `true`
/// if any embedded command substitution in the expression has an
/// observable side effect.
fn expr_has_observable_side_effect(node: &ExprNode, effect: EffectCtx<'_>, depth: u32) -> bool {
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, assume an observable side effect
    // — the conservative direction, so an expression assignment nested deeper
    // than we can walk is never wrongly deleted. (Calls into
    // `word_has_observable_side_effect` re-enter that walker at bracket-text
    // depth 0: a leaf's raw text is a separate, independent recursion axis.)
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match node {
        ExprNode::Command { text, .. } | ExprNode::Raw { text } => {
            word_has_observable_side_effect(text, effect, 0)
        }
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
        ExprNode::String { text, .. } => crate::word_subst::quoted_operand_body(text)
            .is_some_and(|body| word_has_observable_side_effect(body, effect, 0)),
        ExprNode::Var { text, .. } => word_has_observable_side_effect(text, effect, 0),
        _ => false,
    }
}

/// `true` when `stmt` is an assignment whose RHS can be discarded
/// without losing observable behaviour. A literal (`AssignConst`) is
/// always safe; value / expr forms require every embedded command
/// substitution to be provably side-effect-free; `incr v` is safe when
/// its optional amount word has no side effect (whether it can raise is
/// [`RaiseProof`]'s question). Any other statement form is
/// conservatively unsafe — a `Call` among them, so an unbind (`unset x`,
/// `array unset x`) is never removed, whatever reads the definition it
/// makes.
pub(crate) fn assignment_safe_to_delete(stmt: &Statement, purity: PurityCtx<'_>) -> bool {
    assignment_safe_to_delete_with_effect(
        stmt,
        EffectCtx {
            purity,
            execution_namespace: None,
        },
    )
}

fn assignment_safe_to_delete_with_effect(stmt: &Statement, effect: EffectCtx<'_>) -> bool {
    match stmt {
        Statement::AssignConst { .. } => true,
        Statement::AssignValue { value, .. } => !word_has_observable_side_effect(value, effect, 0),
        Statement::AssignExpr { expr, .. } => !expr_has_observable_side_effect(expr, effect, 0),
        // `incr v` reads + writes v — the assignment itself is the
        // observable effect, so deleting it is OK when v is dead and the
        // optional amount word is side-effect-free.
        Statement::Incr { amount, .. } => match amount {
            None => true,
            Some(a) => !word_has_observable_side_effect(a, effect, 0),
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
/// * a typed command cannot have a known binding outside the builtin the statement models;
/// * a statement the solver proved raises where a handler is thrown to
///   ([`crate::sccp::SccpResult::raised`]) never qualifies: its effect is
///   the raise, and the handler runs on without its later statements;
/// * a literal (`AssignConst`) cannot raise;
/// * a value SCCP folds to a constant evaluated cleanly qualifies: SCCP reads
///   an undefined, traced or escaping name as overdefined, and a definition
///   a raise left holding the value before it is preserved
///   ([`crate::sccp::SccpResult::preserved`]), which is no clean evaluation;
/// * otherwise a word value (`AssignValue`) qualifies when the existence rung
///   holds every variable it reads bound as a scalar where the statement
///   reads it ([`crate::sccp::SccpResult::existence_before`]) and it has no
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
struct RaiseProof<'a> {
    fu: &'a FunctionUnit,
    /// The document's text, for a statement the parser rejects.
    source: &'a str,
    /// Who else observes the function's stores; a name another frame or
    /// name reaches may be unset there.
    observers: super::StoreObservers<'a>,
    /// Names a module-wide trace guards; a read trace may raise.
    deferred_reads: Option<&'a crate::ir::DeferredWrites>,
    module_traced: Option<&'a std::collections::BTreeSet<String>>,
    /// Whether every release the profile names creates the cell an `incr`
    /// of an absent place reads (8.5 onwards); 8.4 raises `can't read`.
    incr_creates_absent: bool,
    /// What proves a value's calls complete ([`Self::calls_complete`]).
    calls: CallCompletion<'a>,
}

/// What [`RaiseProof::calls_complete`] reads of the module: the procedures'
/// summaries and how their names stand.
struct CallCompletion<'a> {
    /// Each procedure's summary, by qualified name.
    procedures: &'a HashMap<String, crate::interprocedural::ProcSummary>,
    /// The procedures the module defines more than once.
    redefined: Option<&'a HashSet<String>>,
    /// The module's command bindings: a renamed or aliased procedure's name
    /// denotes another command.
    mutations: &'a crate::command_binding::ModuleCommandMutations,
    /// Whether the module traces a command, whose callback may raise.
    traces_commands: bool,
    /// The document's grammar, which a value's words were lexed under.
    config: tcl_lexer::LexerConfig,
    /// Whether the function runs in a namespace chosen at run time — a
    /// method body — where a relative head names no proven procedure.
    runtime_namespace: bool,
    /// Which procedures are surely defined where the function's calls run.
    defined: Defined<'a>,
}

/// Which procedures are surely defined where a function's calls run.
enum Defined<'a> {
    /// A procedure's body: the callees its summary proves defined before the
    /// load may first run it.
    Callees(&'a [String]),
    /// The load's own statements: a callee whose `proc` statement surely ran
    /// before the call's.
    Before,
    /// Nothing is proved: a method body, or a body a procedure runs.
    Nothing,
}

impl<'a> Defined<'a> {
    /// Which definitions the module and summaries prove for this unit.
    fn of(ctx: &'a PassContext<'_>, fu: &FunctionUnit, identity: FunctionUnitIdentity<'_>) -> Self {
        match identity {
            FunctionUnitIdentity::TopLevel if fu.cfg.top_level => Self::Before,
            FunctionUnitIdentity::Procedure(qname) => ctx
                .interproc
                .procedures
                .get(qname)
                .map_or(Self::Nothing, |summary| {
                    Self::Callees(&summary.defined_callees)
                }),
            FunctionUnitIdentity::TopLevel | FunctionUnitIdentity::Other(_) => Self::Nothing,
        }
    }

    /// Whether `summary`'s procedure is surely defined where a call at
    /// `site` runs.
    fn admits(&self, summary: &crate::interprocedural::ProcSummary, site: u32) -> bool {
        match self {
            Self::Callees(callees) => callees.contains(&summary.qualified_name),
            Self::Before => summary.defined_at.is_some_and(|at| at < site),
            Self::Nothing => false,
        }
    }
}

impl CallCompletion<'_> {
    /// The procedure of the module `head` names from `function`, as Tcl
    /// resolves a command: the function's namespace, then the global one.
    fn procedure(&self, function: &str, head: &str) -> Option<String> {
        if self.runtime_namespace && !head.starts_with("::") {
            return None;
        }
        crate::interprocedural::resolve_internal_call_with(head, function, |qname| {
            self.procedures.contains_key(qname)
        })
    }

    /// Whether a call to `qname` with `words` words after its head, made by
    /// the statement at `site`, cannot raise: the summary proves the
    /// procedure pure and completing, its parameters accept the count, its
    /// definition surely ran, and its name stands for it.
    fn completes(&self, qname: &str, words: usize, site: u32) -> bool {
        self.procedures.get(qname).is_some_and(|summary| {
            summary.pure
                && summary.completes
                && self.defined.admits(summary, site)
                && u16::try_from(words).is_ok_and(|count| {
                    crate::interprocedural::arity_from_names(&summary.params).accepts(count)
                })
        }) && !self
            .redefined
            .is_some_and(|redefined| redefined.contains(qname))
            && self.mutations.trusts_proc_binding(qname)
    }
}

impl<'a> RaiseProof<'a> {
    fn new(
        ctx: &'a PassContext<'_>,
        fu: &'a FunctionUnit,
        identity: FunctionUnitIdentity<'_>,
        execution_namespace: Option<&crate::ir::ExecutionNamespace>,
    ) -> Self {
        // Alias recognition is registry-driven; a registry-less context (unit
        // tests) falls back to the cached default.
        let registry = ctx.registry.unwrap_or_else(|| {
            tcl_registry::model::ingress::static_context_for("tcl8.6").commands()
        });
        Self {
            fu,
            source: ctx.source,
            observers: super::StoreObservers::of(fu, registry, Some(&ctx.interproc)),
            module_traced: ctx.ir_module.map(|m| &m.traced_variables),
            deferred_reads: ctx.ir_module.and_then(|module| {
                module
                    .top_level_deferred_reads()
                    .filter(|_| fu.cfg.top_level)
            }),
            incr_creates_absent: ctx
                .registry
                .is_some_and(crate::value_transfer::typed_incr_creates_absent),
            calls: CallCompletion {
                procedures: &ctx.interproc.procedures,
                redefined: ctx.ir_module.map(|m| &m.redefined_procedures),
                mutations: &ctx.command_mutations,
                traces_commands: ctx
                    .ir_module
                    .is_some_and(|m| !m.traced_commands.is_empty() || m.has_dynamic_trace),
                config: tcl_lexer::LexerConfig::for_profile(ctx.dialect),
                runtime_namespace: execution_namespace.is_some(),
                defined: Defined::of(ctx, fu, identity),
            },
        }
    }

    /// Whether a trace, or another frame or name of the cell, may unset or
    /// guard `name` where this function cannot see it. Element names check
    /// their base too.
    fn observed(&self, name: &str) -> bool {
        let base = crate::naming::normalise_var_name(name);
        self.observers.names().reaches(name)
            || self
                .module_traced
                .is_some_and(|t| t.contains(base.trim_start_matches("::")))
    }

    /// Whether the statement at `idx` of `block`, whose def is `def`, can be
    /// deleted without losing an error its value would raise.
    fn value_cannot_raise(
        &self,
        block: crate::cfg::BlockId,
        idx: usize,
        stmt: &Statement,
        def: &(String, u32),
    ) -> bool {
        if self.fu.cfg.rebound_command_bindings.contains(&stmt.span())
            || self.fu.sccp.raised.contains(&(block, idx))
            || !self.assignment_target_cannot_raise(block, idx, stmt)
            || self.is_malformed(stmt)
        {
            return false;
        }
        let folded = || {
            self.fu.ssa.var_symbol(&def.0).is_some_and(|sym| {
                !self.fu.sccp.preserved.contains_key(&(sym, def.1))
                    && matches!(
                        self.fu.sccp.values.get(&(sym, def.1)),
                        Some(
                            crate::analyses::LatticeValue::Const(_)
                                | crate::analyses::LatticeValue::ConstSet(_)
                        )
                    )
            })
        };
        match stmt {
            Statement::AssignConst { .. } => true,
            // An element read (`$a(k)`, `$a($i)`) raises when its base is a
            // scalar or lacks the element, and a command substitution on its
            // own words, neither of which the reads' existence can show.
            Statement::AssignValue { value, .. } => {
                folded()
                    || (!has_element_substitution(value)
                        && (!has_command_substitution(value) || self.calls_complete(stmt))
                        && self.reads_are_set(block, idx))
            }
            Statement::Incr {
                name,
                name_braced,
                amount,
                ..
            } => {
                folded()
                    || self.incr_cannot_raise(
                        block,
                        idx,
                        crate::naming::element_var_name_braced(name, *name_braced),
                        amount.as_deref(),
                    )
            }
            _ => folded(),
        }
    }

    /// Whether Tcl rejects the command as it parses it: text follows a word's
    /// close-brace or close-quote (`set {a b}(c) 1`).
    fn is_malformed(&self, stmt: &Statement) -> bool {
        let span = full_rewrite_span(self.source, self.fu.abs_span(stmt.span()));
        self.source
            .get(span.start() as usize..span.end() as usize)
            .and_then(|text| tcl_lexer::first_parse_cut(text, self.calls.config))
            .is_some_and(|cut| {
                matches!(
                    cut.message,
                    tcl_lexer::EXTRA_AFTER_CLOSE_BRACE | tcl_lexer::EXTRA_AFTER_CLOSE_QUOTE
                )
            })
    }

    /// An element assignment checks its base and evaluates an unbraced index
    /// before storing. A dead value does not make either check removable.
    fn assignment_target_cannot_raise(
        &self,
        block: crate::cfg::BlockId,
        idx: usize,
        stmt: &Statement,
    ) -> bool {
        let (Statement::AssignConst {
            name, name_braced, ..
        }
        | Statement::AssignValue {
            name, name_braced, ..
        }
        | Statement::AssignExpr {
            name, name_braced, ..
        }) = stmt
        else {
            return true;
        };
        let (base, index) = crate::naming::split_array_name_braced(name, *name_braced);
        let Some(index) = index else {
            return true;
        };
        if self.observed(base) || (!name_braced && index.contains(['$', '[', '\\'])) {
            return false;
        }
        self.fu.ssa.var_symbol(base).is_some_and(|symbol| {
            matches!(
                self.fu.sccp.existence_before(block, idx, symbol),
                Some(Existence::Unbound | Existence::Bound(BindingKind::Array))
            )
        })
    }

    /// Whether every command the value word of `stmt` (an `AssignValue`)
    /// substitutes is a call that cannot raise: to a procedure of the
    /// module, resolved from the function's namespace as Tcl resolves it,
    /// whose summary proves it pure and completing whatever its arguments
    /// hold, called with a word count its parameters accept, under a name no
    /// redefinition, `rename` or alias moves, in a module that traces no
    /// command; each of its words literal, a variable read or a substitution
    /// of the same kind. Whether the reads are set is
    /// [`Self::reads_are_set`]'s question.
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
        let procedure = |head: &str| calls.procedure(&self.fu.name, head);
        let mut walk = crate::interprocedural::CompletionWalk::new(calls.config, &procedure, None);
        let site = stmt.span().start();
        walk.word(value)
            && walk
                .calls
                .iter()
                .all(|(qname, words)| calls.completes(qname, *words, site))
    }

    /// Whether every variable the statement substitutes is bound as a scalar
    /// where it reads it.
    fn reads_are_set(&self, block: crate::cfg::BlockId, idx: usize) -> bool {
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
        block: crate::cfg::BlockId,
        idx: usize,
        place: &str,
        amount: Option<&str>,
    ) -> bool {
        if crate::naming::normalise_var_name(place) != place || self.observed(place) {
            return false;
        }
        if amount.is_some_and(|amount| {
            tcl_registry::value_transfer::ExactValue::from_literal(amount)
                .as_int()
                .is_none()
        }) {
            return false;
        }
        let Some(sym) = self.fu.ssa.var_symbol(place) else {
            return false;
        };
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

    /// Whether the version `(sym, ver)` holds an integer wherever the place
    /// is bound: a constant integer, a φ every incoming value of which does,
    /// or the entry value of a place nothing binds on entry. A φ cycle adds no
    /// value of its own, so a revisited value counts; any other value reaches
    /// the cycle through another φ operand.
    fn integer_where_bound(
        &self,
        sym: crate::ssa::Symbol,
        ver: crate::ssa::Version,
        visiting: &mut HashSet<crate::ssa::ValueKey>,
    ) -> bool {
        use crate::analyses::{ConstValue, LatticeValue};
        if !visiting.insert((sym, ver)) {
            return true;
        }
        match self.fu.sccp.values.get(&(sym, ver)) {
            Some(LatticeValue::Const(value)) => return matches!(value, ConstValue::Int(_)),
            Some(LatticeValue::ConstSet(values)) => {
                return values
                    .iter()
                    .all(|value| matches!(value, ConstValue::Int(_)));
            }
            _ => {}
        }
        if ver == 0 {
            return self.fu.sccp.existence.get(&(sym, 0)) == Some(&Existence::Unbound);
        }
        let incoming: Option<Vec<crate::ssa::Version>> =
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
        block: crate::cfg::BlockId,
        idx: usize,
    ) -> Option<&'a crate::ssa::SsaStatement> {
        self.fu
            .ssa
            .blocks
            .get(&block)
            .and_then(|b| b.statements.get(idx))
    }
}

/// The spans of `fu`'s stores that raise nothing where they stand. A store
/// that may raise cannot move to a path that may not run (#3386).
pub(super) fn stores_that_cannot_raise(
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    identity: FunctionUnitIdentity<'_>,
) -> HashSet<tcl_lexer::Span> {
    let proof = RaiseProof::new(ctx, fu, identity, None);
    let mut safe = HashSet::new();
    let mut may_raise = HashSet::new();
    for (&block, ssa_block) in &fu.ssa.blocks {
        for (idx, stmt) in ssa_block.statements.iter().enumerate() {
            let (Statement::AssignConst { name, .. }
            | Statement::AssignValue { name, .. }
            | Statement::AssignExpr { name, .. }) = &stmt.statement
            else {
                continue;
            };
            let proved = stmt
                .defs
                .iter()
                .find(|&(&symbol, _)| fu.ssa.var_name(symbol) == name)
                .is_some_and(|(_, &version)| {
                    let def = (name.clone(), version);
                    proof.value_cannot_raise(block, idx, &stmt.statement, &def)
                });
            let span = stmt.statement.span();
            if proved {
                safe.insert(span);
            } else {
                may_raise.insert(span);
            }
        }
    }
    // A body lowered more than once has a statement for each copy.
    safe.retain(|span| !may_raise.contains(span));
    safe
}

/// Whether a word runs a command substitution: an unescaped `[`. A bracket
/// inside a braced part of the word is text, which a false positive only
/// treats as a command and so keeps a store.
fn has_command_substitution(word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'[' => return true,
            _ => i += 1,
        }
    }
    false
}

/// Whether a word substitutes an array element: an unescaped `$name(`, or
/// `$(` for the empty-named array. A braced `${a(k)}` names a scalar and is
/// not one; a false positive only keeps a store.
fn has_element_substitution(word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'$' if bytes.get(i + 1) != Some(&b'{') => {
                let mut j = i + 1;
                while j < bytes.len()
                    && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b':')
                {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'(') {
                    return true;
                }
                i = j.max(i + 1);
            }
            _ => i += 1,
        }
    }
    false
}

/// Collect the qualified names of procs / methods that interprocedural
/// analysis has proven pure — threaded into the O109 / O126 RHS-purity
/// gates so `set unused [pureProc]` / `set unused [my pureMethod]` can
/// fold.
fn pure_call_targets(ctx: &PassContext<'_>) -> (HashSet<String>, HashSet<String>) {
    let interproc_pure: HashSet<String> = ctx
        .interproc
        .procedures
        .iter()
        .filter(|(_, s)| s.pure)
        .map(|(q, _)| q.clone())
        .collect();
    let pure_methods: HashSet<String> = ctx
        .interproc
        .methods
        .iter()
        .filter(|(_, s)| s.base.pure)
        .map(|(q, _)| q.clone())
        .collect();
    (interproc_pure, pure_methods)
}

/// Run the elimination pass — emits O107, O108, O109, O126
/// across every function in `cu`.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    // O109/O126 closure: the user-proc / TclOO-method purity sets
    // that gate RHS-side-effect-safe deletion (owned so the `&mut ctx`
    // calls below don't alias `ctx.interproc`).
    let (interproc_pure, pure_methods) = pure_call_targets(ctx);
    // The call-by-name proc-index (caller-locals passed by
    // name to an upvar callee must not be deleted as dead/unused — O109 /
    // O126).  Built once; borrows `ctx.interproc` before the `&mut ctx`
    // emit calls below.
    let proc_index = crate::interprocedural::build_proc_index_from_summaries(&ctx.interproc);

    let bare_bodies = bare_body_starts(ctx.source, &cu.ir_module);

    if deep_analysis_available(&cu.top_level) {
        let result_spans = result_spans_of(&cu.ir_module.top_level, true);
        emit_unreachable(ctx, &cu.top_level, &bare_bodies);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            pure_methods: &pure_methods,
            enclosing_class: None,
            config: tcl_lexer::LexerConfig::for_profile(ctx.dialect),
        };
        let baseline = emit_dead_stores_and_unused(
            ctx,
            &cu.top_level,
            FunctionUnitIdentity::TopLevel,
            purity,
            None,
            &proc_index,
            &result_spans,
        );
        emit_adce(
            ctx,
            &cu.top_level,
            FunctionUnitIdentity::TopLevel,
            &baseline,
            purity,
            None,
            &result_spans,
        );
    }

    // `manager::build_pass_context` populates this shared safety fact once,
    // before every pass runs. Retain the event-only projection here so plain
    // procedures with an equal local spelling are not needlessly suppressed.
    let when_cross_event = ctx.cross_event_vars.clone();
    let saved_proc_cross = std::mem::take(&mut ctx.cross_event_vars);
    for (qname, fu) in &cu.procedures {
        if !deep_analysis_available(fu) {
            continue;
        }
        ctx.cross_event_vars = if qname.starts_with("::when::") {
            when_cross_event.clone()
        } else {
            std::collections::HashSet::new()
        };
        emit_unreachable(ctx, fu, &bare_bodies);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure: &interproc_pure,
            pure_methods: &pure_methods,
            enclosing_class: None,
            config: tcl_lexer::LexerConfig::for_profile(ctx.dialect),
        };
        let identity = FunctionUnitIdentity::Procedure(qname);
        let result_spans = procedure_result_spans(cu, qname);
        let baseline = emit_dead_stores_and_unused(
            ctx,
            fu,
            identity,
            purity,
            None,
            &proc_index,
            &result_spans,
        );
        emit_adce(ctx, fu, identity, &baseline, purity, None, &result_spans);
    }
    ctx.cross_event_vars = saved_proc_cross;

    run_methods(
        ctx,
        cu,
        &interproc_pure,
        &pure_methods,
        &proc_index,
        &bare_bodies,
    );
}

/// [`run`] over the `TclOO` method bodies.
fn run_methods(
    ctx: &mut PassContext<'_>,
    cu: &CompilationUnit,
    interproc_pure: &HashSet<String>,
    pure_methods: &HashSet<String>,
    proc_index: &crate::interprocedural::ProcIndex,
    bare_bodies: &HashSet<u32>,
) {
    // Optimise TclOO method bodies as functions too, passing both the owning
    // class qname and the command execution namespace. The O126 `my <method>`
    // purity gate may resolve a same-class method only after namespace
    // selection proves the command head. Instance variables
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
        let enclosing_class = ir_method.map(|m| m.class_name.as_str());
        let execution_namespace = ir_method.map(|m| &m.execution_namespace);
        ctx.cross_event_vars = ir_method.map_or_default(|m| m.instance_vars.clone());
        emit_unreachable(ctx, fu, bare_bodies);
        let purity = PurityCtx {
            registry: ctx.registry,
            interproc_pure,
            pure_methods,
            enclosing_class,
            config: tcl_lexer::LexerConfig::for_profile(ctx.dialect),
        };
        let identity = FunctionUnitIdentity::Other(fu.name.as_str());
        let result_spans = ir_method.map_or_default(|method| result_spans_of(&method.body, true));
        let baseline = emit_dead_stores_and_unused(
            ctx,
            fu,
            identity,
            purity,
            execution_namespace,
            proc_index,
            &result_spans,
        );
        emit_adce(
            ctx,
            fu,
            identity,
            &baseline,
            purity,
            execution_namespace,
            &result_spans,
        );
    }
    ctx.cross_event_vars = saved_cross;
}

/// The spans of the commands of `script` whose result is read: its final one
/// where `returned`, since a procedure returns it when its body falls off the
/// end, and the final one of each `try` body whose handler binds the result.
/// Every statement within one, a nested body's included, may produce it.
fn result_spans_of(script: &crate::ir::Script, returned: bool) -> Vec<tcl_lexer::Span> {
    let last = |script: &crate::ir::Script| script.statements.last().map(Statement::span);
    let mut spans: Vec<_> = last(script).filter(|_| returned).into_iter().collect();
    crate::ir::for_each_statement(script, &mut |statement| {
        if let Statement::Try { body, handlers, .. } = statement
            && handlers
                .iter()
                .any(|handler| handler.var_name.is_some() || handler.vars_word.is_some())
        {
            spans.extend(last(body));
        }
    });
    spans
}

/// [`result_spans_of`] procedure `qname`. An iRule event's result goes nowhere.
fn procedure_result_spans(cu: &CompilationUnit, qname: &str) -> Vec<tcl_lexer::Span> {
    cu.ir_module
        .procedures
        .get(qname)
        .map_or_default(|procedure| {
            result_spans_of(&procedure.body, !qname.starts_with("::when::"))
        })
}

/// Every function of `cu` with the spans of its commands whose result is read.
pub(super) fn functions_with_result_spans(
    cu: &CompilationUnit,
) -> Vec<(&FunctionUnit, Vec<tcl_lexer::Span>)> {
    let top_level = (
        &cu.top_level,
        result_spans_of(&cu.ir_module.top_level, true),
    );
    let procedures = cu
        .procedures
        .iter()
        .map(|(qname, fu)| (fu, procedure_result_spans(cu, qname)));
    let methods = cu.methods.iter().map(|(name, fu)| {
        let method = cu.ir_module.methods.get(name);
        (
            fu,
            method.map_or_default(|method| result_spans_of(&method.body, true)),
        )
    });
    std::iter::once(top_level)
        .chain(procedures)
        .chain(methods)
        .collect()
}

/// Whether `statement` lies within one of the commands `result_spans`, so that
/// removing it may change the script's result (#2307).
pub(super) fn contributes_to_result(
    fu: &FunctionUnit,
    statement: &crate::ir::Statement,
    result_spans: &[tcl_lexer::Span],
) -> bool {
    let span = fu.abs_span(statement.span());
    result_spans.iter().any(|result| {
        !span.is_empty() && result.start() <= span.start() && span.end() <= result.end()
    })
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

fn emit_unreachable(ctx: &mut PassContext<'_>, fu: &FunctionUnit, bare_bodies: &HashSet<u32>) {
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
        for stmt in &block.statements {
            // CFG statement spans are relative to the unit's `base_offset`;
            // absolutise before slicing `ctx.source` / emitting.
            let span = fu.abs_span(stmt.span());
            // A condition's commands are in a word of the command it guards.
            if stmt.synthetic_marker().is_some() {
                continue;
            }
            // Skip zero-length spans — those are synthesised IR
            // (e.g. implicit barriers) with no user-visible
            // source text to delete.
            if span.is_empty() {
                continue;
            }
            // A loop's condition is a word of the loop, not a command: the
            // marker for what it reads and writes stands at that word.
            if stmt.synthetic_marker().is_some()
                && fu.cfg.condition_owners.contains_key(&stmt.span())
            {
                continue;
            }
            // A statement whose span holds code that runs is not dead code
            // of its own: the binding of a `try` handler's variables carries
            // the span of the whole `try`, and a handler that never runs —
            // one an earlier handler pre-empts, or a `-` handler — leaves the
            // `try` that does.
            if encloses_live_code(stmt.span(), &live) {
                continue;
            }
            // An empty script word (`for {} {0} {} {}`'s step or body) is
            // the word itself, not a command in it: deleting it would leave
            // the loop a word short (#2307, #2403).
            if ctx
                .source
                .get(span.start() as usize..span.end() as usize)
                .and_then(|text| text.trim().strip_prefix('{'))
                .and_then(|text| text.strip_suffix('}'))
                .is_some_and(|inner| inner.trim().is_empty())
            {
                continue;
            }
            ctx.report(Optimisation::new(
                DiagCode::O107,
                "Eliminate unreachable dead code",
                full_rewrite_span(ctx.source, span),
                if bare_bodies.contains(&span.start()) {
                    "{}"
                } else {
                    ""
                },
            ));
        }
    }
}

/// Where each body of `module` that is a bare word (`if {$c} break`)
/// starts. The command it is an argument of still needs a word there (#3312).
fn bare_body_starts(source: &str, module: &crate::ir::Module) -> HashSet<u32> {
    let mut starts = HashSet::new();
    let mut visit = |statement: &Statement| {
        for (_, span) in super::helpers::tokens::bodies_of(statement) {
            let text = source.get(span.start() as usize..).unwrap_or_default();
            if !text.starts_with(['{', '"']) {
                starts.insert(span.start());
            }
        }
    };
    let bodies = std::iter::once(&module.top_level)
        .chain(module.procedures.values().map(|procedure| &procedure.body))
        .chain(module.methods.values().map(|method| &method.body));
    for body in bodies {
        crate::ir::for_each_statement(body, &mut visit);
    }
    starts
}

/// The spans of what the reachable blocks run — their statements and their
/// terminators — sorted by where they start.
fn live_spans(
    cfg: &CfgFunction,
    unreachable: &HashSet<crate::cfg::BlockId>,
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
fn unreachable_blocks(cfg: &CfgFunction, sccp: &SccpResult) -> HashSet<crate::cfg::BlockId> {
    cfg.blocks
        .keys()
        .filter(|id| !sccp.executable_blocks.contains(*id))
        .copied()
        .collect()
}

/// A dead store the optimiser determined eliminable (**O109**) — exposed so
/// tools can show dead stores from where Rust *actually* computes them
/// (the optimiser's SSA def-use pass, with its purity / scope-alias /
/// place-model / cross-event suppression), rather than a naive SSA
/// re-derivation that would over-report. Used by the compiler explorer's
/// `cfgPostSsa` analysis block, dead-store callouts, and `stats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadStore {
    /// The owning function's name (`::add`, …, or the `::top` label).
    pub function: String,
    /// Whether the owner is the top-level script, which a procedure named
    /// `::top` shares its label with.
    pub top_level: bool,
    /// The CFG block holding the dead store.
    pub block: String,
    /// The statement's index within its block.
    pub statement_index: i32,
    /// The dead SSA value's variable name.
    pub variable: String,
    /// The dead SSA value's SSA version.
    pub version: u32,
}

/// Collected per-chain metadata used by
/// [`emit_dead_stores_and_unused`] to sort + emit in span order.
struct DseEntry {
    span: tcl_lexer::Span,
    code: DiagCode,
    msg: &'static str,
    key: (String, u32),
    block: String,
    statement_index: i32,
}

/// The names whose definitions the text of `fu` keeps live.
fn names_kept_live_by_text(ctx: &PassContext<'_>, fu: &FunctionUnit) -> HashSet<String> {
    // The `def_use` builder does not scan Return-value reads or
    // embedded string-interpolation reads; do a supplementary
    // textual pass over the CFG to collect every var name that
    // appears in any source slice. Any def of a name referenced
    // textually is kept live — conservative but correct.
    let mut names = collect_textual_var_references(
        ctx.source,
        &fu.cfg,
        fu.base_offset,
        ctx.braced_var(),
        ctx.var_syntax(),
    );
    // A read-modify-write command's target buried in a substitution
    // (`lappend r [incr i $j]` reads `i`) keeps a feeding `set i 0` alive.
    if let Some(registry) = ctx.registry {
        names.extend(collect_rmw_hidden_reads(fu, registry));
    }
    names
}

/// The statement `index` of `block`, unless a followed script brought it: no
/// text of the document holds such a store, so it stays, and what it reads
/// with it.
fn statement_of_document(block: &crate::cfg::Block, index: usize) -> Option<&crate::ir::Statement> {
    let statement = block.statements.get(index)?;
    (!crate::carried::is_carried(statement.span())).then_some(statement)
}

/// Emit O109 (dead store) + O126 (unused variable) for each
/// dead SSA def in `fu.def_use`. Returns the set of SSA value
/// keys that were reported — the ADCE pass uses it as the
/// "already eliminated" seed for its fixpoint.
fn emit_dead_stores_and_unused(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    identity: FunctionUnitIdentity<'_>,
    purity: PurityCtx<'_>,
    execution_namespace: Option<&crate::ir::ExecutionNamespace>,
    proc_index: &crate::interprocedural::ProcIndex,
    result_spans: &[tcl_lexer::Span],
) -> HashSet<(String, u32)> {
    // A dynamic read (`[set $name]`, `subst $tmpl`) can observe *any* store,
    // so no assignment in this function is provably dead.  Deleting one would
    // change what the program prints, so the
    // optimiser abstains toward not folding — no O109/O126, and no ADCE seed.
    if fu.unseen_effects.view(Policy::Sound).may_read_by_name() {
        return HashSet::new();
    }
    // Whole-module variable-trace facts — the same
    // canonicalised (`::`-stripped) fact SCCP and O102 consult. A write
    // trace fires its callback on every store, so no store to a traced
    // name is provably dead even when the `trace add variable` lives in a
    // different proc or spells the target `::var` while the store is
    // unqualified; a dynamic trace target makes *every* name potentially
    // traced, so the whole function abstains.
    if ctx.ir_module.is_some_and(|m| m.has_dynamic_variable_trace) {
        return HashSet::new();
    }
    // An execution trace may watch the storing command itself (#3456).
    if ctx.command_mutations.assignment_may_be_traced() {
        return HashSet::new();
    }
    let module_traced = ctx.ir_module.map(|m| &m.traced_variables);
    let unreachable = unreachable_blocks(&fu.cfg, &fu.sccp);
    let raise_proof = RaiseProof::new(ctx, fu, identity, execution_namespace);
    // Caller-locals this function passes by name to an
    // upvar callee — not dead/unused even when the name-level SSA sees
    // no read (the callee reads/writes it through the alias).
    let call_by_name = crate::interprocedural::collect_call_by_name_reads(&fu.cfg, proc_index);
    let textually_referenced = names_kept_live_by_text(ctx, fu);

    // The place model: array-element writes the name-level
    // SSA mis-folds (`set a(k) 1` "overwritten" by `set a(j) 2`) but that a read
    // observes.  Shared with the analyser's W220.  Empty unless a registry is
    // bound (set by the `optimise*` entry points) and the function writes array
    // elements — so the bare test/`run_pass` path keeps its prior behaviour.
    let place_suppressed = ctx.registry.map_or_default(|reg| {
        crate::place_bridge::element_writes_observed_by_reads(&fu.cfg, &fu.name, reg)
    });

    // Collect one DseEntry per dead chain then sort + emit.
    let mut entries: Vec<DseEntry> = Vec::new();
    let mut unread: Vec<(String, tcl_lexer::Span)> = Vec::new();

    for chain in fu.def_use.chains.values() {
        if has_running_use(fu, chain) || chain.definition.kind != DefKind::Statement {
            continue;
        }
        let Some(def_block) = fu.cfg.block_id(&chain.definition.block) else {
            continue;
        };
        if unreachable.contains(&def_block) {
            // O107 already reports these.
            continue;
        }
        let Some(block) = fu.cfg.blocks.get(&def_block) else {
            continue;
        };
        let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
            continue;
        };
        let Some(stmt) = statement_of_document(block, idx) else {
            continue;
        };
        // The final command's result is the script's.
        if contributes_to_result(fu, stmt, result_spans) {
            continue;
        }
        // O109/O126 closure: gate deletion on RHS purity. The def is
        // dead at the SSA level, but its RHS may have observable side
        // effects (`set unused [puts X]` prints, `set unused [my
        // impureMethod]` mutates object state). Only delete when every
        // embedded command substitution is provably side-effect-free, and
        // when evaluating the value cannot raise (#2249).
        let effect = EffectCtx {
            purity,
            execution_namespace,
        };
        if !assignment_safe_to_delete_with_effect(stmt, effect)
            || !raise_proof.value_cannot_raise(def_block, idx, stmt, &chain.key)
        {
            continue;
        }
        // Suppress when this element write is observed by a read the name-level
        // SSA can't see (place-model overlap — the O109 sibling of W220).
        if place_suppressed.contains(&(
            chain.definition.block.clone(),
            chain.definition.statement_index,
        )) {
            continue;
        }
        // Skip a store another scope or a call the module cannot see may
        // observe: writes through global / upvar are visible elsewhere.
        let (var, _) = &chain.key;
        let var_base = crate::naming::normalise_var_name(var);
        if raise_proof.observers.observe(chain)
            || raise_proof
                .deferred_reads
                .is_some_and(|reads| reads.may_read(var))
        {
            continue;
        }
        // Traced anywhere in the module, under the canonical `::`-stripped
        // spelling — the store is observed by the trace
        // callback, so it is neither dead nor unused.
        if module_traced.is_some_and(|t| t.contains(var_base.trim_start_matches("::"))) {
            continue;
        }
        if crate::naming::names_namespace_variable(var) {
            continue;
        }
        // Skip cross-event vars (iRules scope; also TclOO instance state —
        // both sets hold base names).
        if ctx.cross_event_vars.contains(var) || ctx.cross_event_vars.contains(var_base) {
            continue;
        }
        // Skip a caller-local passed by name to an upvar
        // callee — the callee consumes it through the alias (O109 / O126).
        if call_by_name.contains(var) || call_by_name.contains(var_base) {
            continue;
        }
        let Some((code, msg)) = dead_chain_code(fu, chain, fu.cfg.top_level, &textually_referenced)
        else {
            continue;
        };
        if left_to_another_irule(ctx, fu, chain) {
            if code == DiagCode::O126 && !ctx.other_irules.is_known() {
                unread.push((var_base.to_owned(), fu.abs_span(stmt.span())));
            }
            continue;
        }
        entries.push(DseEntry {
            // CFG statement span is relative to the unit's `base_offset`.
            span: fu.abs_span(stmt.span()),
            code,
            msg,
            key: chain.key.clone(),
            block: chain.definition.block.clone(),
            statement_index: chain.definition.statement_index,
        });
    }

    for (var, span) in unread {
        note_unused(ctx, &var, span);
    }
    emit_dse_entries(ctx, fu, entries)
}

/// Whether an event handler may end with the value of `chain` still in the
/// variable, for another iRule of the virtual server to read.
fn left_to_another_irule(
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    chain: &crate::def_use::DefUseChain,
) -> bool {
    let var = &chain.key.0;
    if !ctx.other_irules.may_read_after(&fu.name, var) {
        return false;
    }
    let (Some(start), Ok(index)) = (
        fu.cfg.block_id(&chain.definition.block),
        usize::try_from(chain.definition.statement_index),
    ) else {
        return true;
    };
    let replaces = |stmt: &Statement| match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. } => name == var,
        _ => false,
    };
    let mut seen = HashSet::new();
    let mut work = vec![(start, index + 1)];
    while let Some((id, from)) = work.pop() {
        let Some(block) = fu.cfg.blocks.get(&id) else {
            return true;
        };
        if block.statements.iter().skip(from).any(replaces) {
            continue;
        }
        let next = block.successors();
        if next.is_empty() {
            return true;
        }
        work.extend(
            next.into_iter()
                .filter(|&id| seen.insert(id))
                .map(|id| (id, 0)),
        );
    }
    false
}

/// Put a comment above an assignment that nothing in this iRule reads.
fn note_unused(ctx: &mut PassContext<'_>, var: &str, stmt: tcl_lexer::Span) {
    let note =
        format!("'{var}' may be unused, but this can't be determined without access to all iRules");
    if let Some((span, text)) = comment_above(ctx.source, stmt, &format!("# O126: {note}")) {
        ctx.report(Optimisation::new(DiagCode::O126, note, span, text));
    }
}

/// Whether `chain` has a use that can run. A use is a read of the value, save
/// one a φ takes over the edge from the block before a `catch` or `try` body
/// that the solver left closed: that edge carries the state before the body
/// to the handler only where the body's first command can fail before it
/// stores, and the solver opens it unless the command certainly raises after
/// a store (the prefix rule), so a store the command overwrites on every path
/// is read by no handler. Every other edge counts whether or not it runs. A
/// store a later definition preserves is read wherever that definition is
/// ([`preserved_and_read`]).
fn has_running_use(fu: &FunctionUnit, chain: &crate::def_use::DefUseChain) -> bool {
    preserved_and_read(fu, chain)
        || chain.uses.iter().any(|site| {
            if site.kind == crate::def_use::UseKind::PhiIncoming {
                !over_a_closed_entry(fu, site)
            } else {
                !replaced_by_a_loop(fu, chain, site)
            }
        })
}

/// Whether `site` is a loop header that keeps `chain`'s value only when its
/// list is empty, and the solver knows an element the loop binds instead.
fn replaced_by_a_loop(
    fu: &FunctionUnit,
    chain: &crate::def_use::DefUseChain,
    site: &crate::def_use::UseSite,
) -> bool {
    fu.ssa
        .var_symbol(&chain.key.0)
        .and_then(|symbol| {
            let header = fu.ssa.keeping_header(site, symbol)?;
            fu.sccp.values.get(&(symbol, *header.defs.get(&symbol)?))
        })
        .is_some_and(|value| {
            matches!(
                value,
                crate::analyses::LatticeValue::Const(_)
                    | crate::analyses::LatticeValue::ConstSet(_)
            )
        })
}

/// Whether a definition that left `chain`'s place as it was — a command that
/// raised before it reached the place, or whose outcome preserves it — is
/// read. Such a definition holds the store before it, though no use links
/// them: `lassign {x y z} a b c` raising at an array `b` leaves `c` as it was,
/// in a `try` body and in `[catch {…}]` alike, so `set c old` before it is
/// what a later read of `c` sees.
fn preserved_and_read(fu: &FunctionUnit, chain: &crate::def_use::DefUseChain) -> bool {
    let Some(symbol) = fu.ssa.var_symbol(&chain.key.0) else {
        return false;
    };
    fu.sccp.preserved.iter().any(|(&(var, version), &prior)| {
        var == symbol
            && prior == chain.key.1
            && fu
                .def_use
                .chain_for(&chain.key.0, version)
                .is_some_and(|keeper| !keeper.is_dead())
    })
}

/// Whether the φ-incoming `site` arrives only over region entries the solver
/// left closed ([`has_running_use`]): every edge from its predecessor into a
/// block whose φ takes the value is the edge from the block before a body to
/// its handler, and none of them is executable.
fn over_a_closed_entry(fu: &FunctionUnit, site: &crate::def_use::UseSite) -> bool {
    let (Some(pred), Some(symbol)) = (
        fu.cfg.block_id(&site.block),
        fu.ssa.var_symbol(&site.variable),
    ) else {
        return false;
    };
    let targets: Vec<crate::cfg::BlockId> = fu
        .ssa
        .blocks
        .iter()
        .filter(|(_, block)| {
            block
                .phis
                .iter()
                .any(|phi| phi.name == symbol && phi.version == site.phi_version)
        })
        .map(|(&target, _)| target)
        .collect();
    !targets.is_empty()
        && targets.iter().all(|&target| {
            fu.cfg
                .region_entries
                .iter()
                .any(|entry| entry.source == pred && entry.handler == target)
                && !fu.sccp.executable_edges.contains(&(pred, target))
        })
}

/// Classify one dead def-use chain as O109 (dead store) or O126 (unused
/// variable), or `None` when it must not be reported. Extracted from
/// [`emit_dead_stores_and_unused`].
fn dead_chain_code(
    fu: &FunctionUnit,
    chain: &crate::def_use::DefUseChain,
    is_top_level: bool,
    textually_referenced: &HashSet<String>,
) -> Option<(DiagCode, &'static str)> {
    let var = &chain.key.0;
    // A scalar-fact invalidation does not overwrite the executable cell.
    // Reads of its fresh version that can run still observe the earlier
    // store.
    if let Some(symbol) = fu.ssa.var_symbol(var)
        && fu.def_use.chains.iter().any(|(key, consumer)| {
            key.0 == *var
                && key.1 != chain.key.1
                && has_running_use(fu, consumer)
                && fu.ssa.binding_version(symbol, key.1) == chain.key.1
        })
    {
        return None;
    }
    let any_other_live = fu
        .def_use
        .chains
        .iter()
        .any(|(k, c)| k.0 == *var && k.1 != chain.key.1 && has_running_use(fu, c));
    if any_other_live {
        // Dead store — overwritten before read (another version has live
        // consumers). This fires regardless of textual mentions: a later
        // version handles the reads.
        return Some((DiagCode::O109, "Eliminate dead store"));
    }
    if is_top_level {
        // Top-level never emits O126.
        return None;
    }
    // Unused variable — apply the textual-scan keep-live check. The def-use
    // builder does not track reads from `Return` terminators or `"$x"`
    // string interpolations, so a conservative over-approximation of names
    // referenced anywhere in the source text suppresses spurious O126 for
    // legitimately-consumed variables.
    if textually_referenced.contains(var) {
        return None;
    }
    Some((DiagCode::O126, "Remove unused variable assignment"))
}

/// Sort the collected dead-store / unused entries by span, record each O109
/// into `ctx.dead_stores`, emit every optimisation, and return the set of
/// eliminated SSA keys (the ADCE seed). Extracted from
/// [`emit_dead_stores_and_unused`].
fn emit_dse_entries(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    mut entries: Vec<DseEntry>,
) -> HashSet<(String, u32)> {
    entries.sort_by_key(|e| e.span.start());
    let mut removed: HashSet<(String, u32)> = HashSet::new();
    for e in entries {
        // Record O109 dead stores (not O126 unused vars) so tools can show
        // them from where Rust determines them. `run` collects these into
        // `ctx.dead_stores`.
        if e.code == DiagCode::O109 {
            ctx.dead_stores.push(DeadStore {
                function: fu.name.clone(),
                top_level: fu.cfg.top_level,
                block: e.block.clone(),
                statement_index: e.statement_index,
                variable: e.key.0.clone(),
                version: e.key.1,
            });
        }
        ctx.report(Optimisation::new(
            e.code,
            e.msg,
            line_delete_span(ctx.source, full_rewrite_span(ctx.source, e.span)),
            "",
        ));
        removed.insert(e.key);
    }
    removed
}

/// Emit **O108** (transitively dead code) — the ADCE fixpoint.
fn emit_adce(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    identity: FunctionUnitIdentity<'_>,
    baseline: &HashSet<(String, u32)>,
    purity: PurityCtx<'_>,
    execution_namespace: Option<&crate::ir::ExecutionNamespace>,
    result_spans: &[tcl_lexer::Span],
) {
    let (consumer_stmt_keys, mut keep_forever) = build_adce_consumers(fu, result_spans);
    keep_forever.extend(
        fu.def_use
            .chains
            .values()
            .filter(|chain| left_to_another_irule(ctx, fu, chain))
            .map(|chain| chain.key.clone()),
    );
    let stmt_to_defs = build_stmt_to_defs(fu);
    let raise_proof = RaiseProof::new(ctx, fu, identity, execution_namespace);
    let removed = run_adce_fixpoint(
        fu,
        baseline,
        &consumer_stmt_keys,
        &keep_forever,
        &stmt_to_defs,
        EffectCtx {
            purity,
            execution_namespace,
        },
        &raise_proof,
    );
    emit_adce_reports(ctx, fu, baseline, &removed);
}

type ConsumerMap = HashMap<(String, u32), Vec<(String, usize)>>;

fn build_adce_consumers(
    fu: &FunctionUnit,
    result_spans: &[tcl_lexer::Span],
) -> (ConsumerMap, HashSet<(String, u32)>) {
    use crate::def_use::UseKind;
    let mut consumer_stmt_keys: ConsumerMap = HashMap::new();
    let mut keep_forever: HashSet<(String, u32)> = HashSet::new();
    for chain in fu.def_use.chains.values() {
        if chain.definition.kind != DefKind::Statement {
            continue;
        }
        if let Ok(index) = usize::try_from(chain.definition.statement_index)
            && let Some(statement) = fu
                .cfg
                .block_by_name(&chain.definition.block)
                .and_then(|block| block.statements.get(index))
            && contributes_to_result(fu, statement, result_spans)
        {
            keep_forever.insert(chain.key.clone());
        }
        let mut key = chain.key.clone();
        if let Some(symbol) = fu.ssa.var_symbol(&key.0) {
            key.1 = fu.ssa.binding_version(symbol, key.1);
        }
        for use_site in &chain.uses {
            match use_site.kind {
                // A name position consumes the value exactly as an operand
                // does — `incr a` reads `a` — so it keeps the feeding store
                // alive at the statement that names it. Only *rewriting*
                // passes have to tell the two apart.
                UseKind::Operand | UseKind::VariableName => {
                    if let Ok(idx) = usize::try_from(use_site.statement_index) {
                        consumer_stmt_keys
                            .entry(key.clone())
                            .or_default()
                            .push((use_site.block.clone(), idx));
                    }
                }
                UseKind::PhiIncoming | UseKind::Terminator => {
                    keep_forever.insert(key.clone());
                }
            }
        }
    }
    (consumer_stmt_keys, keep_forever)
}

type StmtDefsMap = HashMap<(String, usize), Vec<(String, u32)>>;

fn build_stmt_to_defs(fu: &FunctionUnit) -> StmtDefsMap {
    let mut out: StmtDefsMap = HashMap::new();
    for chain in fu.def_use.chains.values() {
        if chain.definition.kind != DefKind::Statement {
            continue;
        }
        if let Ok(idx) = usize::try_from(chain.definition.statement_index) {
            out.entry((chain.definition.block.clone(), idx))
                .or_default()
                .push(chain.key.clone());
        }
    }
    out
}

fn run_adce_fixpoint(
    fu: &FunctionUnit,
    baseline: &HashSet<(String, u32)>,
    consumer_stmt_keys: &ConsumerMap,
    keep_forever: &HashSet<(String, u32)>,
    stmt_to_defs: &StmtDefsMap,
    effect: EffectCtx<'_>,
    raise_proof: &RaiseProof<'_>,
) -> HashSet<(String, u32)> {
    let unreachable = unreachable_blocks(&fu.cfg, &fu.sccp);
    let mut removed = baseline.clone();
    loop {
        let mut changed = false;
        for chain in fu.def_use.chains.values() {
            if chain.definition.kind != DefKind::Statement {
                continue;
            }
            let key = &chain.key;
            if removed.contains(key)
                || keep_forever.contains(key)
                || crate::naming::names_namespace_variable(&key.0)
                || raise_proof
                    .deferred_reads
                    .is_some_and(|reads| reads.may_read(&key.0))
            {
                continue;
            }
            let Some(def_block) = fu.cfg.block_id(&chain.definition.block) else {
                continue;
            };
            if unreachable.contains(&def_block) {
                continue;
            }
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            let Some(block) = fu.cfg.blocks.get(&def_block) else {
                continue;
            };
            let Some(stmt) = statement_of_document(block, idx) else {
                continue;
            };
            // O108 purity gate: a transitively-dead assignment can only be
            // removed when its RHS has no observable side effect — an
            // embedded `[cmd …]` that mutates state or escapes must keep the
            // statement live. This reuses the same `PurityCtx` /
            // `assignment_safe_to_delete` gate O109/DSE applies rather than
            // treating every assignment as pure.
            if !assignment_safe_to_delete_with_effect(stmt, effect)
                || !raise_proof.value_cannot_raise(def_block, idx, stmt, key)
            {
                continue;
            }
            let empty: Vec<(String, usize)> = Vec::new();
            let consumers: &Vec<(String, usize)> = consumer_stmt_keys.get(key).unwrap_or(&empty);
            if consumers.is_empty() {
                continue;
            }
            let all_removed = consumers.iter().all(|pair: &(String, usize)| {
                stmt_to_defs
                    .get(pair)
                    .is_some_and(|defs: &Vec<(String, u32)>| {
                        defs.iter().all(|d: &(String, u32)| removed.contains(d))
                    })
            });
            if all_removed {
                removed.insert(key.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    removed
}

fn emit_adce_reports(
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    baseline: &HashSet<(String, u32)>,
    removed: &HashSet<(String, u32)>,
) {
    let mut new_reports: Vec<tcl_lexer::Span> = Vec::new();
    for key in removed.difference(baseline) {
        if let Some(chain) = fu.def_use.chains.get(key) {
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            let Some(block) = fu.cfg.block_by_name(&chain.definition.block) else {
                continue;
            };
            let Some(stmt) = block.statements.get(idx) else {
                continue;
            };
            // CFG statement span is relative to the unit's `base_offset`.
            new_reports.push(fu.abs_span(stmt.span()));
        }
    }
    new_reports.sort_by_key(|s| s.start());
    for span in new_reports {
        ctx.report(Optimisation::new(
            DiagCode::O108,
            "Eliminate transitively dead code",
            full_rewrite_span(ctx.source, span),
            "",
        ));
    }
}

/// Scan a slice for `$var` and `${var}` references, inserting names
/// into *out*.  Extracted from `collect_textual_var_references`, which
/// narrows the scan to the function's own CFG extent.
///
/// `braced_var` is the document's `${…}` close rule; the closer is located by
/// the shared owner [`tcl_lexer::braced_var_name_end`], never re-derived here.
/// This harvest is what keeps a textually-referenced variable's def alive, so
/// a name it fails to see is a *wrong transform*, not a missed opportunity:
/// under the default (9.x) rule the lexer spans `${a{b}c}` as one reference to
/// `a{b}c`, while a first-`}` walk harvests `a{b` — a name nothing else in
/// the pipeline uses — leaving `set {a{b}c} 1` reported as a dead store
/// (O109) and an unused variable (W211) despite the live read.
fn scan_dollar_refs(
    slice: &str,
    braced_var: tcl_dialect::BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
    out: &mut HashSet<String>,
) {
    let bytes = slice.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] != b'$' {
            pos += 1;
            continue;
        }
        pos += 1;
        if pos >= bytes.len() {
            break;
        }
        if bytes[pos] == b'{' {
            // ${name} — the name starts just past the `${`.
            let start = pos + 1;
            // An unterminated reference has no name to harvest; resume after
            // the `{` so the rest of the slice is still scanned.
            let close = match tcl_lexer::braced_var_name_end(bytes, start, braced_var) {
                tcl_lexer::BracedVarEnd::Closed(end) => end,
                tcl_lexer::BracedVarEnd::Unterminated => {
                    pos = start;
                    continue;
                }
            };
            if start < close
                && let Ok(name) = std::str::from_utf8(&bytes[start..close])
            {
                // Strip any array index.
                let name = name.split('(').next().unwrap_or(name);
                if !name.is_empty() {
                    out.insert(name.to_owned());
                }
            }
            pos = close + 1; // resume past the closing `}`
            continue;
        }
        // `$name` ends where the lexer ends it (#2996): a whole colon run,
        // and the release's name characters.
        let start = pos;
        pos = tcl_lexer::bare_var_name_end(bytes, pos, var_syntax);
        if start < pos
            && let Ok(name) = std::str::from_utf8(&bytes[start..pos])
        {
            out.insert(name.to_owned());
        }
    }
}

/// Scan a slice for `[set NAME]` (1-arg read form) references.
fn scan_set_read_refs(slice: &str, out: &mut HashSet<String>) {
    let bytes = slice.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] != b'[' {
            pos += 1;
            continue;
        }
        let open = pos;
        let mut cursor = pos + 1;
        while cursor < bytes.len() && (bytes[cursor] == b' ' || bytes[cursor] == b'\t') {
            cursor += 1;
        }
        if slice[cursor..].starts_with("::") {
            cursor += 2;
        }
        if !slice[cursor..].starts_with("set") {
            pos = open + 1;
            continue;
        }
        let after_set = cursor + 3;
        if after_set >= bytes.len() || !(bytes[after_set] == b' ' || bytes[after_set] == b'\t') {
            pos = open + 1;
            continue;
        }
        let mut name_cursor = after_set;
        while name_cursor < bytes.len()
            && (bytes[name_cursor] == b' ' || bytes[name_cursor] == b'\t')
        {
            name_cursor += 1;
        }
        // The slice can end right here — a half-typed `[set ` is an ordinary
        // intermediate state while editing, and this scan runs over partial
        // functions. There is no name word to read, so
        // the conservative answer is "this bracket contributes nothing":
        // stop rather than index off the end (nothing follows it either).
        if name_cursor >= bytes.len() {
            break;
        }
        // A **brace-quoted** name word (`[set {$n}]`, `[set {a b}]`,
        // `[set {arr($i)}]`) is Tcl's literal spelling for a name the bareword
        // scan below cannot match: the braces suppress substitution, so the
        // content *is* the name.  Without this arm the read goes unseen and
        // its `set {$n} 1` is reported unused (W211) / dead (W220) where the
        // identical plain-named script is not.
        if bytes[name_cursor] == b'{' {
            let inner_start = name_cursor + 1;
            let mut depth = 1usize;
            let mut scan = inner_start;
            while scan < bytes.len() && depth > 0 {
                match bytes[scan] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                if depth > 0 {
                    scan += 1;
                }
            }
            if depth == 0 {
                let mut tail = scan + 1;
                while tail < bytes.len() && (bytes[tail] == b' ' || bytes[tail] == b'\t') {
                    tail += 1;
                }
                if tail < bytes.len()
                    && bytes[tail] == b']'
                    && let Ok(name) = std::str::from_utf8(&bytes[inner_start..scan])
                    && !name.is_empty()
                {
                    // Both the element-qualified spelling and its array base,
                    // matching the two naming modes the consumers use.
                    out.insert(name.to_owned());
                    let base = crate::naming::normalise_var_name_braced(name, true);
                    if !base.is_empty() {
                        out.insert(base.to_owned());
                    }
                }
                pos = scan + 1;
                continue;
            }
            pos = open + 1;
            continue;
        }
        let name_start = name_cursor;
        while name_cursor < bytes.len() {
            let byte = bytes[name_cursor];
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                name_cursor += 1;
            } else if byte == b':'
                && name_cursor + 1 < bytes.len()
                && bytes[name_cursor + 1] == b':'
            {
                name_cursor += 2;
            } else {
                break;
            }
        }
        if name_cursor == name_start {
            pos = open + 1;
            continue;
        }
        let mut tail = name_cursor;
        while tail < bytes.len() && (bytes[tail] == b' ' || bytes[tail] == b'\t') {
            tail += 1;
        }
        if tail < bytes.len()
            && bytes[tail] == b']'
            && let Ok(name) = std::str::from_utf8(&bytes[name_start..name_cursor])
            && !name.is_empty()
        {
            out.insert(name.to_owned());
        }
        pos = name_cursor;
    }
}

pub(crate) fn collect_textual_var_references(
    source: &str,
    cfg: &CfgFunction,
    base_offset: i64,
    braced_var: tcl_dialect::BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
) -> HashSet<String> {
    // CFG spans are relative to `base_offset` (0 for a real-position build, the
    // body offset for a memoised offset-0 unit); shift to absolute before
    // slicing `source` (the whole-file text).
    let span_iter = cfg.blocks.values().flat_map(|b| {
        let stmts = b.statements.iter().map(crate::ir::Statement::span);
        let term = b.terminator.as_ref().and_then(crate::cfg::Terminator::span);
        stmts
            .chain(term)
            .filter(|span| !crate::carried::is_carried(*span))
    });
    let Some((lo, hi)) = span_iter.fold(None, |acc: Option<(u32, u32)>, span| {
        let s = span.start();
        let e = span.end();
        match acc {
            None => Some((s, e)),
            Some((l, h)) => Some((l.min(s), h.max(e))),
        }
    }) else {
        return HashSet::new();
    };
    let abs =
        |v: u32| -> usize { usize::try_from((i64::from(v) + base_offset).max(0)).unwrap_or(0) };
    let mut start = abs(lo);
    let mut end = abs(hi).min(source.len());
    if start >= end {
        return HashSet::new();
    }
    // The envelope is a union of statement spans, and a statement span can land
    // inside a multi-byte sequence.  This scan only harvests
    // variable *names* and is suppress-only, so widen to the enclosing `char`
    // boundaries — a superset region — rather than dropping the scan.
    while !source.is_char_boundary(start) {
        start -= 1;
    }
    while !source.is_char_boundary(end) {
        end += 1;
    }
    let slice = &source[start..end];
    let mut out: HashSet<String> = HashSet::new();
    scan_dollar_refs(slice, braced_var, var_syntax, &mut out);
    scan_set_read_refs(slice, &mut out);
    out
}

/// Variable names read *inside command substitutions* that the shallow word
/// scan misses and the SSA does not record where the word runs — a
/// read-modify-write target or a `VarRead`-role argument buried where the
/// lowering records no use, and every `$var` inside a substitution's braced
/// `expr` body or script. Name-level only and **suppress-only**: it keeps a
/// feeding `set i 0` from being reported as a dead store or an unused
/// variable.
///
/// Computed as the deep RMW scan minus the shallow scan, less every name the
/// SSA records where the word runs: a nested cell
/// update (`lappend r [incr i $j]` reads `i`), a `VarRead` role and an
/// existence read — `[info exists x]`, `[array exists x]`, a nested `[unset
/// x]` — are uses of the version they read, which keep exactly that store
/// live, so only what the SSA cannot see is left to suppress at name level.
/// A statement's words are checked against the uses recorded under its span
/// — its own, and those of its word effects, the definition point the
/// lowering pairs with it ([`crate::ssa::word_effects_host`]) — and a
/// `return` word against those of the word effects of the block's dispatch.
pub(crate) fn collect_rmw_hidden_reads(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
) -> HashSet<String> {
    use crate::var_refs::{VarReferenceScanner, VarScanOptions};
    // The document's grammar, from the dialect-selected registry's own
    // profile — the same route `dynamic_names::lexer_config_for` takes.
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let mut deep = VarReferenceScanner::with_config(
        VarScanOptions {
            include_var_read_roles: true,
            recurse_cmd_substitutions: true,
            include_reads_before_write: true,
            element_qualified: false,
        },
        config,
    );
    let mut shallow = VarReferenceScanner::with_config(VarScanOptions::default(), config);
    let mut out: HashSet<String> = HashSet::new();
    let mut found: HashSet<String> = HashSet::new();
    let mut scan = |word: &str, found: &mut HashSet<String>| {
        if !word.contains('[') {
            return;
        }
        let d = deep.scan_word(word, registry);
        let s = shallow.scan_word(word, registry);
        found.extend(d.difference(&s).cloned());
        // Reads buried inside a `[expr {…}]` (or any `[…]`) command substitution
        // whose `{…}` braces suppress `$`-substitution to the generic scanner,
        // but which the inner command re-evaluates as an expression — e.g.
        // `incr i [expr {$w}]` reads `w` (FP-DS-02). Collect every `$var` that
        // appears inside a command substitution. Over-approximating reads is
        // safe for the dead-store / unused suppression: it only ever silences a
        // warning, matching the analyser's correctness-first (err-toward-silence)
        // bias.
        found.extend(dollar_reads_in_cmd_subs(word, registry, config));
    };
    let mut terminator_values: Vec<(String, HashSet<&str>)> = Vec::new();
    for (block_id, block) in &fu.cfg.blocks {
        // Per span, the names the SSA records as read there: a statement's
        // own uses, and those of the word effects the lowering pairs with
        // it; and the uses of the word effects of the block's dispatch, which
        // a `return` word's are.
        let mut recorded: HashMap<tcl_lexer::Span, HashSet<&str>> = HashMap::new();
        let mut dispatch: HashSet<&str> = HashSet::new();
        if let Some(ssa_block) = fu.ssa.blocks.get(block_id) {
            for (index, (stmt, statement)) in block
                .statements
                .iter()
                .zip(&ssa_block.statements)
                .enumerate()
            {
                let names = statement.uses.keys().map(|&symbol| fu.ssa.var_name(symbol));
                match stmt.word_effects_host() {
                    Some(crate::ir::WordEffectsHost::Dispatch) => dispatch.extend(names),
                    Some(crate::ir::WordEffectsHost::Statement) => {
                        if let Some(host) =
                            crate::ssa::word_effects_host(&ssa_block.statements, index)
                        {
                            recorded
                                .entry(block.statements[host].span())
                                .or_default()
                                .extend(names);
                        }
                    }
                    None => recorded.entry(stmt.span()).or_default().extend(names),
                }
            }
        }
        for stmt in &block.statements {
            found.clear();
            match stmt {
                Statement::Call { args, .. } | Statement::Barrier { args, .. } => {
                    for arg in args {
                        scan(arg, &mut found);
                    }
                }
                Statement::AssignValue { value, .. } => scan(value, &mut found),
                // `incr i [expr {$w}]`: the amount word is not a Call/AssignValue
                // arg, so scan it explicitly for the same buried-read reason.
                Statement::Incr {
                    amount: Some(amount),
                    ..
                } => scan(amount, &mut found),
                _ => {}
            }
            let recorded = recorded.get(&stmt.span());
            out.extend(
                found
                    .drain()
                    .filter(|name| !recorded.is_some_and(|names| names.contains(name.as_str()))),
            );
        }
        // A `return`'s value word is a terminator, not a statement, so the
        // loop above never saw it — yet `return [set x]` / `return [incr i]`
        // read exactly as the same word would in an argument position.
        // Missing it reported the feeding `set x 2` as a dead store on code
        // that reads it (tclsh 9.0.4 / 8.6.14: `proc f {} {set n 1; set n 2;
        // return [set n]}; f` → 2).
        //
        // Deliberately the *precise* deep-minus-shallow scan only, without the
        // `dollar_reads_in_cmd_subs` over-approximation the argument scan adds:
        // that one credits every `$x` inside any `[…]`, which on a terminator
        // (`return [subst {$a$b}]`) would silence a genuine dead store of `b`
        // earlier in the proc (FP-DS-12's TN control).  A terminator read is
        // recoverable exactly, so approximating it buys nothing.
        if let Some(crate::cfg::Terminator::Return {
            value: Some(v),
            span,
            ..
        }) = &block.terminator
            && v.contains('[')
        {
            let mut recorded = span
                .and_then(|span| recorded.remove(&span))
                .unwrap_or_default();
            recorded.extend(dispatch);
            terminator_values.push((v.clone(), recorded));
        }
    }
    // Collected above rather than scanned in place: `scan` holds `deep` /
    // `shallow` / `out` mutably borrowed for the duration of the walk.
    for (v, recorded) in &terminator_values {
        let d = deep.scan_word(v, registry);
        let sh = shallow.scan_word(v, registry);
        out.extend(
            d.difference(&sh)
                .filter(|name| !recorded.contains(name.as_str()))
                .cloned(),
        );
    }
    out
}

/// Collect every `$name` / `${name}` / `$arr(idx)` variable reference that
/// appears inside a `[…]` command substitution within `word`. Reads inside an
/// `[expr {…}]` are invisible to the brace-aware generic scanner (the `{…}`
/// suppresses `$`-substitution), yet `expr` (and `if`/`while`/…) re-evaluate
/// that text as an expression where the `$var` is a genuine read. Returns the
/// bare variable names (no `$`).
///
/// Deliberately over-approximating — crediting a read only ever *silences* a
/// dead-store / unused-variable warning — with **one** exception, which is
/// where the over-approximation was not conservative but simply wrong: a
/// brace-quoted word the registry puts in a variable-**name** role
/// ([`tcl_registry::ArgRole::names_variable`]).  `[set {$n}]` reads the cell
/// whose name is the two characters `$n`; it never reads `n`, so crediting
/// `n` masked a W220 real tclsh confirms (`proc f {} {set n 1; puts [set
/// {$n}]}` — `n` is assigned and never read; 9.0.4 / 8.6.16 alike report
/// `can't read "$n": no such variable`, proving the read went to the other
/// cell).
///
/// Everything else keeps abstaining toward silence: an `[expr {…}]` brace, a
/// word that merely *contains* a substitution, an unresolvable head.
fn dollar_reads_in_cmd_subs(
    word: &str,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    push_substituted_script_reads(word, registry, &mut out, 0, config);
    out
}

/// Recursion cap for the descent through nested `[…]` substitutions.
const MAX_SUBST_DEPTH: u32 = 32;

/// Find each `[…]` substitution in an already-extracted **value word** and
/// hand its inner script to [`push_script_dollar_reads`].
fn push_substituted_script_reads(
    text: &str,
    registry: &CommandRegistry,
    out: &mut Vec<String>,
    depth: u32,
    config: tcl_lexer::LexerConfig,
) {
    if depth >= MAX_SUBST_DEPTH || !text.contains('[') {
        return;
    }
    for inner in crate::var_refs::command_subst_texts_with_config(text, config) {
        push_script_dollar_reads(&inner, registry, out, depth + 1, config);
    }
}

/// Every `$name` appearing in one command substitution's script, minus the
/// words the registry proves are *literal* variable names.
fn push_script_dollar_reads(
    script: &str,
    registry: &CommandRegistry,
    out: &mut Vec<String>,
    depth: u32,
    config: tcl_lexer::LexerConfig,
) {
    for cmd in crate::segmenter::segment_commands_with_offset_and_config(script, 0, config) {
        let literal_names: HashSet<usize> =
            crate::var_refs::variable_name_role_words(&cmd, registry)
                .into_iter()
                .filter(|w| w.braced_literal)
                .map(|w| w.word_index)
                .collect();
        for (i, text) in cmd.texts.iter().enumerate() {
            if literal_names.contains(&i) {
                continue;
            }
            let is_substitution = cmd.argv.get(i).is_some_and(|t| t.kind == TokenType::Cmd)
                && cmd.single_token_word.get(i) == Some(&true);
            if is_substitution {
                // A nested substitution is a fresh script — descend so its own
                // name words are recognised rather than byte-scanned.
                let inner = text
                    .strip_prefix('[')
                    .and_then(|t| t.strip_suffix(']'))
                    .unwrap_or(text);
                push_script_dollar_reads(inner, registry, out, depth + 1, config);
            } else {
                scan_dollar_names(text, out);
                push_substituted_script_reads(text, registry, out, depth, config);
            }
        }
    }
}

/// Push every `$name` / `${name}` / `$arr(idx)` spelled in `text`, whatever
/// quoting surrounds it — the deliberate over-approximation.
///
/// The `${…}` form follows C Tcl 9's `Tcl_ParseVarName` exactly
/// (`generic/tclParse.c`): the name runs to the **matching** close brace, with
/// inner `{`/`}` counted as a nesting pair and a backslash consuming the byte
/// after it, so `${a{b}c}` names `a{b}c` and `${a\}b}` names `a\}b`. Scanning
/// to the *first* `}` truncated both. An unterminated `${…}` is a parse error
/// in C (`missing close-brace for variable name`), never a read; the trailing
/// text is still credited so a mid-edit buffer cannot turn a suppression into
/// a spurious warning.
fn scan_dollar_names(text: &str, out: &mut Vec<String>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'$' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if bytes.get(j) == Some(&b'{') {
            j += 1;
            let start = j;
            let mut brace_depth: u32 = 0;
            while j < bytes.len() && (brace_depth > 0 || bytes[j] != b'}') {
                match bytes[j] {
                    b'{' => brace_depth += 1,
                    b'}' => brace_depth = brace_depth.saturating_sub(1),
                    b'\\' if j + 1 < bytes.len() => j += 1,
                    _ => {}
                }
                j += 1;
            }
            if j > start {
                out.push(text[start..j].to_string());
            }
            i = j.saturating_add(1);
            continue;
        }
        // $name / $ns::name / $arr(idx)
        let start = j;
        while j < bytes.len()
            && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b':')
        {
            j += 1;
        }
        if j > start {
            // Bare scalar / namespaced name (the array-base name is the
            // tracked dead-store key; the `(idx)` suffix is dropped).
            out.push(text[start..j].to_string());
        }
        i = j.max(i + 1);
    }
}

/// Scan every CFG block for scope-alias commands (`global`, `variable`,
/// `upvar`, `namespace upvar`, `my variable`) and variable-trace
/// establishers, collecting the variable names they bind or trace.  Those
/// must not be flagged as dead stores / unused — alias writes go to a
/// different scope, and a write trace fires its callback on every `set`.
///
/// Entirely registry-driven: alias recognition comes from
/// `Traits::CREATES_SCOPE_ALIAS` / the per-subcommand flag via
/// [`crate::var_scoping::scope_alias_local_indices`], and trace targets
/// from `Traits::ESTABLISHES_VARIABLE_TRACE` via
/// [`crate::lowering::variable_trace_write_indices`] — no hardcoded
/// command-name grammar here.
pub(crate) fn scan_scope_aliases(
    cfg: &CfgFunction,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<String> {
    let mut aliases: HashSet<String> = HashSet::new();
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            if let Statement::Call { command, args, .. } = stmt {
                for i in crate::var_scoping::scope_alias_local_indices(registry, command, args) {
                    if let Some(a) = args.get(i) {
                        aliases.insert(a.clone());
                        // `variable ::cfg` / `global ::ns::cfg` bind the
                        // local tail `cfg` (#2412).
                        if let Some((_, tail)) = a.rsplit_once("::")
                            && !tail.is_empty()
                        {
                            aliases.insert(tail.to_owned());
                        }
                    }
                }
                // A dynamic `$`-target names no static local and is skipped;
                // a `trace remove`/`vdelete` target counts too — a variable
                // whose trace is being removed had one established, so its
                // stores were observable.
                for i in crate::lowering::variable_trace_write_indices(registry, command, args) {
                    if let Some(t) = args.get(i)
                        && crate::lowering::is_literal_trace_target(t)
                    {
                        aliases.insert(t.clone());
                    }
                }
            }
        }
    }
    aliases
}

/// Scan one CFG for registry-declared aliases that target the interpreter's
/// global namespace.  This is intentionally narrower than
/// [`scan_scope_aliases`]: a `variable` or `upvar` alias may name a same-named
/// local or caller variable, whereas a global alias can inherit an
/// interpreter startup binding.
pub(crate) fn scan_global_scope_aliases(
    cfg: &CfgFunction,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<String> {
    let mut aliases = HashSet::new();
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            if let Statement::Call { command, args, .. } = stmt {
                for i in
                    crate::var_scoping::global_scope_alias_local_indices(registry, command, args)
                {
                    if let Some(alias) = args.get(i) {
                        aliases.insert(alias.clone());
                    }
                }
            }
        }
    }
    aliases
}

/// Module-wide set of namespace-qualified (`::`) globals that carry a variable
/// **write trace** anywhere in the compilation unit.
///
/// A traced global is observable across scopes — a write trace fires its
/// callback on every `set`, so a `set ::w 1` in one proc is neither a dead
/// store (W220) nor unused (W211) even when the `trace add variable ::w …`
/// lives in a *different* proc or at the top level. The per-function
/// [`scan_scope_aliases`] only sees a function's own traces; this closes the
/// cross-scope gap (FP-DS-04). Restricted to `::`-qualified names because those
/// are the only ones that denote the same variable across scopes.
pub(crate) fn scan_module_traced_globals(
    cu: &crate::compilation_unit::CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<String> {
    // Trace-target positions come from the registry
    // (`Traits::ESTABLISHES_VARIABLE_TRACE` + `ArgRole::VarWrite`), the same
    // query the lowering's whole-module trace facts use — this scan adds only
    // the `::`-qualified + literal filters.
    fn scan_cfg(
        cfg: &CfgFunction,
        registry: &tcl_registry::CommandRegistry,
        out: &mut HashSet<String>,
    ) {
        for block in cfg.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call { command, args, .. } = stmt {
                    for i in crate::lowering::variable_trace_write_indices(registry, command, args)
                    {
                        if let Some(t) = args.get(i)
                            && t.contains("::")
                            && crate::lowering::is_literal_trace_target(t)
                        {
                            out.insert(t.clone());
                        }
                    }
                }
            }
        }
    }
    let mut out: HashSet<String> = HashSet::new();
    scan_cfg(&cu.top_level.cfg, registry, &mut out);
    for fu in cu.procedures.values() {
        scan_cfg(&fu.cfg, registry, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use tcl_registry::CommandRegistry;

    use crate::interprocedural::InterproceduralAnalysis;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn run_pass(source: &str) -> Vec<Optimisation> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// The hidden-read scan keeps only what the SSA does not record:
    /// an existence read, a `VarRead` role and a
    /// nested cell update in a statement's words, or in a `return` word, are
    /// uses of the version they read — on the statement itself or on its
    /// word effects, the definition point the lowering pairs with it — so
    /// they leave the scan, as a braced `expr` body in an `incr` amount does.
    #[test]
    fn hidden_reads_are_what_the_ssa_does_not_record() {
        let reg = registry();
        for (src, expected) in [
            (
                "proc p {} {set x 1; puts [info exists x]}",
                Vec::<&str>::new(),
            ),
            (
                "proc p {} {set x 1; set y [info exists x]; return $y}",
                vec![],
            ),
            (
                "proc p {j} {set i 0; lappend r [incr i $j]; return $r}",
                vec![],
            ),
            (
                "proc p {} {set x 1; set y [string length [set x]]; return $y}",
                vec![],
            ),
            ("proc p {} {set x 1; return [info exists x]}", vec![]),
            ("proc p {} {set n 1; set a [incr n]; return $a}", vec![]),
            ("proc p {} {set n 1; return [incr n]}", vec![]),
            (
                "proc p {w} {set i 0; incr i [expr {$w}]; return $i}",
                vec![],
            ),
        ] {
            let cu = CompilationUnit::build_for(src, &reg, false);
            let fu = cu.function("::p").expect("procedure analysed");
            let mut got: Vec<String> = collect_rmw_hidden_reads(fu, &reg).into_iter().collect();
            got.sort();
            assert_eq!(got, expected, "{src}");
        }
    }

    // internal helper tests

    /// `expr_has_observable_side_effect`
    /// recurses once per `ExprNode` level (Tier 1A) and
    /// `word_has_observable_side_effect` once per nested `[cmd …]`
    /// substitution inside a single word's raw text (Tier 1B) — both
    /// genuinely unbounded before this fix. Empirically each overflowed the
    /// native stack (SIGABRT) in the low thousands of levels on a 2 MiB
    /// thread (`cargo test`'s default). 3000 is comfortably past that crash
    /// range and past both caps (256); the assertion is that each returns at
    /// all.
    #[test]
    fn deeply_nested_side_effect_walks_survive() {
        let reg = registry();
        // `a` is treated as an interprocedurally-pure command so
        // `word_has_observable_side_effect` recurses through the nested
        // substitutions rather than early-returning at the first command.
        let interproc_pure: HashSet<String> = ["a".to_owned()].into_iter().collect();
        let pure_methods: HashSet<String> = HashSet::new();
        let purity = PurityCtx {
            registry: Some(&reg),
            interproc_pure: &interproc_pure,
            pure_methods: &pure_methods,
            enclosing_class: None,
            config: tcl_lexer::LexerConfig::default(),
        };
        let effect = EffectCtx {
            purity,
            execution_namespace: None,
        };

        // Tier 1B: `[a [a [a … [a x] … ]]]` nested substitutions.
        let mut deep = "x".to_owned();
        for _ in 0..3000 {
            deep = format!("[a {deep}]");
        }
        let _ = word_has_observable_side_effect(&deep, effect, 0);

        // Tier 1A: a 3000-deep `ExprNode` tree (nested unary `!`).
        let mut node = ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: crate::expr_ast::UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let _ = expr_has_observable_side_effect(&node, effect, 0);
    }

    #[test]
    fn unreachable_blocks_empty_when_all_executable() {
        let cu = CompilationUnit::build_for("set x 1", &registry(), false);
        let unreach = unreachable_blocks(&cu.top_level.cfg, &cu.top_level.sccp);
        assert!(unreach.is_empty());
    }

    // end-to-end tests

    #[test]
    fn empty_source_produces_nothing() {
        let opts = run_pass("");
        assert!(opts.is_empty());
    }

    /// Like [`run_pass`] but with `ctx.ir_module` wired the way the
    /// production entry points wire it, so the whole-module variable-trace
    /// facts reach the O109 / O126 gate.
    fn run_pass_with_module(source: &str) -> Vec<Optimisation> {
        let cu = CompilationUnit::build_for(source, &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.ir_module = Some(&cu.ir_module);
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// #2350, #2351: an element store raises while its base is a scalar, so
    /// the scalar store before it is observed and stays.
    #[test]
    fn scalar_store_before_an_element_store_is_kept() {
        for src in [
            "set y 0; set y(c) 3; puts [array exists y]",
            "proc p {} {catch {set y 1; set y(a) 2} m; return $m}\nputs [p]",
        ] {
            let opts = run_pass_with_module(src);
            assert!(
                opts.iter()
                    .all(|o| !matches!(o.code, DiagCode::O109 | DiagCode::O126)),
                "{src}: {opts:?}",
            );
        }
    }

    /// The trace names `::g`, the store is spelled `g`, and
    /// both name the same top-level global; the write trace observes
    /// `set g 1`, so it is not a dead store.
    #[test]
    fn traced_global_unqualified_store_is_not_dead() {
        let src = "proc onw {a b c} { puts trace }\ntrace add variable ::g write ::onw\nset g 1\nset g 2\nputs $g";
        let opts = run_pass_with_module(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O109),
            "traced global's store must not be a dead store, got {opts:?}",
        );
    }

    /// A dynamic trace target makes every name potentially
    /// traced, so no store anywhere in the module is provably dead.
    #[test]
    fn dynamic_trace_target_blocks_dead_stores() {
        let src = "proc onw {a b c} { puts trace }\ntrace add variable $n write ::onw\nset g 1\nset g 2\nputs $g";
        let opts = run_pass_with_module(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O109),
            "dynamic trace target must block dead-store elimination, got {opts:?}",
        );
    }

    /// Control for the two tests above: without any trace the overwritten
    /// store still reports O109.
    #[test]
    fn untraced_overwritten_store_still_reports_o109() {
        let opts = run_pass_with_module("set g 1\nset g 2\nputs $g");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O109),
            "control: untraced overwritten store must still fire, got {opts:?}",
        );
    }

    #[test]
    fn straight_line_script_is_fully_reachable() {
        let opts = run_pass("set x 1\nset y 2\nputs $x");
        assert!(opts.is_empty());
    }

    #[test]
    fn branch_folding_creates_unreachable_block() {
        // The else branch is unreachable under SCCP because the
        // condition folds to true.
        let opts = run_pass("if {1} { set x 1 } else { set y 2 }");
        // Expect at least one O107 — the else body's `set y 2`.
        assert!(
            opts.iter()
                .any(|o| o.code == DiagCode::O107 && o.message == "Eliminate unreachable dead code"),
            "expected at least one O107, got {opts:?}",
        );
    }

    #[test]
    fn while_false_body_is_unreachable() {
        // The body of `while {0} { ... }` is unreachable.
        let opts = run_pass("while {0} { set x 1 }");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O107),
            "expected an O107 for dead while body, got {opts:?}",
        );
    }

    #[test]
    fn unreachable_statements_emitted_with_empty_replacement() {
        let opts = run_pass("if {0} { set x 1 }");
        let target = opts.iter().find(|o| o.code == DiagCode::O107);
        if let Some(o) = target {
            assert_eq!(o.replacement, "");
            assert!(!o.span.is_empty());
        }
    }

    #[test]
    fn o109_o126_suppressed_for_call_by_name_var() {
        // A caller-local passed by name to an upvar callee
        // must not be deleted as a dead store / unused result.
        // `optimise_raw` builds the interproc summaries the proc-index
        // needs (the bare `run_pass` path has empty interproc).
        let count_dead = |src: &str| -> usize {
            crate::optimiser::optimise_raw(src, &registry(), None)
                .iter()
                .filter(|o| o.code == DiagCode::O109 || o.code == DiagCode::O126)
                .count()
        };
        // `noup` is a plain proc → `tag` is NOT call-by-name → the
        // overwritten `set tag init` is a dead store.
        let no_cbn = count_dead(
            "proc ::noup {x} { return 1 }\nproc ::f {} { set tag init\nset tag x\nnoup tag }",
        );
        // `fill` upvar-writes its param → `tag` is call-by-name → the
        // dead store on `tag` is suppressed.
        let with_cbn = count_dead(
            "proc ::fill {vn} { upvar 1 $vn v\nset v 1 }\nproc ::f {} { set tag init\nset tag x\nfill tag }",
        );
        assert!(
            with_cbn < no_cbn,
            "call-by-name should suppress a dead store (no_cbn={no_cbn}, with_cbn={with_cbn})",
        );
    }

    /// The fresh version a call to code the module cannot see leaves is an
    /// analysis value, not a store: a read of it still reads the store before
    /// the call, which therefore stays.
    #[test]
    fn analysis_value_clobber_keeps_executable_store_live() {
        for body in [
            "set local 1; missing_command; return $local",
            "set local 1; missing_command; puts $local",
            "set local 1; missing_command; set copy $local; return $copy",
        ] {
            let source = format!("proc p {{v}} {{{body}}}");
            let opts = crate::optimiser::optimise(&source, &registry());
            assert!(
                opts.iter().all(|opt| !matches!(
                    opt.code,
                    DiagCode::O108 | DiagCode::O109 | DiagCode::O126
                )),
                "{source}: {opts:?}"
            );
        }
    }

    #[test]
    fn qualified_foreach_keeps_body_writes_visible() {
        for (source, stale_read) in [
            (
                "set i 0\nforeach ::x {1 2} { incr i $::x }\nputs $i\n",
                "puts 0",
            ),
            ("set x 42\nforeach ::x {1 2} {}\nputs $x\n", "puts 42"),
            ("foreach {x ::x} {1 2} {}\nputs $x\n", "puts 1"),
        ] {
            let opts = crate::optimiser::optimise(source, &registry());
            let rewritten = crate::optimiser::apply_optimisations(source, &opts);
            assert!(!rewritten.contains(stale_read), "{rewritten}");
            if source.starts_with("set i") {
                assert!(rewritten.contains("set i 0"), "{rewritten}");
            }
        }
    }

    #[test]
    fn a_procedure_call_observes_read_only_globals() {
        for body in [
            "global g; return $g",
            "return $::g",
            "return [set ::g]",
            "upvar #0 g v; return $v",
            "return [info exists ::g]",
        ] {
            let source = format!(
                "proc p {{}} {{{body}}}\nset g 6\nset r [p]; puts \"<$r>\"\nset g 123\nset r [p]; puts \"<$r>\"\nunset g\n"
            );
            let opts = crate::optimiser::optimise(&source, &registry());
            assert!(
                opts.iter().all(|opt| opt.code != DiagCode::O109
                    || !source[opt.span.start() as usize..opt.span.end() as usize]
                        .contains("set g 6")),
                "{source}: {opts:?}"
            );
        }
    }

    #[test]
    fn a_deferred_callback_can_read_an_earlier_store() {
        for source in [
            "set x 5\nafter 0 {incr x}\nvwait x\nputs $x\n",
            "set x 5\nafter 0 {puts $x}\nupdate\nset x 6\nputs $x\n",
        ] {
            let opts = crate::optimiser::optimise(source, &registry());
            assert!(
                opts.iter()
                    .all(|opt| opt.code != DiagCode::O109 || opt.span.start() != 0),
                "{source}: {opts:?}"
            );
        }
    }

    #[test]
    fn dead_store_fires_o109_when_overwritten_before_read() {
        // First set is dead — second version is the only live
        // value of x when read by puts.
        let opts = run_pass("set x 1\nset x 2\nputs $x");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O109),
            "expected O109 for overwritten store, got {opts:?}",
        );
    }

    /// A cell update nested in a substitution reads its target before
    /// writing it, so the store feeding it is never dead: `set n 1; set
    /// result [incr n]; puts $n` prints 2 and keeps `set n 1` (#2050).
    #[test]
    fn store_read_by_a_nested_cell_update_is_not_dead() {
        for src in [
            "set n 1\nset result [incr n]\nputs $n",
            "set n 1\nset result [incr n]\nputs $result",
            "set l {a}\nset r [lappend l b]\nputs $r",
            "set s x\nputs [append s y]",
        ] {
            let opts = run_pass(src);
            assert!(
                !opts
                    .iter()
                    .any(|o| o.code == DiagCode::O109 || o.code == DiagCode::O126),
                "{src:?}: the nested cell update reads the store, got {opts:?}",
            );
        }
        // The control: a store nothing reads is still dead.
        let opts = run_pass("set n 1\nset n 2\nputs $n");
        assert!(opts.iter().any(|o| o.code == DiagCode::O109), "{opts:?}");
    }

    #[test]
    fn qualified_global_write_is_not_a_dead_store() {
        // `set ::counter 42` inside a proc is a global write
        // visible to other scopes; eliminating it (O109/O126) leaves
        // `::counter` undefined. It must be kept even though the proc
        // never reads it.
        let src = "proc ::setit {} { set ::counter 42 }\n::setit\nputs $::counter";
        let opts = crate::optimiser::optimise(src, &registry());
        let removes_counter = opts.iter().any(|o| {
            (o.code == DiagCode::O109 || o.code == DiagCode::O126)
                && src
                    .get(o.span.start() as usize..o.span.end() as usize)
                    .is_some_and(|t| t.contains("::counter"))
        });
        assert!(
            !removes_counter,
            "must not remove the `set ::counter` global write, got {opts:?}",
        );
    }

    #[test]
    fn o109_array_element_overwrite_not_dead() {
        // Per-element SSA: `a(k)` and `a(j)` are independent variables, so
        // `$a(k)` reads the value of `set a(k)` — never `set a(j)`. With a
        // constant value the pipeline may forward + inline it and then
        // delete the store as a *coupled* rewrite, but the forwarded value
        // must be the same element's `1` (conflation would forward `2`).
        let opts = crate::optimiser::optimise(
            "proc f {} { set a(k) 1; set a(j) 2; puts $a(k) }",
            &registry(),
        );
        // Scoped to the payload-bearing rewrites: a hint-only O102 spans the
        // whole consuming statement and deliberately carries no replacement
        // so it cannot conflate anything.
        assert!(
            opts.iter()
                .all(|o| o.code != DiagCode::O102 || o.hint_only || o.replacement == "1"),
            "a forwarded a(k) load must carry a(k)'s value, got {opts:?}",
        );
        // A non-constant element value cannot be forwarded, so the store
        // stays live through its read — no dead-store report of any kind.
        let live = crate::optimiser::optimise(
            "proc f {x} { set a(k) $x; set a(j) 2; puts $a(k) }",
            &registry(),
        );
        assert!(
            live.iter().all(|o| o.code != DiagCode::O109),
            "a(k) is read by `puts $a(k)`; got {live:?}",
        );
    }

    #[test]
    fn o109_array_element_genuinely_dead_still_fires() {
        // #2620: Tcl 8.6.18, 9.0.4 and Jim 0.84 report `can't set "a(k)":
        // variable isn't array` if a caller sources the top-level version
        // after `set a 0`. Removing the first write changes the error to
        // `can't set "a(j)": variable isn't array`. Clearing the base first
        // makes the first store safe to remove. Both forms print 2 in each
        // interpreter.
        let opts = crate::optimiser::optimise(
            "unset -nocomplain a\nset a(k) 1\nset a(j) 2\nputs $a(j)",
            &registry(),
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O109),
            "O109 expected — a(k) is overwritten and never read; got {opts:?}",
        );
    }

    #[test]
    fn unused_variable_fires_o126_in_proc_body() {
        let opts = run_pass("proc ::f {} { set y 42; return 1 }");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O126),
            "expected O126 for unused var in proc, got {opts:?}",
        );
    }

    #[test]
    fn top_level_unused_variable_not_flagged() {
        // At top level an unused variable is not O126 — the
        // script-return semantics and external consumers (upvar,
        // info exists) could read it.
        let opts = run_pass("set y 42");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O126),
            "top-level unused var should not emit O126, got {opts:?}",
        );
    }

    #[test]
    fn scope_alias_globals_never_flagged() {
        let opts = run_pass("proc ::f {} { global g; set g 42 }");
        assert!(
            opts.iter()
                .all(|o| o.code != DiagCode::O109 && o.code != DiagCode::O126),
            "writes through global should not be flagged, got {opts:?}",
        );
    }

    #[test]
    fn adce_removes_chain_of_dead_defs() {
        // `set a 1` → `set b $a` → `set c $b`; `c` is never
        // read. O126 flags `set c $b`, then ADCE should extend
        // to `set b $a` and `set a 1` since their only consumer
        // is the already-dead chain.
        let opts = run_pass("proc ::f {} { set a 1; set b $a; set c $b; return 7 }");
        let o108 = opts.iter().filter(|o| o.code == DiagCode::O108).count();
        assert!(
            o108 >= 1,
            "expected at least one O108 in transitive dead chain, got {opts:?}",
        );
    }

    #[test]
    fn adce_preserves_impure_link_in_dead_chain() {
        // `b` is read only by the dead `set c $b`, so the transitive
        // chain `set a [puts hi]` → `set b $a` → `set c $b` is dead by
        // def-use. But `set a [puts hi]` still prints — the O108 purity
        // gate must keep it, deleting at most the pure links.
        let src = "proc ::f {} { set a [puts hi]; set b $a; set c $b; return 7 }";
        let opts = crate::optimiser::optimise(src, &registry());
        let removes_puts_line = opts.iter().any(|o| {
            matches!(o.code.as_str(), "O108" | "O109" | "O126")
                && src
                    .get(o.span.start() as usize..o.span.end() as usize)
                    .is_some_and(|slice| slice.contains("puts"))
        });
        assert!(
            !removes_puts_line,
            "impure `set a [puts hi]` must survive ADCE, got {opts:?}",
        );
    }

    #[test]
    fn used_variable_not_flagged() {
        let opts = run_pass("proc ::f {} { set x 1; return $x }");
        assert!(
            opts.iter()
                .all(|o| o.code != DiagCode::O109 && o.code != DiagCode::O126),
            "used var should not be flagged, got {opts:?}",
        );
    }

    /// The textual liveness harvest reads `${…}` through the
    /// shared owner, so the name it keeps alive is the one the lexer spanned.
    ///
    /// This scan is *suppress-only*: a name it fails to see lets O109 delete a
    /// live store and W211 call a read variable unused. Under the default (9.x)
    /// rule the reference names `a{b}c`; under 8.x it names `a{b` and `c}` is
    /// ordinary word text: `set {a{b}c} 7; subst {${a{b}c}}` is `7` on
    /// tclsh 9.0.4 and `can't read "a{b"` on 8.6.16 (`Tcl_ParseVarName`,
    /// `tclParse.c:1315` vs `:1398`).
    #[test]
    fn scan_dollar_refs_follows_the_release_close_rule() {
        use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};
        let names = |slice: &str, style| {
            let mut out = HashSet::new();
            scan_dollar_refs(slice, style, tcl_dialect::VarSyntax::Tcl, &mut out);
            let mut v: Vec<String> = out.into_iter().collect();
            v.sort();
            v
        };

        assert_eq!(
            names("puts ${a{b}c}", Tcl9Nesting),
            vec!["a{b}c".to_owned()]
        );
        assert_eq!(names("puts ${a{b}c}", FirstClose), vec!["a{b".to_owned()]);
        assert_eq!(
            names(r"puts ${a\}b}", Tcl9Nesting),
            vec![r"a\}b".to_owned()]
        );
        assert_eq!(names(r"puts ${a\}b}", FirstClose), vec![r"a\".to_owned()]);

        // A `${…}` that never closes yields no name, and must not swallow the
        // rest of the slice: the following `$tail` is still harvested.
        assert_eq!(names("${a{b $tail", Tcl9Nesting), vec!["tail".to_owned()]);
    }

    /// The bare `$name` harvest ends a name by the release's rule, as the
    /// lexer does (#2996): a colon run is part of the name everywhere, a
    /// non-ASCII character continues it under 8.4 only when its decoded low
    /// byte is a name character, and under Jim every high byte does.
    #[test]
    fn scan_dollar_refs_ends_a_bare_name_by_the_release_rule() {
        use tcl_dialect::{BracedVarStyle::Tcl9Nesting, VarSyntax};
        let names = |slice: &str, syntax| {
            let mut out = HashSet::new();
            scan_dollar_refs(slice, Tcl9Nesting, syntax, &mut out);
            let mut v: Vec<String> = out.into_iter().collect();
            v.sort();
            v
        };
        for syntax in [VarSyntax::Tcl, VarSyntax::Tcl84, VarSyntax::Jim] {
            assert_eq!(names("puts $a:::b", syntax), vec!["a:::b".to_owned()]);
            assert_eq!(names("puts $a:b", syntax), vec!["a".to_owned()]);
        }
        assert_eq!(
            names("puts $م\u{62a}", VarSyntax::Tcl84),
            vec!["م".to_owned()]
        );
        assert!(names("puts $م\u{62a}", VarSyntax::Tcl).is_empty());
        assert_eq!(names("puts $café", VarSyntax::Tcl), vec!["caf".to_owned()]);
        assert_eq!(
            names("puts $café", VarSyntax::Tcl84),
            vec!["caf".to_owned()]
        );
        assert_eq!(names("puts $café", VarSyntax::Jim), vec!["café".to_owned()]);
    }

    #[test]
    fn collect_textual_var_references_detects_set_one_arg_read() {
        // ``[set varname]`` (1-arg form) is a variable read; without
        // it, DCE saw 0 reads on ``varname`` and incorrectly deleted
        // the write.
        let opts = run_pass("proc ::f {} { set x 1; set y [set x]; return $y }");
        // ``x`` is read via ``[set x]`` so neither O109 nor O126
        // should fire on the ``set x 1`` line.
        let bad: Vec<_> = opts
            .iter()
            .filter(|o| {
                (o.code == DiagCode::O109 || o.code == DiagCode::O126) && o.message.contains('x')
            })
            .collect();
        assert!(
            bad.is_empty(),
            "[set x] should count as a read for x; got {opts:?}",
        );
    }

    /// The `[set …]` name scan must survive a slice that ends inside the
    /// command.
    ///
    /// A half-typed `[set ` is an ordinary intermediate state while editing,
    /// and this scan runs over *partial* functions, so the whitespace skip can
    /// walk `name_cursor` to `bytes.len()`. Indexing there would panic, taking
    /// down whatever optimiser / diagnostic pass was asking, where a
    /// conservative answer is wanted.
    #[test]
    fn scan_set_read_refs_survives_truncated_input() {
        for slice in [
            // The slice ends after the separator.
            "[set ",
            "[set  ",
            "[set\t",
            // Off-by-one neighbours around the same cursor.
            "[set",
            "[set ]",
            // Unclosed brace-quoted name words (the arm the guard precedes).
            "[set {",
            "[set {$n",
            "[set {$n}",
            "[set {{",
            "[set {}",
            // Unclosed bareword names.
            "[set n",
            "[set ::",
        ] {
            let mut out = HashSet::new();
            scan_set_read_refs(slice, &mut out);
            assert!(
                out.is_empty(),
                "a truncated `[set …]` names nothing; {slice:?} yielded {out:?}"
            );
        }
    }

    /// TP control for the guard: truncation must not cost the *complete*
    /// reads earlier in the same slice, and the complete forms still parse.
    #[test]
    fn scan_set_read_refs_keeps_complete_reads_before_a_truncation() {
        let mut out = HashSet::new();
        scan_set_read_refs("puts [set x]; return [set ", &mut out);
        assert!(
            out.contains("x"),
            "the complete read is still seen: {out:?}"
        );

        let mut braced = HashSet::new();
        scan_set_read_refs("[set {$n}]", &mut braced);
        assert!(braced.contains("$n"), "{braced:?}");
        let mut spaced = HashSet::new();
        scan_set_read_refs("[set  {$n} ]", &mut spaced);
        assert!(spaced.contains("$n"), "{spaced:?}");
    }

    /// The same shape through the real entry point: an incomplete command in
    /// a document must return conservative results, not crash the pass.
    #[test]
    fn textual_var_reference_scan_survives_an_incomplete_command_in_a_document() {
        for src in [
            "proc ::f {} { set x 1; return [set ",
            "proc ::f {} { set x 1; return [set {",
            "proc ::f {} { set x 1; return [set {$n",
        ] {
            let opts = run_pass(src);
            // No assertion on the verdicts — a half-typed document may
            // legitimately produce anything or nothing. The point is that it
            // returns at all.
            let _ = opts;
        }
    }

    #[test]
    fn collect_textual_var_references_detects_qualified_set_read() {
        // ``[::set varname]`` form should also count.
        let opts = run_pass("proc ::f {} { set x 1; set y [::set x]; return $y }");
        let bad: Vec<_> = opts
            .iter()
            .filter(|o| {
                (o.code == DiagCode::O109 || o.code == DiagCode::O126) && o.message.contains('x')
            })
            .collect();
        assert!(
            bad.is_empty(),
            "[::set x] should count as a read for x; got {opts:?}",
        );
    }

    // O126/O109 RHS-purity gate

    #[test]
    fn o126_preserved_for_impure_command_sub_rhs() {
        // `set unused [puts hi]` discards the result but still prints —
        // the assignment must NOT be deleted (a latent FP: O126 would
        // otherwise fire unconditionally on dead chains).
        let opts = crate::optimiser::optimise(
            "proc ::f {} { set unused [puts hi]; return 1 }",
            &registry(),
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O126),
            "impure cmd-sub RHS must be preserved, got {opts:?}",
        );
    }

    #[test]
    fn o126_takes_the_store_of_a_pure_call_that_completes() {
        // A user proc proven pure by interproc analysis has no observable
        // side effect, and purity is no proof that the call completes
        // (`proc add {a b} {expr {$a + $b}}` raises for `add x 1`); but the
        // summary proves `return 1` completes whatever the call is given, so
        // the call cannot raise and `set unused [::pure]` is dead (tclsh
        // 8.4 to 9.1 run `::f` alike with and without it).
        let opts = crate::optimiser::optimise(
            "proc ::pure {} { return 1 }\nproc ::f {} { set unused [::pure]; return 1 }",
            &registry(),
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O126),
            "a pure, completing proc's unused store should go, got {opts:?}",
        );
    }

    /// The store of a call goes only where the call cannot raise:
    /// a callee whose body may raise, a word count its parameters reject, a
    /// recursion, a read the existence rung does not hold set, a procedure
    /// the caller's namespace shadows, a name a `rename` moves or a second
    /// definition replaces, and a module that traces a command each keep it.
    #[test]
    fn o126_keeps_the_store_of_a_call_that_may_raise() {
        for (source, why) in [
            (
                "proc add {a b} {expr {$a + $b}}\nproc f {} {set unused [add x 1]; return 1}",
                "`expr` may raise",
            ),
            (
                "proc len {x} {return [string length $x]}\nproc f {} {set unused [len]; return 1}",
                "too few words",
            ),
            (
                "proc len {x} {return [string length $x]}\nproc f {} {set unused [len a b]; return 1}",
                "too many words",
            ),
            (
                "proc rec {n} {return [string length [rec $n]]}\nproc f {} {set unused [rec 1]; return 1}",
                "a recursion",
            ),
            (
                "proc first {x} {return [lindex $x 0]}\nproc f {} {set unused [first a]; return 1}",
                "`lindex` may raise",
            ),
            (
                "proc len {x} {return [string length $x]}\nproc f {} {set unused [len $y]; return 1}",
                "`y` is not set",
            ),
            (
                "proc ::len {x} {return [string length $x]}\nnamespace eval ns {\n    proc len {x} {puts $x; return 1}\n    proc f {} {set unused [len a]; return 1}\n}",
                "`len` in `::ns` is the printing `::ns::len`",
            ),
            (
                "proc len {x} {return [string length $x]}\nrename len other\nproc f {} {set unused [len a]; return 1}",
                "`len` was renamed away",
            ),
            (
                "proc len {x} {return [string length $x]}\nproc len {x} {error no}\nproc f {} {set unused [len a]; return 1}",
                "`len` is defined twice",
            ),
            (
                "proc len {x} {return [string length $x]}\nproc cb {args} {error no}\ntrace add execution len enter cb\nproc f {} {set unused [len a]; return 1}",
                "an execution trace may raise",
            ),
        ] {
            let opts = crate::optimiser::optimise(source, &registry());
            assert!(
                opts.iter()
                    .all(|o| !matches!(o.code, DiagCode::O126 | DiagCode::O109 | DiagCode::O108)),
                "{why}: the store stays, got {opts:?}",
            );
        }
    }

    /// A completing call whose words read variables the existence rung holds
    /// set leaves a dead store: `y` is a parameter.
    #[test]
    fn o126_takes_the_store_of_a_completing_call_whose_reads_are_set() {
        let opts = crate::optimiser::optimise(
            "proc len {x} {return [string length $x]}\nproc f {y} {set unused [len $y]; return 1}",
            &registry(),
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O126),
            "a completing call over a set parameter leaves a dead store, got {opts:?}",
        );
    }

    #[test]
    fn o126_still_fires_for_literal_rhs() {
        // The gate must not regress the literal case — `set y 42` has
        // no RHS side effect and stays foldable.
        let opts = run_pass("proc ::f {} { set y 42; return 1 }");
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O126),
            "literal RHS should still fold, got {opts:?}",
        );
    }

    // method-body O126

    #[test]
    fn runtime_selected_my_dispatch_is_not_assumed_pure() {
        // Tcl 9.0.4 resolves bare commands in the receiving object's runtime
        // namespace. Installing `${object_namespace}::my` shadows TclOO's
        // normal self-dispatch command, so even a same-named lexical method
        // proven pure is not an exact binding proof for `[my pure]`.
        let src = "oo::class create C {\n\
                   \x20   method pure {} { ::return 1 }\n\
                   \x20   method uses {} { ::set unused [my pure]; ::return 2 }\n\
                   }";
        let opts = crate::optimiser::optimise(src, &registry());
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O126),
            "runtime-selected `my` binding must preserve the RHS, got {opts:?}",
        );
    }

    #[test]
    fn sf2_o126_preserves_impure_my_dispatch_in_method_body() {
        // An impure method (`puts`) must keep its self-dispatch — the
        // assignment is preserved so the side effect still runs.
        let src = "oo::class create C {\n\
                   \x20   method noisy {} { puts hi }\n\
                   \x20   method uses {} { set unused [my noisy]; return 2 }\n\
                   }";
        let opts = crate::optimiser::optimise(src, &registry());
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O126),
            "impure `my` self-dispatch RHS must be preserved, got {opts:?}",
        );
    }

    #[test]
    fn sf2_instance_var_write_in_method_not_deleted() {
        // An instance-var write inside a method body is object state
        // that escapes the frame — it must not be flagged O109/O126
        // even when the method never reads it back.
        let src = "oo::class create C {\n\
                   \x20   variable n\n\
                   \x20   method bump {} { set n 5 }\n\
                   }";
        let opts = crate::optimiser::optimise(src, &registry());
        assert!(
            opts.iter()
                .all(|o| o.code != DiagCode::O109 && o.code != DiagCode::O126),
            "instance-var write must be preserved, got {opts:?}",
        );
    }

    #[test]
    fn run_passes_dispatches_elimination() {
        let cu = CompilationUnit::build_for("if {0} { set x 1 }", &registry(), false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        super::super::run_passes(&mut ctx, &cu, &[super::super::PassId::Elimination]);
        // At minimum the dispatch must not panic; O107 may or
        // may not fire depending on how SCCP models this exact
        // shape, but running the pass must be side-effect free
        // otherwise.
        let only_o107 = ctx.optimisations.iter().all(|o| o.code == DiagCode::O107);
        assert!(only_o107, "unexpected codes: {:?}", ctx.optimisations);
    }

    /// A write the profile's registry does not have is not a write: under
    /// `tcl8.4` there is no `lassign`, so the store ahead of one stays (#2144).
    ///
    /// Measured on the real interpreters. For
    ///
    /// ```tcl
    /// set a old
    /// catch {lassign {new second} a b} m
    /// puts $a
    /// ```
    ///
    /// tclsh 8.4.20 prints `old` — the body raises
    /// `invalid command name "lassign"` before any write and `catch` swallows
    /// it — while 8.6.18 prints `new`. O109 used to delete `set a old` under
    /// both, and the 8.4 program then failed with
    /// `can't read "a": no such variable`.
    #[test]
    fn a_write_by_a_command_the_profile_lacks_does_not_kill_the_store() {
        let source = "set a old\ncatch {lassign {new second} a b} m\nputs $a\n";

        // The registry has to be the dialect's own, as production builds it
        // (`static_context_for_profile`): availability is a property of the
        // loaded surface, so a default registry would still carry `lassign`.
        let codes = |dialect: &str| {
            let profile =
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
            crate::optimiser::optimise_raw_for_profile(
                source,
                tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
                Some(profile),
            )
            .into_iter()
            .map(|o| o.code)
            .collect::<Vec<_>>()
        };

        // Under 8.4 `a` is provably still `old` at the `puts`, because the
        // `lassign` writes nothing — so the value is forwarded and the store
        // that fed it is then genuinely dead. The rewritten program prints
        // `old`, which is what tclsh 8.4.20 prints.
        let early = codes("tcl8.4");
        assert!(
            early.contains(&DiagCode::O102),
            "8.4 must forward `old` — no lassign there to overwrite it: {early:?}",
        );

        // From 8.5 `lassign` really does write `a`, so its value at the `puts`
        // is unknown and nothing may be forwarded. The body stops at its first
        // error, so what it writes is a may-definition and the store before it
        // stays: the program still prints `new`.
        let late = codes("tcl8.6");
        assert!(
            !late.contains(&DiagCode::O102),
            "8.6 must not forward a value lassign overwrites: {late:?}",
        );
        assert!(
            !late.contains(&DiagCode::O109),
            "and a write the body may not reach leaves the store before it live: {late:?}",
        );
    }

    /// A call to a command the module cannot see may read a top-level name as
    /// it may read `::x`, and a procedure's local through `upvar 1`, so the
    /// store it can observe is no dead store; a store overwritten before any
    /// such call is still dead.
    #[test]
    fn o109_keeps_a_store_a_call_the_module_cannot_see_may_read() {
        let dead = |src: &str| run_pass(src).iter().any(|o| o.code == DiagCode::O109);
        assert!(!dead("set x 1\nfoo\nset x 2\nputs $x\n"));
        assert!(!dead("set ::x 1\nfoo\nset ::x 2\nputs $::x\n"));
        assert!(!dead("set x 1\nsource other.tcl\nset x 2\nputs $x\n"));
        assert!(!dead(
            "proc p {} {\n set x 1\n source other.tcl\n set x 2\n puts $x\n}\n"
        ));
        assert!(!dead(
            "proc p {} {\n set x 1\n foo\n set x 2\n puts $x\n}\n"
        ));
        assert!(dead("set x 1\nset x 2\nfoo\nputs $x\n"));
        assert!(dead("proc p {} {\n set x 1\n set x 2\n foo\n puts $x\n}\n"));
        assert!(dead(
            "proc foo {} { puts hi }\nset x 1\nfoo\nset x 2\nputs $x\n"
        ));
    }
}
