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

//! CFG construction from structured IR.
//!
//! Flattens structured IR (`If`, `For`, `While`, `Switch`, `Catch`,
//! `Try`) into a graph of basic blocks connected by terminators.
//! The per-construct lowering methods live in [`cfg_lower`].
//!
//! Public API:
//! - [`build_cfg`] — build CFGs for a whole module (top-level + procs).
//! - [`build_cfg_function`] — build a CFG for a single script body.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{Span, TokenType};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::model::ingress::static_context_for;
use tcl_registry::{CommandRegistry, EffectiveRegistrySemantics, Traits};

use crate::cfg::{
    AliasObservations, Block, BlockId, CfgModule, Function, LoopNode, ScriptWrites, Terminator,
};
use crate::command_binding::{ModuleCommandBindings, ResolvedCommandTarget};
use crate::expr_ast::ExprNode;
use crate::interprocedural::is_literal_var_name;
use crate::ir::{CommandBindingSite, CommandTokens, Module, Script, Statement, TryHandler};
use crate::ir_helpers::{CommandWord, ScriptPlace};
use crate::naming::normalise_var_name;
use crate::read_scripts::ReadScripts;
use crate::var_refs::{VarReferenceScanner, VarScanOptions};

use self::global_write_info::GlobalWriteInfo;
use self::rebound::{ReboundEffects, rebound_command};
use self::receiver_calls::{ReceiverCall, ReceiverCalls, UnseenWriters};
use self::stated_commands::StatedFrame;
use self::upvar_info::{CallerFrameReach, ComputedCommand, FrameReach, UpvarInfo};

/// Registry traits by which a command declares that it runs code, or raises a
/// barrier, where it is invoked. A head that reaches such a command through a
/// binding other than its own spelling — an `interp alias`, a `rename`, the
/// registry's unresolved-command handler — runs code the graph never lowers,
/// so it is a call to code the module cannot see
/// ([`CfgBuilder::head_is_unseen`]). The command binding lattice resolves
/// aliases and unresolved-command handlers to terminal registry targets before
/// this set is consulted, so it does not name `unknown` directly.
const CODE_RUNNING_TRAITS: Traits = Traits::EVALUATES_CODE
    .union(Traits::CREATES_BARRIER)
    .union(Traits::CREATES_DYNAMIC_BARRIER);

/// Choose the [`CommandTokens`] for a "frozen" `while`/`for` runtime call.
///
/// The frozen-loop barrier hands the source words (the condition expression
/// text, the body script text) to the runtime `while` / `for` builtin, which
/// re-evaluates the condition and body on each iteration. Each word must be
/// pushed *as written*: a braced `{cond}` / `{body}` word verbatim
/// (substitution suppressed), a `$body` word interpolated. The codegen's
/// [`emit_call`] decides this from `argv_kinds[i] == Str && single_token_word`,
/// so the barrier needs the real per-word kinds.
///
/// `source` is the loop's recorded [`Statement::While::raw_tokens`] — the exact
/// segmenter token metadata. When present (always, for lowered loops) it is
/// used directly; the all-verbatim fallback ([`all_str_tokens`]) only covers
/// synthetically-constructed loops that carry no token metadata, matching the
/// braced-word idiom they are built from. Without this the words are pushed as
/// interpolated literals and the condition's command substitution is evaluated
/// *once* at the call site, freezing the loop (`while {[gets $f line] >= 0}`
/// happens to work, but a bare `while {[string length $x]}` would spin forever).
fn frozen_loop_tokens(cmd: &str, args: &[String], source: Option<&CommandTokens>) -> CommandTokens {
    source.cloned().unwrap_or_else(|| all_str_tokens(cmd, args))
}

/// Return `tokens` with the word at `idx` removed from every per-word vector.
///
/// Used to derive a `dict for`/`map` barrier's tokens from the source
/// `dict for {vars} $d {body}` tokens by dropping the `for`/`map` subcommand
/// word (index 1), so the remaining words line up with the barrier's
/// `::tcl::dict::for {vars} $d {body}` argv.
fn drop_word(tokens: &CommandTokens, idx: usize) -> CommandTokens {
    let mut out = tokens.clone();
    if idx < out.argv.len() {
        out.argv.remove(idx);
    }
    if idx < out.argv_texts.len() {
        out.argv_texts.remove(idx);
    }
    if idx < out.word_exprs.len() {
        out.word_exprs.remove(idx);
    }
    if idx < out.argv_kinds.len() {
        out.argv_kinds.remove(idx);
    }
    if idx < out.single_token_word.len() {
        out.single_token_word.remove(idx);
    }
    if let Some(expand) = out.expand_word.as_mut()
        && idx < expand.len()
    {
        expand.remove(idx);
    }
    debug_assert!(out.words_align_with_argv_text());
    out
}

/// Synthesise [`CommandTokens`] marking every word as a single brace-string
/// token — the verbatim fallback for a frozen loop with no recorded source
/// tokens. See [`frozen_loop_tokens`].
fn all_str_tokens(cmd: &str, args: &[String]) -> CommandTokens {
    let word_count = 1 + args.len();
    let mut argv_texts = Vec::with_capacity(word_count);
    argv_texts.push(cmd.to_owned());
    argv_texts.extend(args.iter().cloned());
    CommandTokens::from_lossy_parts(
        vec![Span::new(0, 0); word_count],
        argv_texts,
        vec![TokenType::Str; word_count],
        vec![true; word_count],
        Vec::new(),
        None,
    )
}

/// Whether a `switch` lowers to a dispatch chain of `StrEq` branches, one
/// per arm, rather than to one opaque statement: only an exact,
/// case-sensitive one with no fall-through arm, whose subject no option scan
/// may read, does — the registry's release and whether the arms are one list
/// word or pattern and body words decide that. Its selection is then the
/// chain's decided branches; the opaque forms' is the selection record.
pub(crate) fn switch_is_flattened(
    stmt: &Statement,
    registry: &CommandRegistry,
    config: &tcl_lexer::LexerConfig,
) -> bool {
    let Statement::Switch {
        mode, nocase, arms, ..
    } = stmt
    else {
        return false;
    };
    *mode == crate::ir::SwitchMode::Exact
        && !*nocase
        && !arms.iter().any(|arm| arm.fallthrough)
        && !cfg_lower::subject_may_scan_as_option(stmt, registry, config)
}

/// Where the registry's release compiles the control command `command` of
/// `args`, the word texts after it, each braced where `tokens` says so
/// ([`tcl_registry::release_compilation::compiles_control`]); compiled
/// everywhere where the release or the command is not modelled.
pub(crate) fn release_compiles_control(
    registry: &CommandRegistry,
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
) -> crate::cfg::CompiledAt {
    let Some(release) =
        tcl_registry::value_transfer::TargetSemantics::of(registry.profile()).release
    else {
        return crate::cfg::CompiledAt::ALWAYS;
    };
    let words: Vec<tcl_registry::release_compilation::CompileWord<'_>> = args
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let braced = tokens.is_some_and(|tokens| {
                tokens.argv_kinds.get(index + 1) == Some(&TokenType::Str)
                    && tokens
                        .single_token_word
                        .get(index + 1)
                        .copied()
                        .unwrap_or(false)
            });
            tcl_registry::release_compilation::CompileWord {
                text,
                literal: !tcl_syntax::naming::word_is_dynamic(text, braced),
            }
        })
        .collect();
    let compiles = |in_procedure| {
        tcl_registry::release_compilation::compiles_control(release, command, &words, in_procedure)
            .unwrap_or(true)
    };
    crate::cfg::CompiledAt {
        in_procedure: compiles(true),
        outside_procedure: compiles(false),
    }
}

/// Whether the registry's release compiles the `switch` `stmt` with its
/// compile procedure ([`tcl_registry::release_compilation::compiles_control`]),
/// where its release and command are known.
pub(crate) fn release_compiles_switch(
    stmt: &Statement,
    registry: &CommandRegistry,
) -> Option<bool> {
    let Statement::Switch {
        raw_args,
        raw_arg_braced,
        command,
        ..
    } = stmt
    else {
        return None;
    };
    let release = tcl_registry::value_transfer::TargetSemantics::of(registry.profile()).release?;
    let words: Vec<tcl_registry::release_compilation::CompileWord<'_>> = raw_args
        .iter()
        .enumerate()
        .map(
            |(index, text)| tcl_registry::release_compilation::CompileWord {
                text,
                literal: !tcl_syntax::naming::word_is_dynamic(
                    text,
                    raw_arg_braced.get(index).copied().unwrap_or(false),
                ),
            },
        )
        .collect();
    tcl_registry::release_compilation::compiles_control(release, command, &words, true)
}

pub(crate) mod called_bodies;
mod cfg_lower;
mod event_handlers;
mod frame_links;
pub mod global_write_info;
mod handed_scripts;
mod inert_text;
pub mod jumps;
mod nested_frame_effects;
mod rebound;
mod receiver_calls;
mod stated_commands;
pub mod upvar_info;

/// Mutable block used during construction, frozen into [`Block`] at the end.
struct MutableBlock {
    name: String,
    statements: Vec<Statement>,
    terminator: Option<Terminator>,
}

/// The variables of this frame a call may write that its words do not state.
#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum UnplacedTarget {
    #[default]
    None,
    /// A dispatch on its own object may reach a method that writes this frame.
    /// The marker for unseen code beside it states its reads.
    Method,
    /// An `upvar` alias the call does not place.
    Alias,
}

#[derive(Default)]
struct ResolvedUpvarEffects {
    defs: Vec<String>,
    /// The [`Self::defs`] of the callees that can reach their `upvar`.
    reached_defs: BTreeSet<String>,
    alias_observations: AliasObservations,
    opaque_arguments: bool,
    /// [`Self::opaque_arguments`] from every cause but an embedded command
    /// whose head is computed (`[$o m]`), which the #2607 proof
    /// ([`crate::unwritten_instance_vars`]) decides by its own rule.
    opaque_except_computed_heads: bool,
    unplaced_target: UnplacedTarget,
    frame_barrier: crate::dynamic_names::DynamicNameBarrier,
    /// Whether [`Self::frame_barrier`]'s `writes` has a cause other than a
    /// callee's caller-frame script that spells the names it writes
    /// ([`UpvarInfo::caller_frame_unspelled_writes`]).
    write_names: WriteNames,
    /// The names passed to a package's command whose registry entry does not
    /// describe them ([`crate::ir::SyntheticMarker::PassedNames`]).
    passed_names: BTreeSet<String>,
}

impl ResolvedUpvarEffects {
    /// Whether a variable no script spells may be written in the caller.
    fn writes_unspelled(&self) -> bool {
        self.write_names == WriteNames::Unspelled || self.opaque_arguments
    }

    /// [`Self::writes_unspelled`] for another reason than a computed head.
    fn unspelled_beside_heads(&self) -> bool {
        self.write_names == WriteNames::Unspelled || self.opaque_except_computed_heads
    }
}

/// Whether a call's caller-frame writes name only variables a script spells
/// ([`ResolvedUpvarEffects::write_names`]).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WriteNames {
    /// Every write is a spelled one (or there is none).
    #[default]
    Spelled,
    /// Some write's name is computed, or comes from code the module cannot
    /// see.
    Unspelled,
}

/// The variable effects a loop or branch condition's `[…]` substitutions
/// contribute to the frame the condition is evaluated in.
#[derive(Default)]
struct ConditionEffects {
    /// Variables the condition's substitutions write.
    defs: Vec<String>,
    /// What the condition reads of [`Self::defs`] ahead of their writes, as
    /// [`EmbeddedSubstExtras::reads`] states it.
    reads: Vec<String>,
    /// An embedded callee runs an unreadable script at the global frame.
    opaque_global: bool,
    /// An embedded command is one the module cannot see.
    unseen: bool,
    /// [`ResolvedUpvarEffects::passed_names`] of the embedded commands.
    passed_names: BTreeSet<String>,
    /// [`CfgBuilder::substituted_links_marker`] of the condition.
    links: Option<Statement>,
}

/// Add each of `names` that `to` does not hold yet.
fn add_names(names: impl IntoIterator<Item = String>, to: &mut Vec<String>) {
    for name in names {
        if !to.contains(&name) {
            to.push(name);
        }
    }
}

/// Add the `skippable` writes to `reads`, and return those that nothing there
/// read before.
fn keep_reads(skippable: Vec<String>, reads: &mut Vec<String>) -> BTreeSet<String> {
    let kept: BTreeSet<String> = skippable
        .into_iter()
        .filter(|name| !reads.contains(name))
        .collect();
    reads.extend(kept.iter().cloned());
    kept
}

/// What a statement's substitutions do only through code they run in another
/// frame.
#[derive(Clone, Default)]
struct Elsewhere {
    /// The names the statement defines for it.
    names: BTreeSet<String>,
    /// It alone makes the substitutions unseen.
    unseen: bool,
    /// Only text a callee evaluates makes the statement unseen
    /// ([`ComputedCommand::InText`]).
    in_text: bool,
}

/// The caller-frame effects a statement's `[…]` substitutions contribute.
#[derive(Default)]
struct EmbeddedSubstExtras {
    /// Variables an embedded substitution writes.
    defs: Vec<String>,
    /// What the statement reads of [`Self::defs`] ahead of their writes: the
    /// names an embedded command reads before it writes (`[incr n]`,
    /// `[append s x]`), and those the statement's words read beside a write
    /// ([`CfgBuilder::read_beside_writes`]).
    reads: Vec<String>,
    /// Reads that keep a store live and are never a read before set: the
    /// array of a computed-key update, and what a builtin reached under
    /// another name observes ([`ReboundEffects::reads`]).
    liveness_reads: Vec<String>,
    /// The names among [`Self::reads`] that are there only because their write
    /// may not happen.
    kept: BTreeSet<String>,
    /// What only code in another frame does.
    elsewhere: Elsewhere,
    /// An embedded callee runs an unreadable script at the global frame.
    opaque_global: bool,
    /// An embedded command is one the module cannot see.
    unseen: bool,
    /// The calls through a variable, where they alone make the substitutions
    /// opaque or unseen; `None` where something else does.
    receivers: Option<Vec<ReceiverCall>>,
    /// Names computed by a builtin reached under another name.
    rebound_barrier: crate::dynamic_names::DynamicNameBarrier,
}

/// What a source-order replay of a statement's substitutions finds.
#[derive(Default)]
struct EmbeddedReplay {
    /// A command is one the module cannot see.
    unseen: std::cell::Cell<bool>,
    /// Something else than code run in another frame makes one so.
    unseen_here: std::cell::Cell<bool>,
    /// Something else than text a callee evaluates makes one so.
    unseen_beside_text: std::cell::Cell<bool>,
    /// One such command is no call of [`Self::receivers`].
    unseen_beside_receivers: std::cell::Cell<bool>,
    /// The calls through a variable, which may hold a widget path.
    receivers: std::cell::RefCell<Vec<ReceiverCall>>,
    /// Whether each command, in evaluation order, reaches another one than
    /// it names.
    superseded: std::cell::RefCell<Vec<bool>>,
    /// The effects of those that do.
    rebound: std::cell::RefCell<ReboundEffects>,
    /// The names of this frame that code run in other frames may touch.
    nested: std::cell::RefCell<NestedNames>,
}

/// The names of this frame that code a statement's substitutions run in other
/// frames may touch, and those a callback among it writes in this one.
#[derive(Default)]
struct NestedNames {
    touched: BTreeSet<String>,
    written_here: BTreeSet<String>,
    /// That code alone makes the substitutions unseen.
    alone_unseen: bool,
    /// Only text a callee evaluates makes them unseen.
    unseen_in_text: bool,
}

impl NestedNames {
    /// Add the names to `defs`, and state what is there only for that code,
    /// where nothing else in the statement `runs_script`.
    fn add_to(&self, defs: &mut Vec<String>, runs_script: bool) -> Elsewhere {
        let mut names = self.touched.clone();
        names.retain(|name| !defs.contains(name));
        defs.extend(names.iter().cloned());
        names.retain(|name| !self.written_here.contains(name));
        Elsewhere {
            names,
            unseen: self.alone_unseen && !runs_script,
            in_text: self.unseen_in_text && !runs_script,
        }
    }
}

impl EmbeddedReplay {
    fn nested(&self) -> NestedNames {
        NestedNames {
            alone_unseen: self.unseen.get() && !self.unseen_here.get(),
            unseen_in_text: self.unseen.get() && !self.unseen_beside_text.get(),
            ..self.nested.take()
        }
    }

    /// The calls through a variable, when each command the module cannot see
    /// is one.
    fn receivers_alone(&self) -> Option<Vec<ReceiverCall>> {
        (!self.unseen_beside_receivers.get()).then(|| self.receivers.take())
    }

    /// The commands of `embedded`, which this replay observed, that run under
    /// the name they are written with, each with whether it is inside a body,
    /// and the effects of the others.
    fn into_effects(
        self,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    ) -> (Vec<(&Vec<CommandWord>, bool)>, Option<ReboundEffects>) {
        let superseded = self.superseded.into_inner();
        let written = embedded
            .all_commands()
            .enumerate()
            .filter(|(index, _)| superseded.get(*index) != Some(&true))
            .map(|(index, words)| (words, embedded.is_in_body(index)))
            .collect();
        let rebound = superseded
            .contains(&true)
            .then(|| self.rebound.into_inner());
        (written, rebound)
    }
}

/// The statements a statement's effects expand to
/// ([`CfgBuilder::upvar_invalidated`]).
struct InvalidatedStatement {
    statements: Vec<Statement>,
    /// [`EmbeddedSubstExtras::kept`].
    kept: BTreeSet<String>,
    /// [`EmbeddedSubstExtras::elsewhere`], without what the call does.
    elsewhere: Elsewhere,
    /// Names computed by a builtin reached under another name.
    rebound_barrier: crate::dynamic_names::DynamicNameBarrier,
    /// The call is marked only for a script its callee hands on
    /// ([`crate::cfg::Function::handed_script_calls`]).
    hands_a_script_on: bool,
}

/// Whether a call-shaped IR statement has one statically literal command
/// head. Computed dispatch already has its own dynamic-command handling; a
/// runtime-selected namespace only adds uncertainty for a literal relative
/// head that could be shadowed there.
pub(crate) fn statement_has_literal_head(stmt: &Statement) -> bool {
    match stmt {
        Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => {
            tokens.as_ref().is_none_or(|tokens| {
                tokens.synthetic.is_none()
                    && tokens
                        .words()
                        .first()
                        .is_none_or(|head| crate::registry_invocation::literal_head(head).is_some())
            })
        }
        _ => false,
    }
}

/// What a call site reads of the module's procedures, one copy for every
/// function built from the module.
#[derive(Debug, Default, Clone)]
struct CalledProcedures {
    /// Map from command name to upvar summary, used to pre-populate
    /// caller-side `defs` on calls to procs that use `upvar`.  Empty
    /// when the builder is constructed without an upvar context
    /// (e.g. for one-off CFGs that don't have a Module to scan).
    upvar_procs: HashMap<String, UpvarInfo>,
    /// Map from command name to parameter list, used by the upvar
    /// wiring to resolve param-based upvar sources (`upvar 1 $param
    /// local`) against the actual call-site argument.
    proc_params: HashMap<String, Vec<String>>,
    /// Map from command name to the outer-scope (global/namespace) variable
    /// names that proc's body writes (see [`global_write_info`]), used to
    /// widen caller-side `defs` at a call site exactly like `upvar_procs` —
    /// so SCCP treats a global/namespace name as overdefined across an
    /// opaque call that writes it, not as an ordinary untouched local.
    global_write_procs: HashMap<String, GlobalWriteInfo>,
    /// Whether any procedure's [`Self::global_write_procs`] summary names
    /// an outer-scope read or write, so a module with none skips the per-statement
    /// scan [`CfgBuilder::record_alias_observed`] makes for them.
    global_observers: bool,
}

impl CalledProcedures {
    fn new(
        upvar_procs: HashMap<String, UpvarInfo>,
        proc_params: HashMap<String, Vec<String>>,
        global_write_procs: HashMap<String, GlobalWriteInfo>,
    ) -> Rc<Self> {
        let global_observers = global_write_procs.values().any(|info| {
            !info.names.is_empty()
                || !info.observed.is_empty()
                || info.observes_computed
                || info.opaque_global_frame
        });
        Rc::new(Self {
            upvar_procs,
            proc_params,
            global_write_procs,
            global_observers,
        })
    }
}

/// The frame a script of a statement runs in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    /// That of the statement.
    Own,
    Global,
}

/// Builder that accumulates blocks and loop metadata for one function.
///
/// The independent flags describe separate lowering policies; grouping them
/// would hide that each can be selected by a different public CFG entry point.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct CfgBuilder<'a> {
    counter: u32,
    blocks: HashMap<String, MutableBlock>,
    /// Block name → [`BlockId`], assigned in block-creation order so the
    /// frozen [`Function`]'s interner reflects that order.
    block_ids: FxHashMap<String, BlockId>,
    loop_nodes: HashMap<String, LoopNode>,
    /// The bodies of the opaque `catch` calls, by span
    /// ([`Function::opaque_catch_bodies`]).
    opaque_catch_bodies: HashMap<Span, Script>,
    inline_loops: bool,
    /// Whether the function being built is a procedure body rather than the
    /// top-level script. Only a procedure has a local variable table, so only
    /// there can a `catch` be inlined (#2207): C compiles a top-level
    /// `catch {set a 1} m o` as a plain `invokeStk`, having nowhere to put the
    /// result variable's slot.
    is_proc_body: bool,
    /// The builder asks what procedures do for their callers
    /// ([`inert_text::settle_summaries`]).
    settles_summaries: bool,
    /// Set when the module's own top level is a procedure body, so
    /// `build_function` treats `::top` as one. See
    /// [`Module::top_level_is_procedure_body`](crate::ir::Module::top_level_is_procedure_body).
    top_level_is_proc_body: bool,
    called: Rc<CalledProcedures>,
    /// The locals of the procedure body being built that a scope alias may
    /// link to another cell ([`global_write_info::linked_locals`]); `None` at
    /// the top level, or when a runtime-selected local name may be any of
    /// them. A callee's outer write of a plain spelling reaches only these.
    linked_locals: Option<std::collections::BTreeSet<String>>,
    /// The links of the procedure body being built, where a script it computes
    /// may run in the global frame ([`Self::may_reach_the_global_frame`]).
    outer_links: global_write_info::OuterLinks,
    /// The names of the function being built that hold only text an expression
    /// can substitute without running anything ([`inert_text`]).
    inert_names: std::collections::HashSet<String>,
    /// Closed module command state used to resolve direct and parsed embedded
    /// spellings to effective user-procedure targets, including alias chains.
    command_bindings: ModuleCommandBindings,
    lowered_scripts: called_bodies::LoweredScripts,
    read_scripts: ReadScripts,
    /// Source-order snapshots for the root currently being lowered. Kept
    /// parallel to the historical module lattice so independent roots do not
    /// contaminate each other's executable entry state.
    source_binding_timeline: Option<crate::command_binding::SourceBindingTimeline>,
    /// Namespace in which direct command heads in this function resolve.
    invocation_namespace: crate::ir::ExecutionNamespace,
    /// Whether registry-declared `TclOO` self/next dispatch must conservatively
    /// invalidate this method's caller frame. Method reachability analysis
    /// owns this decision; user-procedure summaries stay identity-pure.
    oo_dispatch: CallerFrameReach,
    /// Stack of `(break_target, continue_target)` block names for the
    /// enclosing loops (no continue target in the step of a `for` outside every loop), so `break` / `continue` in a body lower to a CFG
    /// edge.  Without this a `while 1 { … break }` exit block is
    /// unreachable and O107 false-fires on the code after the loop.
    loop_stack: Vec<(String, Option<String>)>,
    /// The end blocks of the loops that show no way out
    /// ([`Self::record_endless_loop`]).
    endless_loops: FxHashSet<String>,
    /// `try` body→handler exception edges (analysis builds only).
    exception_edges: Vec<(String, String)>,
    /// The exception edges that run from the block before a flattened body,
    /// with the block of the body's first command
    /// ([`crate::cfg::Function::region_entries`]).
    region_entries: Vec<(String, String, String)>,
    /// The flattened `finally` clauses ([`crate::cfg::Function::finally_exits`]).
    finally_exits: Vec<crate::cfg::FinallyExit>,
    /// The flattened `catch` regions, each as the block before its body, the
    /// block that ends it and the `catch` written as a call
    /// ([`crate::cfg::Function::catch_ends`]).
    catch_ends: Vec<(String, String, Statement)>,
    /// The protected region being lowered in an analysis build — a flattened
    /// `catch` body or a `try` body — whose scripts give each statement a
    /// block of its own, so every point at which the body can fail ends a
    /// block an exception edge leaves from; the region's inner blocks are
    /// collected in [`Self::split_blocks`].
    split_region: Option<SplitRegion>,
    /// The points a throw may leave the region from: the blocks its scripts
    /// end a statement in other than their last.
    split_points: Vec<SplitPoint>,
    /// For each block a split began, the block the statement before it ended
    /// in: a region's first statements are the run from its first block.
    split_parent: FxHashMap<String, String>,
    /// The subset of [`Self::exception_edges`] that resume a `break` /
    /// `continue` after a `finally` clause: `(the clause's last block, jump
    /// target)`. An enclosing `try … finally` reroutes them through its own
    /// clause, as it does the jumps its own body makes.
    finally_jump_edges: Vec<(String, String)>,
    /// The edges control takes only if a statement makes a loop jump that is
    /// not written as one ([`crate::cfg::Function::possible_jumps`]).
    possible_jumps: rustc_hash::FxHashSet<(BlockId, BlockId)>,
    /// Blocks a plain `return` with a value that cannot substitute ends:
    /// they complete with `TCL_RETURN`, which a `try` handler may select.
    plain_return_blocks: FxHashSet<String>,
    /// Blocks that intercept *every* completion reaching them by an exception
    /// edge: a `catch`'s end block, and the end block of a `try` whose
    /// `finally` routes every exit through it. A `try` handler is not one —
    /// it selects only some codes.
    total_interceptors: FxHashSet<String>,
    /// The body block of the `try` whose handler edges are being recorded:
    /// the one block of its body that nothing inside the construct runs
    /// before, so the only one whose completion can be known exactly.
    try_entry: Option<String>,
    /// Blocks one of their `try`'s unconditional handlers catches whole: an
    /// enclosing construct must not route them past that handler.
    handler_caught: FxHashSet<String>,
    /// Last blocks of `finally` clauses that both fall through and resume an
    /// unwinding exit (a `return` or an error) once the clause is done. The
    /// fall-through `Goto` stands only for normal completion, so an enclosing
    /// construct treats such a block as an exit of its own.
    unwinding_tails: FxHashSet<String>,
    /// When `true`, record [`Self::exception_edges`] in `lower_try`.  Off for
    /// codegen builds so the default bytecode is unchanged.
    faithful_exceptions: bool,
    /// Every command must retain ordinary runtime dispatch semantics. This is
    /// the CFG half of `Module::plain_command_dispatch`: command-name traits
    /// must not promote a generic call to a builtin-specific return/loop edge,
    /// because the live command may have been replaced.
    plain_command_dispatch: bool,
    /// The exact registry that lowered the IR this builder consumes.  CFG
    /// variable-write recovery must query this registry rather than rebuilding
    /// a release-only approximation from [`Module::dialect`]: callers may add
    /// pack commands or override command descriptors without changing the
    /// dialect name.
    registry: &'a CommandRegistry,
    /// Release/dialect-specific command control-flow facts, derived from the
    /// same registry profile that lowered the module.  Keeping this on the
    /// builder prevents a Tcl 9 command (for example `throw`) from shaping a
    /// Tcl 8.4 CFG where that spelling can be a user procedure.
    command_classes: CfgCommandClasses,
    /// When `Some`, every block that raises an explicit `error` / `throw`
    /// is recorded here. `lower_try` installs a fresh list around its body
    /// so the on-error edge is sourced from each throw point (at its
    /// throw-time SSA versions) rather than the pre-`try` block — a
    /// body-set var is defined at a later throw.
    throw_blocks: Option<Vec<String>>,
    /// The block where the most recent `lower_script` call's straight-line
    /// control finally terminated, when that script had no normal
    /// fall-through (e.g. a trailing `return` / `error`). `None` when the
    /// script fell through. `lower_try` reads this to source an on-error
    /// edge from a body that terminated without an explicit `error`/`throw`
    /// (a bare `return`).
    last_terminal_block: Option<String>,
    /// Registry-described error contexts for inlined command bodies flattened
    /// into the function currently being built. Drained into
    /// [`crate::cfg::Function`] for source-text-independent error-frame
    /// emission.
    inline_body_error_sites: Vec<crate::cfg::InlineBodyErrorSite>,
    /// Structured command dependencies collected from every recursively
    /// flattened IR script in this function.
    command_binding_sites: Vec<CommandBindingSite>,
    rebound_command_bindings: FxHashSet<Span>,
    diagnostic_call_frames: FxHashMap<Span, crate::cfg::DiagnosticCallFrame>,
    handed_script_calls: FxHashSet<Span>,
    /// [`crate::cfg::Function::own_frame_calls`].
    own_frame_calls: FxHashSet<Span>,
    callee_writes: FxHashMap<Span, BTreeSet<String>>,
    caught_steps: FxHashMap<Span, Vec<crate::cfg::CaughtStep>>,
    /// [`crate::cfg::Function::opaque_scripts`].
    opaque_scripts: FxHashMap<Span, ScriptWrites>,
    /// [`crate::cfg::Function::spelled_scripts`].
    spelled_scripts: FxHashSet<Span>,
    /// [`crate::cfg::Function::built_elsewhere`].
    built_elsewhere: FxHashSet<Span>,
    /// [`crate::cfg::Function::opaque_scripts_inside`].
    opaque_scripts_inside: FxHashMap<Span, BTreeSet<String>>,
    /// [`crate::cfg::Function::arm_unbinds`].
    arm_unbinds: FxHashMap<Span, BTreeSet<String>>,
    /// [`crate::cfg::Function::script_words`].
    script_words: FxHashMap<Span, Vec<crate::ir_helpers::WordStep>>,
    /// [`crate::cfg::Function::body_script_words`].
    body_script_words: FxHashSet<Span>,
    /// [`crate::cfg::Function::kept_reads`].
    kept_reads: FxHashMap<Span, BTreeSet<String>>,
    /// [`crate::cfg::Function::elsewhere_writes`].
    elsewhere_writes: FxHashMap<Span, BTreeSet<String>>,
    /// [`crate::cfg::Function::elsewhere_unseen`].
    elsewhere_unseen: FxHashSet<Span>,
    /// The statements and conditions marked as running code the module cannot
    /// see only for text a callee evaluates.
    unseen_in_text: FxHashSet<Span>,
    /// The function being built has a computed word that may be the name of a
    /// variable.
    guesses_names: std::cell::Cell<bool>,
    /// [`crate::cfg::Function::computed_binders`].
    computed_binders: FxHashMap<Span, crate::dynamic_names::DynamicNameBarrier>,
    /// User-procedure dependencies retained by executable IR inlining.
    procedure_binding_requirements: Vec<tcl_runtime_api::ProcedureBindingIdentity>,
    /// Block name to exact owning structured Tcl command for synthetic runtime
    /// revalidation boundaries.
    command_boundary_sites: HashMap<String, CommandBindingSite>,
    condition_owners: HashMap<Span, crate::cfg::ConditionOwner>,
    /// Entry block to continuation block for an explicitly delimited inline
    /// structured-command region.
    command_boundary_continuations: HashMap<String, String>,
    /// Head dispatch block to join block for a branch-lowered `if`/`switch`.
    branch_command_joins: HashMap<String, String>,
    /// The script bodies structured commands evaluate.
    body_scripts: Vec<crate::cfg::BodyScript>,
    /// Caller-frame injection the function currently being built is subject
    /// to: the union of every called procedure's
    /// [`UpvarInfo::caller_frame_barrier`].  Drained into
    /// [`crate::cfg::Function::caller_frame_barrier`], which
    /// [`crate::dynamic_names::dynamic_name_barrier`] folds into the
    /// function's blindness lattice.
    caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier,
    /// [`Self::caller_frame_barrier`] without the writes an embedded
    /// computed-head command (`[$o m]`) alone raises — see
    /// [`crate::cfg::Function::caller_frame_barrier_except_computed_heads`].
    caller_frame_barrier_except_computed_heads: crate::dynamic_names::DynamicNameBarrier,
    /// [`crate::cfg::Function::callee_names`].
    callee_names: crate::cfg::CalleeNames,
    /// [`crate::cfg::Function::caller_frame_barrier_blocks`], by name.
    caller_frame_barrier_blocks: Option<BTreeSet<String>>,
    /// The commands read since the last [`Self::placing_barrier`] raised a
    /// write or a destroy.
    barrier_unplaced: bool,
    /// Caller-frame names a callee may touch through an `upvar` alias or
    /// `uplevel` write — see [`CfgBuilder::record_alias_observed`].  Drained
    /// into [`crate::cfg::Function::alias_observations`].
    alias_observations: AliasObservations,
    /// The calls through a variable that alone make their statement unseen
    /// ([`receiver_calls`]).
    receiver_calls: ReceiverCalls,
    /// What may write a global variable out of the top level's sight; `None`
    /// where anything may, or where no module was given.
    unseen_writers: Option<UnseenWriters>,
    /// Whether the body is a procedure's, whose unlinked variables are its own;
    /// a method's may be the object's and a `namespace eval` body's are the
    /// namespace's.
    owns_locals: bool,
    /// Current `lower_script` recursion depth, bounded by [`MAX_LOWER_DEPTH`]
    /// so deeply-nested bodies cannot overflow the stack.
    depth: u32,
    /// The document's lexer configuration.  The embedded-substitution scans
    /// below (`command_heads_in_text`, `upvar_defs_from_text`,
    /// `global_write_defs_from_text`, `builtin_write_defs_from_text`) re-lex
    /// an IR statement's own argument text to find its `[…]` tokens and split
    /// each one into words, so they must read it under the grammar the
    /// document was lexed with — under `f5-irules` `}{` separates two words,
    /// under Jim `$(…)` is one, under 8.4 `{*}` is literal — or the head they
    /// credit is not the head that runs. Defaults to
    /// `LexerConfig::default()`; the pipeline threads the document's config
    /// through [`build_cfg_with_config`] and friends.
    config: tcl_lexer::LexerConfig,
}

/// Maximum nesting depth for the recursive `lower_script` descent.
/// `lower_script` ↔ `lower_if`/`lower_for`/`lower_while`/`lower_foreach`/
/// `lower_switch`/`lower_try` are mutually recursive with one Rust frame
/// per nesting level; deeply-nested (generated / minified) bodies would
/// otherwise overflow the stack — an uncatchable SIGABRT that takes down
/// the LSP worker or the `tcl` CLI. At the cap we stop descending and
/// treat the over-deep script as a non-fall-through tail, yielding a
/// truncated-but-valid CFG instead of a crash. No real source nests
/// anywhere near this.
///
/// Shares [`crate::depth_guard::MAX_SOURCE_NEST_DEPTH`] with the lowering
/// and analyser body walks — one budget, derived from a measured per-level
/// stack cost, rather than three copies of a hand-picked 256.
///
/// Through the normal pipeline this cap is **unreachable**: `lowering`'s
/// copy of the same number already bounds the IR handed here, so a
/// `Module` built from source cannot nest deeper than the cap in the first
/// place. It matters for a host that builds a `Module` some other way, and
/// its 8,288 bytes a level is what the budget must still afford for that
/// caller — the same defence-in-depth role the optimiser and codegen walks
/// play over the same IR.
const MAX_LOWER_DEPTH: tcl_core_types::RecursionLimit = crate::depth_guard::MAX_SOURCE_NEST_DEPTH;

impl<'a> CfgBuilder<'a> {
    fn with_source_binding_timeline(
        mut self,
        timeline: crate::command_binding::SourceBindingTimeline,
    ) -> Self {
        self.source_binding_timeline = Some(timeline);
        self
    }

    fn new(inline_loops: bool, registry: &'a CommandRegistry) -> Self {
        Self::new_with_upvars(
            inline_loops,
            Rc::default(),
            ModuleCommandBindings::default(),
            registry,
        )
    }

    fn new_with_upvars(
        inline_loops: bool,
        called: Rc<CalledProcedures>,
        command_bindings: ModuleCommandBindings,
        registry: &'a CommandRegistry,
    ) -> Self {
        let command_classes = CfgCommandClasses::from_registry(registry);
        Self::new_with_upvars_and_classes(
            inline_loops,
            called,
            command_bindings,
            registry,
            command_classes,
        )
    }

    fn new_with_upvars_and_classes(
        inline_loops: bool,
        called: Rc<CalledProcedures>,
        command_bindings: ModuleCommandBindings,
        registry: &'a CommandRegistry,
        command_classes: CfgCommandClasses,
    ) -> Self {
        Self {
            counter: 0,
            blocks: HashMap::new(),
            block_ids: FxHashMap::default(),
            loop_nodes: HashMap::new(),
            opaque_catch_bodies: HashMap::new(),
            inline_loops,
            is_proc_body: false,
            settles_summaries: false,
            top_level_is_proc_body: false,
            called,
            linked_locals: None,
            outer_links: global_write_info::OuterLinks::default(),
            inert_names: std::collections::HashSet::new(),
            command_bindings,
            lowered_scripts: called_bodies::LoweredScripts::default(),
            read_scripts: ReadScripts::default(),
            source_binding_timeline: None,
            invocation_namespace: crate::ir::ExecutionNamespace::exact("::"),
            oo_dispatch: CallerFrameReach::None,
            loop_stack: Vec::new(),
            endless_loops: FxHashSet::default(),
            exception_edges: Vec::new(),
            region_entries: Vec::new(),
            finally_exits: Vec::new(),
            catch_ends: Vec::new(),
            split_region: None,
            split_points: Vec::new(),
            split_parent: FxHashMap::default(),
            finally_jump_edges: Vec::new(),
            possible_jumps: rustc_hash::FxHashSet::default(),
            plain_return_blocks: FxHashSet::default(),
            total_interceptors: FxHashSet::default(),
            try_entry: None,
            handler_caught: FxHashSet::default(),
            unwinding_tails: FxHashSet::default(),
            faithful_exceptions: false,
            plain_command_dispatch: false,
            registry,
            command_classes,
            throw_blocks: None,
            last_terminal_block: None,
            inline_body_error_sites: Vec::new(),
            command_binding_sites: Vec::new(),
            rebound_command_bindings: FxHashSet::default(),
            diagnostic_call_frames: FxHashMap::default(),
            handed_script_calls: FxHashSet::default(),
            own_frame_calls: FxHashSet::default(),
            callee_writes: FxHashMap::default(),
            caught_steps: FxHashMap::default(),
            opaque_scripts: FxHashMap::default(),
            spelled_scripts: FxHashSet::default(),
            built_elsewhere: FxHashSet::default(),
            opaque_scripts_inside: FxHashMap::default(),
            arm_unbinds: FxHashMap::default(),
            script_words: FxHashMap::default(),
            body_script_words: FxHashSet::default(),
            kept_reads: FxHashMap::default(),
            elsewhere_writes: FxHashMap::default(),
            elsewhere_unseen: FxHashSet::default(),
            unseen_in_text: FxHashSet::default(),
            guesses_names: std::cell::Cell::new(false),
            computed_binders: FxHashMap::default(),
            procedure_binding_requirements: Vec::new(),
            command_boundary_sites: HashMap::new(),
            condition_owners: HashMap::new(),
            command_boundary_continuations: HashMap::new(),
            branch_command_joins: HashMap::new(),
            body_scripts: Vec::new(),
            caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier::default(),
            caller_frame_barrier_except_computed_heads:
                crate::dynamic_names::DynamicNameBarrier::default(),
            callee_names: crate::cfg::CalleeNames::default(),
            caller_frame_barrier_blocks: Some(BTreeSet::new()),
            barrier_unplaced: false,
            alias_observations: AliasObservations::default(),
            receiver_calls: ReceiverCalls::default(),
            unseen_writers: None,
            owns_locals: false,
            depth: 0,
            // dialect-drift-ok: the builder's own default; the pipeline
            // replaces it via `with_lexer_config` from the unit's config.
            config: tcl_lexer::LexerConfig::default(),
        }
    }

    /// Enable `try` exception-edge recording (analysis builds).
    fn with_faithful_exceptions(mut self) -> Self {
        self.faithful_exceptions = true;
        self
    }

    /// Read every embedded `[…]` substitution under the document's own
    /// grammar (see [`Self::config`]).
    fn with_lexer_config(mut self, config: tcl_lexer::LexerConfig) -> Self {
        self.config = config;
        self
    }

    /// Bind every command-sensitive CFG decision to one resolved command
    /// surface and dispatch mode. Single-function consumers cannot recover
    /// either fact from a detached [`Script`], so their public entry points
    /// require them and funnel through this seam.
    fn with_command_surface(mut self, plain_command_dispatch: bool) -> Self {
        self.plain_command_dispatch = plain_command_dispatch;
        self
    }

    fn with_invocation_namespace(mut self, namespace: crate::ir::ExecutionNamespace) -> Self {
        self.invocation_namespace = namespace;
        self
    }

    fn with_lowered_scripts(mut self, lowered: called_bodies::LoweredScripts) -> Self {
        self.lowered_scripts = lowered;
        self
    }

    fn with_read_scripts(mut self, read: ReadScripts) -> Self {
        self.read_scripts = read;
        self
    }

    const fn with_oo_dispatch(mut self, reach: CallerFrameReach) -> Self {
        self.oo_dispatch = reach;
        self
    }

    /// Registry-owned variable writes projected in the function's actual
    /// command-resolution context. A receiver-selected relative head may be
    /// shadowed by an arbitrary object-local command and therefore widens the
    /// whole variable frame.
    fn variable_write_projection(&self, stmt: &Statement) -> tcl_registry::VariableWriteProjection {
        let (Statement::Call { command: head, .. } | Statement::Barrier { command: head, .. }) =
            stmt
        else {
            return tcl_registry::VariableWriteProjection::default();
        };
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            if !statement_has_literal_head(stmt) {
                return tcl_registry::VariableWriteProjection::default();
            }
            return tcl_registry::VariableWriteProjection {
                opaque_variable_frame: true,
                ..tcl_registry::VariableWriteProjection::default()
            };
        };
        self.bindings_before_call(stmt.span())
            .variable_write_projection(stmt, self.registry, namespace)
    }

    /// Resolve the caller-frame effects of every retained user procedure a
    /// direct source invocation may reach. Command identity and alias-prefix
    /// composition come exclusively from [`ModuleCommandBindings`].
    fn direct_upvar_effects(&self, stmt: &Statement) -> ResolvedUpvarEffects {
        let mut combined = ResolvedUpvarEffects::default();
        let (Statement::Call { command: head, .. } | Statement::Barrier { command: head, .. }) =
            stmt
        else {
            return combined;
        };
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            if !statement_has_literal_head(stmt) {
                return combined;
            }
            combined.unplaced_target = UnplacedTarget::Alias;
            combined.opaque_arguments = true;
            combined.opaque_except_computed_heads = true;
            combined.frame_barrier = crate::dynamic_names::DynamicNameBarrier::OPAQUE_SCRIPT;
            combined.write_names = WriteNames::Unspelled;
            return combined;
        };
        self.command_bindings
            .for_each_resolved_invocation(stmt, namespace, |target, words| {
                self.extend_upvar_effects(
                    &mut combined,
                    &target.command,
                    target.registry_backed,
                    words,
                );
            });
        combined
    }

    /// The command bindings in force where the call at `span` dispatches: the
    /// source-order state the timeline recorded before it, or the module's
    /// closed state where the timeline holds none.
    fn bindings_before_call(&self, span: Span) -> &ModuleCommandBindings {
        self.source_binding_timeline
            .as_ref()
            .and_then(|timeline| timeline.before_direct_call(span))
            .unwrap_or(&self.command_bindings)
    }

    /// Walk a statement's substitutions under the bindings in force when each
    /// one dispatches: a preceding `[rename …]` can change the command a later
    /// substitution reaches.
    fn replay_substitutions(
        &self,
        span: Span,
        walk: impl FnOnce(
            crate::ir_helpers::EmbeddedHeadResolver<'_>,
            crate::ir_helpers::EmbeddedCommandObserver<'_>,
        ) -> crate::ir_helpers::EvaluatedCommandSubstitutions,
    ) -> (
        crate::ir_helpers::EvaluatedCommandSubstitutions,
        EmbeddedReplay,
    ) {
        let bindings = self
            .source_binding_timeline
            .as_ref()
            .and_then(|timeline| timeline.before_substitutions(span))
            .cloned()
            .unwrap_or_else(|| self.command_bindings.clone());
        let state = std::cell::RefCell::new(bindings);
        let replay = EmbeddedReplay::default();
        let embedded = walk(
            &|head: &str| {
                state
                    .borrow()
                    .resolved_embedded_head(head, &self.invocation_namespace)
            },
            &|words: &[CommandWord], reach: crate::ir_helpers::CommandReach| {
                self.observe_in_source_order(&state, &replay, words, reach);
            },
        );
        (embedded, replay)
    }

    /// The effects of the builtins a direct call reaches under another name.
    fn direct_rebound_effects(&self, stmt: &Statement) -> Option<ReboundEffects> {
        let words = crate::ir_helpers::statement_command_words(stmt)?;
        let written = words.first()?.literal()?;
        let bindings = self.bindings_before_call(stmt.span());
        let command = rebound_command(bindings, &self.invocation_namespace, &words, written)?;
        let mut effects = ReboundEffects::default();
        effects.add(
            &command,
            false,
            crate::dynamic_names::Commands {
                registry: self.registry,
                declared: &self.command_bindings.declared_frame_effects(),
                global_frame: !self.is_proc_body,
                links: None,
                spelled_scripts: false,
            },
            self.config,
        );
        if let Statement::Call {
            canonical_command, ..
        }
        | Statement::Barrier {
            canonical_command, ..
        } = stmt
        {
            // Lowering has read the scripts of the command it resolved.
            let lowered = canonical_command.as_deref().unwrap_or(written);
            effects.runs_script &=
                rebound_command(bindings, &self.invocation_namespace, &words, lowered).is_some();
        }
        if let Statement::Call { defs, .. } = stmt {
            // Lowering's own targets, where the builtin does not write them.
            effects.observe_unless_written(defs);
        }
        effects.observe_own_operands(&words, self.registry);
        Some(effects)
    }

    /// One step of a source-order replay over the commands a statement's
    /// substitutions run: whether `words` reaches code the module cannot see
    /// under the bindings in `state`, the effects it has there, then
    /// the binding transition the command makes, which the next command is
    /// resolved after.
    fn observe_in_source_order(
        &self,
        state: &std::cell::RefCell<ModuleCommandBindings>,
        replay: &EmbeddedReplay,
        words: &[CommandWord],
        reach: crate::ir_helpers::CommandReach,
    ) {
        let head = words.first().and_then(CommandWord::literal);
        let unsettled = reach.in_body
            && head.is_some_and(|head| {
                let arguments: Vec<&str> = words[1..]
                    .iter()
                    .map(|word| word.literal().unwrap_or_default())
                    .collect();
                self.head_is_unseen(&state.borrow(), head, &arguments, ComputedCommand::Runs)
            });
        let rebound = head.and_then(|head| {
            rebound_command(&state.borrow(), &self.invocation_namespace, words, head)
        });
        replay
            .superseded
            .borrow_mut()
            .push(unsettled || rebound.is_some());
        if unsettled {
            // A write that is only possible would hide a read before set.
            replay.unseen.set(true);
            replay.unseen_here.set(true);
            replay.unseen_beside_text.set(true);
        } else if let Some(command) = rebound {
            replay.rebound.borrow_mut().add(
                &command,
                reach.may_skip,
                crate::dynamic_names::Commands {
                    registry: self.registry,
                    declared: &self.command_bindings.declared_frame_effects(),
                    global_frame: !self.is_proc_body,
                    links: None,
                    spelled_scripts: false,
                },
                self.config,
            );
        }
        if !(replay.unseen_beside_receivers.get()
            && replay.unseen_here.get()
            && replay.unseen_beside_text.get())
            && self.command_bindings.holds_a_command_table()
        {
            let nested = self.nested_frame_effects(words);
            let mut names = replay.nested.borrow_mut();
            names.touched.extend(nested.names);
            names.written_here.extend(nested.written_here);
            drop(names);
            let reaches = |least| self.command_reaches_unseen(&state.borrow(), words, least, 0);
            let unseen_here = reaches(ComputedCommand::InText);
            if nested.unseen || unseen_here {
                replay.unseen.set(true);
                if nested.unseen || reaches(ComputedCommand::Handed) {
                    replay.unseen_beside_text.set(true);
                }
                replay
                    .unseen_here
                    .set(replay.unseen_here.get() || unseen_here);
                match ReceiverCall::of(words, self.config) {
                    Some(call) if !nested.unseen => replay.receivers.borrow_mut().push(call),
                    _ => replay.unseen_beside_receivers.set(true),
                }
            }
        }
        state.borrow_mut().advance_source_order_for_command(
            words,
            reach.may_skip,
            self.registry,
            &self.invocation_namespace,
        );
    }

    /// Fold one binding-resolved terminal user procedure into a caller-frame
    /// effect set. Both direct statements and parsed embedded commands enter
    /// here, so their parameter projection and barrier semantics cannot drift.
    fn extend_upvar_effects(
        &self,
        combined: &mut ResolvedUpvarEffects,
        command: &str,
        registry_backed: bool,
        words: tcl_registry::InvocationWords<'_>,
    ) {
        if registry_backed {
            self.extend_alias_observers(combined, words);
            self.extend_passed_names(combined, words);
            // TclOO self/next dispatch has no statically named method target.
            // The method-barrier pass enables this capability only for a
            // method whose reachable dispatch surface can mutate its caller.
            // A `next` chain runs its method at this body's own level, so that
            // method's caller-frame effects bypass this frame (#2607).
            let is_oo_dispatch = self.dispatches_on_own_object(command);
            if self.oo_dispatch == CallerFrameReach::Reaches && is_oo_dispatch {
                combined.unplaced_target = combined.unplaced_target.max(UnplacedTarget::Method);
                combined.write_names = WriteNames::Unspelled;
                combined.frame_barrier =
                    combined
                        .frame_barrier
                        .union(crate::dynamic_names::DynamicNameBarrier {
                            writes: true,
                            destroys: false,
                            reads: false,
                        });
            }
            return;
        }
        if !self.called.proc_params.contains_key(command) {
            // The binding owner can recover callable procedure bodies that
            // are absent from Module::procedures. Until summaries carry body
            // generation identities, never treat such a terminal target as
            // an effect-free retained procedure.
            combined.unplaced_target = UnplacedTarget::Alias;
            combined.opaque_arguments = true;
            combined.opaque_except_computed_heads = true;
            combined.frame_barrier = combined
                .frame_barrier
                .union(crate::dynamic_names::DynamicNameBarrier::OPAQUE_SCRIPT);
            combined.write_names = WriteNames::Unspelled;
            return;
        }
        let Some(info) = self.called.upvar_procs.get(command) else {
            return;
        };
        let params: &[String] = self
            .called
            .proc_params
            .get(command)
            .map_or(&[][..], Vec::as_slice);
        let effects = info.caller_side_effects(words.arguments(), params, self.config.escapes);
        combined.opaque_arguments |= effects.opaque;
        combined.opaque_except_computed_heads |= effects.opaque;
        if info.has_unresolvable_caller_target {
            combined.unplaced_target = UnplacedTarget::Alias;
        }
        combined.frame_barrier = combined.frame_barrier.union(info.caller_frame_barrier());
        if info.caller_frame_unspelled_writes() {
            combined.write_names = WriteNames::Unspelled;
        }
        if info.first_exit != upvar_info::FirstExit::BeforeWrites {
            combined.reached_defs.extend(effects.defs.iter().cloned());
        }
        for name in effects.defs {
            if !combined.defs.contains(&name) {
                combined.defs.push(name);
            }
        }
    }

    /// Record the plain names `words` passes to a command whose registry entry
    /// does not describe them, and for a computed word the names it may be.
    /// A build for reports leaves those out ([`Function::rewrites_read_otherwise`]).
    fn extend_passed_names(
        &self,
        combined: &mut ResolvedUpvarEffects,
        words: tcl_registry::InvocationWords<'_>,
    ) {
        let own = self.registry.own_surface_query();
        let resolution = self.registry.resolve_structured_invocation(words, own);
        let operands = if let Some(invocation) = resolution.resolved() {
            invocation.undescribed_operands()
        } else {
            self.operands_described_for_another_release(words)
        };
        for index in operands {
            let Some(word) = words.arguments().literal_at(index) else {
                let names = self.command_bindings.variables_spelled_as_data();
                if self.command_bindings.serves_reports() {
                    self.guesses_names
                        .set(self.guesses_names.get() || !names.is_empty());
                } else {
                    combined.passed_names.extend(names.iter().cloned());
                }
                continue;
            };
            let base = word
                .strip_suffix(')')
                .and_then(|word| word.split_once('('))
                .map_or(word, |(base, _)| base);
            if is_literal_var_name(base) {
                combined
                    .passed_names
                    .insert(crate::naming::element_var_name(word).to_owned());
            }
        }
    }

    /// The operands that may name a variable where `words` calls a package's
    /// command whose entry covers other releases only: an older version of the
    /// package may define it here, and nothing else reads its entry.
    fn operands_described_for_another_release(
        &self,
        words: tcl_registry::InvocationWords<'_>,
    ) -> Vec<usize> {
        let from_a_package = (words.head_literal())
            .and_then(|head| self.registry.get(head))
            .is_some_and(|spec| spec.owning_package().is_some());
        let resolution = self.registry.resolve_structured_invocation(words, None);
        let Some(invocation) = resolution.resolved().filter(|_| from_a_package) else {
            return Vec::new();
        };
        let roles = invocation.arg_roles().unwrap_or_default();
        let named = roles
            .into_iter()
            .filter(|(_, role)| {
                matches!(
                    role,
                    tcl_registry::ArgRole::VarWrite | tcl_registry::ArgRole::VarRead
                )
            })
            .map(|(index, _)| index);
        let mut operands = invocation.undescribed_operands();
        operands.extend(named);
        operands
    }

    /// Observe aliases from the same effective invocation used to project
    /// a procedure's frame effects. The typed transition records the names
    /// of the exact pairs and keeps a computed pair opaque.
    fn extend_alias_observers(
        &self,
        combined: &mut ResolvedUpvarEffects,
        words: tcl_registry::InvocationWords<'_>,
    ) {
        let Some(invocation) = self
            .registry
            .resolve_structured_invocation(words, self.registry.own_surface_query())
            .resolved()
        else {
            return;
        };
        if !invocation.creates_scope_alias() {
            return;
        }
        let transitions = invocation.state_transitions();
        crate::var_observability::for_each_alias_name(&transitions, self.registry, |name, _| {
            let name = normalise_var_name(name);
            if !name.is_empty() {
                combined.alias_observations.names.insert(name.to_owned());
            }
        });
        combined.alias_observations.has_opaque_scope_alias |=
            words.arguments().exact_argv_len().is_none()
                || transitions.widens(tcl_registry::StateTransitionDomain::VariableCells);
    }

    /// Record what `effects` may read of this function's locals. A computed
    /// head in a statement and a dispatch on the own object are left to the
    /// unseen-code rule, which the optimiser applies per site
    /// ([`crate::optimiser::store_observers::StoreObservers`]).
    fn record_local_alias_observers(&mut self, effects: &ResolvedUpvarEffects) {
        self.alias_observations
            .names
            .extend(effects.alias_observations.names.iter().cloned());
        self.alias_observations
            .names
            .extend(effects.defs.iter().cloned());
        self.alias_observations.has_opaque_scope_alias |=
            effects.alias_observations.has_opaque_scope_alias
                || effects.opaque_except_computed_heads
                || effects.unplaced_target == UnplacedTarget::Alias;
    }

    /// Record the locals that the scripts `called` run in this frame hand to a
    /// callee: the body of a command kept whole, and the command a prefix
    /// names, are in no statement of the function
    /// ([`called_bodies::with_called_bodies`]).
    fn observe_called_scripts(&mut self, called: &[Statement]) {
        for stmt in called {
            if matches!(stmt, Statement::UpFrame { .. }) {
                continue;
            }
            self.alias_observations.has_opaque_scope_alias |=
                matches!(stmt, Statement::Call { .. } | Statement::Barrier { .. })
                    && !statement_has_literal_head(stmt);
            let direct = self.direct_upvar_effects(stmt);
            self.record_local_alias_observers(&direct);
            let embedded = self.substitutions_of(stmt);
            let embedded = self.upvar_effects_from_commands(embedded.all_commands());
            self.record_local_alias_observers(&embedded);
            self.alias_observations.has_opaque_scope_alias |= embedded.opaque_arguments;
            // `lsort -command cmp` where `cmp` runs `uplevel 1 {set k $n}`.
            let reads = direct.frame_barrier.reads || embedded.frame_barrier.reads;
            self.caller_frame_barrier.reads |= reads;
            self.caller_frame_barrier_except_computed_heads.reads |= reads;
            for body in crate::ir_helpers::nested_bodies(stmt) {
                self.observe_called_scripts(&body.statements);
            }
        }
    }

    fn diagnostic_call_frame(&self, stmt: &Statement) -> Option<crate::cfg::DiagnosticCallFrame> {
        use crate::cfg::DiagnosticCallFrame;
        use crate::realm::{HeadSpelling, HeadVerdict};

        let Statement::Call {
            command, tokens, ..
        } = stmt
        else {
            return None;
        };
        if !statement_has_literal_head(stmt)
            || tokens
                .as_ref()
                .is_some_and(|tokens| tokens.synthetic.is_some())
        {
            return None;
        }
        let bindings = self.bindings_before_call(stmt.span());
        // Lowering can retain a readable procedure whose computed definer the
        // binding analysis cannot establish. Its call can reach this frame.
        if let Some(namespace) = self.invocation_namespace.for_head(command)
            && bindings.may_dispatch_unresolved(command, namespace)
            && crate::naming::bareword_resolution_candidates(namespace, command)
                .iter()
                .any(|candidate| self.called.proc_params.contains_key(candidate))
            && matches!(
                bindings.resolve_head(
                    HeadSpelling::Literal(command),
                    &self.invocation_namespace,
                    self.registry
                ),
                HeadVerdict::Rebound {
                    resolvable: false,
                    ..
                }
            )
        {
            return Some(DiagnosticCallFrame::Caller);
        }
        self.direct_global_effects(stmt)
            .is_some_and(|summary| summary.opaque_global_frame)
            .then_some(DiagnosticCallFrame::Global)
    }

    /// Whether the text of the procedure that `stmt` calls, and that of the
    /// call, show it to write no variable of another frame
    /// ([`stated_commands`]).
    fn stays_in_its_frame(&self, stmt: &Statement) -> bool {
        let Statement::Call {
            command, tokens, ..
        } = stmt
        else {
            return false;
        };
        let stated = self
            .direct_global_effects(stmt)
            .map_or(StatedFrame::No, |summary| summary.stated);
        if stated == StatedFrame::No || !statement_has_literal_head(stmt) {
            return false;
        }
        let Some(namespace) = self.invocation_namespace.for_head(command) else {
            return false;
        };
        let targets = self
            .bindings_before_call(stmt.span())
            .targets(command, namespace);
        let is_the_procedure = |target: &ResolvedCommandTarget| {
            !target.registry_backed
                && target.prepended.is_empty()
                && qualified_lookup_keys(&target.command).contains(command)
        };
        if targets.is_empty() || !targets.iter().all(is_the_procedure) {
            return false;
        }
        if stated == StatedFrame::Own {
            return true;
        }
        let (Some(tokens), Some(params)) = (tokens, self.called.proc_params.get(command)) else {
            return false;
        };
        let words: Option<Vec<&str>> = tokens
            .word_exprs
            .iter()
            .skip(params.len())
            .map(|word| crate::registry_invocation::invocation_word(word).literal())
            .collect();
        words.is_some_and(|words| {
            stated_commands::arguments_stay(&words, self.registry, &self.command_bindings, "::")
        })
    }

    /// Augment a statement's effective `defs` with caller-side
    /// variable names that any callee proc will modify via `upvar`.
    /// Returns a list of statements — the original (possibly with
    /// merged `defs` for the direct-call form) plus, ahead of it, the
    /// statement's word effects ([`Statement::word_effects`]) when the
    /// embedded-substitution form contributes defs that can't be merged
    /// into the host statement (e.g. an `AssignValue` whose `value` text
    /// contains `[upvar_proc arg]`).
    ///
    /// Direct-call form: resolves the statement through the module command
    /// state, then maps the effective user-procedure target and its
    /// alias-prepended structured arguments through `UpvarInfo` into the
    /// call's own `defs`.
    ///
    /// Embedded-substitution form: scans the call's args / the
    /// `AssignValue`'s value text for `[command_substitution]`
    /// tokens whose head is a known upvar proc; merges those defs
    /// into the host Call when possible, or puts the statement's word
    /// effects, paired with it, ahead of a non-Call host.
    ///
    /// The same two forms also widen `defs` with `global_write_procs`
    /// (a callee that writes an outer-scope name via `global`/`variable`/
    /// `upvar #0`, see [`global_write_info`]) — a global name doesn't
    /// depend on call-site arguments, so no params-based mapping is
    /// needed, just the literal name list.
    fn apply_upvar_invalidation(&mut self, stmt: Statement) -> Vec<Statement> {
        let stays = self.stays_in_its_frame(&stmt);
        if stays {
            self.own_frame_calls.insert(stmt.span());
        } else if let Some(frame) = self.diagnostic_call_frame(&stmt) {
            self.diagnostic_call_frames.insert(stmt.span(), frame);
        }
        let embedded = self.substitutions_of(&stmt);
        let direct_effects = self.direct_upvar_effects(&stmt);
        let embedded_effects = self.upvar_effects_from_commands(embedded.all_commands());
        let unlocated = self.evaluates_unlocated_script(&stmt);
        let unspelled = (
            self.callee_names.unspelled_writes,
            self.receiver_calls.unspelled_writes_beside,
        );
        self.record_caller_frame_barrier(
            stmt.span(),
            &direct_effects,
            &embedded_effects,
            embedded.opaque || unlocated,
        );
        self.record_opaque_scripts_of(&stmt, embedded.opaque, unlocated);
        let own = crate::ir_helpers::statement_command_words(&stmt);
        let set_again = self
            .record_writes_through_links(own.iter().chain(embedded.all_commands()), stmt.span());
        self.record_written_out_global_script(&stmt);
        self.record_built_scripts_elsewhere(&stmt, &embedded);
        if stays {
            self.callee_names.unspelled_writes = unspelled.0 || embedded_effects.writes_unspelled();
            self.receiver_calls.unspelled_writes_beside =
                unspelled.1 || embedded_effects.unspelled_beside_heads();
        }
        self.record_alias_observed(&stmt, &embedded, &direct_effects, &embedded_effects);
        // A word that certainly fails keeps the call from running (#3470).
        let runs = !embedded.commands.iter().any(|words| {
            words.split_first().is_some_and(|(head, args)| {
                let args: Vec<_> = args
                    .iter()
                    .map(crate::ir_helpers::CommandWord::invocation_word)
                    .collect();
                head.literal()
                    .and_then(|head| self.exact_completion(head, &args))
                    .is_some_and(|code| code != tcl_registry::completion::CompletionCode::Ok)
            })
        });
        let mut reached: BTreeSet<String> = embedded_effects
            .reached_defs
            .union(&embedded_effects.passed_names)
            .cloned()
            .collect();
        let global = self.global_effects_from_commands(&embedded.commands).names;
        reached.extend(global.into_iter().filter(|n| self.outer_write_reaches(n)));
        if runs {
            reached.extend(direct_effects.reached_defs.iter().cloned());
            reached.extend(direct_effects.passed_names.iter().cloned());
            let global = self.direct_global_effects(&stmt).map(|info| &info.names);
            let global = global.into_iter().flatten();
            reached.extend(global.filter(|n| self.outer_write_reaches(n)).cloned());
        }
        if !reached.is_empty() {
            self.callee_writes
                .entry(stmt.span())
                .or_default()
                .extend(reached);
        }
        let mut passed = self.variables_set_in_any_case(&stmt);
        passed.extend(set_again);
        let span = stmt.span();
        let links = self.substituted_links_marker(stmt.span(), &embedded);
        let invalidated =
            self.upvar_invalidated(stmt, &embedded, &direct_effects, &embedded_effects);
        self.record_kept_reads(span, invalidated.kept);
        self.record_elsewhere(span, invalidated.elsewhere);
        self.record_rebound_barrier(invalidated.rebound_barrier);
        if invalidated.hands_a_script_on {
            self.handed_script_calls.insert(span);
        }
        let mut statements = invalidated.statements;
        statements.splice(0..0, links);
        if !passed.is_empty() {
            statements.push(Self::passed_names_marker(span, passed));
        }
        statements
    }

    /// The marker of the links that `stmt`'s `[…]` make, if they make any.
    fn substituted_links_marker(
        &self,
        span: Span,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    ) -> Option<Statement> {
        let commands = embedded.all_commands();
        let links = crate::var_observability::links_of_commands(
            commands,
            !self.is_proc_body,
            self.registry,
        );
        (!links.is_empty()).then(|| crate::var_observability::script_links_marker(span, links))
    }

    /// Run `read`, which reads commands `block` holds, and name the block in
    /// [`Self::caller_frame_barrier_blocks`] if they raise the barrier. One
    /// raised outside any such run has no block, so then none is named.
    fn placing_barrier<T>(&mut self, block: &str, read: impl FnOnce(&mut Self) -> T) -> T {
        self.settle_unplaced_barrier();
        let out = read(self);
        if std::mem::take(&mut self.barrier_unplaced)
            && let Some(blocks) = &mut self.caller_frame_barrier_blocks
        {
            blocks.insert(block.to_owned());
        }
        out
    }

    fn settle_unplaced_barrier(&mut self) {
        if std::mem::take(&mut self.barrier_unplaced) {
            self.caller_frame_barrier_blocks = None;
        }
    }

    /// Record the names a builtin reached under another name computes, which
    /// a scan of the written commands ([`crate::dynamic_names`]) cannot see.
    fn record_rebound_barrier(&mut self, barrier: crate::dynamic_names::DynamicNameBarrier) {
        self.barrier_unplaced |= barrier.writes || barrier.destroys;
        self.caller_frame_barrier = self.caller_frame_barrier.union(barrier);
        self.caller_frame_barrier_except_computed_heads = self
            .caller_frame_barrier_except_computed_heads
            .union(barrier);
        self.callee_names.unspelled_writes |= barrier.writes;
        self.receiver_calls.unspelled_writes_beside |= barrier.writes;
    }

    /// The commands `stmt`'s `[…]` substitutions run, each head resolved
    /// through the module's bindings ([`Self::embedded_head_resolver`]):
    /// walked once per statement, and shared by every reader of them here.
    fn substitutions_of(
        &self,
        stmt: &Statement,
    ) -> crate::ir_helpers::EvaluatedCommandSubstitutions {
        let resolve = self.embedded_head_resolver();
        crate::ir_helpers::evaluated_command_substitutions_with_replay(
            stmt,
            self.registry,
            Some(&self.read_scripts),
            Some(&resolve),
            None,
        )
    }

    /// Record every caller-frame name a callee invoked by `stmt` may touch
    /// through an `upvar` alias or an `uplevel` write, so the dead-store /
    /// unused-assignment passes never delete a store such a callee can
    /// observe (`set callervar 5; get` where `get` runs `upvar 1 callervar
    /// m; return $m`).  The names land on
    /// [`crate::cfg::Function::alias_observations`]; recording them as
    /// *reads* on the call statement instead would fabricate
    /// read-before-set uses (a false W210) for the pure out-param shape.
    fn record_alias_observed(
        &mut self,
        stmt: &Statement,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        direct_effects: &ResolvedUpvarEffects,
        embedded_effects: &ResolvedUpvarEffects,
    ) {
        self.record_local_alias_observers(direct_effects);
        self.record_local_alias_observers(embedded_effects);
        if !self.is_proc_body && !self.callee_names.reads_by_value {
            let computed = self.frame_script_evaluates_unread_text(stmt);
            self.record_computed_global_read(computed);
        }
        if self.called.global_observers {
            let embedded_effects = self.global_effects_from_commands(embedded.all_commands());
            let direct_effects = self.direct_global_effects(stmt);
            let computed = embedded_effects.observes_computed
                || direct_effects.is_some_and(|info| info.observes_computed);
            let observed: Vec<_> = direct_effects
                .into_iter()
                .flat_map(|info| info.names.iter().chain(&info.observed))
                .cloned()
                .chain(embedded_effects.names)
                .chain(embedded_effects.observed)
                .collect();
            self.alias_observations.names.extend(observed);
            self.record_computed_global_read(computed);
        }
    }

    /// Record that a callee may read a global only a value spells, which may
    /// be any variable of a global frame. A procedure's own globals are
    /// observed as links already.
    fn record_computed_global_read(&mut self, observes_computed: bool) {
        self.callee_names.reads_by_value |= observes_computed && !self.is_proc_body;
    }

    /// Whether the call statement `stmt` itself runs code the module cannot
    /// see: its head is computed, or is a literal the module cannot name
    /// ([`Self::head_is_unseen`]) under the command bindings in force where it
    /// dispatches, or it sources a file ([`Traits::SOURCES_FILE`]).
    ///
    /// The code such a call reaches can write, unset or read any name of the
    /// frame it runs from with nothing in this function's text to show it: a
    /// plain name at the top level is the global `::name`, and a procedure's
    /// local is in the reach of a callee that runs `upvar 1` or `uplevel 1`.
    /// An autoloaded or unknown-handled callee can do either on every release,
    /// so the CFG marks the call ([`Statement::unseen_call_marker`]) in a procedure
    /// body as at the top level. A head the module can name brings its frame
    /// effect from the registry or from the procedure summary instead. A
    /// builder that holds no module's command table names no head, so it marks
    /// nothing. `least` is what a procedure must run for its call to count.
    fn call_is_unseen(&self, stmt: &Statement, least: ComputedCommand) -> bool {
        let Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } = stmt
        else {
            return false;
        };
        if !self.command_bindings.holds_a_command_table()
            || tokens
                .as_ref()
                .is_some_and(|tokens| tokens.synthetic.is_some())
        {
            return false;
        }
        if !statement_has_literal_head(stmt) {
            return true;
        }
        if crate::ir_helpers::statement_command_words(stmt)
            .is_some_and(|words| self.evaluates_unread_text(&words))
        {
            return true;
        }
        let spellings: Vec<&str> = args.iter().map(String::as_str).collect();
        let lookup = canonical_command.as_deref().unwrap_or(command.as_str());
        self.sources_a_file(lookup, &spellings)
            || self.head_is_unseen(
                self.bindings_before_call(stmt.span()),
                command,
                &spellings,
                least,
            )
    }

    /// Whether the command `head args…` sources a file, which runs in the
    /// frame of the call ([`Traits::SOURCES_FILE`]).
    fn sources_a_file(&self, head: &str, args: &[&str]) -> bool {
        self.registry
            .invocation_traits(head, args, self.registry.own_surface_query())
            .contains(Traits::SOURCES_FILE)
    }

    /// Whether the command `words`, or code it runs, runs code the module cannot
    /// see under `bindings`: a computed head, a literal one that sources a file
    /// or that the module cannot name ([`Self::head_is_unseen`]). Every word the
    /// command runs as code is read, whichever frame it runs in: a body of this
    /// frame (the script of a `catch`), a body that runs in another (`uplevel`,
    /// `namespace eval`), a lambda's body (`apply`), the commands in the text a
    /// `subst` substitutes and those in an expression word; a computed one is
    /// code the module cannot see. Whether such code runs is all this answers:
    /// the names the commands of a substitution write are not stated.
    fn command_reaches_unseen(
        &self,
        bindings: &ModuleCommandBindings,
        words: &[crate::ir_helpers::CommandWord],
        least: ComputedCommand,
        depth: u32,
    ) -> bool {
        let Some(head) = words
            .first()
            .and_then(crate::ir_helpers::CommandWord::literal)
        else {
            return true;
        };
        let spellings: Vec<&str> = words
            .iter()
            .skip(1)
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        if self.sources_a_file(head, &spellings)
            || self.head_is_unseen(bindings, head, &spellings, least)
        {
            return true;
        }
        // Past the cap the text is not read, so it is taken to run anything.
        if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return true;
        }
        let reaches = |text: &str| {
            crate::ir_helpers::tokenise_command_words(text, self.config)
                .iter()
                .any(|inner| self.command_reaches_unseen(bindings, inner, least, depth + 1))
        };
        // A script's own substitutions are not among the commands recovered
        // from the statement, whose words are the only ones scanned for them.
        if depth > 0
            && words.iter().filter(|word| word.substituted).any(|word| {
                crate::var_refs::command_subst_texts_with_config(&word.raw, self.config)
                    .iter()
                    .any(|inner| reaches(inner))
            })
        {
            return true;
        }
        let runs = |index: usize, text_runs: &dyn Fn(&str) -> bool| match words.get(index + 1) {
            Some(word) if !word.substituted => text_runs(&word.text),
            Some(_) => true,
            None => false,
        };
        let role_indices = |role| self.registry.arg_indices_for_role(head, &spellings, role);
        let bodies = role_indices(tcl_registry::ArgRole::Body);
        let clause_list =
            crate::script_binds::case_list_clause_index(self.registry, head, &spellings);
        let clauses_reach = |list: &str| {
            let falls_through = (self.registry.get(head))
                .and_then(|spec| spec.case_list)
                .and_then(|case| case.fallthrough_body);
            crate::script_binds::case_list_arm_scripts(self.registry, head, &spellings, list)
                .iter()
                .any(|script| Some(script.as_str()) != falls_through && reaches(script))
        };
        // A computed list of clauses (`switch $x $clauses`) states no body.
        let unread_clauses = clause_list.is_none()
            && bodies.is_empty()
            && words.iter().skip(1).any(|word| word.substituted)
            && (self.registry.get(head)).is_some_and(|spec| spec.case_list.is_some());
        if unread_clauses
            || bodies.into_iter().any(|index| {
                if clause_list == Some(index) {
                    runs(index, &clauses_reach)
                } else {
                    runs(index, &reaches)
                }
            })
        {
            return true;
        }
        // A lambda literal is a list of its parameters, its body and a namespace.
        let lambda_runs =
            |text: &str| match tcl_syntax::list::split_list_in(text, self.config.escapes) {
                Ok(elements) => elements.get(1).is_some_and(|body| reaches(body)),
                Err(_) => true,
            };
        if role_indices(tcl_registry::ArgRole::LambdaLiteral)
            .into_iter()
            .any(|index| runs(index, &lambda_runs))
        {
            return true;
        }
        let substitutes = self
            .registry
            .substitutions_performed(head, &spellings)
            .is_some_and(|kinds| kinds.commands);
        let concatenates = self
            .registry
            .get(head)
            .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS));
        if self.evaluates_unread_text(words) {
            return true;
        }
        let expressions = role_indices(tcl_registry::ArgRole::Expr);
        (0..spellings.len())
            .filter(|index| substitutes || concatenates || expressions.contains(index))
            .any(|index| match words.get(index + 1) {
                Some(word) if !word.substituted => {
                    crate::var_refs::command_subst_texts_with_config(&word.text, self.config)
                        .iter()
                        .any(|inner| reaches(inner))
                }
                _ => false,
            })
    }

    /// Whether the command `words` evaluates an expression whose text Tcl
    /// substitutes from a value this function does not show to be inert: the
    /// value can name any variable and run any command (`expr $c`).
    fn evaluates_unread_text(&self, words: &[crate::ir_helpers::CommandWord]) -> bool {
        let words = self.expression_words(words);
        words.iter().any(|word| {
            if !word.expanded
                && !word.braced_literal
                && let Some(text) = self.escaped_text(&word.text)
            {
                // `expr \[incr n\]` spells one command in two words, and
                // `expr $k + \$n` a reference past the word read for names.
                return (words.len() > 1 && text.contains(['[', '$']))
                    || !self.runs_no_variable_command(&text);
            }
            word.expanded
                || (word.substituted
                    && !self.word_is_inert(&word.text, &|name| {
                        self.inert_names
                            .contains(crate::naming::normalise_var_name(name))
                    }))
        })
    }

    /// What the commands the arms of the opaque `switch` `stmt` run do to this
    /// frame, beyond the writes the SSA reads off the statement itself
    /// ([`crate::ssa::switch_may_defs`]), as the statements that follow it
    /// ([`Self::opaque_script_effects`]).
    fn opaque_arm_effects(&mut self, stmt: &Statement) -> Vec<Statement> {
        let Statement::Switch {
            arms, default_body, ..
        } = stmt
        else {
            return Vec::new();
        };
        let bodies: Vec<&Script> = arms
            .iter()
            .filter_map(|arm| arm.body.as_ref())
            .chain(default_body.as_ref())
            .collect();
        self.opaque_script_effects(
            stmt.span(),
            &bodies,
            BTreeSet::new(),
            true,
            "a command an arm of the switch runs may write any name",
        )
    }

    /// The names `stmt`, a call the module cannot see, is given: it may set
    /// them through `upvar`.
    fn names_given_to_unseen(&self, stmt: &Statement) -> Vec<String> {
        match stmt {
            Statement::Call { args, .. }
                if statement_has_literal_head(stmt)
                    && !self.handed_script_calls.contains(&stmt.span()) =>
            {
                (args.iter().filter(|arg| is_literal_var_name(arg)))
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// What the commands of the scripts a statement keeps inside itself do to
    /// this frame, as the statements to put beside it.
    ///
    /// The scripts stay inside the statement, so the scans of the statements the
    /// graph lowers never reach a command in one. Each is asked what the graph
    /// would have put beside it had it lowered the script
    /// ([`Self::apply_upvar_invalidation`], whose function-level facts this
    /// records too): the names a callee writes into this frame, which join
    /// `written` as the statement's may-definitions
    /// ([`crate::ir::SyntheticMarker::ArmWrites`]); a barrier for a command that
    /// may write any name (`namespace eval`, `dict with`, `eval $script`, a
    /// callee that aliases a computed name), unless the command leaves the
    /// procedure and `leaves_the_procedure` says that leaving is no resumption
    /// after the statement (an error inside a `catch` or a `try` resumes
    /// there), which counts as a read of any name only where the command has a
    /// callee that may read one; and a marker where code the module cannot see runs.
    fn opaque_script_effects(
        &mut self,
        span: Span,
        scripts: &[&Script],
        mut written: BTreeSet<String>,
        leaves_the_procedure: bool,
        barrier_reason: &str,
    ) -> Vec<Statement> {
        let (mut barrier, mut reads, mut unseen) = (false, false, false);
        let mut in_text = true;
        let mut passed = BTreeSet::new();
        let mut links = crate::var_observability::State::new();
        let mut unbinds = BTreeSet::new();
        let in_another_frame = self.statements_of_another_frame(scripts);
        let around = std::mem::take(&mut self.opaque_scripts);
        for script in scripts {
            unseen |= self.command_bindings.holds_a_command_table()
                && self.script_evaluates_unread_text(script, 0);
            crate::ir::for_each_statement(script, &mut |inner| {
                if !in_another_frame.contains(&std::ptr::from_ref(inner)) {
                    let generate = if self.is_proc_body {
                        crate::var_observability::stmt_gen
                    } else {
                        crate::var_observability::root_stmt_gen
                    };
                    generate(inner, &mut links, self.registry);
                }
                let own: &[String] = match inner {
                    Statement::Call { defs, .. } => defs,
                    _ => &[],
                };
                // A command that leaves the procedure (`exit`, `error`) writes
                // nothing the code after the statement can read.
                let exits = leaves_the_procedure
                    && flow_facts_stmt_with_classes(inner, &self.command_classes).1
                        == Completion::ProcExit;
                let run = (self.unread_built_script(inner)).unwrap_or_else(|| inner.clone());
                for produced in self.apply_upvar_invalidation(run) {
                    match &produced {
                        _ if crate::ssa::is_unseen_call_marker(&produced) => {
                            unseen = true;
                            in_text &= self.unseen_in_text.contains(&inner.span());
                            passed.extend(self.names_given_to_unseen(inner));
                        }
                        _ if crate::var_observability::script_links(&produced)
                            .next()
                            .is_some() =>
                        {
                            for (name, flag) in crate::var_observability::script_links(&produced) {
                                *links.entry(name.to_owned()).or_default() |= flag;
                            }
                        }
                        Statement::Call { defs, .. }
                            if crate::ssa::is_passed_names_marker(&produced) =>
                        {
                            passed.extend(defs.iter().cloned());
                        }
                        Statement::Barrier { .. } | Statement::UpFrame { .. } => {
                            barrier |= !exits;
                            reads |= !exits && crate::ssa::may_read_any_name(&produced);
                        }
                        Statement::Call { defs, .. } => {
                            written.extend(defs.iter().filter(|name| !own.contains(name)).cloned());
                        }
                        _ => {}
                    }
                }
                self.add_unbinds(inner, &mut unbinds);
            });
        }
        let inside = std::mem::replace(&mut self.opaque_scripts, around);
        if !inside.is_empty() {
            let unset = self.unset_after_data(scripts, &inside);
            self.opaque_scripts_inside.insert(span, unset);
        }
        if !unbinds.is_empty() {
            self.arm_unbinds.insert(span, unbinds);
        }
        let mut effects = Vec::new();
        if !links.is_empty() {
            effects.push(crate::var_observability::script_links_marker(span, links));
        }
        if !written.is_empty() {
            effects.push(Self::arm_writes_marker(span, written));
        }
        if !passed.is_empty() {
            effects.push(Self::passed_names_marker(span, passed));
        }
        if barrier {
            effects.push(Self::opaque_frame_barrier(
                span,
                barrier_reason.to_owned(),
                if reads {
                    crate::ir::SyntheticMarker::CallerFrameOpaque
                } else {
                    crate::ir::SyntheticMarker::GlobalFrameOpaque
                },
            ));
        }
        if unseen {
            if in_text {
                self.unseen_in_text.insert(span);
            }
            effects.push(Statement::unseen_call_marker(span));
        }
        effects
    }

    /// The names that `scripts` may unset after the last of the scripts at
    /// `data`, or another command that may write any name, and not set again.
    fn unset_after_data(
        &self,
        scripts: &[&Script],
        data: &FxHashMap<Span, ScriptWrites>,
    ) -> BTreeSet<String> {
        let declared = self.command_bindings.declared_frame_effects();
        let mut unset = BTreeSet::new();
        for script in scripts {
            crate::ir::for_each_statement(script, &mut |stmt| {
                if data.contains_key(&stmt.span())
                    || matches!(stmt, Statement::Barrier { .. } | Statement::UpFrame { .. })
                    || crate::dynamic_names::own_statement_barrier(
                        stmt,
                        self.registry,
                        &declared,
                        self.config,
                    )
                    .writes
                {
                    unset.clear();
                } else if let Some(names) = destroyed_names(stmt, self.registry) {
                    unset.extend(names);
                } else {
                    let written = crate::ssa::writes_of(stmt, self.registry);
                    unset.retain(|name| !written.contains(name));
                }
            });
        }
        unset
    }

    /// The statements of `scripts` that run in a frame other than this
    /// procedure's.
    fn statements_of_another_frame(&self, scripts: &[&Script]) -> FxHashSet<*const Statement> {
        let mut found = FxHashSet::default();
        for script in scripts.iter().filter(|_| self.is_proc_body) {
            crate::ir::for_each_statement(script, &mut |stmt| {
                if let Statement::UpFrame { body, .. } = stmt
                    && global_write_info::runs_in_another_frame(stmt)
                {
                    crate::ir::for_each_statement(body, &mut |inner| {
                        found.insert(std::ptr::from_ref(inner));
                    });
                }
            });
        }
        found
    }

    /// Add the names that `stmt`, or a procedure it reaches, may unset.
    fn add_unbinds(&self, stmt: &Statement, unbinds: &mut BTreeSet<String>) {
        unbinds.extend(destroyed_names(stmt, self.registry).unwrap_or_default());
        let written = self.callee_writes.get(&stmt.span());
        unbinds.extend(written.into_iter().flatten().cloned());
        unbinds.extend(crate::ir_helpers::destroyed_by_commands(
            self.substitutions_of(stmt).all_commands(),
            self.registry,
        ));
    }

    /// Record against `stmt`, a `catch` or `try` kept opaque, what its
    /// scripts do to the names the procedures they reach write here.
    fn record_caught_steps(&mut self, stmt: &Statement) {
        let mut reached = false;
        let steps = match stmt {
            Statement::Catch { body, .. } => {
                let mut steps = self.caught_steps_of(body, &mut reached);
                if let Some(set) = leading_constants(body) {
                    reached = true;
                    steps.insert(0, set);
                }
                steps
            }
            _ => self.caught_try_steps(stmt, &mut reached),
        };
        if reached {
            self.caught_steps.insert(stmt.span(), steps);
        }
    }

    /// What an opaque `try` does: its body, then a handler that can catch the
    /// code the body leaves with, then its `finally` script.
    fn caught_try_steps(
        &self,
        stmt: &Statement,
        reached: &mut bool,
    ) -> Vec<crate::cfg::CaughtStep> {
        use crate::cfg::CaughtStep;
        use tcl_registry::completion::CompletionCode;
        let Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } = stmt
        else {
            return Vec::new();
        };
        let mut steps = self.caught_steps_of(body, reached);
        let leaves = steps.last() == Some(&CaughtStep::Leave);
        let code = if leaves {
            self.leaving_code(body)
        } else {
            Some(CompletionCode::Ok)
        };
        CaughtStep::stay(&mut steps);
        let chain = self.handler_chain(handlers);
        let runs = |index: usize| {
            // A `-` handler runs the next one's script.
            let mut from = handlers[index..].iter();
            from.find(|handler| !handler.fallthrough)
                .map(|handler| &handler.body)
        };
        let certain = code.and_then(|code| chain.first_taking(code));
        let possible: Vec<usize> = (0..handlers.len())
            .filter(|&index| match code {
                // A completed body may as well have failed on the way.
                Some(code) if leaves => {
                    !chain.misses(index, code) && certain.is_none_or(|certain| index <= certain)
                }
                _ => true,
            })
            .collect();
        let handled = !possible.is_empty();
        let mut arms: Vec<_> = possible
            .into_iter()
            .filter_map(runs)
            .map(|script| self.caught_steps_of(script, reached))
            .collect();
        if certain.is_none() {
            // No handler runs. The body may have left then, but what it did not
            // set is still unset where the script around the `try` is caught.
            arms.push(Vec::new());
        }
        // The `finally` script runs after a handler that leaves too, and only
        // then does the `try` leave (#3280).
        if let Some(finally) = finally_body {
            let last = self.caught_steps_of(finally, reached);
            for arm in &mut arms {
                let left = arm.last() == Some(&CaughtStep::Leave);
                CaughtStep::stay(arm);
                arm.extend(last.iter().cloned());
                if left && arm.last() != Some(&CaughtStep::Leave) {
                    arm.push(CaughtStep::Leave);
                }
            }
        }
        steps.push(CaughtStep::Arms {
            arms,
            exhaustive: true,
        });
        // Nothing after a `try` that certainly leaves runs.
        if leaves && !handled {
            steps.push(CaughtStep::Leave);
        }
        steps
    }

    /// The completion code `script`, which certainly leaves, leaves with, when
    /// the registry can say.
    fn leaving_code(&self, script: &Script) -> Option<tcl_registry::completion::CompletionCode> {
        let leaves = |stmt: &&Statement| {
            self.loop_leaves(stmt)
                || flow_facts_stmt_with_classes(stmt, &self.command_classes).1 != Completion::Normal
        };
        let stmt = script.statements.iter().find(leaves)?;
        let (command, tokens) = match stmt {
            Statement::For { body, .. }
            | Statement::While { body, .. }
            | Statement::Foreach { body, .. } => return self.leaving_code(body),
            Statement::Return { .. } => {
                return Some(tcl_registry::completion::CompletionCode::Return);
            }
            Statement::Call {
                command, tokens, ..
            }
            | Statement::Barrier {
                command, tokens, ..
            } => (command, tokens.as_ref()?),
            _ => return None,
        };
        let words: Vec<_> = tokens
            .word_exprs
            .iter()
            .skip(1)
            .map(crate::registry_invocation::invocation_word)
            .collect();
        self.exact_completion(command, &words)
    }

    /// The one completion code `command` with `words` has, when the registry
    /// can say.
    fn exact_completion(
        &self,
        command: &str,
        words: &[tcl_registry::InvocationWord<'_>],
    ) -> Option<tcl_registry::completion::CompletionCode> {
        let target = self
            .command_bindings
            .resolved_embedded_head(command, &self.invocation_namespace)
            .filter(|target| target.prepended.is_empty())?;
        let words = tcl_registry::InvocationArguments::structured(words);
        match self
            .registry
            .exact_invocation_completion_words(&target.command, words, None)?
        {
            tcl_registry::registry::ExactInvocationCompletion::Tcl(code) => Some(code),
            tcl_registry::registry::ExactInvocationCompletion::ProcessExit => None,
        }
    }

    /// What `script` does to the names the procedures it reaches write here,
    /// in the order it runs.
    fn caught_steps_of(&self, script: &Script, reached: &mut bool) -> Vec<crate::cfg::CaughtStep> {
        use crate::cfg::CaughtStep;
        let mut steps = Vec::new();
        for stmt in &script.statements {
            if let Some(names) = destroyed_names(stmt, self.registry) {
                steps.push(CaughtStep::Destroy(names));
            }
            if let Some(writes) = self.callee_writes.get(&stmt.span()) {
                *reached = true;
                steps.push(CaughtStep::Call(Box::new(stmt.clone()), writes.clone()));
            }
            if let Some(name) = carried_assignment(stmt) {
                *reached = true;
                steps.push(CaughtStep::Call(
                    Box::new(stmt.clone()),
                    BTreeSet::from([name]),
                ));
            }
            steps.extend(self.caught_nested_steps(stmt, reached));
            if steps.last() == Some(&CaughtStep::Leave) {
                break;
            }
            if self.loop_leaves(stmt)
                || flow_facts_stmt_with_classes(stmt, &self.command_classes).1 != Completion::Normal
            {
                steps.push(CaughtStep::Leave);
                break;
            }
        }
        steps
    }

    /// Whether `stmt` is a loop that certainly runs and whose body then leaves
    /// past it.
    fn loop_leaves(&self, stmt: &Statement) -> bool {
        let (body, runs) = match stmt {
            Statement::For { body, .. } => (body, self.for_runs_at_least_once(stmt)),
            Statement::While {
                body, condition, ..
            } => (
                body,
                holds(condition, &crate::tcl_expr_eval::Env::default()),
            ),
            Statement::Foreach { body, .. } => (
                body,
                foreach_runs_at_least_once(
                    stmt,
                    tcl_syntax::word_rules::WordValueRules::from_config(&self.config),
                ),
            ),
            _ => return false,
        };
        runs && (flow_facts_script_with_classes(body, &self.command_classes).1
            == Completion::ProcExit
            || body.statements.iter().any(|stmt| self.loop_leaves(stmt)))
            && escaping_loop_jumps_with_classes(body, 0, &self.command_classes) == (false, false)
    }

    /// [`Self::caught_steps_of`] the scripts `stmt` holds. A loop that may run
    /// is taken to, and a nested `catch` ends only its own script.
    fn caught_nested_steps(
        &self,
        stmt: &Statement,
        reached: &mut bool,
    ) -> Vec<crate::cfg::CaughtStep> {
        use crate::cfg::CaughtStep;
        let mut of = |script: &Script| self.caught_steps_of(script, reached);
        let exhaustive = match stmt {
            Statement::Try { .. } => return self.caught_try_steps(stmt, reached),
            Statement::UpFrame { .. } => return Vec::new(),
            Statement::For {
                init, next, body, ..
            } => {
                let mut steps = of(init);
                if steps.last() == Some(&CaughtStep::Leave) {
                    return steps;
                }
                CaughtStep::stay(&mut steps);
                let mut ran = of(body);
                let leaves = ran.last() == Some(&CaughtStep::Leave);
                CaughtStep::stay(&mut ran);
                steps.extend(ran);
                let continues = tcl_registry::completion::CompletionCode::Continue;
                let mut next = of(next);
                CaughtStep::stay(&mut next);
                if leaves && self.leaving_code(body) != Some(continues) {
                    next = vec![CaughtStep::Arms {
                        arms: vec![next],
                        exhaustive: false,
                    }];
                }
                steps.extend(next);
                return steps;
            }
            Statement::If { else_body, .. } => Some(else_body.is_some()),
            Statement::Switch { default_body, .. } => Some(default_body.is_some()),
            _ => None,
        };
        let bodies = crate::ir_helpers::nested_bodies(stmt);
        let mut arms: Vec<_> = bodies.into_iter().map(of).collect();
        if let Some(exhaustive) = exhaustive {
            return vec![CaughtStep::Arms { arms, exhaustive }];
        }
        arms.iter_mut().for_each(CaughtStep::stay);
        arms.into_iter().flatten().collect()
    }

    /// The statement that states the names a statement keeps its scripts in
    /// may write ([`crate::ir::SyntheticMarker::ArmWrites`]).
    fn arm_writes_marker(span: Span, names: BTreeSet<String>) -> Statement {
        Self::may_writes_marker(
            span,
            names,
            "<arm-writes>",
            crate::ir::SyntheticMarker::ArmWrites,
        )
    }

    /// The statement that states the names a call passes to a command whose
    /// registry entry does not describe them
    /// ([`crate::ir::SyntheticMarker::PassedNames`]).
    fn passed_names_marker(span: Span, names: BTreeSet<String>) -> Statement {
        Self::may_writes_marker(
            span,
            names,
            "<passed-names>",
            crate::ir::SyntheticMarker::PassedNames,
        )
    }

    fn may_writes_marker(
        span: Span,
        names: BTreeSet<String>,
        label: &str,
        marker: crate::ir::SyntheticMarker,
    ) -> Statement {
        Statement::Call {
            span,
            command: label.to_owned(),
            canonical_command: None,
            args: Vec::new(),
            defs: names.into_iter().collect(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: Some(crate::ir::CommandTokens::marker(marker)),
            foreach_groups: None,
        }
    }

    /// A widening *effect*, not a command to run: every tracked value is
    /// widened where it stands.
    fn opaque_frame_barrier(
        span: Span,
        reason: String,
        marker: crate::ir::SyntheticMarker,
    ) -> Statement {
        Statement::Barrier {
            span,
            reason,
            command: "<caller-frame-opaque>".to_owned(),
            canonical_command: None,
            args: Vec::new(),
            tokens: Some(crate::ir::CommandTokens::marker(marker)),
        }
    }

    /// Whether `command` runs another method of the object, one level below
    /// this one (`my`).
    fn dispatches_on_own_object(&self, command: &str) -> bool {
        self.registry
            .method_dispatch_keyword(command)
            .is_some_and(tcl_registry::MethodDispatchKind::callee_level_one_is_dispatcher)
    }

    /// Whether the literal head `head`, called with `args` in this function's
    /// namespace under `bindings`, may reach code the module cannot name: a
    /// spelling neither the registry ships for the dialect nor the module binds,
    /// which Tcl dispatches to the unresolved-command handler
    /// ([`ModuleCommandBindings::may_dispatch_unresolved`]); a binding the
    /// source-order timeline cannot name — one a `rename` or an alias of a
    /// computed name may have replaced, or any spelling once a `rename` or an
    /// alias moved a name the timeline cannot name; and a registry command the
    /// head reaches through another binding — an alias, a rename, the
    /// unresolved-command handler — that declares it runs code
    /// ([`CODE_RUNNING_TRAITS`]), which the graph never lowers. The same holds
    /// for a procedure of the module that runs a computed command, `least` or
    /// more ([`UpvarInfo::computed_command`]), for a procedure that a command
    /// runs by a name the module does not hold, and for `my` where a method of
    /// the object may reach this frame. A head whose namespace the builder does
    /// not know is taken to.
    fn head_is_unseen(
        &self,
        bindings: &ModuleCommandBindings,
        head: &str,
        args: &[&str],
        least: ComputedCommand,
    ) -> bool {
        let verdict = bindings.resolve_head(
            crate::realm::HeadSpelling::Literal(head),
            &self.invocation_namespace,
            self.registry,
        );
        if verdict.is_unseen() {
            return true;
        }
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            return true;
        };
        let own = tcl_syntax::naming::normalise_qualified_name(head);
        let runs_computed_command = |target: &ResolvedCommandTarget| {
            self.called
                .upvar_procs
                .get(&target.command)
                .is_some_and(|info| {
                    match (info.computed_command, least) {
                        // An empty spelling may stand for a computed word.
                        (ComputedCommand::InArguments, ComputedCommand::InText) => !args
                            .iter()
                            .copied()
                            .chain(target.prepended.iter().map(String::as_str))
                            .all(|word| !word.is_empty() && self.is_plain(word)),
                        (runs, least) => runs >= least,
                    }
                })
        };
        bindings.targets(head, namespace).iter().any(|target| {
            if !target.registry_backed {
                return runs_computed_command(target);
            }
            if bindings.unseen_event_handlers()
                && self
                    .registry
                    .get(&target.command)
                    .is_some_and(|spec| spec.traits.contains(Traits::RUNS_EVENT_HANDLERS))
            {
                return true;
            }
            if self.oo_dispatch != CallerFrameReach::None
                && self.dispatches_on_own_object(&target.command)
            {
                return true;
            }
            if bindings.invokes_named_procedure(target) {
                let name = args.first().copied().unwrap_or_default();
                let procedures = bindings.named_procedures(target, name, namespace);
                return procedures.is_empty() || procedures.iter().any(runs_computed_command);
            }
            if target.prepended.is_empty()
                && tcl_syntax::naming::normalise_qualified_name(&target.command) == own
            {
                return false;
            }
            let words: Vec<&str> = target
                .prepended
                .iter()
                .map(String::as_str)
                .chain(args.iter().copied())
                .collect();
            self.registry
                .invocation_traits(&target.command, &words, self.registry.own_surface_query())
                .intersects(CODE_RUNNING_TRAITS)
        })
    }

    /// The outer-scope effects of the procedure a direct call reaches.
    /// Whether a callee's write of the outer cell it spells `name` can define
    /// this frame's variable of that spelling: a qualified spelling names the
    /// cell itself, a plain one at the top level is the global, and a plain
    /// one in a procedure is a local unless the body links it
    /// ([`Self::linked_locals`]). `ns::inc` doing `variable n; incr n` leaves
    /// a caller's own `n` alone.
    fn outer_write_reaches(&self, name: &str) -> bool {
        name.contains("::")
            || self
                .linked_locals
                .as_ref()
                .is_none_or(|linked| linked.contains(name))
    }

    /// Whether code `script` runs in another frame, inside `[…]`, names a
    /// variable that may be one of this frame ([`nested_frame_effects`]).
    fn nested_code_names_a_variable(&self, script: &Script) -> bool {
        let mut found = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            found = found
                || self
                    .substitutions_of(stmt)
                    .all_commands()
                    .any(|words| !self.nested_frame_effects(words).names.is_empty());
        });
        found
    }

    /// Whether every command `script` runs reaches a body the module can read:
    /// a procedure of the module, or a registry command that takes no command
    /// prefix. Only then can [`global_write_info::linked_locals`] name every
    /// local the frame links: a computed head, an object, an ensemble or a
    /// forward can run `uplevel 1 {global n}` with nothing here to show it.
    fn runs_only_known_bodies(&self, script: &Script) -> bool {
        let mut known = true;
        crate::ir::for_each_statement(script, &mut |stmt| {
            if !known {
                return;
            }
            known = match stmt {
                Statement::Barrier { .. } => false,
                Statement::Call { command, args, .. } => {
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    statement_has_literal_head(stmt) && self.head_runs_a_known_body(command, &args)
                }
                _ => true,
            };
            if known {
                let embedded = self.substitutions_of(stmt);
                known = !embedded.opaque
                    && embedded.all_commands().all(|words| {
                        let Some(head) = words
                            .first()
                            .and_then(crate::ir_helpers::CommandWord::literal)
                        else {
                            return false;
                        };
                        let args: Vec<&str> = words
                            .iter()
                            .skip(1)
                            .map(|word| word.literal().unwrap_or_default())
                            .collect();
                        self.head_runs_a_known_body(head, &args)
                    });
            }
        });
        known
    }

    fn head_runs_a_known_body(&self, head: &str, args: &[&str]) -> bool {
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            return false;
        };
        let bindings = &self.command_bindings;
        if bindings.target_resolution_may_be_unknown(head, namespace)
            || bindings.may_dispatch_unresolved(head, namespace)
        {
            return false;
        }
        let targets = bindings.targets(head, namespace);
        !targets.is_empty()
            && targets.iter().all(|target| {
                if !target.registry_backed {
                    return true;
                }
                let words: Vec<&str> = target
                    .prepended
                    .iter()
                    .map(String::as_str)
                    .chain(args.iter().copied())
                    .collect();
                self.registry
                    .arg_indices_for_role(
                        &target.command,
                        &words,
                        tcl_registry::arg_role::ArgRole::CommandPrefix,
                    )
                    .is_empty()
            })
    }

    fn direct_global_effects(&self, stmt: &Statement) -> Option<&GlobalWriteInfo> {
        let Statement::Call {
            command,
            canonical_command,
            ..
        } = stmt
        else {
            return None;
        };
        let target = canonical_command.as_deref().unwrap_or(command.as_str());
        self.called.global_write_procs.get(target)
    }

    /// Whole-frame blindness the statement's calls impose on *this*
    /// function, as distinct from the per-name `defs` widening
    /// [`Self::upvar_invalidated`] applies.
    ///
    /// A callee that runs `uplevel 1 $body` — or aliases a caller-frame name
    /// it cannot place — reaches names no `defs` list can enumerate.
    /// Recorded flow-insensitively on the function, in the same lattice and
    /// the same abstention direction as the dynamic-name barrier
    /// ([`crate::dynamic_names`]).
    fn record_caller_frame_barrier(
        &mut self,
        span: Span,
        direct: &ResolvedUpvarEffects,
        embedded: &ResolvedUpvarEffects,
        embedded_opaque: bool,
    ) {
        if embedded_opaque {
            self.caller_frame_barrier = self
                .caller_frame_barrier
                .union(crate::dynamic_names::DynamicNameBarrier::OPAQUE_SCRIPT);
        }
        self.caller_frame_barrier = self
            .caller_frame_barrier
            .union(direct.frame_barrier)
            .union(embedded.frame_barrier);
        let opaque_write = crate::dynamic_names::DynamicNameBarrier {
            writes: true,
            destroys: false,
            reads: false,
        };
        let frame = direct.frame_barrier.union(embedded.frame_barrier);
        self.barrier_unplaced |= embedded_opaque
            || direct.opaque_arguments
            || embedded.opaque_arguments
            || frame.writes
            || frame.destroys;
        self.caller_frame_barrier_except_computed_heads =
            self.caller_frame_barrier_except_computed_heads.union(frame);
        if embedded_opaque {
            self.caller_frame_barrier_except_computed_heads = self
                .caller_frame_barrier_except_computed_heads
                .union(crate::dynamic_names::DynamicNameBarrier::OPAQUE_SCRIPT);
        }
        if direct.opaque_arguments || embedded.opaque_arguments {
            self.caller_frame_barrier = self.caller_frame_barrier.union(opaque_write);
        }
        let opaque_beside_heads =
            direct.opaque_except_computed_heads || embedded.opaque_except_computed_heads;
        self.callee_names.unspelled_writes |=
            direct.writes_unspelled() || embedded.writes_unspelled();
        self.receiver_calls.unspelled_writes_beside |=
            direct.unspelled_beside_heads() || embedded.unspelled_beside_heads();
        if (direct.opaque_arguments || embedded.opaque_arguments) && !opaque_beside_heads {
            self.receiver_calls.frame_writers.insert(span);
        }
        if opaque_beside_heads {
            self.caller_frame_barrier_except_computed_heads = self
                .caller_frame_barrier_except_computed_heads
                .union(opaque_write);
        }
    }

    /// The `defs`-widening half of [`Self::apply_upvar_invalidation`], with
    /// no side effect on the function-level barrier — so a speculative query
    /// ([`Self::init_written_names`]) can ask what a statement writes without
    /// recording the statement twice.
    fn upvar_invalidated(
        &self,
        stmt: Statement,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        direct_effects: &ResolvedUpvarEffects,
        embedded_effects: &ResolvedUpvarEffects,
    ) -> InvalidatedStatement {
        let direct_rebound = self.direct_rebound_effects(&stmt).unwrap_or_default();
        let mut links = self.substituted_link_commands(embedded.all_commands(), stmt.span());
        links.extend(self.call_links(&stmt));
        let runs_unread = direct_rebound.runs_script
            || (self.command_bindings.holds_a_command_table()
                && (self.applies_an_unread_lambda(&stmt)
                    || self.runs_a_body_with_unread_text(&stmt)));
        let call_unseen = runs_unread
            || self.call_is_unseen(&stmt, ComputedCommand::InText)
            || self.command_bindings.holds_a_command_table()
                && self.applies_a_lambda_evaluating_text(&stmt);
        let hands_a_script_on =
            call_unseen && !runs_unread && !self.call_is_unseen(&stmt, ComputedCommand::Runs);
        let span = stmt.span();
        let extras = self.embedded_subst_extras(&stmt, embedded, embedded_effects);
        let substitution_unseen = extras.unseen;
        let kept = extras.kept.clone();
        let mut elsewhere = extras.elsewhere.clone();
        elsewhere.unseen &= !call_unseen;
        let call_beside_text =
            runs_unread || call_unseen && self.call_is_unseen(&stmt, ComputedCommand::Handed);
        elsewhere.in_text =
            !call_beside_text && (elsewhere.in_text || call_unseen && !substitution_unseen);
        if let Statement::Call { defs, .. } = &stmt
            && !elsewhere.names.is_empty()
        {
            let direct = self.direct_call_extras(&stmt, direct_effects);
            let own = defs.iter().chain(&direct).chain(&direct_rebound.defs);
            elsewhere
                .names
                .retain(|name| !own.clone().any(|own| own == name));
        }
        if let Some(mut receivers) = extras.receivers.clone()
            && let direct = self.direct_receiver_call(&stmt)
            && (direct.is_some() || !call_unseen)
        {
            receivers.extend(direct);
            self.receiver_calls.record(span, receivers);
        }
        let rebound_barrier = direct_rebound.barrier.union(extras.rebound_barrier);
        let mut out = self.upvar_effect_statements(stmt, direct_effects, direct_rebound, extras);
        // An embedded command runs while the host's words are still being
        // evaluated, so its marker goes ahead of the host's own reads; the
        // call's own head runs after its words are, so its marker follows:
        // the words read the versions before it, and a read after the call
        // finds the fresh one the marker leaves
        // ([`crate::ssa::SsaFunction::value_clobbers`]).
        if substitution_unseen {
            out.insert(0, Statement::unseen_call_marker(span));
        }
        if !embedded_effects.passed_names.is_empty() {
            let names = embedded_effects.passed_names.clone();
            out.insert(0, Self::passed_names_marker(span, names));
        }
        if !direct_effects.passed_names.is_empty() {
            let names = direct_effects.passed_names.clone();
            out.push(Self::passed_names_marker(span, names));
        }
        if call_unseen {
            out.push(Statement::unseen_call_marker(span));
        }
        out.splice(0..0, links);
        InvalidatedStatement {
            statements: out,
            kept,
            elsewhere,
            rebound_barrier,
            hands_a_script_on,
        }
    }

    /// The statements [`Self::upvar_invalidated`] puts for `stmt` before its
    /// call is marked.
    fn upvar_effect_statements(
        &self,
        mut stmt: Statement,
        direct_effects: &ResolvedUpvarEffects,
        direct_rebound: ReboundEffects,
        extras: EmbeddedSubstExtras,
    ) -> Vec<Statement> {
        // 1. Direct-call extras: command is a known upvar proc / a proc
        //    that writes outer-scope names.
        let mut direct_extras = self.direct_call_extras(&stmt, direct_effects);
        direct_extras.extend(direct_rebound.defs);

        // 2. A callee whose caller-frame effect cannot be fully enumerated per
        //    name widens the call site with an opaque barrier after the call
        //    (SCCP/propagation widen every tracked value at a
        //    `Statement::Barrier`). Keep processing the call, though: a
        //    summary may contain both precise caller-side defs and an opaque
        //    remainder, and dropping the known defs loses useful facts such
        //    as `uplevel 1 [list set $parameter value]`.
        let direct_opaque_barrier = self.opaque_call_barrier(&stmt, direct_effects);

        // 3. Embedded-substitution extras: walk text for
        //    `[upvar_proc arg]` / `[global_write_proc arg]` substitutions.
        let EmbeddedSubstExtras {
            defs: embedded_extras,
            reads: mut embedded_reads,
            mut liveness_reads,
            opaque_global: embedded_opaque_global,
            ..
        } = extras;
        liveness_reads.extend(direct_rebound.reads);
        liveness_reads.extend(direct_rebound.required_reads);

        if direct_extras.is_empty()
            && embedded_extras.is_empty()
            && embedded_reads.is_empty()
            && liveness_reads.is_empty()
            && !embedded_opaque_global
        {
            return match direct_opaque_barrier {
                Some(barrier) => vec![stmt, barrier],
                None => vec![stmt],
            };
        }

        // 2b. An embedded call to a proc that runs an unreadable script at
        //     the global frame (`set y [setter]` where `setter` does
        //     `uplevel #0 $body`): no def list can enumerate
        //     what it clobbers, so prepend an opaque barrier — the same
        //     program-order position the statement's word effects take,
        //     so the host statement's own reads already see the widened
        //     state.
        let opaque_barrier = embedded_opaque_global.then(|| Statement::Barrier {
            span: stmt.span(),
            reason: "embedded call runs an unreadable script at the global frame".to_owned(),
            command: "<global-frame-script>".to_owned(),
            canonical_command: None,
            args: Vec::new(),
            tokens: Some(crate::ir::CommandTokens::marker(
                crate::ir::SyntheticMarker::GlobalFrameScript,
            )),
        });

        // 3. Merge into the host statement when it's a Call.
        if let Statement::Call { defs, reads, .. } = &mut stmt {
            for d in direct_extras {
                if !defs.contains(&d) {
                    defs.push(d);
                }
            }
            for d in embedded_extras {
                if !defs.contains(&d) {
                    defs.push(d);
                }
            }
            // `puts [incr n]` writes `n` *and* reads the value it increments.
            // Recording only the write makes the feeding `set n 1` look
            // overwritten-before-read, and O109 deletes it (#2050).
            for r in embedded_reads {
                if !reads.contains(&r) {
                    reads.push(r);
                }
            }
            let mut out = Vec::new();
            if let Some(barrier) = opaque_barrier {
                out.push(barrier);
            }
            // The update may initialise an absent array. Record its read
            // on the word effects so W210 still checks the host's own reads.
            if !liveness_reads.is_empty() {
                out.push(Statement::word_effects(
                    stmt.span(),
                    (Vec::new(), liveness_reads),
                    crate::ir::WordEffectsHost::Statement,
                ));
            }
            out.push(stmt);
            if let Some(barrier) = direct_opaque_barrier {
                out.push(barrier);
            }
            return out;
        }

        // 4. Non-Call host (e.g. AssignValue) with embedded extras — its
        //    word effects go right ahead of it as a definition point paired
        //    with it, so the affected vars are written in program order.
        let mut out = Vec::new();
        if let Some(barrier) = opaque_barrier {
            out.push(barrier);
        }
        embedded_reads.extend(liveness_reads);
        if !embedded_extras.is_empty() || !embedded_reads.is_empty() {
            out.push(Statement::word_effects(
                stmt.span(),
                (embedded_extras, embedded_reads),
                crate::ir::WordEffectsHost::Statement,
            ));
        }
        out.push(stmt);
        if let Some(barrier) = direct_opaque_barrier {
            out.push(barrier);
        }
        out
    }

    /// The opaque widening barrier for a direct call whose callee's
    /// caller-frame effect has no sound per-name def list: a callee whose
    /// `upvar` caller-side name is unresolvable (`upvar 1 $computed x`) can
    /// write ANY caller variable, and a callee that runs an unreadable
    /// script at the global frame (`uplevel #0 $body`) can write or read ANY
    /// global/namespace name.
    fn opaque_call_barrier(
        &self,
        stmt: &Statement,
        direct_upvar: &ResolvedUpvarEffects,
    ) -> Option<Statement> {
        let Statement::Call {
            command,
            canonical_command,
            span,
            tokens,
            ..
        } = stmt
        else {
            return None;
        };
        let literal_head = tokens.as_ref().is_none_or(|tokens| {
            tokens.synthetic.is_none()
                && tokens.words().first().is_none_or(|head| {
                    crate::registry_invocation::invocation_word(head)
                        .literal()
                        .is_some()
                })
        });
        let target = canonical_command.as_deref().unwrap_or(command.as_str());
        let unresolvable_upvar = direct_upvar.unplaced_target == UnplacedTarget::Alias;
        let opaque_global = self
            .called
            .global_write_procs
            .get(target)
            .is_some_and(|info| literal_head && info.opaque_global_frame);
        let source_opaque_upvar = direct_upvar.opaque_arguments;
        let opaque_variable_write = self.variable_write_projection(stmt).opaque_variable_frame;
        let opaque_dispatch = direct_upvar.unplaced_target == UnplacedTarget::Method;
        if !unresolvable_upvar
            && !source_opaque_upvar
            && !opaque_dispatch
            && !opaque_global
            && !opaque_variable_write
        {
            return None;
        }
        let (reason, marker) = if unresolvable_upvar || source_opaque_upvar {
            (
                format!("{command} upvar-aliases a dynamic caller variable"),
                crate::ir::SyntheticMarker::CallerFrameOpaque,
            )
        } else if opaque_dispatch {
            (
                format!("{command} dispatches to a method that may write this frame"),
                crate::ir::SyntheticMarker::GlobalFrameOpaque,
            )
        } else if opaque_global {
            (
                format!("{command} runs an unreadable script at the global frame"),
                crate::ir::SyntheticMarker::GlobalFrameOpaque,
            )
        } else {
            (
                format!("{command} writes a source-opaque variable name"),
                crate::ir::SyntheticMarker::GlobalFrameOpaque,
            )
        };
        // Not a command to run: the call itself is already in the statement
        // stream immediately beside this barrier, so naming the callee here
        // would make codegen invoke it a second time: `proc p {} { upvar 1 {a
        // b} v ; puts "u=$v" }; p` would print `u=…` twice on the VM where
        // tclsh 8.6.14 / 9.0.4 print it once; `proc setter {body} { uplevel #0
        // $body }; setter {set q 1}` failed with `wrong # args` from the
        // re-invoke. The typed `SyntheticMarker` on the tokens is what stops
        // codegen dispatching it, and `reason` keeps the callee's name.
        Some(Self::opaque_frame_barrier(*span, reason, marker))
    }

    /// The direct-call half of [`Self::upvar_invalidated`]: the caller-side
    /// names a known upvar proc / global-writing proc defines at this call.
    /// Extras are merged as DEFS only; the "the callee may also *read* the
    /// aliased cell" half is recorded on
    /// [`crate::cfg::Function::alias_observations`] by
    /// [`Self::record_alias_observed`] (a read here would fabricate
    /// read-before-set uses — a false W210 — for the pure out-param shape).
    fn direct_call_extras(&self, stmt: &Statement, effects: &ResolvedUpvarEffects) -> Vec<String> {
        if !matches!(stmt, Statement::Call { .. }) {
            return Vec::new();
        }
        let mut extras = effects.defs.clone();
        for name in self.variable_write_projection(stmt).literal_names {
            if !extras.contains(&name) {
                extras.push(name);
            }
        }
        for name in self
            .direct_global_effects(stmt)
            .into_iter()
            .flat_map(|info| &info.names)
            .filter(|name| self.outer_write_reaches(name))
        {
            if !extras.contains(name) {
                extras.push(name.clone());
            }
        }
        extras
    }

    /// Resolve a recovered substitution's head through the module's command
    /// bindings, so a registry-owned role question about it is asked of the
    /// command it really reaches.
    ///
    /// Without this, `interp alias {} e {} expr` hid an expression word from
    /// the in-frame descent: the raw spelling `e` has no `ArgRole::Expr`, so
    /// the `[incr x]` of `[e {$x + [incr x]}]` was invisible and the later
    /// read folded to the stale literal — tclsh 8.6.18 / 9.0.4 print `3` then
    /// `2`.
    ///
    /// Answers only for a spelling with exactly one statically known
    /// registry-backed target. Several possible bindings mean the role
    /// question has no single answer, and a user procedure carries no
    /// registry roles at all; both fall back to the raw spelling.
    fn embedded_head_resolver(
        &self,
    ) -> impl Fn(&str) -> Option<crate::ir_helpers::ResolvedEmbeddedHead> + '_ {
        |head: &str| {
            self.command_bindings
                .resolved_embedded_head(head, &self.invocation_namespace)
        }
    }

    /// Whether `stmt`'s own command evaluates a script, a template or an
    /// expression in this frame that no word written here shows as one
    /// (#3344): a word an expansion or an alias supplies, a clause list whose
    /// layout is not known, or the text a template command or `expr` puts
    /// together.
    fn evaluates_unlocated_script(&self, stmt: &Statement) -> bool {
        let Some(words) = crate::ir_helpers::statement_command_words(stmt) else {
            return false;
        };
        let Some(head) = words.first().and_then(|word| word.literal()) else {
            return false;
        };
        let bindings = self.bindings_before_call(stmt.span());
        let heads = |head: &str| bindings.resolved_embedded_head(head, &self.invocation_namespace);
        let resolved = heads(head);
        let supplied = words.iter().any(|word| word.expanded)
            || resolved
                .as_ref()
                .is_some_and(|target| !target.prepended.is_empty());
        let lookup = resolved.as_ref().map_or(head, |target| &target.command);
        let assembles = self.registry.get(lookup).is_some_and(|spec| {
            spec.traits
                .intersects(Traits::PERFORMS_SUBSTITUTION | Traits::EXPR_CONCATENATES_ARGS)
        });
        // `switch $o a b {…}` that lowering kept whole: `$o` may be an option.
        let unread_cases = matches!(stmt, Statement::Barrier { .. })
            && self
                .registry
                .get(lookup)
                .is_some_and(|spec| spec.case_list.is_some());
        if !supplied && !assembles && !unread_cases {
            return false;
        }
        let own = crate::ir_helpers::own_script_commands(stmt, self.registry, Some(&heads));
        own.opaque || self.may_change_a_variable(&own, bindings)
    }

    /// Record what the scripts of `stmt` that are run-time data may write, where
    /// its substitutions run one (`embedded`) or its command runs one that no
    /// word shows (`unlocated`, [`Self::evaluates_unlocated_script`]).
    fn record_opaque_scripts_of(&mut self, stmt: &Statement, embedded: bool, unlocated: bool) {
        let span = stmt.span();
        if embedded {
            self.record_script_writes(span, ScriptWrites::Any);
        }
        let command = ScriptPlace::Command(stmt);
        match stmt {
            Statement::Barrier { .. } => self.record_opaque_script(true, span, command),
            // The root frame keeps `catch {eval [list puts $x]}` as a call.
            Statement::Call { args, .. } if args.iter().any(|word| word.contains('[')) => {
                let writes = self.writes_of_data_scripts(span, command);
                if writes == ScriptWrites::Any {
                    self.spelled_scripts.remove(&span);
                } else {
                    self.record_script_writes(span, writes);
                }
            }
            _ => {}
        }
        if unlocated {
            let writes = self.writes_of_whole_cases(stmt);
            self.record_script_writes(span, writes.unwrap_or(ScriptWrites::Any));
        }
    }

    /// The variables that `stmt`, which lowering kept whole for a script or a
    /// command built by `list`, sets in any case: `b` in
    /// `try {set b 1} finally [list close $f]` and in `{*}[list set b 1]`.
    fn variables_set_in_any_case(&self, stmt: &Statement) -> BTreeSet<String> {
        let words = crate::ir_helpers::statement_command_words(stmt).unwrap_or_default();
        if words.len() != 1 && !matches!(stmt, Statement::Barrier { .. }) {
            return BTreeSet::new();
        }
        let bindings = self.bindings_before_call(stmt.span());
        let heads = |head: &str| bindings.resolved_embedded_head(head, &self.invocation_namespace);
        let built = |word: &str| self.built_script(word, bindings);
        crate::ir_helpers::variables_set_in_any_case(&words, self.registry, &heads, &built)
    }

    /// Record what the scripts that `list` builds for a global command to run in
    /// a frame it selects may write (`namespace eval :: [list set x $v]`), where
    /// their text is all that makes the command code the module cannot see.
    fn record_built_scripts_elsewhere(
        &mut self,
        stmt: &Statement,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    ) {
        if self.is_proc_body || !self.command_bindings.serves_reports() {
            return;
        }
        let Some(mut words) = crate::ir_helpers::statement_command_words(stmt) else {
            return;
        };
        let spellings: Vec<&str> = words
            .iter()
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        let Some((&head, arguments)) = spellings.split_first() else {
            return;
        };
        let bodies =
            self.registry
                .arg_indices_for_role(head, arguments, tcl_registry::ArgRole::Body);
        let bindings = self.bindings_before_call(stmt.span());
        let heads = |head: &str| bindings.resolved_embedded_head(head, &self.invocation_namespace);
        let mut writes = None;
        for index in bodies {
            let Some(word) = words.get_mut(index + 1).filter(|word| word.substituted) else {
                continue;
            };
            let Some(script) = self.built_script(&word.text, bindings) else {
                return;
            };
            let run = crate::ir_helpers::commands_of_script(&script, self.registry, Some(&heads));
            // The code after such a command does not run.
            let mut commands = run.all_commands();
            if commands
                .any(|words| crate::ir_helpers::never_completes(words, self.registry).is_some())
            {
                return;
            }
            let known = writes.unwrap_or_else(ScriptWrites::default);
            writes = Some(known.and(self.writes_of_commands(&run, bindings, Frame::Own)));
            *word = CommandWord::braced(script);
        }
        let Some(writes) = writes.filter(|writes| *writes != ScriptWrites::Any) else {
            return;
        };
        let least = self.least_unseen();
        let mut commands = embedded.all_commands().chain(std::iter::once(&words));
        if commands.any(|words| self.command_reaches_unseen(bindings, words, least, 0)) {
            return;
        }
        self.record_script_writes(stmt.span(), writes);
        self.unseen_in_text.insert(stmt.span());
        self.built_elsewhere.insert(stmt.span());
    }

    /// The script that a word such as `[list puts $x]` builds, as far as the
    /// source states it.
    fn built_script(&self, word: &str, bindings: &ModuleCommandBindings) -> Option<String> {
        crate::command_binding::constructed_script_text(
            word,
            self.registry,
            bindings,
            &self.invocation_namespace,
            crate::command_binding::ConstructorTrust::SeenScripts(4),
        )
    }

    /// Record what the scripts of `stmt` that are run-time data may write, where
    /// it keeps its body in one piece and they all spell their commands:
    /// [`crate::cfg::Function::opaque_scripts_inside`] has the others.
    fn record_scripts_of_whole_body(&mut self, stmt: &Statement) {
        let writes = self.writes_of_data_scripts(stmt.span(), ScriptPlace::Command(stmt));
        if writes != ScriptWrites::Any {
            self.opaque_scripts_inside.remove(&stmt.span());
            self.record_script_writes(stmt.span(), writes);
        }
    }

    /// What the scripts written in a command with a clause list that lowering
    /// kept whole may write (`switch $x a [list set y 1] b {set z 1}`).
    fn writes_of_whole_cases(&self, stmt: &Statement) -> Option<ScriptWrites> {
        let words = crate::ir_helpers::statement_command_words(stmt)?;
        let bindings = self.bindings_before_call(stmt.span());
        let heads = |head: &str| bindings.resolved_embedded_head(head, &self.invocation_namespace);
        let head = words.first()?.literal()?;
        let target = heads(head);
        let lookup = target.as_ref().map_or(head, |target| &target.command);
        self.registry.get(lookup)?.case_list?;
        if words.iter().any(|word| word.expanded)
            || target.is_some_and(|target| !target.prepended.is_empty())
        {
            return None;
        }
        let written = words.iter().filter(|word| word.braced_literal);
        Some(
            written
                .map(|word| {
                    crate::ir_helpers::commands_of_script(&word.text, self.registry, Some(&heads))
                })
                .map(|run| self.writes_of_commands(&run, bindings, Frame::Own))
                .fold(ScriptWrites::default(), ScriptWrites::and),
        )
    }

    /// Record what the scripts at `place` that are run-time data may write, for
    /// the statement or condition at `span`.
    fn record_opaque_script(&mut self, may_run: bool, span: Span, place: ScriptPlace<'_>) {
        if may_run && self.opaque_scripts.get(&span) != Some(&ScriptWrites::Any) {
            let writes = self.writes_of_data_scripts(span, place);
            self.record_script_writes(span, writes);
        }
    }

    fn record_script_writes(&mut self, span: Span, writes: ScriptWrites) {
        let known = self.opaque_scripts.remove(&span).unwrap_or_default();
        let known = known.and(writes);
        if known == ScriptWrites::Any {
            self.spelled_scripts.remove(&span);
        } else {
            self.spelled_scripts.insert(span);
        }
        if !known.is_none() {
            self.opaque_scripts.insert(span, known);
        }
    }

    /// What the scripts that run in this frame at `place` may write where they
    /// are run-time data: any variable for `catch $script`, `x` for
    /// `catch [list set x $v]`, none for `catch [list package require X]`.
    fn writes_of_data_scripts(&self, span: Span, place: ScriptPlace<'_>) -> ScriptWrites {
        let heads = self.embedded_head_resolver();
        let bindings = self.bindings_before_call(span);
        let built = |word: &str| self.built_script(word, bindings);
        let own =
            crate::ir_helpers::commands_and_built_scripts(place, self.registry, &heads, &built);
        if own.opaque {
            return ScriptWrites::Any;
        }
        let global = self.writes_through_the_global_frame(own.all_commands(), bindings);
        (own.built.iter())
            .map(|script| self.writes_of_script(script, bindings, Frame::Own))
            .fold(global, ScriptWrites::and)
    }

    /// The variables of this frame that the computed scripts which `commands`
    /// run in the global frame may write: in a procedure, those linked to one
    /// there.
    fn writes_through_the_global_frame<'w>(
        &self,
        commands: impl Iterator<Item = &'w Vec<CommandWord>>,
        bindings: &ModuleCommandBindings,
    ) -> ScriptWrites {
        let writes = self.writes_in_the_global_frame(commands, bindings);
        if self.is_proc_body {
            self.outer_links.reached_by(&writes)
        } else {
            writes
        }
    }

    /// The global variables that the computed scripts which `commands` run in
    /// the global frame may write.
    fn writes_in_the_global_frame<'w>(
        &self,
        commands: impl Iterator<Item = &'w Vec<CommandWord>>,
        bindings: &ModuleCommandBindings,
    ) -> ScriptWrites {
        commands
            .filter_map(|words| self.script_for_the_global_frame(words))
            .map(|script| match script {
                [word] => self.built_script(&word.text, bindings),
                _ => None,
            })
            .map(|script| {
                script.map_or(ScriptWrites::Any, |script| {
                    self.writes_of_script(&script, bindings, Frame::Global)
                })
            })
            .fold(ScriptWrites::default(), ScriptWrites::and)
    }

    fn writes_of_script(
        &self,
        script: &str,
        bindings: &ModuleCommandBindings,
        frame: Frame,
    ) -> ScriptWrites {
        let heads = self.embedded_head_resolver();
        let run = crate::ir_helpers::commands_of_script(script, self.registry, Some(&heads));
        self.writes_of_commands(&run, bindings, frame)
    }

    /// The same for a script `stmt` spells (`uplevel #0 {set b 1}`).
    fn record_written_out_global_script(&mut self, stmt: &Statement) {
        if self.outer_links.is_empty() {
            return;
        }
        let names = global_write_info::written_in_the_global_frame(stmt);
        let names = names
            .iter()
            .map(|name| tcl_syntax::naming::qualify("::", name));
        let writes = self
            .outer_links
            .reached_by(&ScriptWrites::Names(names.collect()));
        if !writes.is_none() {
            self.record_script_writes(stmt.span(), writes);
        }
    }

    /// Record what the scripts that `commands`, those of the statement or
    /// condition at `span`, run in the global frame may write in a procedure.
    /// Returns the variables of that frame they may set again after the
    /// procedure unset them.
    fn record_writes_through_links<'w>(
        &mut self,
        commands: impl Iterator<Item = &'w Vec<CommandWord>>,
        span: Span,
    ) -> BTreeSet<String> {
        if self.outer_links.is_empty() {
            return BTreeSet::new();
        }
        let bindings = self.bindings_before_call(span);
        let writes = self.writes_in_the_global_frame(commands, bindings);
        let linked = self.outer_links.reached_by(&writes);
        if !linked.is_none() {
            self.record_script_writes(span, linked);
        }
        self.outer_links.set_again(&writes)
    }

    /// Whether `script` has a word that may select the global frame (`#0`).
    fn may_reach_the_global_frame(&self, script: &Script) -> bool {
        let selects = |words: &[CommandWord]| words.iter().any(|word| word.text.contains('#'));
        let mut found = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            found = found
                || matches!(stmt, Statement::UpFrame { absolute: true, .. })
                || crate::ir_helpers::statement_command_words(stmt)
                    .is_some_and(|words| selects(&words))
                || (self.substitutions_of(stmt).all_commands()).any(|words| selects(words));
        });
        found
    }

    /// The words of the computed script that `words` runs in the global frame:
    /// `[list set b 1]` in `uplevel #0 [list set b 1]`.
    fn script_for_the_global_frame<'w>(
        &self,
        words: &'w [CommandWord],
    ) -> Option<&'w [CommandWord]> {
        let (head, args) = words.split_first()?;
        let spelled: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
        let frame = self.registry.frame_effect(head.literal()?)?;
        if frame.layout != tcl_registry::FrameArgLayout::ScriptInSelectedFrame
            || !frame
                .resolve_in(&spelled, self.registry)
                .0
                .is_global_frame()
        {
            return None;
        }
        let script = args.get(frame.level_word_len(&spelled)..)?;
        (script
            .iter()
            .any(|word| word.literal().is_none() || word.expanded))
        .then_some(script)
    }

    /// Whether one of the commands `own` may write, unset or link a variable,
    /// or reaches code that may.
    fn may_change_a_variable(
        &self,
        own: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        bindings: &ModuleCommandBindings,
    ) -> bool {
        let writes = crate::ir_helpers::variable_write_effects_from_commands(
            own.all_commands(),
            self.registry,
        );
        let callers = self.upvar_effects_from_commands(own.all_commands());
        let commands: Vec<_> = own.all_commands().cloned().collect();
        let global = self.global_effects_from_commands(&commands);
        let another_command = |words: &Vec<CommandWord>| {
            let Some(head) = words.first().and_then(CommandWord::literal) else {
                return true;
            };
            self.changes_the_command_table(words)
                || rebound_command(bindings, &self.invocation_namespace, words, head).is_some()
                || self.command_reaches_unseen(bindings, words, self.least_unseen(), 0)
        };
        writes.opaque
            || !writes.names.is_empty()
            || !callers.defs.is_empty()
            || !callers.alias_observations.names.is_empty()
            || callers.alias_observations.has_opaque_scope_alias
            || callers.opaque_arguments
            || callers.unplaced_target != UnplacedTarget::None
            || global.opaque_global_frame
            || !global.names.is_empty()
            || own.all_commands().any(another_command)
    }

    fn changes_the_command_table(&self, words: &[CommandWord]) -> bool {
        let Some((head, arguments)) = words.split_first() else {
            return false;
        };
        let arguments: Vec<String> = arguments.iter().map(|word| word.text.clone()).collect();
        let head = head.literal().unwrap_or_default();
        crate::alias::command_table_transitions(self.registry, head, &arguments)
            .command_bindings()
            .next()
            .is_some()
    }

    /// The script that `words` hands to a procedure that only runs it in this
    /// frame: `incr z` in `run {incr z}` with `proc run {s} {uplevel 1 $s}`.
    fn script_run_here(
        &self,
        words: &[CommandWord],
        bindings: &ModuleCommandBindings,
    ) -> Option<String> {
        let [head, script] = words else {
            return None;
        };
        let head = head.literal()?;
        let script = script.literal().filter(|_| !script.expanded)?;
        let namespace = self.invocation_namespace.for_head(head)?;
        let targets = bindings.targets(head, namespace);
        let runs_it = |target: &ResolvedCommandTarget| {
            let info = self.called.upvar_procs.get(&target.command);
            !target.registry_backed
                && target.prepended.is_empty()
                && info.is_some_and(|info| info.passthrough_param.is_some())
        };
        (!targets.is_empty() && targets.iter().all(runs_it)).then(|| script.to_owned())
    }

    /// The variables of this frame that the commands `own`, or the code they
    /// reach, may write or link: one that they only unset is no less unset
    /// after them. As where the commands stand by themselves, a command the
    /// module does not hold, or a computed one, reaches a procedure's variables
    /// only by the names it is given.
    fn writes_of_commands(
        &self,
        own: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        bindings: &ModuleCommandBindings,
        frame: Frame,
    ) -> ScriptWrites {
        if own.opaque {
            return ScriptWrites::Any;
        }
        let heads = self.embedded_head_resolver();
        let (scripts, commands): (Vec<_>, Vec<_>) = own
            .all_commands()
            .map(|words| (self.script_run_here(words, bindings), words))
            .partition(|(script, _)| script.is_some());
        let commands: Vec<_> = commands.into_iter().map(|(_, words)| words).collect();
        let elsewhere = commands
            .iter()
            .filter(|_| !self.is_proc_body || frame == Frame::Global)
            .filter_map(|words| crate::ir_helpers::script_run_elsewhere(words, self.registry));
        let scripts: Vec<_> = (scripts.into_iter().filter_map(|(script, _)| script))
            .chain(elsewhere)
            .collect();
        scripts
            .iter()
            .map(|script| {
                crate::ir_helpers::commands_of_script(script, self.registry, Some(&heads))
            })
            .map(|run| self.writes_of_commands(&run, bindings, frame))
            .fold(
                self.writes_of_plain_commands(&commands, bindings, frame),
                ScriptWrites::and,
            )
    }

    /// [`Self::writes_of_commands`] without the scripts they hand on.
    fn writes_of_plain_commands(
        &self,
        commands: &[&Vec<CommandWord>],
        bindings: &ModuleCommandBindings,
        frame: Frame,
    ) -> ScriptWrites {
        let (named, computed): (Vec<_>, Vec<_>) = (commands.iter().copied())
            .partition(|words| words.first().is_some_and(|head| head.literal().is_some()));
        let writes = crate::ir_helpers::variable_write_effects_from_commands(
            named.iter().copied(),
            self.registry,
        );
        let callers = self.upvar_effects_from_commands(named.iter().copied());
        let global = self.global_effects_from_commands(named.iter().copied());
        let several = commands.len() > 1;
        let global_frame = !self.is_proc_body || frame == Frame::Global;
        let another_command = |words: &&Vec<CommandWord>| {
            let head = words[0].literal().unwrap_or_default();
            (several && self.changes_the_command_table(words))
                || rebound_command(bindings, &self.invocation_namespace, words, head)
                    .is_some_and(|command| command.may_be_a_builtin())
        };
        if writes.opaque
            || callers.alias_observations.has_opaque_scope_alias
            || callers.writes_unspelled()
            || callers.frame_barrier.writes
            || callers.frame_barrier.destroys
            || callers.unplaced_target != UnplacedTarget::None
            || named.iter().any(another_command)
        {
            return ScriptWrites::Any;
        }
        let least = self.least_unseen();
        let unseen =
            |words: &&&Vec<CommandWord>| self.command_reaches_unseen(bindings, words, least, 0);
        let unseen: Vec<_> = named.iter().filter(unseen).chain(&computed).collect();
        if global_frame && (global.opaque_global_frame || !unseen.is_empty()) {
            return ScriptWrites::Unseen;
        }
        let given = unseen.iter().flat_map(|words| words.iter().skip(1));
        let given = given.filter_map(CommandWord::literal).map(str::to_owned);
        let outer = global.names.into_iter();
        let outer = outer.filter(|name| frame == Frame::Global || self.outer_write_reaches(name));
        let unbound =
            crate::ir_helpers::unbind_only_variables(named.iter().copied(), self.registry);
        let own = writes.names.into_iter();
        let own = own.filter(|name| !unbound.contains(name));
        let own = (own.chain(callers.reached_defs))
            .chain(callers.passed_names)
            .chain(given);
        // The names of a procedure's own variables are others.
        let own = own.map(|name| {
            if self.is_proc_body && frame == Frame::Global {
                tcl_syntax::naming::qualify("::", &name)
            } else {
                name
            }
        });
        ScriptWrites::Names(own.chain(outer).collect())
    }

    /// The embedded-substitution half of [`Self::upvar_invalidated`]: the
    /// caller-side defs contributed by `[…]` substitutions in the
    /// statement's argument words (or an assignment's value), the subset of
    /// those the embedded command reads before writing, plus whether any
    /// embedded callee runs an unreadable script at the global frame.
    fn embedded_subst_extras(
        &self,
        stmt: &Statement,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        upvar: &ResolvedUpvarEffects,
    ) -> EmbeddedSubstExtras {
        let mut embedded_extras = upvar.defs.clone();
        let mut embedded_opaque_global =
            embedded.opaque || upvar.opaque_arguments || self.evaluates_unlocated_script(stmt);
        let global = self.global_effects_from_commands(embedded.all_commands());
        embedded_opaque_global |= global.opaque_global_frame;
        for d in global
            .names
            .into_iter()
            .filter(|name| self.outer_write_reaches(name))
        {
            if !embedded_extras.contains(&d) {
                embedded_extras.push(d);
            }
        }
        // A var-mutating builtin inside a command substitution
        // (`set y [append x b]`, `[incr x]`, `[lset l …]`) writes its
        // target variable as a side effect; record it so copy / constant
        // propagation (O100) does not propagate a stale value past the
        // mutation (FP-OPT-06).
        // This takes the in-frame words too: a `[incr x]` inside
        // `[expr {…}]`, or the `incr x` of `[catch {incr x}]`, writes `x`
        // whatever word carried it.
        let replayed = self.command_bindings.holds_a_command_table().then(|| {
            self.replay_substitutions(stmt.span(), |resolve, observe| {
                crate::ir_helpers::evaluated_command_substitutions_with_replay(
                    stmt,
                    self.registry,
                    Some(&self.read_scripts),
                    Some(resolve),
                    Some(observe),
                )
            })
        });
        let (replayed, replay) = replayed.unzip();
        let replay = replay.unwrap_or_default();
        let unseen = replay.unseen.get();
        let nested = replay.nested();
        let receivers = replay.receivers_alone();
        let (written, rebound) = replay.into_effects(replayed.as_ref().unwrap_or(embedded));
        let receivers = self.only_receivers(receivers, embedded, &written, rebound.as_ref());
        let rebound = rebound.unwrap_or_default();
        let writes = crate::ir_helpers::variable_write_effects_from_commands(
            written.iter().map(|(words, _)| *words),
            self.registry,
        );
        embedded_opaque_global |= replayed.as_ref().is_some_and(|walk| walk.opaque);
        embedded_opaque_global |= rebound.opaque;
        embedded_opaque_global |= writes.opaque;
        let written_names = writes.names.into_iter().chain(rebound.defs);
        add_names(written_names, &mut embedded_extras);
        let elsewhere = nested.add_to(&mut embedded_extras, rebound.runs_script);
        // A `VarRead`-role word inside a substitution observes its target
        // without writing it (`set e [info exists x]`), so it is never among
        // the write effects. Same rule as the condition path (#2132).
        // A place the statement also writes is an update's read, as `[incr
        // n]`'s is; any other is only observed.
        let (updated, observed): (Vec<_>, Vec<_>) = rebound
            .reads
            .into_iter()
            .partition(|name| embedded_extras.contains(name));
        let mut reads = writes.read_names;
        reads.extend(updated.into_iter().chain(rebound.required_reads));
        let role_reads = crate::ir_helpers::variable_read_effects_from_commands(
            written.iter().map(|(words, _)| *words),
            self.registry,
        );
        // As above, deliberately *not* folded into `opaque`: an unnameable **read**
        // (`[info exists $p]`) observes a cell we cannot name, which is a
        // precision loss, not a claim that anything is written. The
        // `opaque_global` barrier means "this may write any name anywhere",
        // and asserting that for a read made an `[info exists Params($k)]`
        // guard stop folding. A dynamic read's effect on dead-store
        // elimination is already owned by `dynamic_names.reads`, which
        // abstains for the whole function.
        let certain = written.iter().any(|(_, in_body)| *in_body).then(|| {
            crate::ir_helpers::variable_read_effects_from_commands(
                written
                    .iter()
                    .filter(|(_, in_body)| !in_body)
                    .map(|(words, _)| *words),
                self.registry,
            )
            .names
        });
        let (role_reads, body_reads): (Vec<_>, Vec<_>) =
            role_reads.names.into_iter().partition(|name| {
                certain
                    .as_ref()
                    .is_none_or(|certain| certain.contains(name))
            });
        add_names(role_reads, &mut reads);
        let beside = self.read_beside_writes(&embedded_extras, |scanner| {
            crate::ir_helpers::statement_substituted_reads(stmt, embedded, scanner, self.registry)
        });
        let mut protected = self.protected_writes(embedded);
        protected.retain(|name| embedded_extras.contains(name));
        add_names(beside, &mut reads);
        let liveness_reads: Vec<String> = writes
            .computed_key_reads
            .into_iter()
            .chain(observed)
            .chain(body_reads)
            .chain(nested.touched)
            .collect();
        let mut kept = keep_reads(protected, &mut reads);
        kept.retain(|name| !liveness_reads.contains(name));
        EmbeddedSubstExtras {
            defs: embedded_extras,
            elsewhere,
            reads,
            liveness_reads,
            kept,
            opaque_global: embedded_opaque_global,
            unseen: unseen || rebound.runs_script,
            receivers,
            rebound_barrier: rebound.barrier,
        }
    }

    /// `receivers`, when nothing else the substitutions `embedded` run is
    /// code the module cannot see.
    fn only_receivers(
        &self,
        receivers: Option<Vec<ReceiverCall>>,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        written: &[(&Vec<CommandWord>, bool)],
        rebound: Option<&ReboundEffects>,
    ) -> Option<Vec<ReceiverCall>> {
        receivers.filter(|calls| {
            !rebound.is_some_and(|effects| effects.runs_script || effects.opaque)
                && (calls.is_empty() || !self.opaque_beside_receivers(embedded, written))
        })
    }

    /// Whether the substitutions `embedded` are opaque for another reason than
    /// a call through a variable. `written` are those that run under the name
    /// they are written with.
    fn opaque_beside_receivers(
        &self,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        written: &[(&Vec<CommandWord>, bool)],
    ) -> bool {
        let named = |words: &&Vec<CommandWord>| ReceiverCall::of(words, self.config).is_none();
        let commands: Vec<Vec<CommandWord>> =
            embedded.commands.iter().filter(named).cloned().collect();
        embedded.opaque
            || self
                .global_effects_from_commands(&commands)
                .opaque_global_frame
            || self
                .upvar_effects_from_commands(embedded.all_commands().filter(named))
                .opaque_arguments
            || crate::ir_helpers::variable_write_effects_from_commands(
                written.iter().map(|(words, _)| *words).filter(named),
                self.registry,
            )
            .opaque
    }

    /// The places a script among `embedded` writes — a `catch` or `try` body,
    /// an `if` arm or a loop body inside a substitution — or an operand that
    /// `expr` may skip, each of which the statement reads as well as defines:
    /// `$c || [set r 1]` leaves `r` as it was. An arm may not be taken, and a
    /// protected script stops at its first error, which the `catch` or `try`
    /// absorbs, so a place keeps what it held, and the store before the statement
    /// is what a later read sees there: `set c old; set r [catch {lassign {x
    /// y z} a b c} m]` leaves `c` old where `b` is an array (tclsh 8.5 to
    /// 9.1). Read by name, like a read beside a write, of the version before
    /// it.
    fn protected_writes(
        &self,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    ) -> Vec<String> {
        let commands = &embedded.protected_commands;
        let writes =
            crate::ir_helpers::variable_write_effects_from_commands(commands.iter(), self.registry);
        let mut names = writes.names;
        names.extend(self.upvar_effects_from_commands(commands.iter()).defs);
        names.extend(
            self.global_effects_from_commands(commands)
                .names
                .into_iter()
                .filter(|name| self.outer_write_reaches(name)),
        );
        names
    }

    /// The places among `written`, which a statement's `[…]` substitutions
    /// write, that `host_reads` — every variable the statement reads by
    /// substitution — also holds.
    ///
    /// The words of one statement run before, between and after such a write,
    /// and the SSA gives a statement one version of a name. The effect call
    /// that carries the write is placed first and reads the version before
    /// it, so the store feeding a word that runs ahead of the write stays
    /// live. Which word runs where is not modelled: a read after the write is
    /// counted too, and a place no word reads is not, so a store the
    /// statement overwrites unread (`puts [set x 2]`, `[gets $fd line]`)
    /// stays dead.
    fn read_beside_writes(
        &self,
        written: &[String],
        host_reads: impl FnOnce(&mut VarReferenceScanner) -> BTreeSet<String>,
    ) -> Vec<String> {
        if written.is_empty() {
            return Vec::new();
        }
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                recurse_cmd_substitutions: true,
                include_reads_before_write: false,
                element_qualified: true,
            },
            self.config,
        );
        let base = |name: &str| normalise_var_name(name).trim_start_matches("::").to_owned();
        let read: BTreeSet<String> = host_reads(&mut scanner)
            .iter()
            .map(|name| base(name))
            .collect();
        written
            .iter()
            .filter(|name| read.contains(&base(name)))
            .cloned()
            .collect()
    }

    /// The caller-frame effects of the procedures `commands` reach: every
    /// command a statement may run in this frame, a protected script's
    /// included ([`crate::ir_helpers::EvaluatedCommandSubstitutions::all_commands`]).
    fn upvar_effects_from_commands<'w>(
        &self,
        commands: impl IntoIterator<Item = &'w Vec<crate::ir_helpers::CommandWord>>,
    ) -> ResolvedUpvarEffects {
        let mut combined = ResolvedUpvarEffects::default();
        for words in commands {
            let Some(head) = words.first() else {
                continue;
            };
            if head.literal().is_none() {
                combined.opaque_arguments = true;
                continue;
            }
            let head_name = head.literal().expect("literal head checked above");
            let Some(namespace) = self.invocation_namespace.for_head(head_name) else {
                combined.opaque_arguments = true;
                combined.opaque_except_computed_heads = true;
                combined.frame_barrier = combined
                    .frame_barrier
                    .union(crate::dynamic_names::DynamicNameBarrier::OPAQUE_SCRIPT);
                combined.write_names = WriteNames::Unspelled;
                continue;
            };
            self.command_bindings.for_each_resolved_command_words(
                words,
                namespace,
                |target, invocation| {
                    self.extend_upvar_effects(
                        &mut combined,
                        &target.command,
                        target.registry_backed,
                        invocation,
                    );
                },
            );
        }
        combined
    }

    /// Merge the outer-scope effects of procedures reached by substitutions.
    fn global_effects_from_commands<'w>(
        &self,
        commands: impl IntoIterator<Item = &'w Vec<crate::ir_helpers::CommandWord>>,
    ) -> GlobalWriteInfo {
        let mut effects = GlobalWriteInfo::default();
        for words in commands {
            let Some(cmd) = words.first() else {
                continue;
            };
            let Some(cmd_name) = cmd.literal() else {
                effects.opaque_global_frame = true;
                continue;
            };
            let Some(namespace) = self.invocation_namespace.for_head(cmd_name) else {
                effects.opaque_global_frame = true;
                continue;
            };
            effects.opaque_global_frame |= self
                .command_bindings
                .target_resolution_may_be_unknown(cmd_name, namespace);
            for target in self.command_bindings.targets(cmd_name, namespace) {
                if let Some(info) = self.called.global_write_procs.get(&target.command) {
                    effects.union_from(info);
                    effects.observes_computed |= info.opaque_global_frame;
                }
            }
        }
        effects
    }

    /// Fill [`crate::cfg::Function::elsewhere_writes`],
    /// [`crate::cfg::Function::elsewhere_unseen`] and
    /// [`Self::unseen_in_text`].
    fn record_elsewhere(&mut self, span: Span, elsewhere: Elsewhere) {
        if !elsewhere.names.is_empty() {
            self.elsewhere_writes.insert(span, elsewhere.names);
        }
        if elsewhere.unseen {
            self.elsewhere_unseen.insert(span);
        }
        if elsewhere.in_text {
            self.unseen_in_text.insert(span);
        }
    }

    /// Fill [`crate::cfg::Function::kept_reads`].
    fn record_kept_reads(&mut self, span: Span, kept: BTreeSet<String>) {
        if !kept.is_empty() {
            self.kept_reads.insert(span, kept);
        }
    }

    /// Fill [`crate::cfg::Function::script_words`] for the words `embedded` was
    /// recovered from, whose steps `words` gives.
    fn record_script_words(
        &mut self,
        embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
        span: Span,
        words: impl FnOnce(&CommandRegistry) -> Vec<crate::ir_helpers::WordStep>,
    ) {
        let effects = self.upvar_effects_from_commands(embedded.all_commands());
        let in_body = embedded.writes_in_body(self.registry) || !effects.reached_defs.is_empty();
        if in_body {
            self.body_script_words.insert(span);
        }
        // A callee that only links the name defines it here too.
        if in_body || !effects.defs.is_empty() || embedded.writes(self.registry) {
            self.script_words.insert(span, words(self.registry));
        }
    }

    /// Condition-position effects combine registry variable roles, resolved
    /// procedure summaries, and whether a command the condition's
    /// substitutions run, in source order, is one the module cannot see.
    fn condition_out_vars(&mut self, condition: &ExprNode, span: Span) -> ConditionEffects {
        let mut defs = crate::ir_helpers::condition_command_out_vars(condition, self.registry);
        let (embedded, replay) = self.replay_substitutions(span, |resolve, observe| {
            crate::ir_helpers::expression_command_substitutions_with_replay(
                condition,
                self.registry,
                Some(&self.read_scripts),
                Some(resolve),
                Some(observe),
            )
        });
        self.record_script_words(&embedded, span, |registry| {
            crate::ir_helpers::expression_word_steps(condition, registry)
        });
        let unseen = replay.unseen.get();
        let nested = replay.nested();
        let receivers = replay.receivers_alone();
        let (written, rebound) = replay.into_effects(&embedded);
        let receivers = self.only_receivers(receivers, &embedded, &written, rebound.as_ref());
        self.receiver_calls
            .record(span, receivers.unwrap_or_default());
        let rebound = rebound.map_or_else(ReboundEffects::default, |mut effects| {
            effects.observe_unless_written(&defs);
            effects
        });
        self.record_rebound_barrier(rebound.barrier);
        let upvar = self.upvar_effects_from_commands(embedded.all_commands());
        // A condition's callees reach this frame through the caller-frame
        // barrier their summaries carry, as a statement's do
        // ([`Self::apply_upvar_invalidation`]): `if {[ginc]} {}` where `ginc`
        // runs `upvar 1 $v x; incr x` reaches a caller local no def names.
        // A computed head is the condition's own opaque barrier below.
        let summarised = ResolvedUpvarEffects {
            frame_barrier: upvar.frame_barrier,
            write_names: upvar.write_names,
            ..ResolvedUpvarEffects::default()
        };
        let direct = ResolvedUpvarEffects::default();
        self.record_caller_frame_barrier(span, &direct, &summarised, false);
        // A callee in the condition can read the cell it aliases before it
        // writes it, as one in a statement's words can
        // ([`Self::record_alias_observed`]), without a read before set.
        self.record_local_alias_observers(&upvar);
        self.record_opaque_script(embedded.opaque, span, ScriptPlace::Condition(condition));
        let set_again = self.record_writes_through_links(embedded.all_commands(), span);
        let opaque_upvar = upvar.opaque_arguments;
        let mut passed_names = upvar.passed_names;
        passed_names.extend(set_again);
        for name in upvar.defs {
            if !defs.contains(&name) {
                defs.push(name);
            }
        }
        let global = self.global_effects_from_commands(embedded.all_commands());
        self.record_computed_global_read(global.observes_computed);
        self.alias_observations.names.extend(global.observed);
        let mut opaque_global = global.opaque_global_frame || embedded.opaque || opaque_upvar;
        let writes = crate::ir_helpers::variable_write_effects_from_commands(
            written.iter().map(|(words, _)| *words),
            self.registry,
        );
        opaque_global |= writes.opaque || rebound.opaque;
        self.alias_observations
            .names
            .extend(nested.touched.iter().cloned());
        let outer = (global.names.into_iter()).filter(|name| self.outer_write_reaches(name));
        for name in writes.names.into_iter().chain(rebound.defs).chain(outer) {
            if !defs.contains(&name) {
                defs.push(name);
            }
        }
        let elsewhere = nested.add_to(&mut defs, rebound.runs_script);
        self.record_elsewhere(span, elsewhere);
        // A condition's `[incr n]` observes `n` before overwriting it, exactly
        // as the same substitution does in an argument word. Recording only
        // the write made the store feeding the condition look
        // overwritten-before-read, and O109 deleted it: tclsh 9.0.4 prints `6`
        // for `proc p {} {set n 5; if {[incr n]} {puts $n}}` and the optimised
        // program printed `1` (#2132).
        // An `[info exists n]` / `[array size a]` in the condition reads its
        // target without writing it at all, so the read never appears among
        // the write effects above. `proc p {} {set x 1; if {[info exists x]}
        // {puts yes}}` prints `yes` on tclsh 9.0.4; without this the store was
        // removed as unused and the program printed nothing.
        //
        // Deliberately *not* folded into `opaque_global`: an unnameable
        // **read** (`[info exists $p]`) observes a cell we cannot name, which
        // is a precision loss, not a claim that anything is written. A
        // dynamic read's effect on dead-store elimination is already owned by
        // `dynamic_names.reads`, which abstains for the whole function.
        let mut reads = writes.read_names;
        let role_reads = crate::ir_helpers::variable_read_effects_from_commands(
            written.iter().map(|(words, _)| *words),
            self.registry,
        );
        for name in role_reads
            .names
            .into_iter()
            .chain(writes.computed_key_reads)
            .chain(rebound.reads)
            .chain(rebound.required_reads)
        {
            if !reads.contains(&name) {
                reads.push(name);
            }
        }
        let beside = self.read_beside_writes(&defs, |scanner| {
            crate::ir_helpers::condition_substituted_reads(
                condition,
                &embedded,
                scanner,
                self.registry,
            )
        });
        add_names(beside, &mut reads);
        let kept = keep_reads(self.protected_writes(&embedded), &mut reads);
        self.record_kept_reads(span, kept);
        ConditionEffects {
            defs,
            reads,
            opaque_global,
            unseen: unseen || rebound.runs_script,
            passed_names,
            links: self.substituted_links_marker(span, &embedded),
        }
    }

    /// Push the synthetic condition effects and analysis-only barriers, with
    /// an edge for each jump of the loop around it the condition may make.
    /// Returns the block the condition is tested in.
    fn push_condition_effects(&mut self, condition: &ExprNode, span: Span, block: &str) -> String {
        let embedded = self.condition_commands(condition);
        let jumps = if self.tracks_jumps() {
            self.command_jumps(embedded.jumping_commands())
        } else {
            jumps::LoopJumps::default()
        };
        let block = &self.fork_jumps(block.to_owned(), jumps, span);
        let links = self.substituted_link_commands(embedded.all_commands(), span);
        self.block_mut(block).statements.extend(links);
        let ConditionEffects {
            defs,
            reads,
            opaque_global,
            unseen,
            passed_names,
            links,
        } = self.placing_barrier(block, |this| this.condition_out_vars(condition, span));
        self.block_mut(block).statements.extend(links);
        if !passed_names.is_empty() {
            self.block_mut(block)
                .statements
                .push(Self::passed_names_marker(span, passed_names));
        }
        if unseen {
            self.block_mut(block)
                .statements
                .push(Statement::unseen_call_marker(span));
        }
        if !defs.is_empty() || !reads.is_empty() {
            self.block_mut(block).statements.push(Statement::Call {
                span,
                command: "<cond>".into(),
                canonical_command: None,
                args: Vec::new(),
                defs,
                reads,
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: Some(crate::ir::CommandTokens::marker(
                    crate::ir::SyntheticMarker::Condition,
                )),
                foreach_groups: None,
            });
        }
        if opaque_global {
            self.block_mut(block).statements.push(Statement::Barrier {
                span,
                reason: "condition runs an unreadable script at the global frame".into(),
                command: "<global-frame-script>".into(),
                canonical_command: None,
                args: Vec::new(),
                tokens: Some(crate::ir::CommandTokens::marker(
                    crate::ir::SyntheticMarker::GlobalFrameScript,
                )),
            });
        }
        self.fork_jumps(block.clone(), jumps, span)
    }

    /// If `stmt` is a loop jump (the registry's `BREAKS_LOOP` /
    /// `CONTINUES_LOOP` classes) inside a loop, push it into
    /// `current` and set a `Goto` terminator to the loop's exit / continue
    /// target, returning `true`.  Returns `false` (no-op) otherwise.
    /// Matched against the raw command word (no `::` trimming), as the
    /// retired hardcoded comparison was.
    fn lower_loop_jump(&mut self, current: &str, stmt: &Statement) -> bool {
        if self.plain_command_dispatch {
            return false;
        }
        let Statement::Call {
            command,
            canonical_command,
            span,
            tokens,
            ..
        } = stmt
        else {
            return false;
        };
        let own_level = self.command_classes.return_at_own_level(
            command,
            canonical_command.as_deref(),
            tokens.as_ref(),
        );
        let is_break = self.command_classes.is_loop_break_command(command)
            || own_level == Some(OwnLevelReturn::Breaks);
        if !is_break
            && !self.command_classes.is_loop_continue_command(command)
            && own_level != Some(OwnLevelReturn::Continues)
        {
            return false;
        }
        if self.faithful_exceptions && !self.is_its_builtin(command) {
            return false;
        }
        let Some(target_name) = self.loop_target(is_break).cloned() else {
            return false;
        };
        let target = self.bid(&target_name);
        self.block_mut(current).statements.push(stmt.clone());
        self.block_mut(current).terminator = Some(Terminator::Goto {
            target,
            span: Some(*span),
        });
        true
    }

    /// The block a `break` (or else a `continue`) goes to in the innermost
    /// enclosing loop.
    fn loop_target(&self, is_break: bool) -> Option<&String> {
        let (break_target, continue_target) = self.loop_stack.last()?;
        if is_break {
            Some(break_target)
        } else {
            continue_target.as_ref()
        }
    }

    /// Whether `stmt` ends the block it is lowered into and leaves from the
    /// state before it: a `return`, a `break` or `continue` a loop takes, or a
    /// command that terminates the block (`error`, `throw`, `exit`, and in an
    /// analysis build `tailcall`), each with words that substitute nothing, so
    /// it stores nothing and cannot fail before it completes with its code. A
    /// split region keeps such a statement in the block before it: the block's
    /// exit is the state the statement leaves from, and the block's statements
    /// are the run whose exact completion a handler is matched against
    /// (`set z 0; error boom` completes with an error whichever command raises).
    fn leaves_from_the_state_before(&self, stmt: &Statement) -> bool {
        let literal = |word: &crate::ir::WordExpr| {
            matches!(
                word,
                crate::ir::WordExpr::Literal { .. } | crate::ir::WordExpr::BracedLiteral { .. }
            )
        };
        match stmt {
            Statement::Return {
                value,
                value_word,
                braced,
                ..
            } => value.is_none() || *braced || value_word.as_ref().is_some_and(literal),
            Statement::Call {
                command,
                canonical_command,
                tokens,
                ..
            } => {
                if self.plain_command_dispatch
                    || !tokens
                        .as_ref()
                        .is_some_and(|tokens| tokens.word_exprs.iter().all(literal))
                {
                    return false;
                }
                let canon = canonical_command.as_deref().unwrap_or(command);
                let own_level = self.command_classes.return_at_own_level(
                    command,
                    canonical_command.as_deref(),
                    tokens.as_ref(),
                );
                let breaks = self.command_classes.is_loop_break_command(command)
                    || own_level == Some(OwnLevelReturn::Breaks);
                let continues = self.command_classes.is_loop_continue_command(command)
                    || own_level == Some(OwnLevelReturn::Continues);
                let jumps = (breaks || continues) && self.loop_target(breaks).is_some();
                jumps
                    || own_level == Some(OwnLevelReturn::Raises)
                    || self.ends_the_block(command, canon)
            }
            _ => false,
        }
    }

    /// Whether `command`, which runs the registry command `canon`, never
    /// returns to the statement after it. An analysis build counts `tailcall`,
    /// and asks that no procedure of the module may answer to the name.
    fn ends_the_block(&self, command: &str, canon: &str) -> bool {
        (self.command_classes.is_block_terminating_command(canon)
            || (self.faithful_exceptions && self.command_classes.is_tailcall_command(canon)))
            && (!self.faithful_exceptions || self.only_runs(command, canon, true))
    }

    /// The point a split ends at `ended`, where `next` is the statement after
    /// it: a statement of `ended` may leave after its own stores, unless each
    /// is a literal assignment, which raises before it stores if it raises at
    /// all — a block with no statement joins paths that may — and `next` may
    /// fail before it stores ([`NextFailure::of`]).
    fn split_point(&self, ended: String, next: &Statement) -> SplitPoint {
        let after_stores = self.blocks.get(&ended).is_none_or(|block| {
            block.statements.is_empty() || !block.statements.iter().all(is_literal_assignment)
        });
        SplitPoint {
            block: ended,
            after_stores,
            next: NextFailure::of(next),
        }
    }

    /// The code with which `eval [list error $x]` or `uplevel 1 [list return]`
    /// certainly leaves the code it stands in: an error or a return.
    fn leaving_built_script(
        &self,
        stmt: &Statement,
    ) -> Option<tcl_registry::completion::CompletionCode> {
        use tcl_registry::FrameArgLayout::{ScriptInCurrentFrame, ScriptInSelectedFrame};
        use tcl_registry::completion::CompletionCode::{Error, Return};
        if !self.faithful_exceptions {
            return None;
        }
        let words = crate::ir_helpers::statement_command_words(stmt)?;
        let (head, args) = words.split_first()?;
        let bindings = self.bindings_before_call(stmt.span());
        let target = |head: &CommandWord| {
            (bindings.resolved_embedded_head(head.literal()?, &self.invocation_namespace))
                .filter(|target| target.prepended.is_empty())
        };
        let args: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
        let [script] = self
            .registry
            .frame_effect(&target(head)?.command)
            .filter(|effect| matches!(effect.layout, ScriptInCurrentFrame | ScriptInSelectedFrame))?
            .resolve_in(&args, self.registry)
            .1
        else {
            return None;
        };
        let script = self.built_script(script, bindings)?;
        let run = crate::ir_helpers::commands_of_script(&script, self.registry, None);
        let (head, args) = run.all_commands().last()?.split_first()?;
        let args: Vec<_> = args.iter().map(CommandWord::invocation_word).collect();
        (self.exact_completion(&target(head)?.command, &args))
            .filter(|code| matches!(code, Error | Return))
    }

    /// Push a non-control-flow statement into `current` (after upvar
    /// invalidation), promoting `error` / `throw` / `exit` (and, in analysis
    /// builds, `tailcall`) to a `Return` terminator so any following statements
    /// become dead code (mirrors the `TERMINATES_BLOCK` registry trait).
    fn push_plain_statement(&mut self, current: &str, stmt: &Statement) {
        let effects =
            self.placing_barrier(current, |this| this.apply_upvar_invalidation(stmt.clone()));
        for s in effects {
            self.block_mut(current).statements.push(s);
        }
        if self.plain_command_dispatch {
            return;
        }
        if let Statement::Call {
            command,
            canonical_command,
            span,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            span,
            tokens,
            ..
        } = stmt
            && self.block_mut(current).terminator.is_none()
        {
            let canon = canonical_command.as_deref().unwrap_or(command);
            // A `return` that raises at its own level (`-code error`, or
            // options the release rejects) is a throw as `error` is.
            let raises = matches!(stmt, Statement::Call { .. })
                && self.command_classes.return_at_own_level(
                    command,
                    canonical_command.as_deref(),
                    tokens.as_ref(),
                ) == Some(OwnLevelReturn::Raises);
            // `tailcall` (Tcl 8.6+, FP-RBS-13) replaces the current frame and
            // never returns here, so it ends straight-line flow exactly like
            // `error`/`exit`.  Promote it only in analysis builds
            // (`faithful_exceptions`) so the codegen / non-faithful CFG shape
            // stays byte-identical — codegen leaves the call as a fall-through.
            let left = self.leaving_built_script(stmt);
            let raises = raises || left == Some(tcl_registry::completion::CompletionCode::Error);
            let exits_proc = raises || left.is_some() || self.ends_the_block(command, canon);
            if exits_proc {
                // A catchable `error` / `throw` (not `exit` / `tailcall`, which
                // leave the process / pop the frame) is a throw point: record
                // the current block so an enclosing `try`'s on-error edge can be
                // sourced from here, where the body's prior defs are live.
                if (raises || self.command_classes.is_catchable_throw(canon))
                    && let Some(blocks) = self.throw_blocks.as_mut()
                {
                    blocks.push(current.to_owned());
                }
                self.block_mut(current).terminator = Some(Terminator::Return {
                    value: None,
                    value_word: None,
                    span: Some(*span),
                    expr: None,
                    braced: false,
                });
            }
        }
    }

    /// Allocate a new empty block with a unique name, interning its
    /// [`BlockId`] in creation order.
    fn new_block(&mut self, prefix: &str) -> String {
        self.counter += 1;
        let name = format!("{prefix}_{}", self.counter);
        let id = BlockId(u32::try_from(self.block_ids.len()).expect("CFG block count fits in u32"));
        self.block_ids.insert(name.clone(), id);
        self.blocks.insert(
            name.clone(),
            MutableBlock {
                name: name.clone(),
                statements: Vec::new(),
                terminator: None,
            },
        );
        name
    }

    /// The [`BlockId`] interned for a created block name. Panics if the
    /// name was never created by [`Self::new_block`].
    fn bid(&self, name: &str) -> BlockId {
        *self
            .block_ids
            .get(name)
            .unwrap_or_else(|| panic!("block {name} has no id"))
    }

    /// Borrow a mutable block by name. Panics if missing.
    fn block_mut(&mut self, name: &str) -> &mut MutableBlock {
        self.blocks
            .get_mut(name)
            .unwrap_or_else(|| panic!("block {name} not found"))
    }

    /// Set a `Goto` terminator on a block only if it doesn't already
    /// have one.
    fn ensure_goto(&mut self, block_name: &str, target: &str, span: Option<Span>) {
        let target = self.bid(target);
        let block = self.block_mut(block_name);
        if block.terminator.is_none() {
            block.terminator = Some(Terminator::Goto { target, span });
        }
    }

    /// Mark this builder's top-level script as a procedure body.
    fn with_top_level_proc_body(mut self, is_proc_body: bool) -> Self {
        self.top_level_is_proc_body = is_proc_body;
        self
    }

    /// Build a procedure-role [`Function`] by lowering a script starting at a
    /// fresh entry block, then freezing all mutable blocks.
    fn build_function(&mut self, name: &str, script: &Script) -> Function {
        self.build_function_in_role(name, script, false)
    }

    /// Build the document's top-level script, whose role is structural: C Tcl
    /// compiles it with no `Proc` (`CompileEnv.procPtr == NULL`), whatever
    /// any procedure is called.
    fn build_top_level_function(&mut self, script: &Script) -> Function {
        self.build_function_in_role(crate::cfg::TOP_LEVEL_NAME, script, true)
    }

    /// Intern the builder's blocks into `func` in creation order, then move
    /// them in.
    fn freeze_blocks(&mut self, func: &mut Function) {
        let mut ordered: Vec<(BlockId, &String)> =
            self.block_ids.iter().map(|(n, id)| (*id, n)).collect();
        ordered.sort_by_key(|(id, _)| *id);
        for (_, n) in &ordered {
            func.intern_block((*n).clone());
        }
        func.blocks = self
            .blocks
            .drain()
            .map(|(k, mb)| {
                let id = func
                    .block_id(&k)
                    .unwrap_or_else(|| panic!("frozen block {k} not interned"));
                (
                    id,
                    Block {
                        name: mb.name,
                        statements: mb.statements,
                        terminator: mb.terminator,
                    },
                )
            })
            .collect();
    }

    /// `script` followed by the scripts its commands run in its frame, whose
    /// callees and lambdas are recorded as observers of its locals.
    fn with_observed_scripts<'s>(&mut self, script: &'s Script) -> std::borrow::Cow<'s, Script> {
        let namespace = self.invocation_namespace.clone();
        let with_called = match &namespace {
            crate::ir::ExecutionNamespace::Exact(namespace) => called_bodies::with_called_bodies(
                script,
                self.registry,
                &self.command_bindings,
                namespace,
                &self.lowered_scripts,
            ),
            crate::ir::ExecutionNamespace::RuntimeSelected => std::borrow::Cow::Borrowed(script),
        };
        self.observe_called_scripts(&with_called.statements[script.statements.len()..]);
        self.alias_observations.has_opaque_scope_alias |=
            global_write_info::applies_lambda_reaching_this_frame(
                &with_called,
                self.registry,
                &self.command_bindings,
                &namespace,
                global_write_info::CallerLinks {
                    upvar_procs: &self.called.upvar_procs,
                    proc_params: &self.called.proc_params,
                },
            );
        with_called
    }

    /// Move the blocks the commands of `func` start and join at into it.
    fn take_command_joins(&mut self, func: &mut Function) {
        func.command_boundary_sites = std::mem::take(&mut self.command_boundary_sites)
            .into_iter()
            .map(|(block, site)| (self.bid(&block), site))
            .collect();
        func.command_boundary_continuations =
            std::mem::take(&mut self.command_boundary_continuations)
                .into_iter()
                .map(|(entry, continuation)| (self.bid(&entry), self.bid(&continuation)))
                .collect();
        func.branch_command_joins = std::mem::take(&mut self.branch_command_joins)
            .into_iter()
            .map(|(head, join)| (self.bid(&head), self.bid(&join)))
            .collect();
    }

    fn build_function_in_role(&mut self, name: &str, script: &Script, top_level: bool) -> Function {
        self.is_proc_body = !top_level || self.top_level_is_proc_body;
        let with_called = self.with_observed_scripts(script);
        self.linked_locals = None;
        self.linked_locals = (self.is_proc_body
            && (self.called.global_observers || self.nested_code_names_a_variable(script)))
        .then(|| {
            global_write_info::linked_locals(
                &with_called,
                self.registry,
                &self.command_bindings,
                &self.invocation_namespace,
            )
        })
        .flatten()
        .filter(|_| self.runs_only_known_bodies(script));
        self.outer_links = if self.is_proc_body && self.may_reach_the_global_frame(script) {
            global_write_info::OuterLinks::of(
                &with_called,
                self.registry,
                &self.command_bindings,
                &self.invocation_namespace,
            )
        } else {
            global_write_info::OuterLinks::default()
        };
        self.inert_names = self.inert_names_of(name, script, inert_text::Parameters::Unknown);
        let entry = self.new_block("entry");
        let tail = self.lower_script(script, &entry);
        if let Some(tail) = tail {
            let exit = self.new_block("exit");
            self.ensure_goto(&tail, &exit, None);
        }

        // Seed the function's interner in block-creation order (by `BlockId`),
        // so the frozen interner's ids match the ones the builder stamped into
        // every terminator / loop node / exception edge.
        let mut func = Function::new(name, &entry);
        func.top_level = top_level;
        func.variable_namespace = self.invocation_namespace.for_head("").map(str::to_owned);
        self.freeze_blocks(&mut func);

        func.loop_nodes = std::mem::take(&mut self.loop_nodes)
            .into_iter()
            .map(|(k, ln)| (self.bid(&k), ln))
            .collect();
        func.opaque_catch_bodies = std::mem::take(&mut self.opaque_catch_bodies);
        self.finally_jump_edges.clear();
        self.plain_return_blocks.clear();
        self.split_parent.clear();
        self.endless_loops.clear();
        self.total_interceptors.clear();
        self.handler_caught.clear();
        self.unwinding_tails.clear();
        func.exception_edges = std::mem::take(&mut self.exception_edges)
            .into_iter()
            .map(|(from, to)| (self.bid(&from), self.bid(&to)))
            .collect();
        func.possible_jumps = std::mem::take(&mut self.possible_jumps);
        func.finally_exits = std::mem::take(&mut self.finally_exits);
        func.region_entries = std::mem::take(&mut self.region_entries)
            .into_iter()
            .map(|(source, handler, first)| crate::cfg::RegionEntry {
                source: self.bid(&source),
                handler: self.bid(&handler),
                first: self.bid(&first),
            })
            .collect();
        func.catch_ends = std::mem::take(&mut self.catch_ends)
            .into_iter()
            .map(|(entry, end, call)| crate::cfg::CatchEnd {
                entry: self.bid(&entry),
                end: self.bid(&end),
                call,
            })
            .collect();
        self.move_statement_facts(&mut func);
        self.alias_observations
            .names
            .extend(crate::var_observability::same_frame_alias_targets(
                &func,
                self.registry,
            ));
        func.alias_observations = std::mem::take(&mut self.alias_observations);
        self.settle_receiver_calls(&mut func, script);
        if let Some(timeline) = self.source_binding_timeline.take() {
            let [exact, observed] = timeline.into_procedure_calls().map(std::sync::Arc::new);
            func.procedure_calls = exact;
            func.observed_procedure_calls = observed;
        }
        func
    }

    /// The least a procedure runs that counts as code the module cannot see: a
    /// report leaves out the text it evaluates.
    fn least_unseen(&self) -> ComputedCommand {
        if self.command_bindings.serves_reports() {
            ComputedCommand::Handed
        } else {
            ComputedCommand::InText
        }
    }

    /// State whether a build for rewrites reads some call of `func` otherwise,
    /// and drop the marks of calls unseen only for text they evaluate from a
    /// build for reports.
    fn settle_readings(&mut self, func: &mut Function) {
        let guesses_names = self.guesses_names.take();
        let in_text = std::mem::take(&mut self.unseen_in_text);
        func.rewrites_read_otherwise = guesses_names || !in_text.is_empty();
        if in_text.is_empty() || !self.command_bindings.serves_reports() {
            return;
        }
        for block in func.blocks.values_mut() {
            block.statements.retain(|stmt| {
                !crate::ssa::is_unseen_call_marker(stmt) || !in_text.contains(&stmt.span())
            });
        }
        func.elsewhere_unseen.retain(|span| !in_text.contains(span));
    }

    /// Move what lowering found about the body's statements and calls into
    /// `func`.
    fn move_statement_facts(&mut self, func: &mut Function) {
        func.inline_body_error_sites = std::mem::take(&mut self.inline_body_error_sites);
        func.command_binding_sites = std::mem::take(&mut self.command_binding_sites);
        func.rebound_command_bindings = std::mem::take(&mut self.rebound_command_bindings);
        func.knows_module_bindings = self.source_binding_timeline.is_some();
        func.diagnostic_call_frames = std::mem::take(&mut self.diagnostic_call_frames);
        func.handed_script_calls = std::mem::take(&mut self.handed_script_calls);
        func.own_frame_calls = std::mem::take(&mut self.own_frame_calls);
        func.callee_writes = std::mem::take(&mut self.callee_writes);
        func.caught_steps = std::mem::take(&mut self.caught_steps);
        func.arm_unbinds = std::mem::take(&mut self.arm_unbinds);
        func.script_words = std::mem::take(&mut self.script_words);
        func.body_script_words = std::mem::take(&mut self.body_script_words);
        func.kept_reads = std::mem::take(&mut self.kept_reads);
        func.elsewhere_writes = std::mem::take(&mut self.elsewhere_writes);
        func.elsewhere_unseen = std::mem::take(&mut self.elsewhere_unseen);
        self.settle_readings(func);
        func.computed_binders = std::mem::take(&mut self.computed_binders);
        func.procedure_binding_requirements =
            std::mem::take(&mut self.procedure_binding_requirements);
        func.condition_owners = std::mem::take(&mut self.condition_owners);
        self.take_command_joins(func);
        func.body_scripts = std::mem::take(&mut self.body_scripts);
        func.caller_frame_barrier = self.caller_frame_barrier;
        func.caller_frame_barrier_except_computed_heads =
            self.caller_frame_barrier_except_computed_heads;
        func.callee_names = self.callee_names;
        self.settle_unplaced_barrier();
        func.caller_frame_barrier_blocks = self
            .caller_frame_barrier_blocks
            .take()
            .map(|blocks| blocks.iter().map(|block| self.bid(block)).collect());
        func.opaque_scripts = std::mem::take(&mut self.opaque_scripts);
        func.spelled_scripts = std::mem::take(&mut self.spelled_scripts);
        func.built_elsewhere = std::mem::take(&mut self.built_elsewhere);
        func.opaque_scripts_inside = std::mem::take(&mut self.opaque_scripts_inside);
        func.declared_frame_effects = self.command_bindings.declared_frame_effects();
        func.rebound_builtins = self.command_bindings.rebound_builtins();
    }

    fn record_command_binding_site(&mut self, site: CommandBindingSite) {
        self.record_rebound_binding(&site);
        self.command_binding_sites.push(site);
    }

    fn record_rebound_binding(&mut self, site: &CommandBindingSite) {
        let bindings = self.bindings_before_call(site.span);
        if crate::command_binding::command_binding_site_may_be_rebound(
            site,
            bindings,
            &self.invocation_namespace,
            self.registry,
        ) {
            self.rebound_command_bindings.insert(site.span);
        }
    }

    /// Lower a script (sequence of IR statements) into CFG blocks.
    ///
    /// `block_name` is the block where the first statement lands.
    /// Returns `Some(tail_block)` — the block where subsequent code
    /// should go — or `None` if control doesn't fall through (e.g.
    /// the script ends with a `return`).
    /// Depth-guarded entry to the recursive lowering. Every
    /// nested body re-enters here, so bounding this one point caps the
    /// whole `lower_*` recursion. At the cap we stop descending and report
    /// "no fall-through" — `build_function` already handles a `None` tail,
    /// so the result is a truncated-but-valid CFG rather than a stack
    /// overflow.
    fn lower_script(&mut self, script: &Script, block_name: &str) -> Option<String> {
        for site in script.command_binding_sites.iter().cloned() {
            self.record_command_binding_site(site);
        }
        self.procedure_binding_requirements
            .extend(script.procedure_binding_requirements.iter().cloned());
        self.depth += 1;
        if MAX_LOWER_DEPTH.exceeded(self.depth) {
            self.depth -= 1;
            return None;
        }
        let result = self.lower_script_inner(script, block_name);
        self.depth -= 1;
        result
    }

    /// Push a "frozen" loop (`for` / `while` whose condition is a command
    /// substitution) into `current` as an opaque [`Statement::Barrier`]; the
    /// body is kept un-lowered so it is treated as an opaque effect.
    ///
    /// A `Statement::Barrier` has no `defs` field — its own
    /// [`crate::ssa::uses_of`] textually scans *both* `condition` and the
    /// un-lowered body text for `$var` reads (attributing them all to the
    /// barrier's own span), but nothing analogous computes defs for it
    /// beyond the registry's ordinary `VarWrite` role query, which `for` /
    /// `while` themselves never declare. So a `catch`/`regexp`/`scan`
    /// result var, or a known upvar/global-writing user proc's write,
    /// reached only through the frozen condition (`while {[getopt argv
    /// $opts opt arg]} { ... }`, tcllib's `cmdline::getoptions`) would be
    /// invisible to the def-use graph: the read inside
    /// the (un-lowered, but still textually-scanned) body looked
    /// read-before-set even though the condition's own command
    /// substitution completes — including the write — before the body
    /// (or even a second evaluation of the condition) ever runs. Fixed by
    /// pushing a synthetic `<cond>` `Statement::Call` carrying those defs
    /// immediately before the barrier, exactly mirroring the non-frozen
    /// `lower_if`/`lower_while` path's own `condition_out_vars` use — the
    /// barrier's textually-scanned read then resolves to this new SSA
    /// version instead of the undef origin.
    fn push_frozen_loop_barrier(
        &mut self,
        command: &str,
        condition: &ExprNode,
        raw_args: &[String],
        raw_tokens: Option<&CommandTokens>,
        span: Span,
        current: &str,
    ) -> String {
        let current = self.push_condition_effects(condition, span, current);
        self.block_mut(&current)
            .statements
            .push(Statement::Barrier {
                span,
                reason: format!("frozen {command} (cmd-subst condition)"),
                command: command.to_owned(),
                canonical_command: None,
                args: raw_args.to_vec(),
                tokens: Some(frozen_loop_tokens(command, raw_args, raw_tokens)),
            });
        current
    }

    /// What the scripts a frozen loop runs may write, stated ahead of its
    /// condition and its barrier (#2386). The condition and the body run again
    /// after each pass, so every read in them, and every read after the loop,
    /// sees either what the frame held or what an earlier pass wrote: the
    /// marker's may-definitions, never the version the loop was entered with.
    /// A caller's seed for a parameter the body rewrites
    /// (`while {[llength $l]} {set l [lrange $l 1 end]}`) is then no constant
    /// inside the loop or after it.
    fn push_frozen_loop_script_effects(&mut self, span: Span, scripts: &[&Script], current: &str) {
        let mut written = BTreeSet::new();
        for script in scripts {
            crate::ssa::nested_writes(script, self.registry, &mut written);
        }
        for effect in self.opaque_script_effects(
            span,
            scripts,
            written,
            false,
            "a command a frozen loop runs may write any name",
        ) {
            self.block_mut(current).statements.push(effect);
        }
    }

    /// Lower a `for`, or freeze it as an opaque barrier when its condition is a
    /// command substitution (`for {…} [cond] {…} {…}`).
    fn lower_for_or_frozen(&mut self, stmt: &Statement, current: &str) -> Option<String> {
        if let Statement::For {
            init,
            condition,
            next,
            body,
            raw_args,
            raw_tokens,
            span,
            ..
        } = stmt
            && matches!(condition, ExprNode::Command { .. })
            && !raw_args.is_empty()
        {
            self.push_frozen_loop_script_effects(*span, &[init, body, next], current);
            Some(self.push_frozen_loop_barrier(
                "for",
                condition,
                raw_args,
                raw_tokens.as_ref(),
                *span,
                current,
            ))
        } else {
            self.lower_for(stmt, current)
        }
    }

    /// Lower a `while`, or freeze it as an opaque barrier when its condition is
    /// a command substitution (`while [cond] {…}`).
    fn lower_while_or_frozen(&mut self, stmt: &Statement, current: &str) -> String {
        if let Statement::While {
            condition,
            body,
            raw_args,
            raw_tokens,
            span,
            ..
        } = stmt
            && matches!(condition, ExprNode::Command { .. })
            && !raw_args.is_empty()
        {
            self.push_frozen_loop_script_effects(*span, &[body], current);
            self.push_frozen_loop_barrier(
                "while",
                condition,
                raw_args,
                raw_tokens.as_ref(),
                *span,
                current,
            )
        } else {
            self.lower_while(stmt, current)
        }
    }

    /// Keep a barrier's runtime dispatch and end its analysis block when
    /// it cannot complete normally.
    fn lower_nonfallthrough_barrier(&mut self, stmt: &Statement, span: Span, current: &str) {
        self.push_plain_statement(current, stmt);
        self.block_mut(current).terminator = Some(Terminator::Return {
            value: None,
            value_word: None,
            span: Some(span),
            expr: None,
            braced: false,
        });
    }

    /// A literal namespace body consisting solely of a trusted ordinary
    /// return cannot complete normally in the caller's frame. Keep the
    /// dispatch and the separately analysed namespace body intact. A
    /// protected region must still be able to handle any exceptional code
    /// from dispatch, so this only claims absence of normal fall-through.
    fn namespace_body_must_return(&self, stmt: &Statement) -> bool {
        use crate::ir::{ExecutionNamespace, WordExpr};
        use tcl_registry::registry::ExactInvocationCompletion;

        if self.plain_command_dispatch || self.command_bindings.has_execution_trace() {
            return false;
        }
        let Statement::Barrier {
            span,
            tokens: Some(tokens),
            ..
        } = stmt
        else {
            return false;
        };
        let [
            WordExpr::Literal { text: head, .. },
            WordExpr::Literal {
                text: subcommand, ..
            },
            WordExpr::Literal {
                text: namespace, ..
            },
            WordExpr::BracedLiteral { text: body, .. },
        ] = tokens.words()
        else {
            return false;
        };
        let bindings = self.bindings_before_call(*span);
        if bindings.has_opaque_domain() {
            return false;
        }
        let Some(target) = bindings.resolved_embedded_head(head, &self.invocation_namespace) else {
            return false;
        };
        let args = [subcommand.as_str(), namespace.as_str(), body.as_str()];
        if !target.prepended.is_empty()
            || !self
                .registry
                .resolve_call(&target.command, &args, self.registry.own_surface_query())
                .is_some_and(|call| {
                    call.lowering_hook == Some(LoweringHookId::NamespaceEval)
                        && call
                            .sub
                            .is_some_and(|sub| sub.traits.contains(Traits::DECLARES_NAMESPACE))
                })
        {
            return false;
        }
        let Some(namespace) =
            crate::command_binding::qualify_execution_name(&self.invocation_namespace, namespace)
                .map(ExecutionNamespace::exact)
        else {
            return false;
        };
        let source = tcl_syntax::word_rules::WordValueRules::from_config(&self.config)
            .collapse_braced_word(body);
        let script = crate::lowering::command_at_time_script_with_config(&source, self.config);
        let ([command], None) = (script.commands.as_slice(), script.fatal_tail) else {
            return false;
        };
        if command.is_partial || !(1..=2).contains(&command.argv.len()) {
            return false;
        }
        let parts = CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(&source),
            self.config,
            command,
        );
        let [WordExpr::Literal { text: head, .. }, rest @ ..] = parts.words() else {
            return false;
        };
        let args = match rest {
            [] => &[][..],
            [WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. }] => {
                &[text.as_str()][..]
            }
            _ => return false,
        };
        bindings
            .resolved_embedded_head(head, &namespace)
            .is_some_and(|target| {
                target.prepended.is_empty()
                    && self.registry.exact_invocation_completion(
                        &target.command,
                        args,
                        self.registry.own_surface_query(),
                    ) == Some(ExactInvocationCompletion::Tcl(tcl_core_types::Code::Return))
            })
    }

    fn lower_return_statement(&mut self, stmt: &Statement, current: &str) -> String {
        let Statement::Return {
            span,
            value,
            value_word,
            expr,
            command_binding,
            braced,
        } = stmt
        else {
            unreachable!();
        };

        // Every substitution in the returned value runs before the frame
        // unwinds. Materialise its analysis effects before installing the
        // terminator.
        let current = self.push_embedded_control_effects(
            stmt,
            current,
            "return value invokes an opaque embedded command",
        );
        if let Some(binding) = command_binding {
            self.record_command_binding_site(CommandBindingSite {
                span: *span,
                binding: binding.clone(),
                shape: tcl_registry::release_compilation::InvocationShape::counted(usize::from(
                    value.is_some() || expr.is_some(),
                )),
            });
        }
        // No value, a braced one, or a literal word: nothing can raise before
        // the `return` itself completes with `TCL_RETURN`.
        if value.is_none()
            || *braced
            || matches!(
                value_word,
                Some(
                    crate::ir::WordExpr::Literal { .. } | crate::ir::WordExpr::BracedLiteral { .. }
                )
            )
        {
            self.plain_return_blocks.insert(current.clone());
        }
        self.block_mut(&current).terminator = Some(Terminator::Return {
            value: value.clone(),
            value_word: value_word.clone(),
            span: Some(*span),
            expr: expr.clone(),
            braced: *braced,
        });
        current
    }

    /// Materialise the variable effects of substitutions executed by a
    /// control statement before its terminator or dispatch is installed,
    /// with an edge for each jump of the loop around it they may make.
    /// Returns the block the statement goes on in.
    fn push_embedded_control_effects(
        &mut self,
        stmt: &Statement,
        current: &str,
        opaque_reason: &str,
    ) -> String {
        self.placing_barrier(current, |this| {
            this.read_embedded_control_effects(stmt, current, opaque_reason)
        })
    }

    fn read_embedded_control_effects(
        &mut self,
        stmt: &Statement,
        current: &str,
        opaque_reason: &str,
    ) -> String {
        let embedded = self.substitutions_of(stmt);
        let jumps = if self.tracks_jumps() {
            self.command_jumps(embedded.jumping_commands())
        } else {
            jumps::LoopJumps::default()
        };
        let current = &self.fork_jumps(current.to_owned(), jumps, stmt.span());
        let direct_effects = self.direct_upvar_effects(stmt);
        let embedded_effects = self.upvar_effects_from_commands(embedded.all_commands());
        if embedded.opaque {
            self.record_script_writes(stmt.span(), ScriptWrites::Any);
        }
        self.record_caller_frame_barrier(
            stmt.span(),
            &direct_effects,
            &embedded_effects,
            embedded.opaque,
        );
        self.record_alias_observed(stmt, &embedded, &direct_effects, &embedded_effects);
        let links = self.substituted_links_marker(stmt.span(), &embedded);
        self.block_mut(current).statements.extend(links);
        let EmbeddedSubstExtras {
            defs: extras,
            reads: mut extra_reads,
            liveness_reads,
            kept,
            elsewhere,
            opaque_global: opaque,
            unseen,
            receivers,
            rebound_barrier,
        } = self.embedded_subst_extras(stmt, &embedded, &embedded_effects);
        self.record_kept_reads(stmt.span(), kept);
        self.record_elsewhere(stmt.span(), elsewhere);
        self.receiver_calls
            .record(stmt.span(), receivers.unwrap_or_default());
        self.record_rebound_barrier(rebound_barrier);

        let links = self.substituted_link_commands(embedded.all_commands(), stmt.span());
        self.block_mut(current).statements.extend(links);
        if !embedded_effects.passed_names.is_empty() {
            self.block_mut(current)
                .statements
                .push(Self::passed_names_marker(
                    stmt.span(),
                    embedded_effects.passed_names,
                ));
        }
        if unseen {
            self.block_mut(current)
                .statements
                .push(Statement::unseen_call_marker(stmt.span()));
        }
        if opaque {
            self.block_mut(current).statements.push(Statement::Barrier {
                span: stmt.span(),
                reason: opaque_reason.to_owned(),
                command: "<global-frame-script>".to_owned(),
                canonical_command: None,
                args: Vec::new(),
                tokens: Some(crate::ir::CommandTokens::marker(
                    crate::ir::SyntheticMarker::GlobalFrameScript,
                )),
            });
        }
        extra_reads.extend(liveness_reads);
        self.record_script_words(&embedded, stmt.span(), |registry| {
            crate::ir_helpers::statement_word_steps(stmt, registry)
        });
        if !extras.is_empty() || !extra_reads.is_empty() {
            self.block_mut(current)
                .statements
                .push(Statement::word_effects(
                    stmt.span(),
                    (extras, extra_reads),
                    crate::ir::WordEffectsHost::Dispatch,
                ));
        }
        self.fork_jumps(current.clone(), jumps, stmt.span())
    }

    /// State what the substituting `words` of a loop's or a `try`'s variable
    /// lists and selectors read, and what they may bind. Tcl evaluates them
    /// once, before the statement dispatches; they are stated ahead of what the
    /// other words write, so that no such write hides the store they read.
    fn push_binder_words(&mut self, stmt: &Statement, words: Vec<&str>, current: &str) {
        if words.is_empty() {
            return;
        }
        let commands = crate::dynamic_names::Commands {
            registry: self.registry,
            declared: &self.command_bindings.declared_frame_effects(),
            global_frame: !self.is_proc_body,
            links: None,
            spelled_scripts: false,
        };
        let barrier = crate::dynamic_names::binder_words_barrier(stmt, commands, self.config);
        let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
            crate::var_refs::VarScanOptions {
                include_var_read_roles: true,
                recurse_cmd_substitutions: true,
                include_reads_before_write: false,
                element_qualified: true,
            },
            self.config,
        );
        let reads: BTreeSet<String> = words
            .into_iter()
            .flat_map(|word| scanner.scan_word(word, self.registry))
            .collect();
        self.computed_binders.insert(stmt.span(), barrier);
        self.block_mut(current)
            .statements
            .push(Statement::word_effects(
                stmt.span(),
                (Vec::new(), reads.into_iter().collect()),
                crate::ir::WordEffectsHost::Dispatch,
            ));
    }

    fn lower_script_statement(&mut self, stmt: &Statement, current: &str) -> Option<String> {
        self.mark_command_boundary(current, stmt);
        self.record_body_error_sites(stmt);
        match stmt {
            Statement::If { .. } => Some(self.lower_if(stmt, current)),
            Statement::For { .. } => self.lower_for_or_frozen(stmt, current),
            Statement::While { .. } => Some(self.lower_while_or_frozen(stmt, current)),
            Statement::Foreach { .. } => Some(self.lower_foreach_dispatch(stmt, current)),
            Statement::Catch { .. } => Some(self.lower_catch_dispatch(stmt, current)),
            Statement::Try { .. } => Some(self.lower_try_dispatch(stmt, current)),
            Statement::Switch { .. } => Some(self.lower_switch(stmt, current)),
            // A procedure of the module may answer to the name, and return here.
            Statement::Return { .. }
                if self.faithful_exceptions && !self.is_its_builtin("return") =>
            {
                let returns = self.new_block("return_builtin");
                let next = self.new_block("return_procedure");
                self.branch_to_any(current, &[returns.clone(), next.clone()], Some(stmt.span()));
                self.lower_return_statement(stmt, &returns);
                self.block_mut(&next)
                    .statements
                    .push(Statement::unseen_call_marker(stmt.span()));
                Some(next)
            }
            Statement::Return { .. } => Some(self.lower_return_statement(stmt, current)),
            Statement::Block { .. } if let Some(unread) = self.unread_built_script(stmt) => {
                Some(self.push_jumping_statement(&unread, current))
            }
            // Inline block: flatten the body's statements into the current
            // control-flow stream so SSA / codegen see them as plain inline
            // statements. Preserve any registry-described Tcl error context
            // with the original command span.
            Statement::Block {
                body,
                span,
                error_context,
                ..
            } => {
                // The statements of a script that `list` builds stand here.
                if (body.statements.first())
                    .is_some_and(|first| crate::carried::is_carried(first.span()))
                {
                    self.built_elsewhere.insert(*span);
                }
                if let Some(context) = error_context {
                    self.inline_body_error_sites
                        .push(crate::cfg::InlineBodyErrorSite {
                            span: *span,
                            context: crate::cfg::BodyErrorContext::Registry(*context),
                            region: *span,
                            compiled: crate::cfg::CompiledAt::NEVER,
                        });
                }
                let owns_inline_region = self
                    .command_boundary_sites
                    .get(current)
                    .is_some_and(|site| site.span == *span);
                if !self.faithful_exceptions && owns_inline_region {
                    let owner = self.command_boundary_sites.get(current).cloned();
                    let body_block = self.new_block("inline_block_body");
                    let continuation = self.new_block("inline_block_end");
                    self.ensure_goto(current, &body_block, Some(*span));
                    self.command_boundary_continuations
                        .insert(current.to_owned(), continuation.clone());
                    if let Some(tail) = self.lower_body(owner.as_ref(), body, &body_block) {
                        self.ensure_goto(&tail, &continuation, Some(*span));
                    }
                    Some(continuation)
                } else {
                    self.lower_script(body, current)
                }
            }
            // `return -options …` / `return {*}…args` lower to a
            // Statement::Barrier, but still unconditionally exit the proc
            // in analysis builds.
            Statement::Barrier { span, .. }
                if self.faithful_exceptions
                    && (stmt.is_return_barrier() || self.namespace_body_must_return(stmt)) =>
            {
                self.lower_nonfallthrough_barrier(stmt, *span, current);
                Some(current.to_owned())
            }
            other => Some(self.push_jumping_statement(other, current)),
        }
    }

    /// The command `stmt` itself where lowering read it as the script `list`
    /// builds (`eval [list set x 1]`, `{*}[list set x 1]`), but `list` may be
    /// another command than the builtin: what it runs is not known.
    fn unread_built_script(&self, stmt: &Statement) -> Option<Statement> {
        let Statement::Block {
            span,
            tokens: Some(tokens),
            ..
        } = stmt
        else {
            return None;
        };
        if !self.faithful_exceptions {
            return None;
        }
        let (command, args) = tokens.argv_texts.split_first()?;
        let built = tokens.argv_texts.last()?;
        let script = built.strip_prefix('[')?.strip_suffix(']')?;
        let bindings = self.bindings_before_call(*span);
        crate::ir_helpers::commands_of_script(script, self.registry, None)
            .all_commands()
            .filter_map(|words| words.first()?.literal())
            .any(|head| !bindings.is_the_builtin(head, &self.invocation_namespace, self.registry))
            .then(|| Statement::Barrier {
                span: *span,
                reason: "a script that another command than `list` may build".to_owned(),
                command: command.clone(),
                canonical_command: None,
                args: args.to_vec(),
                tokens: Some(tokens.clone()),
            })
    }

    /// Whether this build lowers the `switch` `stmt` to a chain of branches
    /// ([`switch_is_flattened`]); for bytecode, only a form the release
    /// compiles, any other running as the command.
    fn flattens_switch(&self, stmt: &Statement) -> bool {
        switch_is_flattened(stmt, self.registry, &self.config)
            && (self.faithful_exceptions
                || release_compiles_switch(stmt, self.registry) != Some(false))
    }

    /// Record the `errorInfo` frame each body of the structured control
    /// command `stmt` adds where the release runs the command rather than
    /// compiling it, and where it compiles it ([`InlineBodyErrorSite`]).
    fn record_body_error_sites(&mut self, stmt: &Statement) {
        use crate::cfg::{BodyErrorContext, CompiledAt};
        let mut sites: Vec<(BodyErrorContext, Span)> = Vec::new();
        let compiled = match stmt {
            Statement::Foreach {
                body_span,
                is_lmap,
                is_dict_iteration: false,
                is_array_iteration: false,
                is_file_iteration: false,
                raw_args,
                raw_tokens,
                ..
            } => {
                let command = if *is_lmap { "lmap" } else { "foreach" };
                sites.push((BodyErrorContext::LoopBody(command), *body_span));
                release_compiles_control(self.registry, command, raw_args, raw_tokens.as_ref())
            }
            Statement::While {
                body_span,
                raw_args,
                raw_tokens,
                ..
            } => {
                sites.push((BodyErrorContext::LoopBody("while"), *body_span));
                release_compiles_control(self.registry, "while", raw_args, raw_tokens.as_ref())
            }
            Statement::For {
                init_span,
                next_span,
                body_span,
                raw_args,
                raw_tokens,
                ..
            } => {
                sites.push((
                    BodyErrorContext::Clause("\"for\" initial command"),
                    *init_span,
                ));
                sites.push((
                    BodyErrorContext::Clause("\"for\" loop-end command"),
                    *next_span,
                ));
                sites.push((BodyErrorContext::LoopBody("for"), *body_span));
                release_compiles_control(self.registry, "for", raw_args, raw_tokens.as_ref())
            }
            Statement::If {
                clauses, else_span, ..
            } => {
                sites.extend(
                    clauses
                        .iter()
                        .map(|clause| (BodyErrorContext::Script, clause.body_span)),
                );
                sites.extend(else_span.map(|span| (BodyErrorContext::Script, span)));
                CompiledAt::ALWAYS
            }
            Statement::Switch { arms, .. } if self.flattens_switch(stmt) => {
                sites.extend(arms.iter().filter_map(|arm| {
                    arm.body_span
                        .map(|body| (BodyErrorContext::Arm(arm.pattern_span), body))
                }));
                CompiledAt::ALWAYS
            }
            _ => return,
        };
        let span = stmt.span();
        self.inline_body_error_sites
            .extend(
                sites
                    .into_iter()
                    .map(|(context, region)| crate::cfg::InlineBodyErrorSite {
                        span,
                        context,
                        region,
                        compiled,
                    }),
            );
    }

    /// Associate `block` with the explicit structured-command site retained by
    /// lowering for `stmt`. Statements without such a site are deliberately not
    /// inferred from their source text.
    fn mark_command_boundary(&mut self, block: &str, stmt: &Statement) {
        if let Some(site) = self
            .command_binding_sites
            .iter()
            .rev()
            .find(|site| site.span == stmt.span())
            .cloned()
        {
            self.command_boundary_sites.insert(block.to_owned(), site);
        }
    }

    /// Lower `body`, a script the structured command `owner` evaluates, into
    /// `entry`, recording the blocks that run it.
    fn lower_body(
        &mut self,
        owner: Option<&CommandBindingSite>,
        body: &Script,
        entry: &str,
    ) -> Option<String> {
        let block_count = |builder: &Self| {
            u32::try_from(builder.block_ids.len()).expect("CFG block count fits in u32")
        };
        let nested_from = block_count(self);
        let tail = self.lower_script(body, entry);
        if let Some(site) = owner {
            self.body_scripts.push(crate::cfg::BodyScript {
                owner: site.clone(),
                entry: self.bid(entry),
                nested: nested_from..block_count(self),
            });
        }
        tail
    }

    /// Propagate an established owner to a helper block which emits the same
    /// structured command's synthetic runtime boundary.
    fn copy_command_boundary(&mut self, owner: &str, block: &str) {
        if let Some(site) = self.command_boundary_sites.get(owner).cloned() {
            self.command_boundary_sites.insert(block.to_owned(), site);
        }
    }

    fn lower_script_inner(&mut self, script: &Script, block_name: &str) -> Option<String> {
        let mut current = block_name.to_owned();
        // The block the *main* (reachable) path ends in once it hits an
        // unconditional terminator — everything after is dead code captured
        // in orphan blocks, and the script does not fall through to its
        // caller — with the number of throw points recorded by then.
        let mut main_terminal: Option<(String, usize)> = None;
        // A `catch` body's request is for this script alone, not for those it
        // holds; a `try` body's holds for every script inside it.
        let split = match self.split_region {
            Some(region) if region.nested() => Some(region),
            _ => self.split_region.take(),
        };

        for (index, stmt) in script.statements.iter().enumerate() {
            if let Some(region) = split
                && index > 0
                && self.block_mut(&current).terminator.is_none()
                && !(region.selective() && self.leaves_from_the_state_before(stmt))
            {
                let next = self.new_block(region.step());
                self.copy_command_boundary(block_name, &next);
                self.ensure_goto(&current, &next, Some(stmt.span()));
                self.split_parent.insert(next.clone(), current.clone());
                let ended = std::mem::replace(&mut current, next);
                let point = self.split_point(ended, stmt);
                if !region.selective() || point.may_leave() {
                    self.split_points.push(point);
                }
            }
            // If the current block is already terminated, subsequent
            // statements are dead code.  Route them into a fresh orphan
            // block with no incoming edge (rather than dropping them) so
            // SCCP marks it unreachable and O107 can flag the dead code.
            if self.block_mut(&current).terminator.is_some() {
                if main_terminal.is_none() {
                    let throws = self.throw_blocks.as_ref().map_or(0, Vec::len);
                    main_terminal = Some((current.clone(), throws));
                }
                current = self.new_block("unreachable");
            }

            // `break` / `continue` inside a loop body lower to a CFG edge to
            // the loop's exit / continue target, so the loop-exit block stays
            // reachable (a `while 1 { … break }` post-loop block is live).
            if self.lower_loop_jump(&current, stmt) {
                continue;
            }
            current = self.lower_script_statement(stmt, &current)?;
        }

        // Always return the block control finally rests in, even when it is
        // terminated by a straight-line `return`/`error`.
        // `build_function` then appends a synthetic (unreachable) `exit` block
        // via `ensure_goto` (a no-op on the already-terminated block).
        // Termination is tracked separately in
        // `last_terminal_block` so `lower_try`
        // can source an on-error edge from a body that ended without an explicit
        // `error`/`throw`.  Nested control-flow lowerings still signal "no
        // continuation" by returning `None` (propagated through this loop's
        // `?` / explicit-`None` arms).
        // The script leaves where its main path ends, not in the dead code
        // after it, and the dead code holds no throw point: a `try` handler is
        // thrown to from there, so in `try {return r3; set y 1} on return {}
        // {…}` the handler's source is the block of `return r3`, never the
        // orphan block of `set y 1`, which no path reaches.
        self.last_terminal_block = match main_terminal {
            Some((block, throws)) => {
                if let Some(blocks) = self.throw_blocks.as_mut() {
                    blocks.truncate(throws);
                }
                Some(block)
            }
            None => self
                .block_mut(&current)
                .terminator
                .is_some()
                .then(|| current.clone()),
        };
        Some(current)
    }

    /// Dispatch `Foreach` — dict for/map, opaque top-level, or inlined.
    fn lower_foreach_dispatch(&mut self, stmt: &Statement, current: &str) -> String {
        let Statement::Foreach {
            is_dict_iteration,
            is_array_iteration,
            is_file_iteration,
            raw_args,
            raw_tokens,
            iterators,
            is_lmap,
            span,
            ..
        } = stmt
        else {
            unreachable!();
        };

        let words = iterators.iter().filter_map(|it| it.vars_word.as_deref());
        self.push_binder_words(stmt, words.collect(), current);
        // Foreach/lmap list words substitute once, before the header binds
        // any iteration variables; the back edge only advances the iterators.
        let current = &self.push_embedded_control_effects(
            stmt,
            current,
            "foreach list runs an unreadable script at the global frame",
        );

        // `array for {k v} arr body` (Tcl 9.0): the body runs in the caller's
        // frame, so the analysis CFG inlines it (shared reaching-defs / const
        // lattice, loop vars bound) while codegen barriers it to the
        // `::tcl::array::for` ensemble invoke the array hook resolves — keeping
        // the emitted bytecode byte-identical to C Tcl.
        if *is_array_iteration {
            if self.faithful_exceptions {
                return self.lower_foreach(stmt, current);
            }
            self.block_mut(current).statements.push(Statement::Barrier {
                span: *span,
                reason: "array for".into(),
                command: "array".into(),
                canonical_command: None,
                args: raw_args.clone(),
                tokens: raw_tokens.clone(),
            });
            return current.to_owned();
        }

        // `foreachLine` is a library procedure: bytecode calls it.
        if *is_file_iteration && !self.faithful_exceptions {
            self.block_mut(current).statements.push(Statement::Barrier {
                span: *span,
                reason: "foreachLine".into(),
                command: raw_tokens
                    .as_ref()
                    .and_then(|tokens| tokens.argv_texts.first())
                    .map_or("foreachLine", String::as_str)
                    .into(),
                canonical_command: None,
                args: raw_args.clone(),
                tokens: raw_tokens.clone(),
            });
            return current.to_owned();
        }

        if *is_dict_iteration && !raw_args.is_empty() {
            // `dict for`/`dict map {k v} $d body`: the body runs in the caller's
            // frame, so the analysis CFG inlines it (shared reaching-defs / const
            // lattice, loop vars bound, and — crucially — the body's *own* control
            // flow lowered into real blocks, so a read nested inside an `if` /
            // `while` / `catch` body is a first-class SSA use). Codegen barriers it
            // to the `::tcl::dict::for`/`::tcl::dict::map` ensemble invoke below,
            // keeping the emitted bytecode byte-identical to C Tcl. Mirrors the
            // `array for` split above. Without the inlined body, a command-name or
            // brace-nested `$var` read the shallow barrier-word scan can't see is
            // lost, so the loop's outer reads look dead.
            if self.faithful_exceptions {
                return self.lower_foreach(stmt, current);
            }
            let sub = if *is_lmap { "map" } else { "for" };
            let qual_cmd = format!("::tcl::dict::{sub}");
            // The barrier re-emits `::tcl::dict::for {vars} $dict {body}` — the
            // source `dict for …` tokens with the `for`/`map` subcommand word
            // dropped — so the braced var-list / body push verbatim and the
            // `$dict` argument substitutes (else the body's command subs are
            // evaluated once, before the loop variables exist).
            let args = raw_args[1..].to_vec();
            let tokens = raw_tokens
                .as_ref()
                .map_or_else(|| all_str_tokens(&qual_cmd, &args), |t| drop_word(t, 1));
            self.block_mut(current).statements.push(Statement::Barrier {
                span: *span,
                reason: "dict for/map".into(),
                command: qual_cmd,
                canonical_command: None,
                args,
                tokens: Some(tokens),
            });
            return current.to_owned();
        }

        let has_qualified_vars = iterators
            .iter()
            .any(|it| it.vars.iter().any(|v| v.starts_with("::")));

        // Keep qualified binders opaque for codegen, which needs to preserve
        // the namespace variable rather than allocate a local slot.
        if (!self.inline_loops && !raw_args.is_empty())
            || (has_qualified_vars && !self.faithful_exceptions)
        {
            let cmd = if *is_lmap { "lmap" } else { "foreach" };
            let loop_vars: Vec<String> = iterators.iter().flat_map(|it| it.vars.clone()).collect();
            self.block_mut(current).statements.push(Statement::Call {
                span: *span,
                command: cmd.into(),
                canonical_command: None,
                args: raw_args.clone(),
                defs: loop_vars,
                reads: vec![],
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: Some(frozen_loop_tokens(cmd, raw_args, raw_tokens.as_ref())),
                foreach_groups: None,
            });
            return current.to_owned();
        }

        self.lower_foreach(stmt, current)
    }

    /// Dispatch `Catch` — inlined into real blocks, or deferred opaque.
    ///
    /// Mirrors [`Self::lower_try_dispatch`]. Inlining is what lets the
    /// ordinary emitters compile the body, so its variables reach the LVT and
    /// the optimiser can see inside it (#2207); the opaque arm stays for the
    /// shapes that cannot be lowered faithfully.
    ///
    /// `{*}` expansion keeps the opaque path: the body word is re-parsed by
    /// the inline emitters, and `parse_cmd_parts` splits an adjacent
    /// `{*}$args` into a literal `*` and `$args`, changing the callee's argv.
    /// A qualified result/options variable keeps it too — those are not frame
    /// locals, so the store the inline form emits would address the wrong
    /// variable.
    fn lower_catch_dispatch(&mut self, stmt: &Statement, current: &str) -> String {
        let current = &self.push_embedded_control_effects(
            stmt,
            current,
            "catch header invokes an opaque embedded command",
        );
        let Statement::Catch { body, raw_args, .. } = stmt else {
            unreachable!();
        };

        let expands = raw_args.iter().any(|arg| arg.contains("{*}"));
        // The destination words have to be written as plain scalar locals.
        // Lowering normalises `$dst` to `dst` and `a(key)` to `a`, so the
        // names alone no longer say what was written: inlining
        // `catch {…} $dst` would store into `dst` rather than into the
        // variable it names, and `catch {…} a(key)` into a scalar `a`.
        let indirect_destination = raw_args
            .iter()
            .skip(1)
            .any(|word| !is_plain_local_destination(word));

        if !self.is_proc_body
            || raw_args.is_empty()
            || body.statements.is_empty()
            || expands
            || indirect_destination
            || !self.catch_body_is_one_block(body)
        {
            self.emit_opaque_catch(stmt, current);
            return current.to_owned();
        }

        self.lower_catch(stmt, current)
    }

    /// Whether a `catch` body lowers to a single straight-line block.
    ///
    /// The inline emitter compiles the body itself, so that it can leave the
    /// last statement's value on the stack for `catch`'s result variable
    /// rather than popping it as the ordinary block walk would. That only
    /// works while the body *is* one block: anything that terminates a block
    /// — `error`, `throw`, `return`, `break`, `continue`, `exit` — splits the
    /// body, and the split-off part would fall outside the exception range
    /// and escape the `catch` entirely.
    ///
    /// The terminator set is the registry's [`Traits::TERMINATES_BLOCK`], not
    /// a name list here. Nested control flow needs its own blocks for the
    /// same reason and is rejected too.
    fn catch_body_is_one_block(&self, body: &Script) -> bool {
        body.statements.iter().all(|s| match s {
            Statement::If { .. }
            | Statement::For { .. }
            | Statement::While { .. }
            | Statement::Foreach { .. }
            | Statement::Catch { .. }
            | Statement::Try { .. }
            | Statement::Switch { .. }
            | Statement::Block { .. }
            | Statement::UpFrame { .. }
            | Statement::Return { .. } => false,
            // The bytecode target keeps a `try` whole, one statement that
            // leaves one value.
            Statement::Barrier { command, .. } => self
                .registry
                .get(command)
                .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Try)),
            Statement::Call { command, .. } => !self
                .registry
                .get(command)
                .is_some_and(|spec| spec.traits.contains(Traits::TERMINATES_BLOCK)),
            _ => true,
        })
    }

    /// Emit an opaque `catch` call, with the effects of its body ahead of it.
    ///
    /// The body runs inside the statement and stops at its first error, so every
    /// name it writes is a may-definition, and what its commands do to the frame
    /// ([`Self::opaque_script_effects`]) goes ahead of the call, which assigns
    /// its result and options variables once the body has finished.
    fn emit_opaque_catch(&mut self, stmt: &Statement, current: &str) {
        let Statement::Catch {
            body,
            result_var,
            options_var,
            raw_args,
            span,
            tokens,
            ..
        } = stmt
        else {
            unreachable!();
        };

        let mut written = BTreeSet::new();
        crate::ssa::nested_writes(body, self.registry, &mut written);
        for effect in self.opaque_script_effects(
            *span,
            &[body],
            written,
            false,
            "a command the catch body runs may write any name",
        ) {
            self.block_mut(current).statements.push(effect);
        }
        self.record_caught_steps(stmt);
        let mut catch_defs: Vec<String> = result_var.iter().chain(options_var).cloned().collect();
        self.observe_scalars_of_bound_elements(catch_defs.iter(), raw_args);
        dedup_preserve_order(&mut catch_defs);
        // Preserve ``tokens`` on the synthetic ``Statement::Call``
        // so the codegen's eval-fallback can detect the braced
        // body word and re-wrap it in ``{…}`` when reconstructing
        // the script for ``tcl_eval``.  Without this,
        // ``catch {$undef} msg`` would lower to ``catch $undef
        // msg`` and the var-read trap would fire before catch
        // could intercept it.
        let call = Statement::Call {
            span: *span,
            command: "catch".into(),
            canonical_command: None,
            args: raw_args.clone(),
            defs: catch_defs,
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: tokens.clone(),
            foreach_groups: None,
        };
        self.record_scripts_of_whole_body(&call);
        self.block_mut(current).statements.push(call);
        self.opaque_catch_bodies.insert(*span, body.clone());
    }

    /// Dispatch `Try` — deferred opaque or inlined.
    fn lower_try_dispatch(&mut self, stmt: &Statement, current: &str) -> String {
        if let Statement::Try { handlers, .. } = stmt {
            let words = handlers.iter().flat_map(TryHandler::substituted_words);
            self.push_binder_words(stmt, words.collect(), current);
        }
        // Header words substitute before either the generic invocation or
        // the inlined body begins, and may mutate this frame through a handler.
        let current = &self.push_embedded_control_effects(
            stmt,
            current,
            "try header invokes an opaque embedded command",
        );
        let Statement::Try {
            handlers,
            finally_body,
            raw_args,
            body,
            span,
            ..
        } = stmt
        else {
            unreachable!();
        };

        let defer = !self.inline_loops
            && !raw_args.is_empty()
            && (!handlers.is_empty() || finally_body.is_none());

        if defer {
            // As an opaque `catch`: what the body, the handlers and the
            // `finally` script write is a may-definition, since each stops at
            // its first error, and a handler's variables are set only when it
            // runs.
            let mut written = BTreeSet::new();
            let mut scripts: Vec<&Script> = vec![body];
            for handler in handlers {
                written.extend(handler.var_name.iter().cloned());
                written.extend(handler.options_var.iter().cloned());
                scripts.push(&handler.body);
            }
            scripts.extend(finally_body.as_ref());
            for script in &scripts {
                crate::ssa::nested_writes(script, self.registry, &mut written);
            }
            for effect in self.opaque_script_effects(
                *span,
                &scripts,
                written,
                false,
                "a command the try body or its handlers run may write any name",
            ) {
                self.block_mut(current).statements.push(effect);
            }
            self.record_caught_steps(stmt);
            self.block_mut(current).statements.push(Statement::Call {
                span: *span,
                command: "try".into(),
                canonical_command: None,
                args: raw_args.clone(),
                defs: Vec::new(),
                reads: vec![],
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: None,
                foreach_groups: None,
            });
            return current.to_owned();
        }

        self.lower_try(stmt, current)
    }
}

/// The step that sets the variables `script` gives a constant before any
/// command that may fail: `catch {set p 1; if {$x} {…}}` leaves `p` set
/// wherever it stops (#3559).
fn leading_constants(script: &Script) -> Option<crate::cfg::CaughtStep> {
    let names: BTreeSet<String> = script
        .statements
        .iter()
        .map_while(|stmt| match stmt {
            Statement::AssignConst {
                name, name_braced, ..
            } if !crate::ssa::is_dynamic_write_target(name, *name_braced) => {
                Some(normalise_var_name(name).to_owned())
            }
            _ => None,
        })
        .collect();
    let first = script.statements.first().filter(|_| !names.is_empty())?;
    Some(crate::cfg::CaughtStep::Call(Box::new(first.clone()), names))
}

/// The variable `stmt`, an assignment of a carried script, writes. The words
/// of the statement that runs the script do not show it.
fn carried_assignment(stmt: &Statement) -> Option<String> {
    let (Statement::AssignConst {
        name, name_braced, ..
    }
    | Statement::AssignExpr {
        name, name_braced, ..
    }
    | Statement::AssignValue {
        name, name_braced, ..
    }
    | Statement::Incr {
        name, name_braced, ..
    }) = stmt
    else {
        return None;
    };
    (crate::carried::is_carried(stmt.span())
        && !crate::ssa::is_dynamic_write_target(name, *name_braced))
    .then(|| normalise_var_name(name).to_owned())
}

/// The names a statement that destroys variables names, `None` for any other.
pub(crate) fn destroyed_names(stmt: &Statement, registry: &CommandRegistry) -> Option<Vec<String>> {
    let Statement::Call { command, args, .. } = stmt else {
        return None;
    };
    registry
        .get(command)
        .is_some_and(|spec| spec.traits.contains(Traits::DESTROYS_VARIABLE))
        .then(|| args.clone())
}

// Public API

/// Every spelling a call site may use for the procedure named `qname`.
///
/// A qualified definition is reachable by its absolute name, by its bare
/// tail, **and** by any `::`-boundary suffix in between: written from
/// `::other`, the word `demo::setdef` resolves relative to the current
/// namespace first and then falls back to `::demo::setdef`, so that
/// spelling has to key the same summary — otherwise the relative-qualified
/// spelling silently misses the caller-frame defs the bare and absolute
/// spellings pick up.
///
/// Registering a suffix is the same over-approximation the bare tail
/// already was: a same-named proc in a different namespace can claim the
/// key. The consequence is a *widened* `defs` list at a call site, which
/// only ever silences a warning.
#[must_use]
pub fn qualified_lookup_keys(qname: &str) -> Vec<String> {
    let mut keys = vec![qname.to_owned()];
    let mut push = |key: &str| {
        if !key.is_empty() && !keys.iter().any(|k| k == key) {
            keys.push(key.to_owned());
        }
    };
    // `::demo::setdef` → `demo::setdef` → `setdef`: drop one leading
    // namespace segment at a time, so every relative spelling of the same
    // definition keys the same summary.
    let mut rest = qname.trim_start_matches("::");
    push(rest);
    while let Some((_, tail)) = rest.split_once("::") {
        let tail = tail.trim_start_matches("::");
        push(tail);
        rest = tail;
    }
    keys
}

/// Scan a module for procedures with a caller-frame effect
/// (`upvar` / `uplevel`), returning a map from command name to its
/// [frame-effect summary][UpvarInfo].  Every spelling a call site may use
/// ([`qualified_lookup_keys`]) is registered so the lookup does not depend
/// on how the caller happened to write the name.
#[must_use]
pub fn detect_upvar_procs(module: &Module) -> HashMap<String, UpvarInfo> {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    detect_upvar_procs_with_registry(module, registry)
}

/// Scan caller-frame effects against the exact registry that lowered
/// `module`.
#[must_use]
pub fn detect_upvar_procs_with_registry(
    module: &Module,
    registry: &CommandRegistry,
) -> HashMap<String, UpvarInfo> {
    let (command_bindings, alias_trace) =
        ModuleCommandBindings::analyse_with_alias_trace(module, registry);
    detect_upvar_procs_with_bindings(module, registry, &command_bindings, alias_trace)
}

/// Scan caller-frame effects using the module binding summary already
/// prepared by the whole-module CFG pipeline.
fn detect_upvar_procs_with_bindings(
    module: &Module,
    registry: &CommandRegistry,
    command_bindings: &ModuleCommandBindings,
    alias_trace: bool,
) -> HashMap<String, UpvarInfo> {
    let rules = tcl_syntax::word_rules::WordValueRules::of_dialect_name(module.dialect.as_deref());
    let bodies = called_bodies::procedure_bodies(
        module,
        registry,
        command_bindings,
        &ReadScripts::default(),
    );
    let own = bodies
        .iter()
        .map(|body| {
            collect_procedure_upvars(
                body,
                registry,
                command_bindings,
                rules,
                &mut global_write_info::BodySubstitutions::new(registry),
                alias_trace,
            )
        })
        .collect();
    let own = handed_scripts::with_handed_effects(
        &bodies,
        own,
        handed_scripts::SummaryContext {
            registry,
            bindings: command_bindings,
            rules,
            alias_trace,
        },
    );
    compose_procedure_upvars(module, &own)
}

fn collect_procedure_upvars(
    body: &called_bodies::ProcedureBody<'_>,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
    rules: tcl_syntax::word_rules::WordValueRules,
    substitutions: &mut global_write_info::BodySubstitutions<'_>,
    alias_trace: bool,
) -> UpvarInfo {
    let procedure = body.procedure;
    let mut info = upvar_info::collect_upvar_targets_with_bindings(
        &body.body,
        &procedure.params,
        registry,
        bindings,
        &procedure.execution_namespace,
        substitutions,
        alias_trace,
    );
    info.script_params.clone_from(&body.script_params);
    info.passthrough_param =
        crate::inline_uplevel::param_body_passthrough_param(procedure, registry);
    if body.scripts.applies_an_unread_lambda(&procedure.params) {
        info.note_called_command(ComputedCommand::InText);
    }
    info.param_defaults = upvar_info::name_param_defaults(&info, &procedure.params_raw, rules);
    let classes = CfgCommandClasses::from_registry(registry);
    let jumps = jumps::body_jumps(
        &body.body,
        &procedure.params,
        procedure.execution_namespace.as_str(),
        &classes,
        bindings,
        substitutions,
    );
    info.loop_jumps = jumps.own;
    info.jump_scripts = jumps.script_params;
    info.tail_calls = jumps.tail_calls;
    info.outer_jumps = jumps.beyond;
    // The appended scripts run before the exit, not after the body.
    if !info.is_empty()
        && matches!(body.body, std::borrow::Cow::Borrowed(_))
        && upvar_info::leaves_before_writing(procedure, registry, |statement| {
            flow_facts_stmt_with_classes(statement, &classes).1 != Completion::Normal
        })
    {
        info.first_exit = upvar_info::FirstExit::BeforeWrites;
    }
    info
}

fn compose_procedure_upvars(
    module: &Module,
    own: &[handed_scripts::SummarisedBody<'_>],
) -> HashMap<String, UpvarInfo> {
    let mut result: HashMap<String, UpvarInfo> = HashMap::new();
    // Keep the current lexical ordering for short lookup keys shared by
    // more than one procedure.
    let mut by_name = HashMap::new();
    for body in own {
        for key in qualified_lookup_keys(&body.name) {
            by_name.insert(key, (&*body.name, &body.info, &*body.params));
        }
    }
    let has_deep_effects = own
        .iter()
        .any(|body| !body.info.beyond_caller.is_empty() || body.info.runs_computed_command());
    let mut calls = HashMap::new();
    let mut from_selected_frame = HashMap::new();
    let mut composed = HashMap::new();
    for body in own {
        let (qname, own_info) = (&*body.name, &body.info);
        let mut info = own_info.clone();
        for (callee, constructed) in &own_info.uplevel_forwarded_calls {
            if let Some((_, callee_info, callee_params)) = by_name.get(callee.as_str()) {
                upvar_info::compose_forwarded(callee_info, callee_params, constructed, &mut info);
            } else {
                // The forwarded command still runs in the caller's frame.
                info.caller_frame_opaque_writes = true;
                info.caller_frame_opaque_reads = true;
            }
        }
        if has_deep_effects {
            from_selected_frame.insert(
                qname,
                own_info
                    .selected_frame_calls
                    .iter()
                    .filter_map(|callee| by_name.get(callee.as_str()))
                    .map(|(name, _, _)| *name)
                    .collect(),
            );
            calls.insert(
                qname,
                own_info
                    .plain_calls
                    .union(&own_info.selected_frame_calls)
                    .filter_map(|callee| by_name.get(callee.as_str()))
                    .map(|(name, _, _)| (*name).to_owned())
                    .collect(),
            );
        }
        // The call edges are local to the composition pass, apart from the
        // frame effects that callers consume.
        info.plain_calls.clear();
        info.selected_frame_calls.clear();
        composed.insert(qname, info);
    }
    if has_deep_effects {
        compose_frame_calls(&calls, &from_selected_frame, &mut composed);
    }
    compose_tail_call_jumps(&mut composed);

    for body in own.iter().filter(|body| !body.is_lambda()) {
        let qname = &*body.name;
        let info = composed.remove(qname).expect("composed procedure");
        if info.is_empty() {
            continue;
        }
        for key in qualified_lookup_keys(qname) {
            if key == qname {
                continue;
            }
            result.insert(key, info.clone());
        }
        result.insert(qname.to_owned(), info);
    }
    for qname in &module.redefined_procedures {
        let opaque = UpvarInfo {
            has_unresolvable_caller_target: true,
            caller_frame_opaque_writes: true,
            caller_frame_opaque_reads: true,
            frame_reach: FrameReach::PastTheCaller,
            loop_jumps: jumps::LoopJumps::EITHER,
            beyond_caller: BTreeSet::from([tcl_registry::frame_effect::FrameLevel::Dynamic]),
            ..UpvarInfo::default()
        };
        for key in qualified_lookup_keys(qname) {
            result.insert(key, opaque.clone());
        }
    }
    result
}

/// Give each procedure the jumps of those it leaves for by `tailcall`, and
/// those a procedure makes further out than its own call.
fn compose_tail_call_jumps(summaries: &mut HashMap<&str, UpvarInfo>) {
    // Which procedure is that many calls out is not followed: any may be.
    let mut outer = jumps::LoopJumps::default();
    for info in summaries.values_mut() {
        outer.add(std::mem::take(&mut info.outer_jumps));
    }
    if outer.any() {
        for info in summaries.values_mut() {
            info.loop_jumps.add(outer);
        }
    }
    let calls: Vec<(&str, BTreeSet<String>)> = summaries
        .iter_mut()
        .map(|(name, info)| (*name, std::mem::take(&mut info.tail_calls)))
        .filter(|(_, callees)| !callees.is_empty())
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for (name, callees) in &calls {
            let before = summaries[name].loop_jumps;
            let mut jumps = before;
            for info in callees
                .iter()
                .filter_map(|name| summaries.get(name.as_str()))
            {
                jumps.add(info.loop_jumps);
            }
            if jumps != before {
                summaries.get_mut(name).expect("caller summary").loop_jumps = jumps;
                changed = true;
            }
        }
    }
}

/// Carry a callee's selection one frame towards the caller on each
/// ordinary call. An effect at level 1 lands in the calling procedure and
/// has no remaining distance to propagate. A call that a script in another
/// frame makes (`from_selected_frame`) starts from that frame, so its
/// distance is not placed. Recursive components widen only when a selection
/// can travel around the component.
fn compose_frame_calls(
    calls: &HashMap<&str, BTreeSet<String>>,
    from_selected_frame: &HashMap<&str, BTreeSet<&str>>,
    summaries: &mut HashMap<&str, UpvarInfo>,
) {
    use tcl_registry::frame_effect::FrameLevel;

    let names: Vec<_> = calls.keys().copied().collect();
    for component in crate::interprocedural::procedure_components(&names, calls) {
        let recursive = component.len() > 1 || calls[component[0]].contains(component[0]);
        for caller in &component {
            let carried: BTreeSet<FrameLevel> = calls[caller]
                .iter()
                .filter(|callee| !recursive || component.binary_search(&callee.as_str()).is_err())
                .flat_map(|callee| {
                    let selected = from_selected_frame[caller].contains(callee.as_str());
                    summaries[callee.as_str()]
                        .beyond_caller
                        .iter()
                        .map(move |level| match level {
                            FrameLevel::Relative(_) if selected => FrameLevel::Dynamic,
                            level => *level,
                        })
                })
                .collect();
            let computed = calls[caller]
                .iter()
                .map(|callee| summaries[callee.as_str()].computed_command)
                .max()
                .unwrap_or_default();
            let info = summaries.get_mut(*caller).expect("caller summary");
            info.note_called_command(computed);
            for level in carried {
                let remaining = match level {
                    FrameLevel::Relative(distance) => FrameLevel::Relative(distance - 1),
                    level => level,
                };
                if remaining.is_caller_frame() {
                    info.caller_frame_opaque_writes = true;
                } else {
                    upvar_info::widen_beyond_caller(info, remaining);
                }
                info.caller_frame_opaque_reads = true;
            }
        }
        let computed = component
            .iter()
            .map(|name| summaries[name].computed_command)
            .max()
            .unwrap_or_default();
        if recursive && computed != ComputedCommand::None {
            for name in &component {
                let info = summaries
                    .get_mut(*name)
                    .expect("recursive procedure summary");
                info.note_called_command(computed);
            }
        }
        if recursive
            && component
                .iter()
                .any(|name| !summaries[name].beyond_caller.is_empty())
        {
            for name in component {
                let info = summaries
                    .get_mut(name)
                    .expect("recursive procedure summary");
                upvar_info::widen_beyond_caller(info, FrameLevel::Dynamic);
                info.caller_frame_opaque_reads = true;
            }
        }
    }
}

/// Module-wide CFG-determining context: the upvar-procs map, the
/// parameter-list map, the global-write-procs map, and the closed command
/// binding state
/// ([`global_write_info::detect_global_write_procs`]) [`prepare_cfg_context`]
/// returns. The single canonical definition [`crate::compilation_unit`]
/// reuses for its own `CfgContext` alias, so the two never drift apart.
pub type CfgContext = (
    HashMap<String, UpvarInfo>,
    HashMap<String, Vec<String>>,
    HashMap<String, GlobalWriteInfo>,
    ModuleCommandBindings,
);

/// Prepared module facts shared by every CFG builder in one lowering pipeline.
/// The tuple [`CfgContext`] remains the public compatibility boundary.
pub(crate) struct PreparedCfgContext {
    pub(crate) context: CfgContext,
    pub(crate) alias_trace: bool,
    command_classes: CfgCommandClasses,
    lowered_scripts: called_bodies::LoweredScripts,
    pub(crate) read_scripts: ReadScripts,
}

impl PreparedCfgContext {
    /// Borrow the closed binding lattice shared by downstream CFG and codegen
    /// consumers.
    pub(crate) fn command_bindings(&self) -> &ModuleCommandBindings {
        &self.context.3
    }
}

/// Return the upvar-procs map, the parameter-list map, and the
/// global-write-procs map ([`global_write_info::detect_global_write_procs`])
/// used by the CFG builder's call-site invalidation pass.  Both the
/// qualified and short forms are registered for every proc.
#[must_use]
pub fn prepare_cfg_context(module: &Module) -> CfgContext {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    prepare_cfg_context_with_registry(module, registry)
}

/// Prepare the module-wide CFG context against the exact registry that
/// lowered the module.
#[must_use]
pub fn prepare_cfg_context_with_registry(
    module: &Module,
    registry: &CommandRegistry,
) -> CfgContext {
    prepare_cfg_context_bundle(module, registry).context
}

#[must_use]
pub(crate) fn prepare_cfg_context_bundle(
    module: &Module,
    registry: &CommandRegistry,
) -> PreparedCfgContext {
    let read_scripts = ReadScripts::of(module);
    let (mut command_bindings, alias_trace) =
        ModuleCommandBindings::analyse_with_alias_trace_reading(module, registry, &read_scripts);
    let rules = tcl_syntax::word_rules::WordValueRules::of_dialect_name(module.dialect.as_deref());
    let bodies =
        called_bodies::procedure_bodies(module, registry, &command_bindings, &read_scripts);
    let mut own_upvars = Vec::new();
    let global_write_procs = global_write_info::detect_global_write_procs_observing_bodies(
        module,
        &bodies,
        registry,
        &command_bindings,
        None,
        &read_scripts,
        |body, substitutions| {
            let info = collect_procedure_upvars(
                body,
                registry,
                &command_bindings,
                rules,
                substitutions,
                alias_trace,
            );
            own_upvars.push(info);
        },
    );
    let own_upvars = handed_scripts::with_handed_effects(
        &bodies,
        own_upvars,
        handed_scripts::SummaryContext {
            registry,
            bindings: &command_bindings,
            rules,
            alias_trace,
        },
    );
    let upvar_procs = compose_procedure_upvars(module, &own_upvars);
    let mut proc_params: HashMap<String, Vec<String>> = HashMap::new();
    // Iterate procedures in a deterministic (qualified-name) order: a *short*
    // name shared by two procedures (`::a::x` and `::b::x`) is inserted by both,
    // so last-write-wins must be order-independent — otherwise `proc_params`
    // (and the `CfgContext` it feeds into the `function_lattice` memo key) would
    // depend on `HashMap` iteration order and the per-procedure lattice cache
    // would hit or miss by random seed.  Qualified names are unique, so their
    // entries are unaffected.
    let mut entries: Vec<(&String, &crate::ir::Procedure)> = module.procedures.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    for (qname, proc) in entries {
        for key in qualified_lookup_keys(qname) {
            proc_params.insert(key, proc.params.clone());
        }
    }
    // A call that hands a callee a name it writes through `upvar 1` writes
    // that caller variable, which the caller's own `global`, `upvar #0` or a
    // `::` spelling may make a global one (#2410). The callee summaries the
    // first walk composed are what name those writes.
    let global_write_procs = if upvar_procs.is_empty() {
        global_write_procs
    } else {
        global_write_info::detect_global_write_procs_observing_bodies(
            module,
            &bodies,
            registry,
            &command_bindings,
            Some(global_write_info::CallerLinks {
                upvar_procs: &upvar_procs,
                proc_params: &proc_params,
            }),
            &read_scripts,
            |_, _| {},
        )
    };
    let jumps = jumps::ModuleJumps::of(module, registry, &command_bindings, &upvar_procs);
    command_bindings.set_jumps(jumps);
    let command_classes = CfgCommandClasses::from_registry(registry);
    let context = inert_text::settle_summaries(
        (
            upvar_procs,
            proc_params,
            global_write_procs,
            command_bindings,
        ),
        &bodies,
        registry,
        &command_classes,
    );
    let context = event_handlers::settle_event_handlers(
        context,
        module,
        registry,
        &command_classes,
        &read_scripts,
    );
    PreparedCfgContext {
        context,
        alias_trace,
        command_classes,
        lowered_scripts: called_bodies::LoweredScripts::default(),
        read_scripts,
    }
}

/// Build CFGs for a whole module: top-level script + each procedure.
///
/// When `defer_top_level` is `true`, `foreach`/`catch`/`try` at the
/// top level are compiled as opaque calls (matching tclsh bytecode
/// output). Analysis passes should leave this `false` to get full
/// inlining of loop bodies.
///
/// The builder also applies the upvar-invalidation pass — calls to
/// procedures whose bodies use `upvar` have their `defs` augmented
/// with the caller-side variable names the callee will modify.  See
/// [`prepare_cfg_context`] for the per-module scan.
#[must_use]
pub fn build_cfg(module: &Module, defer_top_level: bool) -> CfgModule {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    let config = tcl_lexer::LexerConfig::from_grammar(tcl_dialect::grammar_of_dialect_name(
        module.dialect.as_deref(),
    ));
    build_cfg_with_registry_and_config(module, defer_top_level, registry, config)
}

/// [`build_cfg`] with the document's exact [`tcl_lexer::LexerConfig`].
#[must_use]
pub fn build_cfg_with_config(
    module: &Module,
    defer_top_level: bool,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    build_cfg_with_registry_and_config(module, defer_top_level, registry, config)
}

/// Build analysis CFGs against the exact registry that lowered `module`.
#[must_use]
pub fn build_cfg_with_registry(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
) -> CfgModule {
    build_cfg_with_registry_and_config(
        module,
        defer_top_level,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// Build analysis CFGs against both the exact command surface and lexer
/// configuration that lowered `module`.
#[must_use]
pub fn build_cfg_with_registry_and_config(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    build_cfg_inner(module, defer_top_level, true, registry, config)
}

/// Build analysis CFGs from an already-prepared registry-owned module context.
pub(crate) fn build_cfg_with_registry_and_context(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
    context: &PreparedCfgContext,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    build_cfg_inner_with_context(module, defer_top_level, true, registry, context, config)
}

/// Build CFGs for codegen (bytecode / WASM): the plain, byte-identical loop /
/// switch shape with no analysis-only transforms.
#[must_use]
pub fn build_cfg_codegen(module: &Module, defer_top_level: bool) -> CfgModule {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    let config = tcl_lexer::LexerConfig::from_grammar(tcl_dialect::grammar_of_dialect_name(
        module.dialect.as_deref(),
    ));
    build_cfg_codegen_with_registry_and_config(module, defer_top_level, registry, config)
}

/// [`build_cfg_codegen`] with the document's exact lexer configuration.
#[must_use]
pub fn build_cfg_codegen_with_config(
    module: &Module,
    defer_top_level: bool,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    let registry = static_context_for(module.dialect.as_deref().unwrap_or("tcl")).commands();
    build_cfg_codegen_with_registry_and_config(module, defer_top_level, registry, config)
}

/// Build code-generation CFGs against the exact registry that lowered
/// `module`.
#[must_use]
pub fn build_cfg_codegen_with_registry(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
) -> CfgModule {
    build_cfg_codegen_with_registry_and_config(
        module,
        defer_top_level,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// Build code-generation CFGs against both the exact command surface and lexer
/// configuration that lowered `module`.
#[must_use]
pub fn build_cfg_codegen_with_registry_and_config(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    build_cfg_inner(module, defer_top_level, false, registry, config)
}

/// Build code-generation CFGs from an already-prepared registry-owned module
/// context.
pub(crate) fn build_cfg_codegen_with_registry_and_context(
    module: &Module,
    defer_top_level: bool,
    registry: &CommandRegistry,
    context: &PreparedCfgContext,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    build_cfg_inner_with_context(module, defer_top_level, false, registry, context, config)
}

fn build_cfg_inner(
    module: &Module,
    defer_top_level: bool,
    faithful: bool,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    let context = prepare_cfg_context_bundle(module, registry);
    build_cfg_inner_with_context(
        module,
        defer_top_level,
        faithful,
        registry,
        &context,
        config,
    )
}

fn build_cfg_inner_with_context(
    module: &Module,
    defer_top_level: bool,
    faithful: bool,
    registry: &CommandRegistry,
    context: &PreparedCfgContext,
    config: tcl_lexer::LexerConfig,
) -> CfgModule {
    let (upvar_procs, proc_params, global_write_procs, command_bindings) = &context.context;
    let called = CalledProcedures::new(
        upvar_procs.clone(),
        proc_params.clone(),
        global_write_procs.clone(),
    );

    let new_builder = |inline: bool| {
        let b = CfgBuilder::new_with_upvars_and_classes(
            inline,
            Rc::clone(&called),
            command_bindings.clone(),
            registry,
            context.command_classes.clone(),
        )
        .with_lexer_config(config)
        .with_lowered_scripts(context.lowered_scripts.clone())
        .with_read_scripts(context.read_scripts.clone())
        .with_command_surface(module.plain_command_dispatch);
        if faithful {
            b.with_faithful_exceptions()
        } else {
            b
        }
    };

    let top_namespace = module.top_level_command_namespace();
    let top_timeline = command_bindings.source_binding_timeline(
        &module.top_level,
        registry,
        &crate::ir::ExecutionNamespace::exact(top_namespace),
        true,
        &module.procedures,
        &context.read_scripts,
    );
    let mut top_builder = new_builder(!defer_top_level)
        .with_invocation_namespace(crate::ir::ExecutionNamespace::exact(top_namespace))
        .with_source_binding_timeline(top_timeline.clone())
        .with_top_level_proc_body(module.top_level_kind == crate::ir::TopLevelKind::ProcedureBody);
    top_builder.unseen_writers = UnseenWriters::of(module);
    let mut top_cfg = top_builder.build_top_level_function(&module.top_level);
    if top_namespace == "::" && module.top_level_kind == crate::ir::TopLevelKind::Script {
        top_cfg.frame = crate::cfg::BodyFrame::Root;
    }

    let reach = body_entry_reach(module, registry, command_bindings);
    let entries = top_timeline.body_entries(command_bindings);
    let mut proc_cfgs = HashMap::new();
    for (qname, proc) in &module.procedures {
        let namespace = crate::ir::ExecutionNamespace::exact(proc.execution_namespace.as_str());
        let definition = proc.span.start();
        let after = reach
            .as_ref()
            .map_or(definition, |reach| reach.body_runs_after(qname, definition));
        let timeline = entries
            .as_ref()
            .map(|entries| entries.after(after))
            .map_or_else(
                || {
                    command_bindings.source_binding_timeline(
                        &proc.body,
                        registry,
                        &namespace,
                        false,
                        &module.procedures,
                        &context.read_scripts,
                    )
                },
                |initial| {
                    ModuleCommandBindings::source_binding_timeline_from_initial(
                        &proc.body,
                        registry,
                        &namespace,
                        initial,
                        Some(&module.procedures),
                        false,
                        &context.read_scripts,
                    )
                },
            );
        let mut builder = new_builder(true)
            .with_invocation_namespace(namespace)
            .with_source_binding_timeline(timeline);
        builder.owns_locals = true;
        proc_cfgs.insert(qname.clone(), builder.build_function(qname, &proc.body));
    }

    CfgModule {
        top_level: top_cfg,
        procedures: proc_cfgs,
    }
}

/// The definition reach a procedure body's entry bindings are read from
/// ([`crate::interprocedural::DefinitionReach::body_runs_after`]), where the
/// load runs a procedure only from a statement that reach sees naming it:
/// no trace may run a callback from a statement that names none, and no
/// builtin a typed statement lowers (`set`, `incr`) is rebound to code the
/// statement would run. `None` keeps every body at its definition point.
fn body_entry_reach(
    module: &Module,
    registry: &CommandRegistry,
    bindings: &ModuleCommandBindings,
) -> Option<crate::interprocedural::DefinitionReach> {
    let traced = module.has_dynamic_trace
        || module.has_dynamic_variable_trace
        || !module.traced_commands.is_empty()
        || !module.traced_variables.is_empty();
    (!traced && !bindings.mutation_projection(registry).rebinds_builtins())
        .then(|| crate::interprocedural::DefinitionReach::of_bodies(module, registry))
}

/// Build a CFG for a single script body against one resolved command surface.
#[must_use]
pub fn build_cfg_function(
    name: &str,
    script: &Script,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
) -> Function {
    build_cfg_function_with_config(
        name,
        script,
        inline_loops,
        registry,
        plain_command_dispatch,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// [`build_cfg_function`] with the exact lexer configuration used to lower
/// `script`.
#[must_use]
pub fn build_cfg_function_with_config(
    name: &str,
    script: &Script,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    config: tcl_lexer::LexerConfig,
) -> Function {
    let mut builder = CfgBuilder::new(inline_loops, registry)
        .with_lexer_config(config)
        .with_command_surface(plain_command_dispatch)
        .with_invocation_namespace(crate::ir::ExecutionNamespace::exact(command_namespace(
            name,
        )));
    builder.build_function(name, script)
}

/// Build a CFG for one body with the registry-owned module context prepared by
/// [`prepare_cfg_context`].
#[must_use]
pub fn build_cfg_function_with_upvars(
    name: &str,
    script: &Script,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: CfgContext,
) -> Function {
    build_cfg_function_with_upvars_and_config(
        name,
        script,
        inline_loops,
        registry,
        plain_command_dispatch,
        context,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// Build a CFG for one body with both the registry-owned module context and the
/// exact dialect-aware lexer configuration used during lowering.
#[must_use]
pub fn build_cfg_function_with_upvars_and_config(
    name: &str,
    script: &Script,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: CfgContext,
    config: tcl_lexer::LexerConfig,
) -> Function {
    build_cfg_function_with_upvars_inner(
        name,
        script,
        crate::ir::ExecutionNamespace::exact(command_namespace(name)),
        inline_loops,
        registry,
        plain_command_dispatch,
        context,
        (CallerFrameReach::None, false),
        None,
        config,
    )
}

/// Build one procedure's CFG as the whole-module build does, resolving its
/// commands in the procedure's [`crate::ir::Procedure::execution_namespace`].
#[must_use]
pub fn build_cfg_procedure_with_upvars_and_config(
    qname: &str,
    execution_namespace: &str,
    body: &Script,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: CfgContext,
    config: tcl_lexer::LexerConfig,
) -> Function {
    build_cfg_function_with_upvars_inner(
        qname,
        body,
        crate::ir::ExecutionNamespace::exact(execution_namespace),
        true,
        registry,
        plain_command_dispatch,
        context,
        (CallerFrameReach::None, true),
        None,
        config,
    )
}

/// Build an ordinary body CFG using the module's already-prepared facts.
pub(crate) fn build_cfg_function_with_prepared_context(
    name: &str,
    script: &Script,
    execution_namespace: &str,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: &PreparedCfgContext,
    config: tcl_lexer::LexerConfig,
) -> Function {
    build_cfg_function_with_upvars_inner(
        name,
        script,
        crate::ir::ExecutionNamespace::exact(execution_namespace),
        true,
        registry,
        plain_command_dispatch,
        context.context.clone(),
        (CallerFrameReach::None, false),
        Some(context),
        config,
    )
}

/// Test seam for building one method with an explicitly supplied context.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn build_cfg_method_function_with_upvars(
    name: &str,
    script: &Script,
    execution_namespace: crate::ir::ExecutionNamespace,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: CfgContext,
    oo_dispatch: CallerFrameReach,
) -> Function {
    build_cfg_function_with_upvars_inner(
        name,
        script,
        execution_namespace,
        inline_loops,
        registry,
        plain_command_dispatch,
        context,
        (oo_dispatch, false),
        None,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// Build a method CFG using the module's already-prepared facts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_cfg_method_function_with_prepared_context(
    name: &str,
    script: &Script,
    execution_namespace: crate::ir::ExecutionNamespace,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: &PreparedCfgContext,
    oo_dispatch: CallerFrameReach,
    config: tcl_lexer::LexerConfig,
) -> Function {
    build_cfg_function_with_upvars_inner(
        name,
        script,
        execution_namespace,
        inline_loops,
        registry,
        plain_command_dispatch,
        context.context.clone(),
        (oo_dispatch, false),
        Some(context),
        config,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_cfg_function_with_upvars_inner(
    name: &str,
    script: &Script,
    execution_namespace: crate::ir::ExecutionNamespace,
    inline_loops: bool,
    registry: &CommandRegistry,
    plain_command_dispatch: bool,
    context: CfgContext,
    (oo_dispatch, owns_locals): (CallerFrameReach, bool),
    prepared: Option<&PreparedCfgContext>,
    config: tcl_lexer::LexerConfig,
) -> Function {
    let (upvar_procs, proc_params, global_write_procs, command_bindings) = context;
    let (command_classes, lowered_scripts, read_scripts) = prepared.map_or_else(
        || {
            (
                CfgCommandClasses::from_registry(registry),
                called_bodies::LoweredScripts::default(),
                ReadScripts::default(),
            )
        },
        |prepared| {
            (
                prepared.command_classes.clone(),
                prepared.lowered_scripts.clone(),
                prepared.read_scripts.clone(),
            )
        },
    );
    let timeline = command_bindings.source_binding_timeline_from_boundary(
        script,
        registry,
        &execution_namespace,
        &read_scripts,
    );
    let mut builder = CfgBuilder::new_with_upvars_and_classes(
        inline_loops,
        CalledProcedures::new(upvar_procs, proc_params, global_write_procs),
        command_bindings,
        registry,
        command_classes,
    )
    .with_faithful_exceptions()
    .with_lexer_config(config)
    .with_lowered_scripts(lowered_scripts)
    .with_read_scripts(read_scripts)
    .with_command_surface(plain_command_dispatch)
    .with_invocation_namespace(execution_namespace)
    .with_source_binding_timeline(timeline)
    .with_oo_dispatch(oo_dispatch);
    builder.owns_locals = owns_locals;
    builder.build_function(name, script)
}

/// Whether a `catch` destination word is a plain scalar frame local, written
/// literally.
///
/// Anything needing substitution (`$dst`, `[cmd]`), an array element
/// (`a(key)`), a qualified name (`::ns::v`) or an empty word keeps the opaque
/// path, where the runtime resolves the word itself.
fn is_plain_local_destination(word: &str) -> bool {
    !word.is_empty()
        && !word.contains("::")
        && !word.contains(['$', '[', ']', '(', ')', '{', '}', '\\', ' ', '\t', '\n'])
}

fn command_namespace(qname: &str) -> String {
    let (holder, _) = tcl_syntax::naming::key_holder_and_tail(qname);
    if holder.is_empty() {
        "::".to_owned()
    } else {
        holder.to_owned()
    }
}

/// Deduplicate a `Vec` while preserving first-occurrence order.
fn dedup_preserve_order(v: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    v.retain(|item| seen.insert(item.clone()));
}

// Registry-derived command classifications
//
// These are facts of one resolved release/dialect registry, not a
// process-global union. In particular Tcl 8.4 has no builtin `throw`; a
// procedure with that name is an ordinary fall-through call in that profile.
// The owning [`CfgBuilder`] carries the classes derived for its module and
// passes them through the recursive flow-fact helpers below.

/// Name sets for the command classifications the CFG builder keys
/// control-flow shape on, each derived from one registry trait.
#[derive(Clone)]
struct CfgCommandClasses {
    /// The registry's one effective-spec index, shared with command-binding
    /// analysis. Classification stays trait-driven without rebuilding five
    /// complete name sets for every compilation unit.
    semantics: Arc<EffectiveRegistrySemantics>,
    /// The profile the registry serves, whose release reads `return`'s
    /// options ([`Self::return_at_own_level`]).
    profile: Option<&'static tcl_dialect::DialectProfile>,
}

/// What a call to `return` that completes at its own level does to the flow
/// around it ([`CfgCommandClasses::return_at_own_level`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnLevelReturn {
    /// It raises, as `error` does: `-code error`, or options the release
    /// rejects (8.4 has no `-level`).
    Raises,
    /// It leaves the loop around it, as `break` does.
    Breaks,
    /// It starts the loop's next iteration, as `continue` does.
    Continues,
}

impl CfgCommandClasses {
    fn from_registry(registry: &CommandRegistry) -> Self {
        Self {
            semantics: registry.effective_semantics(),
            profile: registry.profile(),
        }
    }

    /// What a call to `return` completes with at its own level, as the
    /// registry decodes its words
    /// ([`tcl_registry::value_transfer::completion::decode_return_words`]).
    /// The lowering keeps a `return` that leaves the procedure, or whose
    /// completion is not known, as the `return with options` barrier, and
    /// makes a call of one that completes where it stands. A normal
    /// completion is a plain statement, and gives `None`, as a call to any
    /// other command does.
    fn return_at_own_level(
        &self,
        command: &str,
        canonical_command: Option<&str>,
        tokens: Option<&CommandTokens>,
    ) -> Option<OwnLevelReturn> {
        use tcl_registry::completion::CompletionCode;
        use tcl_registry::value_transfer::completion::{ReturnCompletion, ReturnDecoding};
        let canon = canonical_command.unwrap_or(command);
        let facts = self.semantics.command(canon.trim_start_matches(':'))?;
        if facts.lowering_hook() != Some(LoweringHookId::Return) {
            return None;
        }
        let words: Vec<_> = tokens?
            .word_exprs
            .iter()
            .skip(1)
            .map(crate::registry_invocation::invocation_word)
            .collect();
        match self.decode_return(tcl_registry::InvocationArguments::structured(&words)) {
            ReturnDecoding::Rejects
            | ReturnDecoding::Completes(ReturnCompletion {
                level: 0,
                code: CompletionCode::Error,
                ..
            }) => Some(OwnLevelReturn::Raises),
            ReturnDecoding::Completes(ReturnCompletion {
                level: 0,
                code: CompletionCode::Break,
                ..
            }) => Some(OwnLevelReturn::Breaks),
            ReturnDecoding::Completes(ReturnCompletion {
                level: 0,
                code: CompletionCode::Continue,
                ..
            }) => Some(OwnLevelReturn::Continues),
            ReturnDecoding::Completes(_) | ReturnDecoding::Unknown(_) => None,
        }
    }

    /// What `return` completes with, given `args`.
    fn decode_return(
        &self,
        args: tcl_registry::InvocationArguments<'_>,
    ) -> tcl_registry::value_transfer::completion::ReturnDecoding {
        tcl_registry::value_transfer::completion::decode_return_words(self.profile, args)
    }

    #[cfg(test)]
    fn for_dialect(dialect: Option<&str>) -> Self {
        Self::from_registry(static_context_for(dialect.unwrap_or("tcl")).commands())
    }

    fn is_block_terminating_command(&self, command: &str) -> bool {
        self.semantics
            .command(command.trim_start_matches(':'))
            .is_some_and(|facts| {
                facts.has_traits(Traits::TERMINATES_BLOCK)
                    && facts.lowering_hook() != Some(LoweringHookId::Return)
            })
    }

    fn is_tailcall_command(&self, command: &str) -> bool {
        self.semantics
            .command(command.trim_start_matches(':'))
            .is_some_and(|facts| facts.has_traits(Traits::REPLACES_FRAME))
    }

    fn is_loop_break_command(&self, name: &str) -> bool {
        self.semantics
            .command(name)
            .is_some_and(|facts| facts.has_traits(Traits::BREAKS_LOOP))
    }

    fn is_loop_continue_command(&self, name: &str) -> bool {
        self.semantics
            .command(name)
            .is_some_and(|facts| facts.has_traits(Traits::CONTINUES_LOOP))
    }

    fn is_catchable_throw(&self, command: &str) -> bool {
        self.semantics
            .command(command.trim_start_matches(':'))
            .is_some_and(|facts| facts.has_traits(Traits::CATCHABLE_THROW))
    }
}

impl Default for CfgCommandClasses {
    fn default() -> Self {
        Self::from_registry(&CommandRegistry::build_default())
    }
}

// Definite-assignment ("flow facts") over un-lowered IR scripts
//
// Shared by the CFG builder (to promote an opaque `switch` whose every arm
// exits the *procedure* — FP-RBS-15 — and to wire its loop-jump edges) and
// by SSA (to recover the def set an opaque switch *definitely* establishes —
// FP-RBS-14).  Both consumers agree on one model.
//
// Each statement/script is classified by how it leaves: it can complete NORMALly
// (fall through to the next statement), jump within an enclosing loop (LoopJump
// — `break`/`continue`), or exit the procedure (ProcExit —
// `return`/`error`/`throw`/`exit`/`tailcall`).  The distinction matters for an
// *opaque* switch (whose arm bodies are not lowered into the CFG, so their
// loop-jump edges are invisible): a ProcExit arm reaches no later code at all,
// but a LoopJump arm still reaches the code after the enclosing loop *without*
// the other arms' definitions — so it must NOT be treated as vacuous when
// recovering the switch's defs, and an all-LoopJump switch is NOT a procedure
// terminator.

/// How a statement/script leaves: fall through, jump to an enclosing loop, or
/// exit the procedure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Completion {
    /// Falls through to the next statement.
    Normal,
    /// `break` / `continue` — leaves to an enclosing-loop target (still reaches
    /// the code after that loop).
    LoopJump,
    /// `return` / `error` / `throw` / `exit` / `tailcall` — leaves the proc.
    ProcExit,
}

/// How a protected region's scripts split their statements into blocks in an
/// analysis build, so that every point at which the region can fail ends a
/// block an exception edge leaves from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitRegion {
    /// A flattened `catch` body: each of its straight-line statements, every
    /// block a split ends a point the end block is thrown to from.
    Catch,
    /// A `try` body: each statement of it and of every script it holds, save
    /// a nested `try` or `catch` body, which is a region of its own.
    Try,
}

impl SplitRegion {
    /// The prefix the blocks a split begins are named with.
    pub(super) const fn step(self) -> &'static str {
        match self {
            Self::Catch => "catch_step",
            Self::Try => "try_step",
        }
    }

    /// Whether the scripts the region's statements hold — an `if` arm, a loop
    /// body, a handler of a nested `try` — split too. A flattened `catch` body
    /// is straight-line statements and holds none.
    pub(super) const fn nested(self) -> bool {
        matches!(self, Self::Try)
    }

    /// Whether a statement that leaves from the state before it stays in the
    /// block before it ([`CfgBuilder::leaves_from_the_state_before`]), and a
    /// block a split ends is a point a throw leaves from only where one may
    /// ([`CfgBuilder::a_throw_may_leave_from`]): a `try`'s handlers select by
    /// completion, so an edge one cannot take is a path that never runs.
    pub(super) const fn selective(self) -> bool {
        matches!(self, Self::Try)
    }
}

/// A point a throw may leave a protected region from: the exit of a block a
/// split ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SplitPoint {
    /// The block whose exit the point is.
    pub(super) block: String,
    /// Whether a statement of the block may leave after its own stores, with
    /// any code.
    pub(super) after_stores: bool,
    /// How the statement after the block fails before it stores.
    pub(super) next: NextFailure,
}

impl SplitPoint {
    /// A point anything may leave from: a body's tail, a throw point, or a
    /// point of a nested body that hands its ways out to the region around it.
    pub(super) fn any(block: String) -> Self {
        Self {
            block,
            after_stores: true,
            next: NextFailure::Any,
        }
    }

    /// Whether a throw may leave from the point at all.
    pub(super) fn may_leave(&self) -> bool {
        self.after_stores || self.next != NextFailure::Intercepted
    }

    /// Whether the statement after the point may fail before it stores with
    /// a code a target takes when `takes` says so.
    pub(super) fn next_fails_for(&self, takes: impl Fn(tcl_core_types::Code) -> bool) -> bool {
        match self.next {
            NextFailure::Intercepted => false,
            NextFailure::Error => takes(tcl_core_types::Code::Error),
            NextFailure::Any => true,
        }
    }
}

/// How a statement fails before it stores, for the state before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NextFailure {
    /// It runs a clause of its own first — a `catch`, which takes every
    /// completion of its script, or a `try` with a `finally`, whose clause is
    /// the way out of it — so nothing leaves from the state before it.
    Intercepted,
    /// It raises an error if it fails at all: a literal assignment.
    Error,
    /// It may complete with any code.
    Any,
}

impl NextFailure {
    /// How `stmt` fails before it stores.
    pub(super) fn of(stmt: &Statement) -> Self {
        if matches!(
            stmt,
            Statement::Catch { .. }
                | Statement::Try {
                    finally_body: Some(_),
                    ..
                }
        ) {
            Self::Intercepted
        } else if is_literal_assignment(stmt) {
            Self::Error
        } else {
            Self::Any
        }
    }
}

/// Whether `stmt` assigns a literal to a name that substitutes nothing: it
/// completes normally or raises `TCL_ERROR` (the name is an array, a write
/// trace fails), never another code, and it raises before it stores.
pub(super) fn is_literal_assignment(stmt: &Statement) -> bool {
    matches!(stmt, Statement::AssignConst { name, name_braced, .. }
        if *name_braced || !name.contains('['))
}

/// Whether `stmt` certainly ends the interpreter, running no enclosing
/// `finally`: a process-terminating command (`Traits::TERMINATES_PROCESS`,
/// e.g. `exit`) that nothing can stop from running.
///
/// [`Completion`] folds `exit` into `ProcExit` with `return` and `error`,
/// which is right for what follows the statement and wrong for an enclosing
/// `finally`: a `return` runs it, an `exit` does not (tclsh 8.6.18 and 9.0.4:
/// `try {exit 7} finally {puts FINALLY}` prints nothing).
///
/// "Nothing can stop it" is the whole difficulty, and review found it three
/// ways: an earlier statement may `return`; the command's own words may throw
/// before it runs (`exit [error boom]` runs the clause); and so may a literal
/// word it rejects (`exit abc` raises "expected integer"; `exit 09` does in
/// 8.x). The same holds for an `if` condition or a `switch` subject in front
/// of an all-`exit` body — `switch -glob $nosuch {…}` throws on the unset
/// variable. So this accepts only the command itself, with every word
/// literal and a status the registry says it accepts, and an enclosing
/// construct is never looked through. Missing a real exit
/// costs an O107; accepting a false one rewrote a live program.
fn always_exits_process(
    stmt: &Statement,
    registry: &CommandRegistry,
    resolve: &dyn Fn(&str) -> Option<crate::ir_helpers::ResolvedEmbeddedHead>,
) -> bool {
    exact_statement_completion(stmt, registry, resolve)
        == Some(tcl_registry::registry::ExactInvocationCompletion::ProcessExit)
}

/// The completion `stmt` certainly produces, when the registry can say:
/// every word literal, the call resolved by the command-binding owner to one
/// registry-backed target, and that target's alias prefix joined to the
/// written words before the registry classifies the composed invocation.
///
/// Every word must be literal because a substituted one runs first and may
/// throw. The words must be *all* the words: `interp alias {} bye {} exit abc`
/// — or the same alias named `::foo::exit` and called as `exit` inside
/// `::foo` — raises "expected integer" (found in review). Whether a literal
/// is a status the command accepts is the registry's release-aware answer:
/// `exit 09` is an invalid octal in 8.x but status 9 in 9.0.
pub(super) fn exact_statement_completion(
    stmt: &Statement,
    registry: &CommandRegistry,
    resolve: &dyn Fn(&str) -> Option<crate::ir_helpers::ResolvedEmbeddedHead>,
) -> Option<tcl_registry::registry::ExactInvocationCompletion> {
    let (Statement::Call {
        command, tokens, ..
    }
    | Statement::Barrier {
        command, tokens, ..
    }) = stmt
    else {
        return None;
    };
    let written = tokens.as_ref().and_then(|tokens| {
        tokens
            .word_exprs
            .iter()
            .skip(1)
            .map(|word| match word {
                crate::ir::WordExpr::Literal { text, .. }
                | crate::ir::WordExpr::BracedLiteral { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Option<Vec<&str>>>()
    })?;
    let target = resolve(command)?;
    let words: Vec<&str> = target
        .prepended
        .iter()
        .map(String::as_str)
        .chain(written)
        .collect();
    registry.exact_invocation_completion(&target.command, &words, None)
}

/// `(must-defines, completion)` for a single statement.
///
/// * assignments (`set`/`incr`/`expr`-assign) contribute their target and
///   complete normally; a plain `Call` contributes its synthetic `defs` and
///   completes normally — *except* `error`/`throw`/`exit` and `tailcall`, which
///   `ProcExit`, and `break`/`continue`, which `LoopJump`; `Return` and a
///   `return -code` / expansion `Barrier` `ProcExit`;
/// * `Block` / `UpFrame` bodies always run, so recurse;
/// * an `If` *with* an else, or a `Switch` *with* a default, combine their
///   branches via [`intersect_completing`]; an else-less `If` / default-less
///   `Switch` has a fall-through path, so it completes normally assigning
///   nothing for certain;
/// * loops (`For`/`While`/`Foreach`), `Catch`/`Try` and everything else may not
///   execute / always complete (`catch` even swallows `break`), so they
///   contribute no must-define and complete normally.
fn flow_facts_stmt_with_classes(
    stmt: &Statement,
    command_classes: &CfgCommandClasses,
) -> (BTreeSet<String>, Completion) {
    match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::Incr { name, .. } => {
            let mut set = BTreeSet::new();
            let n = normalise_var_name(name);
            if !n.is_empty() {
                set.insert(n.to_owned());
            }
            (set, Completion::Normal)
        }
        Statement::Return { .. } => (BTreeSet::new(), Completion::ProcExit),
        Statement::Barrier {
            command,
            canonical_command,
            ..
        } => {
            // A `return -options …` / `return {*}…` barrier unconditionally
            // exits the proc.  An opaque callback barrier still retains its
            // host command identity; preserve registry-declared unconditional
            // control transfer such as `tailcall` rather than treating the
            // callback's unknown effects as evidence that the host falls
            // through.
            let canon = canonical_command.as_deref().unwrap_or(command);
            if stmt.is_return_barrier()
                || command_classes.is_block_terminating_command(canon)
                || command_classes.is_tailcall_command(canon)
            {
                (BTreeSet::new(), Completion::ProcExit)
            } else {
                (BTreeSet::new(), Completion::Normal)
            }
        }
        Statement::Call {
            command,
            canonical_command,
            defs,
            tokens,
            ..
        } => {
            let canon = canonical_command.as_deref().unwrap_or(command);
            let bare = canon.trim_start_matches(':');
            let own_level = command_classes.return_at_own_level(
                command,
                canonical_command.as_deref(),
                tokens.as_ref(),
            );
            let completion = if command_classes.is_loop_break_command(bare)
                || command_classes.is_loop_continue_command(bare)
                || matches!(
                    own_level,
                    Some(OwnLevelReturn::Breaks | OwnLevelReturn::Continues)
                ) {
                // A loop jump leaves to the enclosing loop's target — it still
                // reaches the code after that loop, just without later defs.
                Completion::LoopJump
            } else if own_level == Some(OwnLevelReturn::Raises)
                || command_classes.is_block_terminating_command(canon)
                || command_classes.is_tailcall_command(canon)
            {
                Completion::ProcExit
            } else {
                Completion::Normal
            };
            (defs.iter().cloned().collect(), completion)
        }
        Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
            flow_facts_script_with_classes(body, command_classes)
        }
        Statement::If {
            clauses,
            else_body: Some(eb),
            ..
        } => {
            let mut bodies: Vec<&Script> = clauses.iter().map(|c| &c.body).collect();
            bodies.push(eb);
            intersect_completing(&bodies, command_classes)
        }
        Statement::Switch {
            arms,
            default_body: Some(default),
            ..
        } => {
            let mut bodies: Vec<&Script> = vec![default];
            bodies.extend(arms.iter().filter_map(|arm| arm.body.as_ref()));
            intersect_completing(&bodies, command_classes)
        }
        // An else-less `If` / default-less `Switch` has a fall-through path that
        // assigns nothing for certain; everything else may not run / always
        // completes.
        _ => (BTreeSet::new(), Completion::Normal),
    }
}

/// Profile-less compatibility entry point. Module CFG construction uses the
/// release-aware `*_with_classes` path owned by its [`CfgBuilder`].
#[cfg(test)]
pub(crate) fn flow_facts_stmt(stmt: &Statement) -> (BTreeSet<String>, Completion) {
    flow_facts_stmt_with_classes(stmt, &CfgCommandClasses::default())
}

/// `(vars definitely assigned, completion)` for an un-lowered IR script.
///
/// Walk statements in order accumulating must-defines; the first statement that
/// does not complete normally makes the rest dead and gives the script that
/// statement's completion (`ProcExit` or `LoopJump`), with the must-defines
/// being those accumulated up to (and including) it.  Only names guaranteed to
/// be assigned are returned, so it never over-claims (which would hide a real
/// read-before-set).
fn flow_facts_script_with_classes(
    script: &Script,
    command_classes: &CfgCommandClasses,
) -> (BTreeSet<String>, Completion) {
    let mut assigned = BTreeSet::new();
    for stmt in &script.statements {
        let (defs, completion) = flow_facts_stmt_with_classes(stmt, command_classes);
        assigned.extend(defs);
        if completion != Completion::Normal {
            return (assigned, completion);
        }
    }
    (assigned, Completion::Normal)
}

/// Combine branch bodies into `(must-defines, completion)`.
///
/// A `ProcExit` branch reaches no code after the construct, so it is vacuous
/// (⊤) and excluded from the must-define intersection.  A `Normal` or
/// `LoopJump` branch *does* reach later code (the fall-through successor, or —
/// for a loop jump — the code after the enclosing loop), so its must-defines
/// (those established before it leaves) ARE intersected: this keeps the result
/// sound when a `break`/`continue` arm escapes an opaque switch without the
/// other arms' defs.  The combined completion is `Normal` if any branch falls
/// through, else `LoopJump` if any jumps, else `ProcExit` (every branch exits).
fn intersect_completing(
    bodies: &[&Script],
    command_classes: &CfgCommandClasses,
) -> (BTreeSet<String>, Completion) {
    let mut common: Option<BTreeSet<String>> = None;
    let mut any_normal = false;
    let mut any_loop_jump = false;
    for body in bodies {
        let (assigned, completion) = flow_facts_script_with_classes(body, command_classes);
        match completion {
            Completion::ProcExit => continue,
            Completion::Normal => any_normal = true,
            Completion::LoopJump => any_loop_jump = true,
        }
        common = Some(match common {
            None => assigned,
            Some(acc) => acc.intersection(&assigned).cloned().collect(),
        });
    }
    let combined = if any_normal {
        Completion::Normal
    } else if any_loop_jump {
        Completion::LoopJump
    } else {
        Completion::ProcExit
    };
    (common.unwrap_or_default(), combined)
}

/// Variables an opaque `switch` assigns on *every* non-proc-exit path.
///
/// Empty unless the switch has a `default` arm (otherwise an unmatched subject
/// falls through assigning nothing).  Intersection over the default and every
/// arm-with-a-body, excluding only arms that exit the procedure (which reach no
/// later code).  A `break`/`continue` arm is *kept* (with the defs it makes
/// before jumping), because it still reaches the code after the enclosing loop —
/// so an arm that breaks without assigning `y` correctly drops `y` rather than
/// letting it be claimed defined.
pub(crate) fn switch_must_defines(
    stmt: &Statement,
    registry: Option<&CommandRegistry>,
) -> BTreeSet<String> {
    let command_classes = registry.map_or_else(CfgCommandClasses::default, |registry| {
        CfgCommandClasses::from_registry(registry)
    });
    flow_facts_stmt_with_classes(stmt, &command_classes).0
}

/// `(can_break, can_continue)` for `break`/`continue` that escape *script* to an
/// enclosing loop.
///
/// Recurses into `if`/`switch`/`Block`/`UpFrame` bodies (which don't capture a
/// loop jump) and into `try` — a `try` does NOT capture `break`/`continue`:
/// without a matching `on`/`trap` handler a jump in the body, a handler body, or
/// the `finally` body propagates to the enclosing loop (confirmed in tclsh
/// 9.0.3, contrast `catch {break}` which yields code 3 and is absorbed).  Does
/// NOT recurse into nested loops (`for`/`while`/`foreach`) or `catch`, which
/// capture their own jumps.  Scanning stops at the first statement that cannot
/// complete normally (`return`/`error`/`exit`/`tailcall`, or `break`/`continue`
/// itself): a jump after it is dead code that never executes, so it must not
/// create a spurious loop-exit edge.
/// `depth` is the nesting level of `script` — reuses [`MAX_LOWER_DEPTH`]
/// (this walk is mutually recursive with [`switch_escaping_jumps`], and
/// both are transitively bounded today via the same cap `lower_script`
/// already builds every `Script` under, so this is defence-in-depth /
/// consistency with that cap rather than a currently-reachable path).
fn escaping_loop_jumps_with_classes(
    script: &Script,
    depth: u32,
    command_classes: &CfgCommandClasses,
) -> (bool, bool) {
    if MAX_LOWER_DEPTH.exceeded(depth) {
        return (false, false);
    }
    let mut can_break = false;
    let mut can_continue = false;
    for stmt in &script.statements {
        match stmt {
            Statement::Call {
                command,
                canonical_command,
                tokens,
                ..
            } => {
                let bare = canonical_command
                    .as_deref()
                    .unwrap_or(command)
                    .trim_start_matches(':');
                let own_level = command_classes.return_at_own_level(
                    command,
                    canonical_command.as_deref(),
                    tokens.as_ref(),
                );
                if command_classes.is_loop_break_command(bare)
                    || own_level == Some(OwnLevelReturn::Breaks)
                {
                    can_break = true;
                } else if command_classes.is_loop_continue_command(bare)
                    || own_level == Some(OwnLevelReturn::Continues)
                {
                    can_continue = true;
                }
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                for clause in clauses {
                    let (b, c) =
                        escaping_loop_jumps_with_classes(&clause.body, depth + 1, command_classes);
                    can_break |= b;
                    can_continue |= c;
                }
                if let Some(eb) = else_body {
                    let (b, c) = escaping_loop_jumps_with_classes(eb, depth + 1, command_classes);
                    can_break |= b;
                    can_continue |= c;
                }
            }
            Statement::Switch { .. } => {
                let (b, c) = switch_escaping_jumps_with_classes(stmt, depth, command_classes);
                can_break |= b;
                can_continue |= c;
            }
            Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
                let (b, c) = escaping_loop_jumps_with_classes(body, depth + 1, command_classes);
                can_break |= b;
                can_continue |= c;
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                let (b, c) = escaping_loop_jumps_with_classes(body, depth + 1, command_classes);
                can_break |= b;
                can_continue |= c;
                for h in handlers {
                    let (b, c) =
                        escaping_loop_jumps_with_classes(&h.body, depth + 1, command_classes);
                    can_break |= b;
                    can_continue |= c;
                }
                if let Some(fb) = finally_body {
                    let (b, c) = escaping_loop_jumps_with_classes(fb, depth + 1, command_classes);
                    can_break |= b;
                    can_continue |= c;
                }
            }
            _ => {}
        }
        // A statement that cannot complete normally makes everything after it
        // dead code (a later `break`/`continue` never runs), so stop scanning —
        // otherwise a dead `break` after `error`/`return` would forge a
        // loop-exit edge and fire W210 on unreachable post-loop code.
        if flow_facts_stmt_with_classes(stmt, command_classes).1 != Completion::Normal {
            break;
        }
    }
    (can_break, can_continue)
}

/// Profile-less compatibility entry point. Module CFG construction uses the
/// release-aware `*_with_classes` path owned by its [`CfgBuilder`].
#[cfg(test)]
pub(crate) fn escaping_loop_jumps(script: &Script, depth: u32) -> (bool, bool) {
    escaping_loop_jumps_with_classes(script, depth, &CfgCommandClasses::default())
}

/// `(can_break, can_continue)` over all bodies of an opaque `switch`.
/// `depth` is `stmt`'s own nesting level — see
/// [`escaping_loop_jumps_with_classes`].
fn switch_escaping_jumps_with_classes(
    stmt: &Statement,
    depth: u32,
    command_classes: &CfgCommandClasses,
) -> (bool, bool) {
    let Statement::Switch {
        arms, default_body, ..
    } = stmt
    else {
        return (false, false);
    };
    let mut can_break = false;
    let mut can_continue = false;
    if let Some(default) = default_body {
        let (b, c) = escaping_loop_jumps_with_classes(default, depth + 1, command_classes);
        can_break |= b;
        can_continue |= c;
    }
    for arm in arms {
        if let Some(body) = &arm.body {
            let (b, c) = escaping_loop_jumps_with_classes(body, depth + 1, command_classes);
            can_break |= b;
            can_continue |= c;
        }
    }
    (can_break, can_continue)
}

// Guaranteed-iteration loops
//
// A loop whose body provably runs at least once does not skip its body, so a
// variable the body assigns is defined when code after the loop reads it.  The
// usual CFG models every loop as possibly running zero times (the header's exit
// edge), false-firing W210 on such a read.  In analysis builds we *rotate* a
// provably-non-empty loop so the 0-iteration skip becomes a *separate*
// entry-guard edge whose condition is statically true; SCCP marks that edge dead
// and the FP-RBS-16 dead-edge phi filter then ignores the version-0 operand it
// carried — with no synthetic def, so SCCP values are untouched.  `break` /
// `continue` stay real CFG edges, so partial-def exits remain sound.

/// True when `text` is a static, non-empty Tcl list literal.
///
/// Conservative: any `$`, `[` or `\` in a word that is not braced disqualifies
/// it, so a list computed at run time, or an escape that spells nothing
/// (`"\x20"` is an empty list), is never claimed non-empty. `foreach` stores a
/// braced list with its outer braces stripped (`{1 2 3}` → `1 2 3`), so a
/// literal splits directly.
fn list_literal_nonempty(
    text: &str,
    braced: bool,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> bool {
    if text.is_empty() || (!braced && text.contains(['$', '[', '\\'])) {
        return false;
    }
    !crate::tcl_expr_eval::split_tcl_list(text, rules).is_empty()
}

/// True when a `foreach`/`lmap` provably iterates ≥1 time.
///
/// `foreach` runs `max` over its iterator groups, so *any* non-empty iterator
/// list guarantees at least one iteration (shorter lists just pad their loop
/// vars with `""`).
pub(crate) fn foreach_runs_at_least_once(
    stmt: &Statement,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> bool {
    let Statement::Foreach {
        iterators,
        is_array_iteration,
        is_file_iteration,
        ..
    } = stmt
    else {
        return false;
    };
    // The word of `array for` or `foreachLine` names an array or a file, which
    // may be empty.
    !*is_array_iteration
        && !*is_file_iteration
        && iterators
            .iter()
            .any(|it| list_literal_nonempty(&it.list_arg, it.list_braced, rules))
}

impl CfgBuilder<'_> {
    /// Whether a `foreach` or `lmap` surely never runs its body: each of its
    /// lists is written empty, or is a command that gives an empty one (`[list]`).
    pub(crate) fn foreach_never_runs(&self, stmt: &Statement) -> bool {
        let Statement::Foreach {
            iterators,
            is_array_iteration: false,
            is_file_iteration: false,
            span,
            ..
        } = stmt
        else {
            return false;
        };
        let blank = |text: &str| {
            text.bytes()
                .all(|byte| matches!(byte, b' ' | b'\t'..=b'\r'))
        };
        !iterators.is_empty()
            && iterators.iter().all(|it| {
                blank(&it.list_arg)
                    || (!it.list_braced
                        && self.gives(&it.list_arg, *span).is_some_and(|v| blank(&v)))
            })
    }

    /// The value of `word`, one command in brackets of the statement at `span`,
    /// where its text decides it.
    fn gives(&self, word: &str, span: Span) -> Option<String> {
        let script = word.strip_prefix('[')?.strip_suffix(']')?;
        let bindings = self.bindings_before_call(span);
        crate::const_subst::ConstSubstCtx {
            registry: self.registry,
            resolution_namespace: "::",
            version: (self.registry.profile())
                .and_then(tcl_dialect::DialectProfile::const_fold_version),
            defining_class: None,
            trusts: &|head| {
                bindings
                    .resolved_embedded_head(head, &self.invocation_namespace)
                    .is_some_and(|target| target.prepended.is_empty())
            },
            lookup_var: &|_| None,
            availability: None,
            source_encoding: None,
        }
        .fold_cmd_subst(script)
    }

    /// Names a non-`AssignConst` init statement may write.  `None` means "can't
    /// tell" — the caller then drops *all* constant bindings (a write it can't
    /// characterise might clobber any of them).
    ///
    /// A `Call`'s write set includes the caller-side variables an `upvar`-using
    /// callee modifies (direct call or `[upvar_proc …]` embedded substitution),
    /// recovered via [`Self::apply_upvar_invalidation`] — the module upvar pass
    /// adds these to a call's `defs`, but they are absent from the raw IR the
    /// init clause carries.  Without this, `for {set i 0; setter} {$i < 3} …`
    /// where `setter` runs `upvar 1 i i; set i 5` would keep the stale
    /// `i = 0` binding and be wrongly judged guaranteed.
    fn init_written_names(&self, stmt: &Statement) -> Option<Vec<String>> {
        let mut names: Vec<String> = match stmt {
            Statement::AssignValue { name, .. }
            | Statement::AssignExpr { name, .. }
            | Statement::Incr { name, .. } => {
                let n = normalise_var_name(name);
                if n.is_empty() {
                    Vec::new()
                } else {
                    vec![n.to_owned()]
                }
            }
            // A plain call contributes only the (augmented) defs collected
            // below.
            Statement::Call { .. } => Vec::new(),
            // Any other statement shape in the init (a nested if/loop/…) is not
            // characterised here — clear every constant binding to stay sound.
            _ => return None,
        };
        let embedded = self.substitutions_of(stmt);
        let direct_effects = self.direct_upvar_effects(stmt);
        let embedded_effects = self.upvar_effects_from_commands(embedded.all_commands());
        for s in self
            .upvar_invalidated(stmt.clone(), &embedded, &direct_effects, &embedded_effects)
            .statements
        {
            // A widening barrier means the callee can write ANY caller
            // variable (an `upvar` with a dynamic caller-side name) — no
            // per-name set exists, so report "can't tell" and let the
            // caller drop every constant binding.
            if matches!(s, Statement::Barrier { .. }) {
                return None;
            }
            if let Statement::Call { defs, .. } = &s {
                for d in defs {
                    if !names.contains(d) {
                        names.push(d.clone());
                    }
                }
            }
        }
        Some(names)
    }

    /// True when a `for` loop's condition is statically true on entry.
    ///
    /// Evaluates the condition against the constant bindings the init clause
    /// establishes (`for {set i 0} {$i < 3} …` → `i = 0` → `0 < 3` is true),
    /// which proves the first iteration always runs.  Init statements are
    /// processed in order: an `AssignConst` (re)binds a constant, but any
    /// *other* write *invalidates* that variable's binding — so
    /// `for {set i 0; set i $n} …` and `for {set i 0; incr i 5} …` leave `i`
    /// unknown rather than stale-constant `0`, and an `upvar`-writing call in
    /// the init invalidates the var it writes through the caller frame.
    /// Conservative: a condition referencing an unbound variable (or
    /// a command-substitution condition) evaluates to `None` → not guaranteed.
    pub(crate) fn for_runs_at_least_once(&self, stmt: &Statement) -> bool {
        let Statement::For {
            init, condition, ..
        } = stmt
        else {
            return false;
        };
        let mut env: crate::tcl_expr_eval::Env = std::collections::HashMap::new();
        for s in &init.statements {
            if let Statement::AssignConst { name, value, .. } = s {
                let n = normalise_var_name(name);
                if !n.is_empty() {
                    env.insert(n.to_owned(), coerce_scalar(value));
                }
                continue;
            }
            match self.init_written_names(s) {
                // Unknown write — every prior constant binding is now suspect.
                None => env.clear(),
                Some(names) => {
                    for n in names {
                        env.remove(&n);
                    }
                }
            }
        }
        holds(condition, &env)
    }
}

/// Whether `condition` is known to be true in `env`.
fn holds(condition: &ExprNode, env: &crate::tcl_expr_eval::Env) -> bool {
    use crate::tcl_expr_eval::TclValue;
    match crate::tcl_expr_eval::eval_tcl_expr(condition, env) {
        Some(TclValue::Int(i)) => i != 0,
        Some(TclValue::Float(f)) => f != 0.0,
        // A bignum is canonical (beyond i64), hence never zero.
        Some(TclValue::Big(_)) => true,
        None => false,
    }
}

/// Coerce a literal assignment value to int/float when possible (else str),
/// for the `for`-init constant environment.
fn coerce_scalar(text: &str) -> crate::tcl_expr_eval::EnvValue {
    use crate::tcl_expr_eval::EnvValue;
    if let Ok(i) = text.parse::<i64>() {
        return EnvValue::Int(i);
    }
    if let Ok(f) = text.parse::<f64>() {
        return EnvValue::Float(f);
    }
    EnvValue::Str(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{ForeachIterator, IfClause, Script, SwitchArm, SwitchMode};
    use tcl_lexer::Span;

    fn build_test_cfg_function(name: &str, script: &Script, inline_loops: bool) -> Function {
        build_cfg_function(
            name,
            script,
            inline_loops,
            &CommandRegistry::build_default(),
            false,
        )
    }

    /// The registry-derived commands which leave a procedure when they appear
    /// as ordinary calls. Keep test data tied to traits rather than duplicating
    /// command names alongside the production lookup.
    fn proc_exit_host_commands() -> Vec<String> {
        let classes = CfgCommandClasses::for_dialect(Some("tcl9.0"));
        let mut commands: Vec<_> = classes
            .semantics
            .command_names_with_traits(Traits::TERMINATES_BLOCK)
            .filter(|name| {
                classes
                    .semantics
                    .command(name)
                    .is_some_and(|facts| facts.lowering_hook() != Some(LoweringHookId::Return))
            })
            .chain(
                classes
                    .semantics
                    .command_names_with_traits(Traits::REPLACES_FRAME),
            )
            .map(str::to_owned)
            .collect();
        commands.sort_unstable();
        commands.dedup();
        commands
    }

    fn host_call(command: String) -> Statement {
        Statement::Call {
            span: Span::new(0, 1),
            command,
            canonical_command: None,
            args: Vec::new(),
            defs: Vec::new(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        }
    }

    fn host_barrier(command: String) -> Statement {
        Statement::Barrier {
            span: Span::new(0, 1),
            reason: "opaque host command".into(),
            command,
            canonical_command: None,
            args: Vec::new(),
            tokens: None,
        }
    }

    fn build_analysis_cfg(name: &str, script: &Script) -> Function {
        CfgBuilder::new(true, tcl_registry::default_registry())
            .with_faithful_exceptions()
            .build_function(name, script)
    }

    fn proc_exit_barrier_switch(mode: SwitchMode) -> Script {
        let commands = proc_exit_host_commands();
        let arms = commands
            .iter()
            .enumerate()
            .map(|(i, command)| SwitchArm {
                pattern: i.to_string(),
                pattern_braced: true,
                pattern_span: Span::new(0, 1),
                // Exercise absolute spellings inside both flattened and opaque
                // switch paths; classification must normalise the `::` prefix.
                body: Some(Script::from_statements(vec![host_barrier(format!(
                    "::{command}"
                ))])),
                body_span: Some(Span::new(0, 1)),
                fallthrough: false,
            })
            .collect();
        Script::from_statements(vec![Statement::Switch {
            subject_braced: false,
            raw_arg_braced: Vec::new(),
            raw_arg_quoted: Vec::new(),
            command: "switch".into(),
            span: Span::new(0, 1),
            subject: "$which".into(),
            subject_span: Span::new(0, 1),
            arms,
            default_body: Some(Script::from_statements(vec![host_barrier(format!(
                "::{}",
                commands[0]
            ))])),
            default_span: Some(Span::new(0, 1)),
            mode,
            nocase: false,
            raw_args: Vec::new(),
            patterns_braced: true,
        }])
    }

    /// Drift guard: the registry-derived classification sets must equal the
    /// name lists pinned here, so a trait stamping change is a conscious
    /// CFG-shape decision rather than a silent one.
    #[test]
    fn registry_derived_cfg_classes_match_previous_hardcodes() {
        fn sorted(classes: &CfgCommandClasses, traits: Traits) -> Vec<&str> {
            let mut v: Vec<&str> = classes
                .semantics
                .command_names_with_traits(traits)
                .collect();
            v.sort_unstable();
            v
        }
        let classes = CfgCommandClasses::for_dialect(Some("tcl9.0"));
        // `return` carries TERMINATES_BLOCK but lowers to
        // `Statement::Return`, so the name-keyed terminator set excludes it.
        let mut terminates = sorted(&classes, Traits::TERMINATES_BLOCK);
        terminates.retain(|name| {
            classes
                .semantics
                .command(name)
                .is_some_and(|facts| facts.lowering_hook() != Some(LoweringHookId::Return))
        });
        assert_eq!(terminates, ["error", "exit", "throw"]);
        assert_eq!(
            sorted(&classes, Traits::CATCHABLE_THROW),
            ["error", "throw"]
        );
        assert_eq!(sorted(&classes, Traits::REPLACES_FRAME), ["tailcall"]);
        assert_eq!(sorted(&classes, Traits::BREAKS_LOOP), ["break"]);
        assert_eq!(sorted(&classes, Traits::CONTINUES_LOOP), ["continue"]);

        let tcl84 = CfgCommandClasses::for_dialect(Some("tcl8.4"));
        assert!(
            !tcl84.is_block_terminating_command("throw") && !tcl84.is_catchable_throw("throw"),
            "Tcl 8.4 must select its visible spec set, not inherit later `throw` traits"
        );
    }

    #[test]
    fn cfg_and_binding_analysis_share_the_registry_semantic_index() {
        let registry = CommandRegistry::build_default();
        let module = crate::lowering::lower_to_ir("set value 1", &registry);
        let bindings = ModuleCommandBindings::analyse(&module, &registry);
        let classes = CfgCommandClasses::from_registry(&registry);

        assert!(Arc::ptr_eq(
            bindings.effective_semantics(),
            &classes.semantics
        ));
    }

    #[test]
    fn whole_module_cfg_uses_the_exact_custom_registry_traits() {
        let mut registry = CommandRegistry::build_default();
        let mut custom = registry.get("puts").expect("puts spec").clone();
        custom.traits |= Traits::TERMINATES_BLOCK;
        registry.insert(custom);

        let module = crate::lowering::lower_to_ir("puts before\nset reached 1", &registry);
        let cfg = build_cfg_with_registry(&module, false, &registry);
        let entry = &cfg.top_level.blocks[&cfg.top_level.entry];
        assert!(
            matches!(entry.terminator, Some(Terminator::Return { .. })),
            "the custom registry's terminating command must shape the whole-module CFG: {entry:?}"
        );
        assert!(
            cfg.top_level.blocks.values().any(|block| {
                block.name.starts_with("unreachable")
                    && block.statements.iter().any(|statement| {
                        matches!(statement, Statement::AssignConst { name, .. } if name == "reached")
                    })
            }),
            "the statement after the custom terminator must be unreachable"
        );
    }

    #[test]
    fn condition_var_writes_use_the_exact_custom_registry_roles() {
        let mut registry = CommandRegistry::build_default();
        let mut custom = registry.get("list").expect("list spec").clone();
        custom.arg_roles = &[(0, tcl_registry::ArgRole::VarWrite)];
        custom.arg_role_resolver = None;
        registry.insert(custom);

        let module = crate::lowering::lower_to_ir("if {[list slot]} {puts yes}", &registry);
        let cfg = build_cfg_with_registry(&module, false, &registry);
        let condition_defs = cfg
            .top_level
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .find_map(|statement| match statement {
                Statement::Call { command, defs, .. } if command == "<cond>" => Some(defs),
                _ => None,
            })
            .expect("condition command substitutions produce a synthetic CFG call");
        assert!(
            condition_defs.iter().any(|name| name == "slot"),
            "custom VarWrite role was replaced by a default Tcl registry: {condition_defs:?}"
        );
    }

    /// The classification helpers keep each site's own name
    /// normalisation: the terminator / throw / tailcall checks trim
    /// leading `:` runs (so canonical `::error` classifies), while
    /// [`CfgBuilder::lower_loop_jump`] matches the raw word (so
    /// `::break` stays a plain call there).
    #[test]
    fn cfg_class_helpers_keep_site_normalisation() {
        let classes = CfgCommandClasses::for_dialect(Some("tcl9.0"));
        assert!(classes.is_block_terminating_command("error"));
        assert!(classes.is_block_terminating_command("::throw"));
        assert!(classes.is_block_terminating_command("exit"));
        assert!(!classes.is_block_terminating_command("return"));
        assert!(!classes.is_block_terminating_command("break"));
        assert!(classes.is_catchable_throw("::error"));
        assert!(!classes.is_catchable_throw("exit"));
        assert!(classes.is_tailcall_command("::tailcall"));
        assert!(!classes.is_tailcall_command("error"));
        assert!(classes.is_loop_break_command("break"));
        assert!(!classes.is_loop_break_command("::break"));
        assert!(classes.is_loop_continue_command("continue"));
        assert!(!classes.is_loop_continue_command("break"));
    }

    #[test]
    fn opaque_host_barriers_match_calls_for_every_registry_proc_exit_command() {
        // This is deliberately registry-driven: today the traits yield
        // `error`, `exit`, `throw`, and `tailcall`, but a trait change must
        // extend this test automatically. Test both source spellings the CFG
        // accepts, including the global-qualified form.
        for command in proc_exit_host_commands() {
            for spelling in [command.clone(), format!("::{command}")] {
                for (kind, statement) in [
                    ("Call", host_call(spelling.clone())),
                    ("Barrier", host_barrier(spelling.clone())),
                ] {
                    assert_eq!(
                        flow_facts_stmt(&statement).1,
                        Completion::ProcExit,
                        "{kind} {spelling} must leave the procedure",
                    );

                    let script = Script::from_statements(vec![
                        statement,
                        Statement::AssignConst {
                            span: Span::new(2, 3),
                            name: "dead".into(),
                            name_braced: false,
                            value: "1".into(),
                            value_span: None,
                        },
                    ]);
                    let func = build_analysis_cfg("::test", &script);
                    let entry = &func.blocks[&func.entry];
                    assert_eq!(
                        entry.statements.len(),
                        1,
                        "{kind} {spelling} must keep following statements unreachable",
                    );
                    assert!(
                        matches!(entry.terminator, Some(Terminator::Return { .. })),
                        "{kind} {spelling} must terminate its CFG block, got {:?}",
                        entry.terminator,
                    );
                }
            }
        }
    }

    #[test]
    fn proc_exit_host_barriers_terminate_direct_and_opaque_switch_forms() {
        // Exact switches lower each arm directly; glob switches remain an
        // opaque Statement::Switch. In both representations, barriers whose
        // host command is a registry-described proc exit must retain the same
        // completion fact as a Call.
        let commands = proc_exit_host_commands();
        let direct = build_analysis_cfg("::direct", &proc_exit_barrier_switch(SwitchMode::Exact));
        assert!(matches!(
            direct.blocks[&direct.entry].terminator,
            Some(Terminator::Branch { .. })
        ));
        let direct_barriers: Vec<_> = direct
            .blocks
            .values()
            .filter(|block| {
                block
                    .statements
                    .iter()
                    .any(|stmt| matches!(stmt, Statement::Barrier { .. }))
            })
            .collect();
        assert_eq!(direct_barriers.len(), commands.len() + 1);
        assert!(
            direct_barriers
                .iter()
                .all(|block| { matches!(block.terminator, Some(Terminator::Return { .. })) })
        );

        let opaque = build_analysis_cfg("::opaque", &proc_exit_barrier_switch(SwitchMode::Glob));
        let entry = &opaque.blocks[&opaque.entry];
        assert!(matches!(
            entry.statements.as_slice(),
            [Statement::Switch { .. }]
        ));
        assert!(
            matches!(entry.terminator, Some(Terminator::Return { .. })),
            "an all-proc-exit opaque switch must not fall through, got {:?}",
            entry.terminator,
        );
    }

    #[test]
    fn empty_script_produces_entry_exit() {
        let func = build_test_cfg_function("::test", &Script::new(), true);
        assert_eq!(func.name, "::test");
        assert!(func.blocks.contains_key(&func.entry));
        // entry → exit
        assert!(func.blocks.len() >= 2);
    }

    #[test]
    fn linear_script() {
        let script = Script::from_statements(vec![
            Statement::AssignConst {
                span: Span::new(0, 7),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            },
            Statement::AssignConst {
                span: Span::new(8, 15),
                name: "y".into(),
                name_braced: false,
                value: "2".into(),
                value_span: None,
            },
        ]);
        let func = build_test_cfg_function("::test", &script, true);
        // Entry block should have both statements.
        let entry = &func.blocks[&func.entry];
        assert_eq!(entry.statements.len(), 2);
    }

    #[test]
    fn return_terminates() {
        let script = Script::from_statements(vec![
            Statement::AssignConst {
                span: Span::new(0, 7),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            },
            Statement::Return {
                span: Span::new(8, 16),
                value: Some("$x".into()),
                value_word: None,
                expr: None,
                command_binding: None,
                braced: false,
            },
            Statement::AssignConst {
                span: Span::new(17, 24),
                name: "y".into(),
                name_braced: false,
                value: "2".into(), // dead code
                value_span: None,
            },
        ]);
        let func = build_test_cfg_function("::test", &script, true);
        let entry = &func.blocks[&func.entry];
        // Only one statement before the return terminator.
        assert_eq!(entry.statements.len(), 1);
        assert!(matches!(entry.terminator, Some(Terminator::Return { .. })));
    }

    #[test]
    fn if_creates_branches() {
        let script = Script::from_statements(vec![Statement::If {
            span: Span::new(0, 30),
            clauses: vec![IfClause {
                condition: ExprNode::Var {
                    text: "$x".into(),
                    name: "x".into(),
                    start: 0,
                    end: 2,
                },
                condition_span: Span::new(3, 5),
                body: Script::from_statements(vec![Statement::AssignConst {
                    span: Span::new(7, 14),
                    name: "y".into(),
                    name_braced: false,
                    value: "1".into(),
                    value_span: None,
                }]),
                body_span: Span::new(6, 15),
                condition_base: None,
            }],
            else_body: None,
            else_span: None,
        }]);
        let func = build_test_cfg_function("::test", &script, true);
        // Should have at least: entry, if_then, if_next, if_end, exit
        assert!(func.blocks.len() >= 4);
        // Entry block should have a Branch terminator.
        let entry = &func.blocks[&func.entry];
        assert!(
            matches!(entry.terminator, Some(Terminator::Branch { .. })),
            "entry should branch; got {:?}",
            entry.terminator
        );
    }

    #[test]
    fn build_cfg_module() {
        let module = Module::default();
        let cfg = build_cfg(&module, false);
        assert_eq!(cfg.top_level.name, "::top");
        assert!(cfg.procedures.is_empty());
    }

    #[test]
    fn prepared_context_cfg_matches_compatibility_entry_point() {
        let registry = CommandRegistry::build_default();
        let module = crate::lowering::lower_to_ir(
            "proc writer {} { global answer; set answer 42 }\n\
             interp alias {} write-answer {} writer\n\
             write-answer\n",
            &registry,
        );
        let context = prepare_cfg_context_bundle(&module, &registry);

        assert_eq!(
            build_cfg_with_registry_and_context(
                &module,
                false,
                &registry,
                &context,
                tcl_lexer::LexerConfig::for_profile(registry.profile()),
            ),
            build_cfg_with_registry(&module, false, &registry),
        );
    }

    #[test]
    fn drop_word_keeps_structured_words_aligned() {
        let tokens = CommandTokens::from_lossy_parts(
            vec![Span::new(0, 4), Span::new(5, 8), Span::new(9, 13)],
            vec!["dict".into(), "for".into(), "body".into()],
            vec![TokenType::Esc, TokenType::Esc, TokenType::Str],
            vec![true, true, true],
            Vec::new(),
            None,
        );
        let dropped = drop_word(&tokens, 1);
        assert_eq!(dropped.argv_texts, vec!["dict", "body"]);
        assert!(dropped.words_align_with_argv_text());
        assert_eq!(dropped.words()[1].legacy_text(), "body");
    }

    /// A `catch` whose body is one straight-line block is lowered into real
    /// blocks, so the ordinary emitters compile it: its variables reach the
    /// LVT and the optimiser can see inside (#2207).
    #[test]
    fn straight_line_catch_lowers_to_real_blocks() {
        let func = build_test_cfg_function("::test", &straight_line_catch_script(), true);
        let body_id = func
            .blocks
            .keys()
            .find(|id| func.block_name(**id).starts_with("catch_body_"))
            .copied()
            .expect("expected a catch_body block");
        // The body's own statement is in the body block, not summarised onto
        // an opaque call.
        assert!(
            func.blocks[&body_id]
                .statements
                .iter()
                .any(|s| matches!(s, Statement::AssignConst { name, .. } if name == "inner")),
            "the body's write belongs to the body block",
        );
        // The result variable is still defined for SSA, on the block both
        // paths reach.
        assert!(
            func.blocks.iter().any(|(id, blk)| {
                func.block_name(*id).starts_with("catch_end_")
                    && blk.statements.iter().any(|s| {
                        matches!(
                            s,
                            Statement::Call { command, defs, .. }
                                if command == "catch" && defs.iter().any(|d| d == "result")
                        )
                    })
            }),
            "result var must be defined at the merge",
        );
    }

    /// A body that terminates its block — here an `error` — keeps the opaque
    /// form: the split-off part would fall outside the exception range.
    #[test]
    fn catch_with_terminating_body_stays_opaque() {
        let script = Script::from_statements(vec![Statement::Catch {
            span: Span::new(0, 30),
            body: Script::from_statements(vec![Statement::Call {
                span: Span::new(7, 14),
                command: "error".into(),
                canonical_command: None,
                args: vec!["boom".into()],
                defs: vec![],
                reads: vec![],
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: None,
                foreach_groups: None,
            }]),
            body_span: Span::new(6, 15),
            result_var: Some("result".into()),
            options_var: None,
            raw_args: vec!["{error boom}".into(), "result".into()],
            tokens: None,
        }]);
        let func = build_test_cfg_function("::test", &script, true);
        let entry = &func.blocks[&func.entry];
        assert!(
            entry.statements.iter().any(|s| matches!(
                s,
                Statement::Call { command, defs, .. } if command == "catch" && !defs.is_empty()
            )),
            "a terminating body keeps the opaque call with summarised defs",
        );
        assert!(
            !func
                .blocks
                .keys()
                .any(|id| func.block_name(*id).starts_with("catch_body_")),
            "and is not lowered into blocks",
        );
    }

    fn straight_line_catch_script() -> Script {
        Script::from_statements(vec![Statement::Catch {
            span: Span::new(0, 30),
            body: Script::from_statements(vec![Statement::AssignConst {
                span: Span::new(7, 14),
                name: "inner".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            }]),
            body_span: Span::new(6, 15),
            result_var: Some("result".into()),
            options_var: None,
            raw_args: vec!["{set inner 1}".into(), "result".into()],
            tokens: None,
        }])
    }

    #[test]
    fn foreach_synthetic_call_records_iterator_group_sizes() {
        // ``foreach {a b} L1 c L2 { … }`` has two iterator groups
        // — the first binds two vars, the second binds one.  The
        // synthesised header `Statement::Call` must record the
        // group sizes via ``foreach_groups`` so codegen can
        // reconstruct the original pairing.
        let body = Script::from_statements(vec![Statement::AssignConst {
            span: Span::new(0, 0),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        }]);
        let script = Script::from_statements(vec![Statement::Foreach {
            span: Span::new(0, 0),
            iterators: vec![
                ForeachIterator {
                    vars: vec!["a".into(), "b".into()],
                    vars_word: None,
                    list_arg: "L1".into(),
                    list_braced: false,
                },
                ForeachIterator {
                    vars: vec!["c".into()],
                    vars_word: None,
                    list_arg: "L2".into(),
                    list_braced: false,
                },
            ],
            body,
            body_span: Span::new(0, 0),
            is_lmap: false,
            raw_args: vec![],
            is_dict_iteration: false,
            is_array_iteration: false,
            is_file_iteration: false,
            raw_tokens: None,
        }]);
        let func = build_test_cfg_function("::test", &script, true);
        let mut found_groups: Option<Vec<usize>> = None;
        for block in func.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call {
                    command,
                    foreach_groups,
                    ..
                } = stmt
                    && command == "foreach"
                {
                    found_groups = foreach_groups.clone();
                }
            }
        }
        assert_eq!(found_groups, Some(vec![2, 1]));
    }

    #[test]
    fn dedup_preserves_order() {
        let mut v = vec!["a".into(), "b".into(), "a".into(), "c".into(), "b".into()];
        dedup_preserve_order(&mut v);
        assert_eq!(v, vec!["a", "b", "c"]);
    }

    // Uplevel-literal-set wiring tests.
    //
    // Each test drives the full pipeline:
    // `lower_to_ir` → `build_cfg` (which calls `prepare_cfg_context`).
    // The assertions inspect the resulting CFG to confirm that calls
    // to upvar-using procs carry the expected caller-side defs.

    fn lower_module(src: &str) -> Module {
        use tcl_registry::CommandRegistry;
        crate::lowering::lower_to_ir(src, &CommandRegistry::build_default())
    }

    #[test]
    fn functions_of_one_module_lower_each_nested_body_once() {
        let source = "namespace eval a {\nnamespace eval b {\nnamespace eval c {\nset x 1\n}\n}\n}";
        let registry = tcl_registry::CommandRegistry::build_default();
        let module = crate::lowering::lower_to_ir(source, &registry);
        let context = prepare_cfg_context_bundle(&module, &registry);
        let build = |name: &str, body: &Script, namespace: &str| {
            build_cfg_function_with_prepared_context(
                name,
                body,
                namespace,
                &registry,
                false,
                &context,
                tcl_lexer::LexerConfig::default(),
            );
        };
        build("::top", &module.top_level, "::");
        assert_eq!(context.lowered_scripts.len(), 3);
        for (name, unit) in &module.body_units {
            build(name, &unit.body, &unit.execution_namespace);
        }
        assert_eq!(context.lowered_scripts.len(), 3);
    }

    // --- escaping_loop_jumps: try propagation and
    // dead-code early-stop
    //
    // These exercise the helper directly: their end-to-end W210 effect is
    // masked by a separate, pre-existing `while 1` exit-reachability behaviour
    // (Rust treats the post-loop block of an infinite loop as reachable), so we
    // assert the `(can_break, can_continue)` result the wiring keys off.

    #[test]
    fn escaping_loop_jumps_follows_try_but_not_catch() {
        // `try { break }` (no matching handler) propagates the break to the
        // enclosing loop; `catch { break }` absorbs it (yields code 3). Confirmed
        // against tclsh 9.0.3.
        assert_eq!(
            escaping_loop_jumps(&lower_module("try { break }").top_level, 0),
            (true, false),
            "try propagates break",
        );
        assert_eq!(
            escaping_loop_jumps(&lower_module("try { continue } finally { }").top_level, 0),
            (false, true),
            "try (with finally) propagates continue",
        );
        assert_eq!(
            escaping_loop_jumps(
                &lower_module("try { puts x } on error {} { break }").top_level,
                0
            ),
            (true, false),
            "a break in a try handler body propagates",
        );
        assert_eq!(
            escaping_loop_jumps(&lower_module("catch { break }").top_level, 0),
            (false, false),
            "catch absorbs break (does not propagate)",
        );
    }

    #[test]
    fn escaping_loop_jumps_stops_after_non_completing_stmt() {
        // A `break`/`continue` after a statement that cannot complete normally
        // is dead code and must not be collected as an escaping jump (else it
        // forges a spurious loop-exit edge).
        assert_eq!(
            escaping_loop_jumps(&lower_module("error bad\nbreak").top_level, 0),
            (false, false),
            "dead break after error is not collected",
        );
        assert_eq!(
            escaping_loop_jumps(&lower_module("return\ncontinue").top_level, 0),
            (false, false),
            "dead continue after return is not collected",
        );
        // A live jump before dead code IS collected (and stops the scan there).
        assert_eq!(
            escaping_loop_jumps(&lower_module("break\nset x 1").top_level, 0),
            (true, false),
            "live break is collected",
        );
    }

    /// `escaping_loop_jumps` and the
    /// mutually-recursive `switch_escaping_jumps` recurse once per nested
    /// `if`/`switch`/`Block`/`UpFrame`/`try` body, with no depth cap of
    /// their own before this fix. Transitively bounded to
    /// `MAX_LOWER_DEPTH` (256) by the lowering pass today, so this is
    /// defence-in-depth / consistency with every other full-tree walker in
    /// this crate, not a currently-reproducible crash. 1000 levels of
    /// source nesting is comfortably past this new cap; the assertion is
    /// that `escaping_loop_jumps` returns at all, not what it returns.
    /// Spawns its own big-stack thread since the lexer/CST/segmenter
    /// stages upstream of the lowering cap still walk the full
    /// un-truncated source nesting before that cap trims it — same
    /// rationale as
    /// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
    #[test]
    fn deeply_nested_if_survives_escaping_loop_jumps() {
        const DEPTH: usize = 1000;
        const STACK_SIZE: usize = 64 * 1024 * 1024;
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("break\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let _ = escaping_loop_jumps(&lower_module(&src).top_level, 0);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    fn find_call_defs<'a>(func: &'a Function, command: &str) -> Option<&'a [String]> {
        for block in func.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call {
                    command: c, defs, ..
                } = stmt
                    && c == command
                {
                    return Some(defs);
                }
            }
        }
        None
    }

    #[test]
    fn rooted_regexp_value_form_does_not_widen_runtime_selected_method_frame() {
        let registry = CommandRegistry::build_default();
        let module = crate::lowering::lower_to_ir(
            "oo::class create C {\n\
                 method value {re s} {::regexp $re $s}\n\
                 method capture {re s target} {::regexp $re $s $target}\n\
             }",
            &registry,
        );
        let context = prepare_cfg_context_with_registry(&module, &registry);
        let build = |name: &str| {
            let method = &module.methods[name];
            build_cfg_method_function_with_upvars(
                name,
                &method.body,
                method.execution_namespace.clone(),
                true,
                &registry,
                module.plain_command_dispatch,
                context.clone(),
                CallerFrameReach::None,
            )
        };
        let has_opaque_variable_barrier = |function: &Function| {
            function.blocks.values().any(|block| {
                block.statements.iter().any(|statement| {
                    matches!(
                        statement,
                        Statement::Barrier { reason, .. }
                            if reason.contains("writes a source-opaque variable name")
                    )
                })
            })
        };

        let value = build("::C::value");
        assert!(
            !has_opaque_variable_barrier(&value),
            "an absolute two-operand regexp has no capture variable"
        );

        let capture = build("::C::capture");
        assert!(
            has_opaque_variable_barrier(&capture),
            "a dynamic capture name must still widen the variable frame"
        );
    }

    #[test]
    fn detect_upvar_procs_registers_short_and_qualified() {
        let module = lower_module("proc ::ns::p {} { upvar 1 caller_x x }\nproc ::ns::p2 {} {}");
        let upvar_procs = detect_upvar_procs(&module);
        assert!(upvar_procs.contains_key("::ns::p"));
        assert!(upvar_procs.contains_key("p"));
        // p2 has no upvar — not registered.
        assert!(!upvar_procs.contains_key("::ns::p2"));
        assert!(!upvar_procs.contains_key("p2"));
    }

    #[test]
    fn redefined_procedure_generation_is_an_opaque_frame_effect() {
        let module = lower_module(
            "proc p {} {}\n\
             rename p old\n\
             proc p {} {upvar 1 x y; set y 2}\n\
             proc caller {} {p}",
        );
        let summaries = detect_upvar_procs(&module);
        assert!(summaries["::p"].caller_frame_barrier().writes);
        let cfg = build_cfg(&module, false);
        assert!(cfg.procedures["::caller"].caller_frame_barrier.writes);
    }

    #[test]
    fn recovered_procedure_without_a_published_summary_is_opaque() {
        let module = lower_module(
            "namespace eval ::n [list proc writer {} {upvar 1 x y; ::set y 2}]\n\
             proc caller {} {::n::writer}",
        );
        assert!(!module.procedures.contains_key("::n::writer"));
        let cfg = build_cfg(&module, false);
        assert!(cfg.procedures["::caller"].caller_frame_barrier.writes);
    }

    // A wrapper proc
    // that reaches an already-known upvar proc through a *plain* call
    // (`real_worker $fvar $nvar $script`, not `uplevel`) does NOT itself
    // become an upvar-write target for its own caller — tclsh9.0/8.6-
    // verified (`can't read "myf": no such variable"` when the caller reads
    // the variable in a statement separate from the call, i.e. genuinely
    // outside any `uplevel`'d script argument). A plain call only shares
    // *values*, not stack frames: `real_worker`'s own `upvar 1` reaches the
    // wrapper's frame, not the wrapper's caller's frame; treating such a
    // pass-through as transitive is wrong, as reading the variable outside
    // any uplevel'd script shows. The tcllib idiom
    // (`page::util::flow`) reaches its own worker via `uplevel 1 [list
    // ... ]`, not a plain call — that genuinely propagates one frame further,
    // confirmed against tclsh9.0 — but modelling it soundly (composing the
    // wrapper's own uplevel level with the callee's upvar level) is not done
    // here.

    /// The summary of a procedure that does nothing to its caller's frame and
    /// hands `param` to one that runs it as a script.
    fn only_hands_on(param: &str) -> UpvarInfo {
        UpvarInfo {
            computed_command: ComputedCommand::Handed,
            script_params: BTreeSet::from([param.to_owned()]),
            ..UpvarInfo::default()
        }
    }

    #[test]
    fn detect_upvar_procs_does_not_propagate_through_a_plain_call_wrapper() {
        // TN — `wrapper` has no `upvar` of its own, and its call to the
        // known upvar proc `real_worker` is a plain call (not `uplevel`),
        // so its summary must hold only the script it hands on (#3566).
        let module = lower_module(
            "proc real_worker {fvar nvar script} {\n\
             upvar 1 $fvar f\n\
             upvar 1 $nvar n\n\
             set f 1\n\
             set n 2\n\
             uplevel 1 $script\n\
             }\n\
             proc wrapper {fvar nvar script} {\n\
             real_worker $fvar $nvar $script\n\
             }",
        );
        let upvar_procs = detect_upvar_procs(&module);
        assert_eq!(
            upvar_procs["wrapper"],
            only_hands_on("script"),
            "a plain-call wrapper must not be treated as a transitive upvar proc",
        );
    }

    #[test]
    fn detect_upvar_procs_does_not_propagate_when_args_are_not_passed_through() {
        // TN — `unrelated_wrapper` calls the known upvar proc `real_worker`,
        // but with literal args ("x"/"y"), not its own parameters passed
        // through unchanged — real tclsh9.0/8.6 confirms this genuinely
        // errors ("can't read \"myf\": no such variable"), so its summary
        // must hold only the script it hands on (#3566).
        let module = lower_module(
            "proc real_worker {fvar nvar script} {\n\
             upvar 1 $fvar f\n\
             upvar 1 $nvar n\n\
             set f 1\n\
             set n 2\n\
             uplevel 1 $script\n\
             }\n\
             proc unrelated_wrapper {a b c} {\n\
             real_worker x y $c\n\
             }",
        );
        let upvar_procs = detect_upvar_procs(&module);
        assert_eq!(
            upvar_procs["unrelated_wrapper"],
            only_hands_on("c"),
            "unrelated_wrapper passes literal args, not its own params — must not propagate",
        );
    }

    /// The *other* half of the rule
    /// the two tests above pin. A level-**1** effect stops at the wrapper's
    /// own frame, but a level that lands past the callee's caller reaches
    /// this proc's caller through an ordinary call, so the wrapper really
    /// does become a caller-frame writer.
    ///
    /// Byte-identical on tclsh 9.0.4 and 8.6.16:
    ///
    /// ```tcl
    /// proc setUp2 {var} { uplevel 2 [list set $var 99] }
    /// proc middle {}    { setUp2 answer }
    /// proc outer  {}    { middle ; return $answer }
    /// puts [outer]        ;# -> 99
    /// ```
    #[test]
    fn detect_upvar_procs_propagates_a_beyond_caller_effect_one_plain_hop() {
        let module = lower_module(
            "proc setUp2 {var} {\n             uplevel 2 [list set $var 99]\n             }\n             proc middle {} {\n             setUp2 answer\n             }",
        );
        let upvar_procs = detect_upvar_procs(&module);
        let middle = upvar_procs
            .get("middle")
            .expect("a plain call to a beyond-caller writer registers the wrapper");
        assert!(
            middle.caller_frame_opaque_writes,
            "setUp2's `uplevel 2` lands in middle's caller: {middle:?}"
        );
        assert!(
            middle.caller_frame_opaque_reads,
            "the same script may read there too: {middle:?}"
        );
    }

    /// On tclsh 9.0.4:
    ///
    /// ```tcl
    /// proc far {} {uplevel 2 {set x 2}}
    /// interp alias {} via {} far
    /// proc middle {} {via}
    /// proc outer {} {set x 1; middle; return $x}
    /// puts [outer] ;# -> 2
    /// ```
    #[test]
    fn alias_terminal_proc_propagates_a_beyond_caller_effect() {
        let module = lower_module(
            "proc far {} {uplevel 2 {set x 2}}\n\
             interp alias {} via {} far\n\
             proc middle {} {via}",
        );
        let upvar_procs = detect_upvar_procs(&module);
        let middle = upvar_procs
            .get("::middle")
            .expect("the alias resolves to far's beyond-caller effect");
        assert!(middle.caller_frame_opaque_writes, "{middle:?}");
        assert!(middle.caller_frame_opaque_reads, "{middle:?}");
    }

    /// TN — `uplevel #0` (global) and `uplevel 0` (the callee's own frame)
    /// reach no caller at all, so neither is a beyond-caller effect and
    /// neither makes a plain-call wrapper one.
    #[test]
    fn detect_upvar_procs_does_not_propagate_a_global_or_own_frame_level() {
        for level in ["#0", "0"] {
            let module = lower_module(&format!(
                "proc setSomewhere {{var}} {{\n                 uplevel {level} [list set $var 99]\n                 }}\n                 proc wrapper {{}} {{\n                 setSomewhere answer\n                 }}"
            ));
            let upvar_procs = detect_upvar_procs(&module);
            assert!(
                !upvar_procs.contains_key("wrapper"),
                "`uplevel {level}` never touches a caller frame: {upvar_procs:?}"
            );
        }
    }

    /// The published summaries carry no composition bookkeeping — they are
    /// folded into every procedure's `function_lattice` memo key, so only
    /// what a call site actually reads may travel in them.
    #[test]
    fn detect_upvar_procs_publishes_no_plain_call_bookkeeping() {
        let module = lower_module(
            "proc setUp2 {var} {\n             uplevel 2 [list set $var 99]\n             }\n             proc middle {} {\n             setUp2 answer\n             }",
        );
        for (name, info) in detect_upvar_procs(&module) {
            assert!(
                info.plain_calls.is_empty(),
                "{name} published composition input: {info:?}"
            );
        }
    }

    #[test]
    fn prepare_cfg_context_registers_params_for_all_procs() {
        let module = lower_module("proc ::ns::p {a b} { upvar 1 $a x }\nproc q {c} {}");
        let (_upvar_procs, proc_params, _global_write_procs, _command_bindings) =
            prepare_cfg_context(&module);
        assert_eq!(
            proc_params.get("::ns::p"),
            Some(&vec!["a".to_string(), "b".to_string()]),
        );
        assert_eq!(
            proc_params.get("p"),
            Some(&vec!["a".to_string(), "b".to_string()]),
        );
        // q has no upvar but its params should still be in proc_params.
        assert_eq!(proc_params.get("q"), Some(&vec!["c".to_string()]));
    }

    #[test]
    fn literal_upvar_proc_call_augments_defs() {
        // Caller invokes a proc whose body has `upvar 1 caller_x x`.
        // The call should land with `caller_x` in its defs.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; set x 1 }\n\
             setter",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(
            defs.contains(&"caller_x".to_string()),
            "expected caller_x in defs, got {defs:?}",
        );
    }

    #[test]
    fn alias_to_upvar_uses_its_prepended_frame_level() {
        // Tcl 9.0.4: `bind` executes `upvar 1 target local`; assigning
        // `local` in `setter` therefore assigns `target` in its caller.
        // The frame descriptor and argv are both supplied by the closed
        // command binding, not by the source spelling `bind`.
        let module = lower_module(
            "interp alias {} bind {} upvar 1\n\
             proc setter {} { bind target local; set local 99 }\n\
             setter",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(
            defs.contains(&"target".to_owned()),
            "the aliased upvar target must invalidate its caller: {defs:?}"
        );
    }

    #[test]
    fn param_upvar_proc_call_resolves_call_site_arg() {
        // `proc setter {name} { upvar 1 $name x }` aliased to whatever
        // the caller passes for `name`.  Call `setter my_var` should
        // augment the call with `my_var` in defs.
        let module = lower_module(
            "proc setter {name} { upvar 1 $name x; set x 1 }\n\
             setter my_var",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(
            defs.contains(&"my_var".to_string()),
            "expected my_var in defs, got {defs:?}",
        );
    }

    #[test]
    fn early_and_late_aliases_to_upvar_proc_prepend_the_caller_target() {
        for source in [
            "interp alias {} assign {} setter target\n\
             proc setter {name} { upvar 1 $name x; set x 1 }\n\
             proc outer {} { assign }",
            "proc setter {name} { upvar 1 $name x; set x 1 }\n\
             proc outer {} { assign }\n\
             interp alias {} assign {} setter target",
        ] {
            let module = lower_module(source);
            let cfg = build_cfg(&module, false);
            let outer = cfg
                .procedures
                .get("::outer")
                .expect("outer proc CFG should exist");
            let defs = find_call_defs(outer, "assign").expect("alias call should be in outer CFG");
            assert!(
                defs.contains(&"target".to_owned()),
                "alias definition order must not hide its prepended upvar target: {defs:?}",
            );
        }
    }

    #[test]
    fn alias_chain_preserves_prefix_order_for_upvar_proc_arguments() {
        let module = lower_module(
            "proc setter {first name} { upvar 1 $name x; set x 1 }\n\
             interp alias {} inner {} setter first\n\
             interp alias {} outer {} inner second\n\
             outer",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "outer")
            .expect("outer alias call should be in top-level CFG");
        assert!(
            defs.contains(&"second".to_owned()),
            "inner then outer alias prefixes must remain in runtime argv order: {defs:?}",
        );
        assert!(
            !defs.contains(&"first".to_owned()),
            "the first fixed argument must not be projected onto the second parameter: {defs:?}",
        );
    }

    #[test]
    fn substituted_upvar_actual_is_opaque_not_a_literal_def() {
        // The source spelling `$caller_var` is not the variable name passed
        // at runtime. No precise def may be manufactured from that spelling.
        let module = lower_module(
            "proc setter {name} { upvar 1 $name x }\n\
             setter $caller_var",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(
            !defs.contains(&"caller_var".to_string()),
            "substituted source text became a literal caller def: {defs:?}",
        );
        assert_eq!(
            cfg.top_level.caller_frame_barrier,
            crate::dynamic_names::DynamicNameBarrier {
                writes: true,
                destroys: false,
                reads: false,
            }
        );
    }

    #[test]
    fn trailing_expansion_preserves_a_known_upvar_actual_prefix() {
        let module = lower_module(
            "proc setter {name args} { upvar 1 $name x; set x 1 }\n\
             setter my_var {*}$rest",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(defs.contains(&"my_var".to_string()), "defs={defs:?}");
    }

    #[test]
    fn expanded_upvar_actual_is_opaque_not_a_literal_def() {
        let module = lower_module(
            "proc setter {name} { upvar 1 $name x; set x 1 }\n\
             setter {*}$actual",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert!(
            defs.is_empty(),
            "expanded source text became defs: {defs:?}"
        );
        assert_eq!(
            cfg.top_level.caller_frame_barrier,
            crate::dynamic_names::DynamicNameBarrier {
                writes: true,
                destroys: false,
                reads: false,
            }
        );
    }

    /// A call omitting a `Name` parameter defines the place the parameter's
    /// default names, as Tcl binds the default; a default that names no
    /// variable the analysis can place widens the caller's frame, as a
    /// substituted argument does.
    #[test]
    fn an_omitted_upvar_parameter_defines_its_default() {
        let module = lower_module(
            "proc setter {{name n}} { upvar 1 $name x; set x 1 }\n\
             setter",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call should be in top-level CFG");
        assert_eq!(defs, vec!["n".to_owned()]);
        assert_eq!(
            cfg.top_level.caller_frame_barrier,
            crate::dynamic_names::DynamicNameBarrier::default()
        );
        let module = lower_module(
            "proc setter {{name a(1)}} { upvar 1 $name x; set x 1 }\n\
             setter",
        );
        let cfg = build_cfg(&module, false);
        assert_eq!(
            cfg.top_level.caller_frame_barrier,
            crate::dynamic_names::DynamicNameBarrier {
                writes: true,
                destroys: false,
                reads: false,
            }
        );
    }

    #[test]
    fn computed_or_expanded_direct_head_is_not_misidentified_as_a_static_callee() {
        for call in ["$command target", "{*}$invocation"] {
            let module = lower_module(&format!(
                "proc setter {{name}} {{ upvar 1 $name x; set x 1 }}\n{call}"
            ));
            let cfg = build_cfg(&module, false);
            assert_eq!(
                cfg.top_level.caller_frame_barrier,
                crate::dynamic_names::DynamicNameBarrier::default(),
                "call={call}"
            );
        }
    }

    #[test]
    fn non_upvar_proc_call_unchanged() {
        // No upvar in the callee — the call's defs should be empty.
        let module = lower_module("proc no_upvar {} { set x 1 }\nno_upvar");
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "no_upvar")
            .expect("no_upvar call should be in top-level CFG");
        assert!(defs.is_empty(), "expected no augmented defs, got {defs:?}");
    }

    #[test]
    fn qualified_call_resolves_via_qualified_key() {
        // `proc ::ns::setter` is registered under both `::ns::setter`
        // and `setter`.  A qualified call site `::ns::setter` should
        // resolve via the qualified key.
        let module = lower_module(
            "proc ::ns::setter {} { upvar 1 caller_x x }\n\
             ::ns::setter",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "::ns::setter")
            .expect("::ns::setter call should be in top-level CFG");
        assert!(
            defs.contains(&"caller_x".to_string()),
            "expected caller_x in defs (qualified call), got {defs:?}",
        );
    }

    #[test]
    fn cross_proc_call_inside_proc_body_augments_defs() {
        // Outer proc calls an inner upvar-using proc.  The outer
        // proc's CFG should reflect the augmented defs.
        let module = lower_module(
            "proc inner {} { upvar 1 caller_x x }\n\
             proc outer {} { inner }",
        );
        let cfg = build_cfg(&module, false);
        let outer = cfg
            .procedures
            .get("::outer")
            .expect("outer proc CFG should exist");
        let defs = find_call_defs(outer, "inner").expect("inner call should be in outer CFG");
        assert!(
            defs.contains(&"caller_x".to_string()),
            "expected caller_x in inner's defs (called from outer), got {defs:?}",
        );
    }

    #[test]
    fn late_alias_call_inside_proc_uses_projected_global_write_summary() {
        // `outer` links its `x` to the global the projected summary writes;
        // without the link its `x` is a local no callee reaches (#3001).
        for (link, defined) in [("global x; ", true), ("", false)] {
            let module = lower_module(&format!(
                "proc ::mutate {{}} {{ global x; set x 99 }}\n\
                 proc ::z::mutate {{}} {{}}\n\
                 proc ::outer {{}} {{ {link}call_mutate }}\n\
                 interp alias {{}} call_mutate {{}} mutate",
            ));
            let cfg = build_cfg(&module, false);
            let outer = cfg
                .procedures
                .get("::outer")
                .expect("outer proc CFG should exist");
            let defs = find_call_defs(outer, "call_mutate")
                .expect("late alias call should be in outer CFG");
            assert_eq!(
                defs.contains(&"x".to_owned()),
                defined,
                "projected alias summary at the inner call ({link:?}): {defs:?}",
            );
        }
    }

    #[test]
    fn upvar_call_inside_if_branch_augments_defs() {
        // Calls inside structured constructs (if branches, while
        // bodies, ...) must also be augmented — the wiring runs in
        // `lower_script`, which is invoked recursively for every
        // body.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_y y }\n\
             if {1} { setter }",
        );
        let cfg = build_cfg(&module, false);
        let defs = find_call_defs(&cfg.top_level, "setter")
            .expect("setter call in if-branch should be in top-level CFG");
        assert!(
            defs.contains(&"caller_y".to_string()),
            "expected caller_y in defs (call inside if branch), got {defs:?}",
        );
    }

    #[test]
    fn empty_module_no_upvar_context_no_panic() {
        // Empty module → empty upvar_procs and proc_params.  Building
        // a CFG should still succeed.
        let module = Module::default();
        let cfg = build_cfg(&module, false);
        assert_eq!(cfg.top_level.name, "::top");
        assert!(cfg.procedures.is_empty());
    }

    #[test]
    fn build_cfg_function_does_not_apply_upvar_wiring() {
        // `build_cfg_function` is the no-context variant used by
        // tests and one-off CFG construction.  It MUST NOT augment
        // defs even when the script calls a known upvar proc —
        // the function only sees the script, not a module.
        let module = lower_module("proc setter {} { upvar 1 caller_x x }\nsetter");
        // Build only the top-level CFG via the no-context API.
        let func = build_cfg_function(
            "::top",
            &module.top_level,
            true,
            &CommandRegistry::build_default(),
            module.plain_command_dispatch,
        );
        let defs = find_call_defs(&func, "setter").expect("setter call should be in top-level CFG");
        assert!(
            defs.is_empty(),
            "build_cfg_function without context should leave defs empty, got {defs:?}",
        );
    }

    // Embedded-substitution form: `[upvar_proc arg]` in every evaluated
    // statement value, argument, expression, return, or condition surface.

    /// Walk every block looking for a Call whose `defs` contain
    /// *def*.  Returns the command name when found.
    fn find_call_with_def<'a>(func: &'a Function, def: &str) -> Option<&'a str> {
        for block in func.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call { command, defs, .. } = stmt
                    && defs.iter().any(|d| d == def)
                {
                    return Some(command);
                }
            }
        }
        None
    }

    #[test]
    fn embedded_subst_in_assign_value_emits_its_word_effects() {
        // `set foo [setter]` where setter upvars caller_x.  The
        // resulting CFG should have a word-effects `<word-effects>`
        // Call with `caller_x` in its defs, emitted BEFORE the
        // `set foo ...` AssignValue.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; return $x }\n\
             set foo [setter]",
        );
        let cfg = build_cfg(&module, false);
        let cmd = find_call_with_def(&cfg.top_level, "caller_x")
            .expect("expected a Call carrying caller_x in defs");
        assert_eq!(cmd, "<word-effects>");
    }

    /// The `(defs, reads)` of the first call named `command` in `func`.
    fn defs_and_reads<'a>(
        func: &'a Function,
        command: &str,
    ) -> Option<(&'a [String], &'a [String])> {
        func.blocks.values().find_map(|block| {
            block.statements.iter().find_map(|stmt| match stmt {
                Statement::Call {
                    command: name,
                    defs,
                    reads,
                    ..
                } if name == command => Some((defs.as_slice(), reads.as_slice())),
                _ => None,
            })
        })
    }

    /// Where a statement's `[…]` substitutions write a place its own words read,
    /// the call that carries the write reads it too — the version before the
    /// write feeds the word that runs ahead of it. A read inside a command the
    /// statement runs, or inside the expression word of one, is a read of the
    /// statement.
    #[test]
    fn the_call_carrying_a_write_reads_the_place_its_statement_reads() {
        for (body, carrier) in [
            ("set r [expr {$x + [set x 10] + $x}]", "<word-effects>"),
            ("expr {$x + [set x 10]}", "<word-effects>"),
            ("set r \"$x [set x 10]\"", "<word-effects>"),
            ("incr r [expr {$x + [set x 10]}]", "<word-effects>"),
            ("return [expr {$x + [set x 10]}]", "<word-effects>"),
            (
                "set r [expr {[string length $x] + [set x 10]}]",
                "<word-effects>",
            ),
            (
                "set r [expr {[expr {$x + 1}] + [set x 10]}]",
                "<word-effects>",
            ),
            ("if {$x + [set x 10] > 3} {puts a}", "<cond>"),
            ("while {$x + [set x 10] < 3} {break}", "<cond>"),
            ("puts [expr {$x + [set x 10] + $x}]", "puts"),
            ("foo $x [incr x] $x", "foo"),
        ] {
            let module = lower_module(&format!("proc p {{}} {{ set x 1; set r 5; {body} }}"));
            let cfg = build_cfg(&module, false);
            let p = cfg.procedures.get("::p").expect("::p CFG");
            let (defs, reads) = defs_and_reads(p, carrier).expect(body);
            assert!(defs.iter().any(|name| name == "x"), "{body}: {defs:?}");
            assert!(reads.iter().any(|name| name == "x"), "{body}: {reads:?}");
        }
    }

    /// A place no word of the statement reads is no read of the call that
    /// carries its write: the store the write overwrites stays dead, as it was
    /// before a statement's reads were told from its writes, and a `gets` that
    /// fills a loop's variable reads nothing of it.
    #[test]
    fn the_call_carrying_a_write_leaves_a_place_its_statement_never_reads_alone() {
        for (body, carrier, place) in [
            ("set r [expr {[set x 10] + 1}]", "<word-effects>", "x"),
            ("puts [set x 2]", "puts", "x"),
            (
                "while {[gets $fd line] >= 0} {puts $line}",
                "<cond>",
                "line",
            ),
            ("if {[set x 10] > $r} {puts a}", "<cond>", "x"),
        ] {
            let module = lower_module(&format!(
                "proc p {{fd}} {{ set x 1; set r 5; set line {{}}; {body} }}"
            ));
            let cfg = build_cfg(&module, false);
            let p = cfg.procedures.get("::p").expect("::p CFG");
            let (defs, reads) = defs_and_reads(p, carrier).expect(body);
            assert!(defs.iter().any(|name| name == place), "{body}: {defs:?}");
            assert!(!reads.iter().any(|name| name == place), "{body}: {reads:?}");
        }
    }

    /// The `(command, defs)` of every call in `func`'s blocks, in order.
    fn calls_in_order(func: &Function) -> Vec<(&str, &[String])> {
        func.blocks
            .values()
            .flat_map(|block| &block.statements)
            .filter_map(|stmt| match stmt {
                Statement::Call { command, defs, .. } => Some((command.as_str(), defs.as_slice())),
                _ => None,
            })
            .collect()
    }

    fn position_of(calls: &[(&str, &[String])], command: &str) -> usize {
        calls
            .iter()
            .position(|(name, _)| *name == command)
            .unwrap_or_else(|| panic!("no {command} in {calls:?}"))
    }

    /// A body runs only once its procedure is invoked, so a call to a
    /// procedure the file defines later is the module's own where the load
    /// cannot run the caller before the callee's definition (#2407). A run of
    /// the caller before it, by name, through a renamed or aliased command, or
    /// by code no name shows, a definition the
    /// load may not surely run, a callback stored before the callee's
    /// definition (an event-loop entry may run it there), a trace or a rebound
    /// builtin keeps it unseen.
    #[test]
    fn a_forward_call_in_a_body_the_load_runs_later_is_named() {
        let unseen_in = |src: &str| {
            let cfg = build_cfg(&lower_module(src), false);
            calls_in_order(&cfg.procedures["::twice"])
                .iter()
                .any(|(command, _)| *command == "<unseen-call>")
        };
        let twice = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n";
        let bump = "proc bump {name} {upvar 1 $name v; incr v}\n";
        let caller = "proc c {} {set x 0; twice x; return $x}\n";
        for between in [
            "",
            "set x 0\n",
            "variable y 1\n",
            "package provide p 1\n",
            "proc d {} {set y 0; twice y; return $y}\n",
        ] {
            let src = format!("{twice}{between}{bump}{caller}puts [c]\n");
            assert!(!unseen_in(&src), "{src}");
        }
        for src in [
            format!("{twice}set x 0\ntwice x\n{bump}"),
            format!("{twice}{caller}puts [c]\n{bump}"),
            format!("{twice}{caller}after 0 {{puts [c]}}\nupdate\n{bump}"),
            format!("{twice}eval $script\n{bump}"),
            format!("{twice}{caller}proc runner {{}} {{c}}\nrename runner early\nearly\n{bump}"),
            format!("{twice}{caller}interp alias {{}} early {{}} c\nearly\n{bump}"),
            format!("if {{$cond}} {{\n{twice}}}\n{bump}"),
            format!("{twice}trace add variable x write cb\n{bump}"),
            format!("{twice}proc incr {{args}} {{}}\n{bump}"),
        ] {
            assert!(unseen_in(&src), "{src}");
        }
    }

    /// An opaque `catch` keeps its body inside the statement and stops at the
    /// body's first error, so what the body writes is a may-definition stated
    /// ahead of the call, and only the result and options variables the call
    /// assigns once the body has finished are its own definitions.
    #[test]
    fn an_opaque_catch_states_what_its_body_writes_as_may_definitions_ahead_of_the_call() {
        let module =
            lower_module("set g 5\ncatch { if {[gets stdin] eq {q}} { set g 0 } } msg opts\n");
        let cfg = build_cfg(&module, false);
        let calls = calls_in_order(&cfg.top_level);
        let marker = position_of(&calls, "<arm-writes>");
        let catch = position_of(&calls, "catch");
        assert!(marker < catch, "{calls:?}");
        assert_eq!(calls[marker].1, ["g"]);
        assert_eq!(calls[catch].1, ["msg", "opts"]);
    }

    /// A callee an opaque `catch` body calls writes the caller's name through
    /// `upvar`, as it would at a call the graph lowers: the name joins the
    /// may-definitions.
    #[test]
    fn a_callee_an_opaque_catch_body_calls_may_define_the_name_it_writes() {
        let module = lower_module(
            "proc zero {v} {upvar 1 $v x; set x 0}\n\
             proc p {} {\n set go 1\n catch { if {1} { zero go } }\n puts $go\n}\n",
        );
        let cfg = build_cfg(&module, false);
        let p = cfg.procedures.get("::p").expect("::p CFG");
        let calls = calls_in_order(p);
        assert_eq!(calls[position_of(&calls, "<arm-writes>")].1, ["go"]);
    }

    /// The marker for where code the module cannot see runs, and the barrier
    /// for a command that may write any name, stand ahead of the opaque
    /// `catch` call whose body runs it: at the top level a plain name is the
    /// global the code reaches, in a procedure a local is in the reach of a
    /// callee that runs `upvar 1`, and a sourced file runs in the frame of the
    /// call.
    #[test]
    fn an_opaque_catch_marks_the_unseen_code_and_the_barrier_its_body_runs() {
        let has_marker = |func: &Function, marker: crate::ir::SyntheticMarker| {
            func.blocks
                .values()
                .flat_map(|block| &block.statements)
                .any(|stmt| {
                    matches!(
                        stmt,
                        Statement::Call { tokens: Some(tokens), .. }
                            | Statement::Barrier { tokens: Some(tokens), .. }
                            if tokens.synthetic == Some(marker)
                    )
                })
        };
        let top = |src: &str| build_cfg(&lower_module(src), false).top_level;
        let in_proc = |src: &str| {
            let module = lower_module(&format!("proc p {{}} {{\n{src}\n}}"));
            build_cfg(&module, false).procedures["::p"].clone()
        };
        for src in [
            "catch {foo}",
            "catch {foo} msg",
            "catch { if {1} { foo } }",
            "catch { puts [foo] }",
            "catch { source other.tcl }",
            "if {[catch {foo}]} { puts bad }",
            "set rc [catch {foo} msg]",
            "puts [catch { puts [foo] }]",
            "while {[catch {if {1} {foo}}]} { break }",
            "set rc [catch $script]",
        ] {
            let func = top(src);
            assert!(
                has_marker(&func, crate::ir::SyntheticMarker::UnseenCall),
                "{src}"
            );
        }
        // An autoloaded or unknown-handled callee reaches a procedure's local
        // through `upvar 1`; a sourced file runs in its frame.
        for src in [
            "catch { if {1} { foo } }",
            "if {[catch {foo}]} { puts bad }",
            "set rc [catch {foo} msg]",
            "puts [catch { puts [foo] }]",
        ] {
            assert!(
                has_marker(&in_proc(src), crate::ir::SyntheticMarker::UnseenCall),
                "proc: {src}"
            );
        }
        assert!(has_marker(
            &in_proc("if {[catch {source other.tcl}]} { puts bad }"),
            crate::ir::SyntheticMarker::UnseenCall
        ));
        assert!(has_marker(
            &in_proc("catch { if {1} { source other.tcl } }"),
            crate::ir::SyntheticMarker::UnseenCall
        ));
        for (func, src) in [
            (top("catch { namespace eval :: {set go 0} }"), "top"),
            (
                in_proc("catch { if {1} { namespace eval :: {set go 0} } }"),
                "proc",
            ),
            (
                in_proc("catch { if {1} { dict with d { set go 0 } } }"),
                "dict with",
            ),
        ] {
            assert!(
                [
                    crate::ir::SyntheticMarker::CallerFrameOpaque,
                    crate::ir::SyntheticMarker::GlobalFrameOpaque,
                ]
                .into_iter()
                .any(|marker| has_marker(&func, marker)),
                "{src}"
            );
        }
        // A body that writes another name and runs only commands the module
        // knows states no marker.
        let func = top("catch { if {1} { set other 1 } }");
        assert!(!has_marker(&func, crate::ir::SyntheticMarker::UnseenCall));
        assert!(!has_marker(
            &func,
            crate::ir::SyntheticMarker::CallerFrameOpaque
        ));
    }

    /// The marker for a call whose own head runs code the module cannot see
    /// follows the call and carries nothing: the names the call's words read,
    /// which may be rewritten as it runs, are the SSA's to state.
    #[test]
    fn the_marker_for_a_call_follows_it_and_states_no_name() {
        for (src, host) in [
            ("set cmd puts\n$cmd hi", "${cmd}"),
            ("set suffix _hi\nfoo$suffix", "foo${suffix}"),
            ("set a 1\nget $a", "get"),
            ("set f x.tcl\nsource $f", "source"),
        ] {
            let cfg = build_cfg(&lower_module(src), false);
            let calls = calls_in_order(&cfg.top_level);
            assert_eq!(
                calls,
                [(host, &[][..]), ("<unseen-call>", &[][..])],
                "{src}"
            );
        }
    }

    /// A computed head runs whatever its value names, so it is code the module
    /// cannot see, as a literal head it does not define is, at the top level
    /// and in a procedure body alike.
    #[test]
    fn a_computed_head_is_an_unseen_call() {
        let unseen = |func: &Function| {
            calls_in_order(func)
                .iter()
                .any(|(command, _)| *command == "<unseen-call>")
        };
        for src in [
            "$cmd",
            "$cmd arg",
            "puts [$cmd]",
            "set x [$cmd]",
            "if {[$cmd]} { puts a }",
        ] {
            assert!(
                unseen(&build_cfg(&lower_module(src), false).top_level),
                "{src}"
            );
        }
        for src in ["$cmd", "puts [$cmd]", "set x [$cmd]"] {
            let module = lower_module(&format!("proc p {{}} {{\n{src}\n}}"));
            let cfg = build_cfg(&module, false);
            assert!(unseen(&cfg.procedures["::p"]), "proc: {src}");
        }
    }

    /// The CFG reads who a head is from `resolve_head`: with a user `unknown`
    /// in the module, an ensemble implementation the registry ships is still
    /// the builtin (tclsh 8.5.19 to 9.1.0 print `5` and never run `unknown`),
    /// while an absent command is dispatched to `unknown`, unseen.
    #[test]
    fn an_ensemble_implementation_is_seen_beside_a_user_unknown() {
        let unseen = |func: &Function| {
            calls_in_order(func)
                .iter()
                .any(|(command, _)| *command == "<unseen-call>")
        };
        let build = |call: &str| {
            let module = lower_module(&format!(
                "proc unknown {{args}} {{ return 0 }}\nproc p {{}} {{\n{call}\n}}"
            ));
            build_cfg(&module, false).procedures["::p"].clone()
        };
        assert!(!unseen(&build("::tcl::string::length hello")));
        assert!(unseen(&build("missing hello")));
        // Tcl 8.4 has no `::tcl::string::length`: tclsh 8.4.20 runs `unknown`.
        let registry = static_context_for("tcl8.4").commands();
        let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
        let module = crate::lowering::lower_to_ir_with(
            crate::lowering::Lowerer::with_config(registry, config)
                .with_dialect(registry.profile()),
            "proc unknown {args} { return 0 }\nproc p {} {\n::tcl::string::length hello\n}",
        );
        let p = build_cfg_with_registry(&module, false, registry).procedures["::p"].clone();
        assert!(unseen(&p), "tcl8.4");
    }

    /// A command the document declares as a plain call that states its frame
    /// effect is one the module can name: under `-frame own` and `-frame none`
    /// its call, direct or in a substitution, marks nothing, and under
    /// `-frame caller` it brings `argparse`'s caller-frame effect to the
    /// computed-name walk. A declaration that states no frame effect, or
    /// names a word the flow graph would have to follow, stays a call to code
    /// the module cannot see; one with a body word lowers to the barrier
    /// `time {…}` lowers to, whatever its frame effect.
    #[test]
    fn a_declared_plain_call_brings_the_frame_effect_it_states() {
        let registry = static_context_for("tcl8.6").commands();
        let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
        let build = |stub: &str, body: &str| {
            let src = format!(
                "# tcl-lsp: stubs-begin\n# tcl-lsp: stub {stub}\n# tcl-lsp: stubs-end\n\
                 proc p {{}} {{\n    set g 5\n    {body}\n    puts $g\n}}\n"
            );
            let declared = crate::analyser::utils::document_declared_surface(&src, None, "tcl8.6");
            let module = crate::lowering::lower_to_ir_with(
                crate::lowering::Lowerer::with_config(registry, config)
                    .with_dialect(registry.profile())
                    .with_declared_commands(Some(&declared)),
                &src,
            );
            build_cfg_with_registry(&module, false, registry).procedures["::p"].clone()
        };
        let unseen = |func: &Function| {
            calls_in_order(func)
                .iter()
                .any(|(command, _)| *command == "<unseen-call>")
        };
        let writes = |func: &Function| {
            crate::dynamic_names::dynamic_name_barrier(func, registry, config).writes
        };
        for stub in [
            "db_query {sql} -frame own",
            "db_query {sql:pattern} -pure -frame none",
        ] {
            for body in ["db_query {select 1}", "set n [db_query {select 1}]"] {
                let func = build(stub, body);
                assert!(!unseen(&func), "{stub}: {body}");
                assert!(!writes(&func), "{stub}: {body}");
                assert_eq!(
                    func.declared_frame_effects.get("::db_query"),
                    Some(&None),
                    "{stub}"
                );
            }
        }
        for body in ["db_query {select 1}", "set n [db_query {select 1}]"] {
            let func = build("db_query {sql} -frame caller", body);
            assert!(!unseen(&func), "caller: {body}");
            assert!(writes(&func), "caller: {body}");
        }
        for stub in [
            "db_query {sql}",
            "db_query {sql} -frame bogus",
            "db_query {row:var} -frame own",
            "db_query {sql:expr} -frame own",
            "db_query {sql} -barrier -frame own",
            "db_query {sql} -extension -frame own",
        ] {
            let func = build(stub, "db_query {select 1}");
            assert!(unseen(&func), "{stub}");
            assert!(func.declared_frame_effects.is_empty(), "{stub}");
        }
        let barrier_reason = |func: &Function, head: &str| {
            func.blocks
                .values()
                .flat_map(|block| &block.statements)
                .find_map(|stmt| match stmt {
                    Statement::Barrier {
                        command, reason, ..
                    } if command == head => Some(reason.clone()),
                    _ => None,
                })
        };
        let registry_body = build("db_query {sql} -frame own", "time {set x 1}");
        assert!(barrier_reason(&registry_body, "time").is_some());
        for stub in [
            "db_eval {sql script:body} -frame own",
            "db_eval {sql script:body} -frame none",
            "db_eval {sql script:body}",
            "db_eval {sql cb:command_prefix} -frame own",
        ] {
            let declared_body = build(stub, "db_eval {select 1} {set x 1}");
            assert_eq!(
                barrier_reason(&declared_body, "db_eval"),
                barrier_reason(&registry_body, "time"),
                "{stub}"
            );
            assert!(declared_body.declared_frame_effects.is_empty(), "{stub}");
        }
    }

    /// A substitution's command reaches code the module cannot see through every
    /// word it runs as code: a lambda's body, a body that runs in another frame
    /// (`uplevel`, `namespace eval`), the commands in a `subst` text and in an
    /// expression word of a body, as through a body of this frame, in a
    /// procedure as at the top level. A body that holds no such code marks
    /// nothing.
    #[test]
    fn a_substitution_marks_the_unseen_code_in_every_word_its_command_runs() {
        let unseen = |func: &Function| {
            calls_in_order(func)
                .iter()
                .any(|(command, _)| *command == "<unseen-call>")
        };
        for src in [
            "set x [apply {{} {foo}}]",
            "set x [apply {{x} {foo $x}} 1]",
            "set x [apply {{} {if {1} {foo}}}]",
            "set x [namespace eval ns {foo}]",
            "set x [namespace eval ns {namespace eval inner {foo}}]",
            "set x [uplevel #0 {foo}]",
            "set x [subst {[foo]}]",
            "set x [subst -nobackslashes {a [foo] b}]",
            "set x [catch {apply {{} {foo}}}]",
            "set x [catch {if {[foo]} {puts a}}]",
            "set x [catch {while {[foo]} {puts a}}]",
            "set x [catch {expr {[foo] + 1}}]",
            "set x [apply {{} {if {[foo]} {puts a}}}]",
            "puts [apply {{} {foo}}]",
            "if {[apply {{} {foo}}]} {puts a}",
            "set x [apply $lambda]",
            "set x [namespace eval ns $script]",
        ] {
            assert!(
                unseen(&build_cfg(&lower_module(src), false).top_level),
                "{src}"
            );
        }
        for src in [
            "set x [apply {{} {set y 1}}]",
            "set x [apply {{x} {set y $x}} 1]",
            "set x [namespace eval ns {set y 1}]",
            "set x [uplevel #0 {set y 1}]",
            "set x [subst {abc}]",
            "set x [subst {[set y 1]}]",
            "set x [subst -nocommands {a [foo] b}]",
            "set x [catch {apply {{} {set y 1}}}]",
            "set x [catch {if {[set y 1]} {puts a}}]",
            "set x [apply {{} {if {[set y 1]} {puts a}}}]",
        ] {
            assert!(
                !unseen(&build_cfg(&lower_module(src), false).top_level),
                "{src}"
            );
        }
        // A callee the code reaches runs `upvar 1` into a procedure's frame too.
        for src in [
            "set x [apply {{} {foo}}]",
            "set x [namespace eval ns {foo}]",
            "set x [subst {[foo]}]",
        ] {
            let module = lower_module(&format!("proc p {{}} {{\n{src}\n}}"));
            let cfg = build_cfg(&module, false);
            assert!(unseen(&cfg.procedures["::p"]), "proc: {src}");
        }
    }

    /// A `try` the codegen shape keeps as one call states what its body, its
    /// handlers and its `finally` script write as may-definitions, and the
    /// variables its handlers bind are among them: a handler runs only when it
    /// is selected.
    #[test]
    fn a_deferred_try_states_what_its_scripts_write_as_may_definitions() {
        let module =
            lower_module("try { foo } on error {msg opts} { set a 1 } finally { set b 2 }\n");
        let cfg = build_cfg(&module, true);
        let calls = calls_in_order(&cfg.top_level);
        let marker = position_of(&calls, "<arm-writes>");
        let call = position_of(&calls, "try");
        assert!(marker < call, "{calls:?}");
        assert_eq!(calls[marker].1, ["a", "b", "msg", "opts"]);
        assert!(calls[call].1.is_empty(), "{calls:?}");
        assert!(calls.iter().any(|(command, _)| *command == "<unseen-call>"));
    }

    #[test]
    fn embedded_subst_in_return_emits_its_word_effects_before_terminator() {
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; set x 1; return 0 }\n\
             proc outer {} { return [setter] }",
        );
        let cfg = build_cfg(&module, false);
        let outer = cfg.procedures.get("::outer").expect("::outer CFG");
        assert_eq!(
            find_call_with_def(outer, "caller_x"),
            Some("<word-effects>")
        );
        assert!(
            outer
                .blocks
                .values()
                .any(|block| { matches!(block.terminator, Some(Terminator::Return { .. })) })
        );
    }

    #[test]
    fn switch_word_substitutions_invalidate_before_dispatch() {
        let module = lower_module(
            "proc setter {name} { upvar 1 $name value; set value 1; return 0 }\n\
             proc outer {} {\n\
                 set subject 1\n\
                 set pattern 1\n\
                 switch [setter subject] [setter pattern] { return ok } default { return no }\n\
             }",
        );
        let cfg = build_cfg(&module, false);
        let outer = cfg.procedures.get("::outer").expect("::outer CFG");
        for name in ["subject", "pattern"] {
            assert_eq!(
                find_call_with_def(outer, name),
                Some("<word-effects>"),
                "the unbraced switch {name} substitution must invalidate before dispatch"
            );
        }
        assert!(outer.blocks.values().any(|block| {
            block.statements.iter().any(|stmt| {
                stmt.word_effects_host() == Some(crate::ir::WordEffectsHost::Dispatch)
                    && matches!(
                        stmt,
                        Statement::Call { defs, .. }
                            if defs.iter().any(|name| name == "subject")
                                && defs.iter().any(|name| name == "pattern")
                    )
            }) && matches!(block.terminator, Some(Terminator::Branch { .. }))
        }));
    }

    #[test]
    fn braced_switch_words_do_not_invalidate_before_dispatch() {
        let module = lower_module(
            "proc setter {name} { upvar 1 $name value; set value 1; return 0 }\n\
             proc outer {} {\n\
                 switch {[setter subject]} {[setter pattern]} { return ok }\n\
             }",
        );
        let cfg = build_cfg(&module, false);
        let outer = cfg.procedures.get("::outer").expect("::outer CFG");
        assert_eq!(find_call_with_def(outer, "subject"), None);
        assert_eq!(find_call_with_def(outer, "pattern"), None);
    }

    #[test]
    fn embedded_subst_in_assign_expr_and_expr_eval_emits_invalidation() {
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; set x 1; return 0 }\n\
             proc assign_expr {} { set result [expr {[setter] + 1}] }\n\
             proc expr_eval {} { expr {[setter] + 1} }",
        );
        let cfg = build_cfg(&module, false);
        for proc_name in ["::assign_expr", "::expr_eval"] {
            let function = cfg.procedures.get(proc_name).expect("procedure CFG");
            assert_eq!(
                find_call_with_def(function, "caller_x"),
                Some("<word-effects>"),
                "missing embedded invalidation in {proc_name}"
            );
        }
    }

    #[test]
    fn embedded_subst_in_call_arg_merges_into_call_defs() {
        // `puts [setter]` — Call host with embedded substitution.
        // The defs should merge into the existing Call's defs (no
        // word effects needed since the host is a Call).
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; return $x }\n\
             puts [setter]",
        );
        let cfg = build_cfg(&module, false);
        let defs =
            find_call_defs(&cfg.top_level, "puts").expect("puts call should be in top-level CFG");
        assert!(
            defs.contains(&"caller_x".to_string()),
            "expected caller_x merged into puts's defs, got {defs:?}",
        );
        // No word effects should appear (the Call branch
        // merged in place).
        let synthetic = find_call_with_def(&cfg.top_level, "caller_x");
        assert_eq!(
            synthetic,
            Some("puts"),
            "embedded extras should merge into the Call host, not a synthetic",
        );
    }

    #[test]
    fn embedded_subst_param_form_resolves_call_site_arg() {
        // setter takes a parameter `name`; its upvar source is `$name`.
        // `set foo [setter myvar]` — the embedded call passes "myvar",
        // which becomes the caller-side def.
        let module = lower_module(
            "proc setter {name} { upvar 1 $name x; set x 1 }\n\
             set foo [setter myvar]",
        );
        let cfg = build_cfg(&module, false);
        let cmd = find_call_with_def(&cfg.top_level, "myvar")
            .expect("expected word effects carrying myvar");
        assert_eq!(cmd, "<word-effects>");
    }

    /// On tclsh 9.0.4:
    ///
    /// ```tcl
    /// proc far {name} {upvar 1 $name v; set v 2; return ok}
    /// interp alias {} via {} far x
    /// proc p {} {set x 1; set y [via]; return $x}
    /// puts [p] ;# -> 2
    /// ```
    #[test]
    fn embedded_alias_prefix_terminal_proc_invalidates_its_caller_target() {
        let module = lower_module(
            "proc far {name} {upvar 1 $name v; set v 2; return ok}\n\
             interp alias {} via {} far x\n\
             proc p {} {set x 1; set y [via]; return $x}",
        );
        let cfg = build_cfg(&module, false);
        let p = cfg.procedures.get("::p").expect("::p CFG");
        assert_eq!(find_call_with_def(p, "x"), Some("<word-effects>"));
    }

    #[test]
    fn embedded_terminal_proc_honours_namespace_and_unknown_resolution() {
        let namespace_module = lower_module(
            "namespace eval ::a {\n\
                 proc mutate {} {upvar 1 x v; set v 2; return ok}\n\
                 proc p {} {set x 1; set y [mutate]; return $x}\n\
             }\n\
             namespace eval ::b {\n\
                 proc mutate {} {upvar 1 y v; set v 3; return ok}\n\
             }",
        );
        let namespace_cfg = build_cfg(&namespace_module, false);
        let p = namespace_cfg.procedures.get("::a::p").expect("::a::p CFG");
        assert_eq!(find_call_with_def(p, "x"), Some("<word-effects>"));
        assert_eq!(find_call_with_def(p, "y"), None);

        let unknown_module = lower_module(
            "proc unknown {name args} {upvar 1 $name v; set v 2; return ok}\n\
             proc p {} {set missing 1; set y [missing]; return $missing}",
        );
        let unknown_cfg = build_cfg(&unknown_module, false);
        let p = unknown_cfg.procedures.get("::p").expect("::p CFG");
        assert_eq!(find_call_with_def(p, "missing"), Some("<word-effects>"));
    }

    #[test]
    fn embedded_subst_unknown_command_ignored() {
        // `[not_upvar]` — unknown command, should produce no
        // word effects.
        let module = lower_module("proc setter {} { set x 1 }\nset foo [setter]");
        let cfg = build_cfg(&module, false);
        // setter has no upvar, so neither direct nor embedded form
        // contributes — the only Call in the CFG should be
        // for the literal `setter` lookup (none here) or nothing.
        for block in cfg.top_level.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call { command, .. } = stmt {
                    assert_ne!(
                        command, "<word-effects>",
                        "no word effects should appear for non-upvar embedded calls",
                    );
                }
            }
        }
    }

    #[test]
    fn embedded_subst_no_bracket_in_text_short_circuits() {
        // `set foo "plain string"` — value has no `[`, so the
        // embedded-substitution scan should short-circuit on the
        // `text.contains('[')` guard and produce no extras.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x }\n\
             set foo plain",
        );
        let cfg = build_cfg(&module, false);
        let synthetic = find_call_with_def(&cfg.top_level, "caller_x");
        assert!(
            synthetic.is_none(),
            "no word effects expected when text has no `[`, got {synthetic:?}",
        );
    }

    #[test]
    fn embedded_subst_synthetic_appears_before_host_assign() {
        // The word effects must land BEFORE the host
        // AssignValue in program order, so SSA / dataflow correctly
        // see the invalidation before any later use of the variable.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x }\n\
             set foo [setter]",
        );
        let cfg = build_cfg(&module, false);
        let entry = &cfg.top_level.blocks[&cfg.top_level.entry];
        // Find the word effects' index and the AssignValue's index; assert
        // ordering.
        let mut synthetic_idx = None;
        let mut assign_idx = None;
        for (i, stmt) in entry.statements.iter().enumerate() {
            match stmt {
                _ if stmt.word_effects_host() == Some(crate::ir::WordEffectsHost::Statement) => {
                    synthetic_idx = Some(i);
                }
                Statement::AssignValue { name, .. } if name == "foo" => {
                    assign_idx = Some(i);
                }
                _ => {}
            }
        }
        let s = synthetic_idx.expect("<word-effects> should be in entry block");
        let a = assign_idx.expect("set foo AssignValue should be in entry block");
        assert!(s < a, "word effects at {s} should precede assign at {a}");
    }

    // A known upvar proc's call-by-name write reached
    // only through a nested `[...]` (a wrapping command around it, or a
    // loop/branch condition) must still be recovered — real tcllib
    // `cmdline::getoptions` repro: `while {[set err [getopt argv $opts
    // opt arg]]} { ... }`.

    #[test]
    fn embedded_subst_recovers_a_wrapped_upvar_proc_call() {
        // TP — `set x [set err [setter]]`: `setter` is nested one bracket
        // deeper than the embedded-substitution scan's own top-level word
        // check reaches (`set` itself is never a known upvar proc), so
        // recovering it requires recursing into the inner text rather than
        // pattern-matching the (bracket-stripped) word list.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; set x 1 }\n\
             set out [set err [setter]]",
        );
        let cfg = build_cfg(&module, false);
        let cmd = find_call_with_def(&cfg.top_level, "caller_x")
            .expect("expected word effects recovering caller_x through the wrapper");
        assert_eq!(cmd, "<word-effects>");
    }

    #[test]
    fn condition_out_vars_recovers_catch_scan_gets_regexp_and_upvar_procs() {
        // TP — `condition_out_vars` unions the hardcoded builtin scan with
        // the upvar-proc / global-write-proc resolution; a known upvar
        // proc's write reached through a condition must appear in the
        // union exactly like a `catch` result var already does.
        let module = lower_module(
            "proc setter {} { upvar 1 caller_x x; set x 1 }\n\
             if {[setter]} { puts $caller_x }",
        );
        let cfg = build_cfg(&module, false);
        let defs =
            find_call_defs(&cfg.top_level, "<cond>").expect("expected a <cond> Call in the CFG");
        assert!(
            defs.contains(&"caller_x".to_string()),
            "expected caller_x in the <cond> Call's defs, got {defs:?}",
        );
    }

    #[test]
    fn frozen_while_condition_carries_upvar_proc_defs() {
        // TP — `while {[getopt ...]}`'s condition is purely a command
        // substitution, so `lower_while_or_frozen` freezes the whole loop
        // as an opaque `Statement::Barrier` (no `defs` field at all) rather
        // than calling `lower_while`. Without a separate synthetic `<cond>`
        // Call carrying the condition's defs, `getopt`'s upvar write to
        // `opt` would be invisible to the def-use graph even though the
        // barrier's own `uses_of` textually scans the (un-lowered) body
        // for `$opt` and attributes the read to the same statement.
        let module = lower_module(
            "proc getopt {ovar} { upvar 1 $ovar opt; set opt 1 }\n\
             while {[getopt opt]} { puts $opt }",
        );
        let cfg = build_cfg(&module, false);
        let defs =
            find_call_defs(&cfg.top_level, "<cond>").expect("expected a <cond> Call in the CFG");
        assert!(
            defs.contains(&"opt".to_string()),
            "expected opt in the frozen while's <cond> Call defs, got {defs:?}",
        );
        // The barrier itself must still be there too — freezing, not
        // ordinary `lower_while`, is exactly the shape under test.
        let has_barrier = cfg.top_level.blocks.values().any(|b| {
            b.statements
                .iter()
                .any(|s| matches!(s, Statement::Barrier { command, .. } if command == "while"))
        });
        assert!(
            has_barrier,
            "expected the loop to still freeze as a Barrier"
        );
    }

    #[test]
    fn frozen_for_condition_carries_upvar_proc_defs() {
        // TP — the `for` loop's identical frozen-barrier path: the same rule
        // applies to `for {...} [cond] {...} {...}`.
        let module = lower_module(
            "proc getopt {ovar} { upvar 1 $ovar opt; set opt 1 }\n\
             for {} {[getopt opt]} {} { puts $opt }",
        );
        let cfg = build_cfg(&module, false);
        let defs =
            find_call_defs(&cfg.top_level, "<cond>").expect("expected a <cond> Call in the CFG");
        assert!(
            defs.contains(&"opt".to_string()),
            "expected opt in the frozen for's <cond> Call defs, got {defs:?}",
        );
    }

    #[test]
    fn frozen_while_condition_with_no_upvar_proc_omits_synthetic_cond() {
        // TN — a frozen loop whose condition calls an *ordinary* (non-
        // upvar, non-`catch`/`scan`/`gets`/`regexp`) command must not gain
        // a synthetic `<cond>` Call at all — nothing for it to carry.
        let module = lower_module("proc pureCheck {} { return 1 }\nwhile {[pureCheck]} { }");
        let cfg = build_cfg(&module, false);
        assert!(
            find_call_defs(&cfg.top_level, "<cond>").is_none(),
            "no synthetic <cond> Call expected when the condition defines nothing",
        );
    }

    #[test]
    fn try_handler_return_options_terminates() {
        // A `try` handler ending in `return -code error …` (lowered to a
        // "return with options" barrier) returns from the proc, so it must
        // *terminate* its block rather than fall through to the post-`try`
        // join. Regression for the spurious `try_handler → try_end` edge +
        // phi (e.g. `auto_mkindex`). Analysis builds only (`build_cfg` sets
        // `faithful_exceptions`); codegen leaves the barrier as a plain stmt.
        let module =
            lower_module("proc f {} { try { set a 1 } on error {} { return -code error boom } }");
        let cfg = build_cfg(&module, false);
        let func = cfg.procedures.get("::f").expect("::f cfg");
        let handler = func
            .blocks
            .values()
            .find(|b| b.name.starts_with("try_handler"))
            .expect("try_handler block");
        assert!(
            matches!(handler.terminator, Some(Terminator::Return { .. })),
            "return-options handler must terminate (no fall-through to try_end), got {:?}",
            handler.terminator,
        );
    }
}
