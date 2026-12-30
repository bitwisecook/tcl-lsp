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

//! Flow-sensitive variable alias + trace-observability lattice.
//!
//! Answers, at every program
//! point, *why* an access to a variable is not a private-local access:
//!
//! * **alias** — the name is bound (via `global` / `variable` /
//!   `namespace upvar` / `upvar`) to out-of-frame storage, so a write
//!   may be observed elsewhere;
//! * **observability** — the name is under a `trace`, so *every* access
//!   fires a callback and must not be elided.
//!
//! Computed as a forward data-flow lattice over the CFG ([`EscapeFlag`]
//! is a set-union lattice; `NONE` is ⊥ and the join is bitwise OR).
//! Because the marks are flow-sensitive, a `trace add variable x` or a
//! `global x` only marks accesses that *follow* it.
//!
//! Distinct from [`crate::var_escape`], which answers the *codegen*
//! slot-resolution question (`Local` vs `Frame`) and carries no
//! `TRACED` flag — this is the optimiser-soundness lattice (the
//! foundation for an applicable O104 string-build fold and flow-
//! sensitive alias/trace reasoning in memory-SSA / SCCP / GVN).  The
//! current O104 is hint-only, so this lattice has no optimiser
//! consumer yet; it is the foundation those consumers need.
//!
//! As with [`crate::command_binding`], predecessors come from
//! [`CfgFunction::block_successors`].  That canonical successor view includes
//! analysis-only `try` exception edges, so handler entry conservatively joins
//! alias and trace state that may have been established before the exception.

use std::collections::HashMap;

use bitflags::bitflags;
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::{CallerFrameSelection, CommandRegistry, StateTransition, VariableAliasTarget};

use crate::cfg::{BlockId, Function as CfgFunction};
use crate::ir::Statement;
use crate::lowering::variable_trace_write_indices;
use crate::naming::normalise_var_name;
use crate::var_escape::helpers::invocation_facts;
use crate::var_scoping::my_variable_declaration_indices;

bitflags! {
    /// Why an access to a variable is not a private-local access.  A
    /// set-union lattice: `empty()` is ⊥ and the join of two states is
    /// their bitwise OR.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct EscapeFlag: u8 {
        /// `global` / `upvar #0` — aliases the global frame.
        const GLOBAL = 1 << 0;
        /// `variable` / `namespace upvar` — aliases an enclosing namespace.
        const NAMESPACE = 1 << 1;
        /// `upvar N>=1` — aliases a *caller* frame.
        const UPVAR = 1 << 2;
        /// Under a `trace` — every access is observable.
        const TRACED = 1 << 3;
        /// A same-frame alias can write this target without naming it.
        const SAME_FRAME_TARGET = 1 << 4;
        /// In the root frame, another spelling of the same cell (`g` and
        /// `::g`) reaches it
        /// ([`crate::optimiser::store_observers::root_frame_peers`]).
        const ROOT_FRAME_PEER = 1 << 5;
        /// In the root frame, a global the runtime writes as a script runs
        /// (`errorInfo`, `errorCode`).
        const RUNTIME_WRITTEN = 1 << 6;
    }
}

impl EscapeFlag {
    /// True when the name is bound to any out-of-frame storage.
    #[must_use]
    pub fn aliased(self) -> bool {
        self.intersects(Self::GLOBAL | Self::NAMESPACE | Self::UPVAR)
    }

    /// True when a write reaches a global / enclosing-namespace variable.
    /// (Caller-frame `upvar` writes escape to the *caller*, not
    /// necessarily a global, so they are excluded here.)
    #[must_use]
    pub fn writes_outer_scope(self) -> bool {
        self.intersects(Self::GLOBAL | Self::NAMESPACE)
    }

    /// True when the name is under a `trace`.
    #[must_use]
    pub fn is_traced(self) -> bool {
        self.contains(Self::TRACED)
    }
}

/// A per-variable flag map; absent names default to `EscapeFlag::empty()`.
///
/// `pub(crate)` so [`crate::cfg_builder::global_write_info`] can thread the
/// same state type through its own flow-insensitive whole-body walk (it
/// reuses [`stmt_gen`] rather than re-deriving the `global`/`variable`/
/// `upvar` recognition logic).
pub(crate) type State = HashMap<String, EscapeFlag>;

/// Union `flag` into `state[name]` (after normalising `name`).
fn mark(state: &mut State, args: &[String], idx: usize, flag: EscapeFlag) {
    if let Some(a) = args.get(idx) {
        let name = normalise_var_name(a);
        if !name.is_empty() {
            *state.entry(name.to_owned()).or_default() |= flag;
        }
    }
}

fn mark_name(state: &mut State, name: &str, flag: EscapeFlag) {
    let name = normalise_var_name(name);
    if !name.is_empty() {
        *state.entry(name.to_owned()).or_default() |= flag;
    }
}

fn alias_flag(
    target: &VariableAliasTarget,
    registry: &tcl_registry::CommandRegistry,
) -> EscapeFlag {
    match target {
        VariableAliasTarget::Global { .. } => EscapeFlag::GLOBAL,
        VariableAliasTarget::CurrentNamespace { .. } | VariableAliasTarget::Namespace { .. } => {
            EscapeFlag::NAMESPACE
        }
        VariableAliasTarget::CallerSelectedFrame { frame, .. } => match frame {
            CallerFrameSelection::Explicit(level)
                if level.literal().is_some_and(|level| {
                    FrameLevel::parse_in(level, registry).is_some_and(FrameLevel::is_global_frame)
                }) =>
            {
                EscapeFlag::GLOBAL
            }
            CallerFrameSelection::DefaultCaller | CallerFrameSelection::Explicit(_) => {
                EscapeFlag::UPVAR
            }
        },
    }
}

/// Project the names a registry-declared link makes observable in this
/// frame. The source of a current-frame link is another spelling of the
/// same cell and is visible through the link as well; a computed level may
/// select the current frame.
pub(crate) fn for_each_alias_name(
    transitions: &tcl_registry::StateTransitions,
    registry: &CommandRegistry,
    mut observe: impl FnMut(&str, EscapeFlag),
) {
    for alias in transitions.variable_aliases() {
        if let Some(local) = alias.local.literal() {
            observe(local, alias_flag(&alias.target, registry));
        }
        if let VariableAliasTarget::CallerSelectedFrame { frame, variable } = &alias.target
            && frame
                .frame_level(registry)
                .is_some_and(|level| level.is_current_frame() || level == FrameLevel::Dynamic)
            && let Some(target) = variable.literal()
        {
            observe(target, EscapeFlag::SAME_FRAME_TARGET);
        }
    }
}

/// The statement that states the `links` the scripts of a statement make
/// ([`crate::ir::SyntheticMarker::ScriptLinks`]).
pub(crate) fn script_links_marker(span: tcl_lexer::Span, links: State) -> Statement {
    let mut links: Vec<_> = links.into_iter().collect();
    links.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    Statement::Call {
        span,
        command: "<script-links>".to_owned(),
        canonical_command: None,
        args: links
            .into_iter()
            .flat_map(|(name, flag)| [name, flag.bits().to_string()])
            .collect(),
        defs: Vec::new(),
        reads: Vec::new(),
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: Some(crate::ir::CommandTokens::marker(
            crate::ir::SyntheticMarker::ScriptLinks,
        )),
        foreach_groups: None,
    }
}

/// The names `stmt` states the links and traces of, if it is such a marker
/// ([`script_links_marker`]).
pub(crate) fn script_links(stmt: &Statement) -> impl Iterator<Item = (&str, EscapeFlag)> {
    let args: &[String] = match stmt {
        Statement::Call { args, .. }
            if stmt.synthetic_marker() == Some(crate::ir::SyntheticMarker::ScriptLinks) =>
        {
            args
        }
        _ => &[],
    };
    args.as_chunks::<2>().0.iter().map(|[name, bits]| {
        let flag = bits.parse().map(EscapeFlag::from_bits_truncate);
        (name.as_str(), flag.unwrap_or(EscapeFlag::all()))
    })
}

/// Names a same-frame link can observe without a use in their own SSA chains.
pub(crate) fn same_frame_alias_targets(
    cfg: &CfgFunction,
    registry: &CommandRegistry,
) -> impl Iterator<Item = String> {
    let mut state = State::new();
    for stmt in cfg.blocks.values().flat_map(|block| &block.statements) {
        stmt_gen(stmt, &mut state, registry);
    }
    state
        .into_iter()
        .filter_map(|(name, flag)| flag.contains(EscapeFlag::SAME_FRAME_TARGET).then_some(name))
}

/// The global names the links of a root-frame body reach, however a link
/// spells them ([`for_each_root_link_target`]).
pub(crate) fn root_link_targets(cfg: &CfgFunction, registry: &CommandRegistry) -> Vec<String> {
    let mut targets = Vec::new();
    let mut visit = |stmt: &Statement| {
        if let Some(facts) = invocation_facts(stmt, registry)
            && let Some(transitions) = facts.state_transitions.declared()
        {
            for_each_root_link_target(transitions, registry, |name| targets.push(name));
        }
    };
    for stmt in cfg.blocks.values().flat_map(|block| &block.statements) {
        visit(stmt);
        for script in crate::ir_helpers::nested_bodies(stmt) {
            crate::ir::for_each_statement(script, &mut visit);
        }
    }
    targets
}

/// The global names a command links where it runs in the root frame:
/// `upvar #0 g z`, `upvar 0 ::g z` and `namespace upvar :: g z` all link `z`
/// to the `g` the body names plainly.
fn for_each_root_link_target(
    transitions: &tcl_registry::StateTransitions,
    registry: &CommandRegistry,
    mut observe: impl FnMut(String),
) {
    for alias in transitions.variable_aliases() {
        let target = match &alias.target {
            VariableAliasTarget::Global { variable } => variable.literal().map(str::to_owned),
            VariableAliasTarget::CallerSelectedFrame { frame, variable } => variable
                .literal()
                .filter(|_| {
                    frame
                        .frame_level(registry)
                        .is_some_and(|level| level.is_current_frame() || level.is_global_frame())
                })
                .map(str::to_owned),
            VariableAliasTarget::Namespace {
                namespace,
                variable,
            } => namespace
                .literal()
                .zip(variable.literal())
                .map(|(namespace, variable)| format!("{namespace}::{variable}")),
            VariableAliasTarget::CurrentNamespace { .. } => None,
        };
        if let Some(target) = target {
            observe(target);
        }
    }
}

/// [`stmt_gen`] for a statement of the root frame, where a link to a global
/// is one to a name of the same frame.
pub(crate) fn root_stmt_gen(stmt: &Statement, state: &mut State, registry: &CommandRegistry) {
    stmt_gen(stmt, state, registry);
    if let Some(facts) = invocation_facts(stmt, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        mark_root_link_targets(transitions, state, registry);
    }
}

fn mark_root_link_targets(
    transitions: &tcl_registry::StateTransitions,
    state: &mut State,
    registry: &CommandRegistry,
) {
    for_each_root_link_target(transitions, registry, |target| {
        let plain = target.trim_start_matches(':');
        if !plain.contains("::") {
            mark_name(state, plain, EscapeFlag::SAME_FRAME_TARGET);
        }
    });
}

/// The links the `commands` of a statement's `[…]` make, which outlast it. The
/// statement itself does not show them ([`script_links_marker`]).
pub(crate) fn links_of_commands<'a>(
    commands: impl IntoIterator<Item = &'a Vec<crate::ir_helpers::CommandWord>>,
    root_frame: bool,
    registry: &CommandRegistry,
) -> State {
    let mut state = State::new();
    for words in commands {
        let Some((head, args)) = words.split_first() else {
            continue;
        };
        let args: Vec<_> = args
            .iter()
            .map(crate::ir_helpers::CommandWord::invocation_word)
            .collect();
        let words = tcl_registry::InvocationWords::structured(head.invocation_word(), &args);
        let resolution =
            registry.resolve_structured_invocation(words, registry.own_surface_query());
        let Some(call) = resolution.resolved() else {
            continue;
        };
        let transitions = call.state_transitions();
        for_each_alias_name(&transitions, registry, |name, flag| {
            mark_name(&mut state, name, flag);
        });
        if root_frame {
            mark_root_link_targets(&transitions, &mut state, registry);
        }
    }
    state
}

/// Apply `stmt`'s alias / trace declarations to `state` in place. What the
/// scripts an opaque statement keeps inside itself declare is in the marker
/// beside it ([`script_links_marker`]).
///
/// `pub(crate)`: reused by [`crate::cfg_builder::global_write_info`] for its
/// own flow-insensitive whole-body scan — the recognition logic for
/// `global` / `variable` / `upvar` / `trace` lives here once.
pub(crate) fn stmt_gen(stmt: &Statement, state: &mut State, registry: &CommandRegistry) {
    let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = stmt else {
        return;
    };
    if stmt.synthetic_marker() == Some(crate::ir::SyntheticMarker::ScriptLinks) {
        for (name, flag) in script_links(stmt) {
            mark_name(state, name, flag);
        }
        return;
    }
    // Alias / trace declarations key off the canonical command name.
    let canon = stmt.canonical_command_or_source();
    // `my variable NAME …` (TclOO) binds each instance variable into the
    // method's local scope — a namespace-style scope alias, exactly like a
    // bare `variable`, but reached through the `my` dispatch so the base
    // command word is `my` and the declared names follow a `variable`
    // subcommand word. An instance variable's intrep is externally
    // determined (the constructor / other methods can set it to anything),
    // so a use-site / merge / loop-oscillation check must treat it as
    // escaping — the same protection a bare `variable` gets. Whether the head
    // *is* the self-dispatch keyword comes from
    // the registry, not a name literal; `get` resolves the
    // `::`-qualified spelling itself.
    if registry.method_dispatch_keyword(canon)
        == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
    {
        for i in my_variable_declaration_indices(args) {
            mark(state, args, i, EscapeFlag::NAMESPACE);
        }
    }
    if let Some(facts) = invocation_facts(stmt, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        for_each_alias_name(transitions, registry, |name, flag| {
            mark_name(state, name, flag);
        });
    }

    // Variable-trace targets, registry-driven: any subcommand carrying
    // `Traits::ESTABLISHES_VARIABLE_TRACE` (`trace add|remove|variable|
    // vdelete` — not the read-only `info`/`vinfo` forms) marks its
    // `ArgRole::VarWrite` target(s) TRACED. Mirrors
    // `crate::lowering::populate_variable_trace_facts`'s whole-module
    // fact via the same shared query, so this carries no hardcoded
    // knowledge of `trace`'s subcommand grammar.
    for i in variable_trace_write_indices(registry, canon, args) {
        mark(state, args, i, EscapeFlag::TRACED);
    }
}

/// Union `src` into `dst`; return `true` if `dst` changed.
fn join_into(dst: &mut State, src: &State) -> bool {
    let mut changed = false;
    for (name, &flag) in src {
        let entry = dst.entry(name.clone()).or_default();
        let merged = *entry | flag;
        if merged != *entry {
            *entry = merged;
            changed = true;
        }
    }
    changed
}

/// The names of a root-frame body the runtime writes while a script runs,
/// with their elements: a failing command sets `errorInfo` and `errorCode`
/// (#3355). A `::` spelling is another frame's to write already.
fn runtime_written_names(
    cfg: &CfgFunction,
    ssa: &crate::ssa::SsaFunction,
    registry: &CommandRegistry,
) -> std::collections::HashSet<String> {
    if !cfg.in_root_frame() {
        return std::collections::HashSet::new();
    }
    ssa.var_names()
        .iter()
        .map(|name| (name, normalise_var_name(name)))
        .filter(|(_, base)| registry.is_runtime_written(base))
        .flat_map(|(name, base)| [name.clone(), base.to_owned()])
        .collect()
}

/// Result of the alias/observability analysis for one function.
pub struct VarObservability<'a> {
    block_entry: HashMap<BlockId, State>,
    ordered_blocks: Vec<BlockId>,
    cfg: &'a CfgFunction,
    registry: &'a CommandRegistry,
    root_frame_peers: std::collections::HashSet<String>,
    runtime_written: std::collections::HashSet<String>,
}

impl VarObservability<'_> {
    fn state_at(&self, block: BlockId, stmt_idx: usize) -> State {
        let mut state = self.block_entry.get(&block).cloned().unwrap_or_default();
        if let Some(blk) = self.cfg.blocks.get(&block) {
            for stmt in blk.statements.iter().take(stmt_idx) {
                stmt_gen(stmt, &mut state, self.registry);
            }
        }
        state
    }

    /// The escape flags of `name` when `block::stmt_idx` executes.
    #[must_use]
    pub fn flag_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> EscapeFlag {
        let name = normalise_var_name(name);
        let mut flag = self
            .state_at(block, stmt_idx)
            .get(name)
            .copied()
            .unwrap_or_default();
        flag.set(
            EscapeFlag::ROOT_FRAME_PEER,
            self.root_frame_peers.contains(name),
        );
        flag.set(
            EscapeFlag::RUNTIME_WRITTEN,
            self.runtime_written.contains(name),
        );
        flag
    }

    /// True when `name` is aliased or traced at this point.
    #[must_use]
    pub fn is_escaping_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> bool {
        !self.flag_at(block, stmt_idx, name).is_empty()
    }

    /// True when `name` is under a `trace` at this point.
    #[must_use]
    pub fn is_traced_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> bool {
        self.flag_at(block, stmt_idx, name).is_traced()
    }

    /// Whole-function union: every name that is ever aliased or traced
    /// at any point in the body.  The flow-insensitive view.
    #[must_use]
    pub fn escaping_var_names(&self) -> std::collections::HashSet<String> {
        self.escaping_var_names_with_owned(None)
    }

    /// A transfer run may own a caller-linked name, but writes through a
    /// same-frame alias still bypass that name's SSA definitions.
    pub(crate) fn escaping_var_names_with_owned(
        &self,
        owned: Option<&std::collections::HashSet<String>>,
    ) -> std::collections::HashSet<String> {
        let mut names = self.root_frame_peers.clone();
        names.extend(self.runtime_written.iter().cloned());
        for block in &self.ordered_blocks {
            let mut state = self.block_entry.get(block).cloned().unwrap_or_default();
            collect_escaping(&state, owned, &mut names);
            if let Some(blk) = self.cfg.blocks.get(block) {
                for stmt in &blk.statements {
                    stmt_gen(stmt, &mut state, self.registry);
                    collect_escaping(&state, owned, &mut names);
                }
            }
        }
        names
    }

    /// Whole-function union: every name that is ever under a `trace` at any
    /// point in the body — [`Self::escaping_var_names`] narrowed to the
    /// `TRACED` flag alone (excluding a plain `global` / `variable` /
    /// `upvar` alias with no trace). The flow-insensitive view: a trace
    /// added partway through the function is treated as covering the whole
    /// function, the same conservative widening [`Self::escaping_var_names`]
    /// already applies for SCCP.
    #[must_use]
    pub fn traced_var_names(&self) -> std::collections::HashSet<String> {
        let mut names = std::collections::HashSet::new();
        for block in &self.ordered_blocks {
            let mut state = self.block_entry.get(block).cloned().unwrap_or_default();
            collect_traced(&state, &mut names);
            if let Some(blk) = self.cfg.blocks.get(block) {
                for stmt in &blk.statements {
                    stmt_gen(stmt, &mut state, self.registry);
                    collect_traced(&state, &mut names);
                }
            }
        }
        names
    }
}

fn collect_traced(state: &State, names: &mut std::collections::HashSet<String>) {
    for (name, flag) in state {
        if flag.is_traced() {
            names.insert(name.clone());
        }
    }
}

fn collect_escaping(
    state: &State,
    owned: Option<&std::collections::HashSet<String>>,
    names: &mut std::collections::HashSet<String>,
) {
    for (name, flag) in state {
        if !flag.is_empty()
            && (flag.contains(EscapeFlag::SAME_FRAME_TARGET)
                || owned.is_none_or(|owned| !owned.contains(name)))
        {
            names.insert(name.clone());
        }
    }
}

/// Whole-module scan: every (normalised) variable name declared via a
/// literal `global NAME …` statement anywhere in the module — the
/// top-level script, every procedure, every `TclOO` method body, and every
/// synthetic body unit (`apply` lambda / `namespace eval` body).
///
/// The per-function escaping-set computed by [`analyse_var_observability`]
/// (and consulted by [`crate::sccp::sccp`]) answers "is this name aliased
/// *within this function's own body*" — sound for an ordinary procedure,
/// whose local frame is genuinely private unless *that body itself*
/// declares `global`/`variable`/`upvar`. It is unsound for the *top-level*
/// script: top-level names already live in the global frame (there is no
/// separate local frame for them to shadow), so a name the top-level body
/// never mentions via `global` can still be reassigned mid-run by any
/// *other* procedure's own `global NAME; set NAME …` — an ordinary call,
/// with nothing textually resembling an alias, from the top level's point
/// of view.  (Reproduced against tclsh 8.6/9.0: `set n 1; proc p {} {global
/// n; set n 2}; p; puts $n` prints `2`; before this scan fed into SCCP as
/// `extra_escaping`, the optimiser proposed folding the final `puts` to the
/// stale literal `1`.)
///
/// This whole-module union is fed into the *top-level* unit's SCCP build
/// (see `CompilationUnit::build_for_with_config`) as `extra_escaping` to
/// close that gap; per-procedure/method scoping needs no such widening —
/// each already protects its own declared aliases flow-sensitively.
///
/// `registry` resolves the alias grammar
/// ([`StateTransition::VariableCellAlias`] onto
/// [`VariableAliasTarget::Global`]), so — exactly as for
/// [`analyse_var_observability`] below — the same dialect the caller lowered
/// `ir_module` under must be passed. A mismatched registry is worse here
/// than there: a name this scan *misses* is a name the top level is told
/// does not escape, which licenses folding a value another procedure
/// reassigns through `global`. There is deliberately no default-registry
/// fallback inside this function.
#[must_use]
pub fn scan_module_global_names(
    ir_module: &crate::ir::Module,
    registry: &CommandRegistry,
) -> std::collections::HashSet<String> {
    use crate::ir::{Script, Statement, for_each_statement};
    let mut names = std::collections::HashSet::new();
    let mut visit = |script: &Script| {
        for_each_statement(script, &mut |stmt| {
            let (Statement::Call { .. } | Statement::Barrier { .. }) = stmt else {
                return;
            };
            let Some(facts) = invocation_facts(stmt, registry) else {
                return;
            };
            let Some(transitions) = facts.state_transitions.declared() else {
                return;
            };
            for fact in transitions.facts() {
                let StateTransition::VariableCellAlias(alias) = &fact.transition else {
                    continue;
                };
                if matches!(alias.target, VariableAliasTarget::Global { .. })
                    && let Some(local) = alias.local.literal()
                {
                    let name = normalise_var_name(local);
                    if !name.is_empty() {
                        names.insert(name.to_owned());
                    }
                }
            }
        });
    };
    visit(&ir_module.top_level);
    for proc in ir_module.procedures.values() {
        visit(&proc.body);
    }
    for method in ir_module.methods.values() {
        visit(&method.body);
    }
    for body in ir_module.body_units.values() {
        visit(&body.body);
    }
    names
}

/// Compute the flow-sensitive alias/observability lattice for `cfg`, whose
/// SSA is `ssa`. A root-frame name another spelling of the same cell reaches
/// is flagged [`EscapeFlag::ROOT_FRAME_PEER`] throughout, from the one owner
/// of who observes a store ([`crate::optimiser::store_observers`]).
///
/// `registry` resolves the variable-trace grammar (`Traits::
/// ESTABLISHES_VARIABLE_TRACE` + `ArgRole::VarWrite`), so the same
/// dialect the caller lowered `cfg` under must be passed — a mismatched
/// registry could silently miss (or misidentify) a trace-target
/// position.
#[must_use]
pub fn analyse_var_observability<'a>(
    cfg: &'a CfgFunction,
    ssa: &crate::ssa::SsaFunction,
    registry: &'a CommandRegistry,
) -> VarObservability<'a> {
    let mut preds: HashMap<BlockId, Vec<BlockId>> =
        cfg.blocks.keys().map(|id| (*id, Vec::new())).collect();
    for &id in cfg.blocks.keys() {
        for succ in cfg.block_successors(id) {
            if let Some(v) = preds.get_mut(&succ) {
                v.push(id);
            }
        }
    }

    let order = cfg.reverse_postorder();
    let mut block_entry: HashMap<BlockId, State> = cfg
        .blocks
        .keys()
        .map(|id| (*id, State::default()))
        .collect();
    let mut block_exit = block_entry.clone();

    // Monotonic forward fixpoint: the per-name lattice is a finite
    // bitset and the union join only rises, so RPO iteration terminates.
    let mut changed = true;
    while changed {
        changed = false;
        for &id in &order {
            let mut entry = State::default();
            if let Some(ps) = preds.get(&id) {
                for p in ps {
                    join_into(&mut entry, &block_exit[p]);
                }
            }
            block_entry.insert(id, entry.clone());
            let mut exit_state = entry;
            if let Some(blk) = cfg.blocks.get(&id) {
                for stmt in &blk.statements {
                    stmt_gen(stmt, &mut exit_state, registry);
                }
            }
            if exit_state != block_exit[&id] {
                block_exit.insert(id, exit_state);
                changed = true;
            }
        }
    }

    VarObservability {
        block_entry,
        ordered_blocks: order,
        cfg,
        registry,
        root_frame_peers: crate::optimiser::store_observers::root_frame_peers(cfg, ssa, registry),
        runtime_written: runtime_written_names(cfg, ssa, registry),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn cu(src: &str) -> CompilationUnit {
        CompilationUnit::build_for(src, &registry(), false)
    }

    #[test]
    fn global_marks_following_accesses_only() {
        // `set x 1` (private) then `global g` → only g is flagged, and
        // only from the `global` onward.
        let c = cu("proc ::p {} { set x 1\nglobal g\nset g 2 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        let entry = fu.cfg.entry;
        // x is never aliased.
        assert!(!obs.is_escaping_at(entry, 3, "x"));
        // g is GLOBAL-aliased after the `global` declaration.
        assert!(obs.flag_at(entry, 3, "g").contains(EscapeFlag::GLOBAL));
        assert!(obs.escaping_var_names().contains("g"));
        assert!(!obs.escaping_var_names().contains("x"));
    }

    #[test]
    fn variable_marks_namespace_alias() {
        let c = cu("proc ::p {} { variable v\nset v 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(
            obs.flag_at(fu.cfg.entry, 2, "v")
                .contains(EscapeFlag::NAMESPACE)
        );
        assert!(obs.flag_at(fu.cfg.entry, 2, "v").writes_outer_scope());
    }

    #[test]
    fn my_variable_marks_namespace_alias() {
        // `my variable x` (TclOO) binds an instance variable into the method
        // scope — a namespace-style escape, exactly like a bare `variable`.
        let c = cu("proc ::p {} { my variable x\nset x 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(
            obs.flag_at(fu.cfg.entry, 2, "x")
                .contains(EscapeFlag::NAMESPACE),
            "my variable x should mark x as a namespace alias"
        );
        assert!(obs.escaping_var_names().contains("x"));
    }

    #[test]
    fn trace_marks_observable() {
        let c = cu("proc ::p {} { trace add variable t write cb\nset t 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
        assert!(obs.escaping_var_names().contains("t"));
        assert!(obs.traced_var_names().contains("t"));
    }

    #[test]
    fn try_handler_joins_trace_and_alias_state_from_exception_edge() {
        // The body may fail before or after either registry-described state
        // transition.  A handler access must therefore retain both hazards;
        // treating it as a private, untraced local could authorise an invalid
        // load/store elimination.
        let c = cu(
            "proc ::p {} {\n try {\n  trace add variable t write cb\n  global g\n } on error {} {\n  set t 1\n  set g 2\n }\n}",
        );
        let fu = c.function("::p").unwrap();
        let handler = fu
            .cfg
            .blocks
            .iter()
            .find_map(|(&id, block)| block.name.starts_with("try_handler").then_some(id))
            .expect("try handler block");
        assert!(
            fu.cfg
                .exception_edges
                .iter()
                .any(|&(_, target)| target == handler),
            "the test must exercise an analysis-only exception edge"
        );

        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(
            obs.flag_at(handler, 0, "t").contains(EscapeFlag::TRACED),
            "handler access must remain trace-observable"
        );
        assert!(
            obs.flag_at(handler, 0, "g").contains(EscapeFlag::GLOBAL),
            "handler access must retain the global alias"
        );
    }

    /// [`VarObservability::traced_var_names`] narrows `escaping_var_names`
    /// to the `TRACED` flag alone — a plain alias with no trace (`global g`)
    /// must not appear in it, even though it does appear in the broader
    /// `escaping_var_names` set.
    #[test]
    fn traced_var_names_excludes_untraced_aliases() {
        let c = cu("proc ::p {} { global g\nset g 1\ntrace add variable t write cb\nset t 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.escaping_var_names().contains("g"));
        assert!(obs.escaping_var_names().contains("t"));
        assert!(
            !obs.traced_var_names().contains("g"),
            "an untraced global alias must not appear in traced_var_names"
        );
        assert!(obs.traced_var_names().contains("t"));
    }

    #[test]
    fn legacy_trace_variable_form_marks_observable() {
        // The deprecated `trace variable name ops command` spelling (8.4-8.6
        // only) must mark the target the same as the modern `trace add
        // variable` form — no per-form gap in the registry-driven query.
        let c = cu("proc ::p {} { trace variable t w cb\nset t 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
        assert!(obs.escaping_var_names().contains("t"));
    }

    #[test]
    fn trace_through_interp_alias_marks_observable() {
        // `interp alias {} tracer {} trace` means `tracer add variable ...`
        // is really a `trace add variable ...` call — `stmt_gen` must key
        // off the canonical (alias-resolved) command name when locating the
        // trace-target argument, not the source-surface `tracer` spelling.
        let c = cu(
            "interp alias {} tracer {} trace\nproc ::p {} { tracer add variable t write cb\nset t 1 }",
        );
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.is_traced_at(fu.cfg.entry, 2, "t"));
        assert!(obs.escaping_var_names().contains("t"));
    }

    #[test]
    fn trace_add_execution_does_not_mark_a_variable() {
        // `trace add execution` targets a *command* name, not a variable —
        // must not spuriously flag its target as a TRACED variable.
        let c = cu("proc ::p {} { trace add execution foo enter cb\nset foo 1 }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(!obs.is_traced_at(fu.cfg.entry, 2, "foo"));
    }

    #[test]
    fn upvar_level_zero_is_global_other_is_caller() {
        let reg = registry();
        let c0 = cu("proc ::p {} { upvar #0 g loc }");
        let f0 = c0.function("::p").unwrap();
        let o0 = analyse_var_observability(&f0.cfg, &f0.ssa, &reg);
        assert!(
            o0.flag_at(f0.cfg.entry, 1, "loc")
                .contains(EscapeFlag::GLOBAL)
        );

        let c1 = cu("proc ::p {} { upvar 1 caller loc }");
        let f1 = c1.function("::p").unwrap();
        let o1 = analyse_var_observability(&f1.cfg, &f1.ssa, &reg);
        let f = o1.flag_at(f1.cfg.entry, 1, "loc");
        assert!(f.contains(EscapeFlag::UPVAR));
        assert!(f.aliased());
        assert!(
            !f.writes_outer_scope(),
            "caller-frame upvar is not outer-scope"
        );
    }

    #[test]
    fn private_local_has_no_flags() {
        let c = cu("proc ::p {} { set x 1\nset y $x }");
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.escaping_var_names().is_empty());
        assert!(EscapeFlag::empty().is_empty());
    }
    #[test]
    fn scan_module_global_names_finds_proc_body_global() {
        let c = cu("proc ::p {} { global n\nset n 2 }");
        let names = scan_module_global_names(&c.ir_module, &registry());
        assert!(names.contains("n"), "{names:?}");
    }

    #[test]
    fn scan_module_global_names_ignores_local_and_namespace_vars() {
        let c = cu("proc ::p {} { set x 1\nvariable v\nset v 2 }");
        let names = scan_module_global_names(&c.ir_module, &registry());
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn scan_module_global_names_finds_declaration_nested_in_if() {
        // A `global` declaration buried inside a conditional body must still
        // be found — the scan is flow-insensitive (any occurrence counts).
        let c = cu("proc ::p {} { if {1} { global n\nset n 2 } }");
        let names = scan_module_global_names(&c.ir_module, &registry());
        assert!(names.contains("n"), "{names:?}");
    }

    #[test]
    fn scan_module_global_names_finds_declaration_in_method_body() {
        let c = cu("oo::class create C {\n method m {} { global n\nset n 2 }\n}");
        let names = scan_module_global_names(&c.ir_module, &registry());
        assert!(names.contains("n"), "{names:?}");
    }

    #[test]
    fn scan_module_global_names_finds_declaration_inside_static_uplevel_body() {
        // FN guard: a `global` declaration hidden inside a
        // static-body `uplevel #0 { ... }` lowers to `Statement::UpFrame`,
        // not a plain nested block — `for_each_statement` must still descend
        // into it. Confirmed against tclsh 8.6: `set g 4; proc helper {}
        // { uplevel #0 { global g; set g 17 } }; helper; puts $g` prints
        // `17`, so missing this name here would let SCCP/O102 fold the
        // final read to the stale literal `4`.
        let c = cu("proc ::helper {} { uplevel #0 { global n\nset n 2 } }");
        let names = scan_module_global_names(&c.ir_module, &registry());
        assert!(names.contains("n"), "{names:?}");
    }

    // ---- registry-threading coverage (issue #1788) ----
    //
    // `scan_module_global_names` used to resolve its alias facts against a
    // hardcoded `tcl8.6` registry. Every test below therefore has to turn on
    // a registry whose answer *differs* from `tcl8.6`'s, or it would pass
    // just as happily with the defect in place.
    //
    // No shipped dialect profile gives `global` a different alias grammar —
    // `global` carries the identical `VariableCellAlias`/`Global`
    // transition on 8.4 through 9.1, iRules, tmsh and every EDA profile — so
    // the difference has to come from the other axis the registry varies on:
    // a command a *custom* registry carries and the plain 8.6 one does not
    // (a `SpecTcl` workspace pack, an authored overlay). That is the axis the
    // issue names, and it is the axis on which a missed name is a miscompile.

    /// The `global`-shaped alias fact, declared by a command no shipped
    /// `tcl8.6` registry knows: argument 0 becomes a local alias of the
    /// same-named global cell.
    ///
    /// Authored as registry data, per the registry rule — nothing in
    /// `scan_module_global_names` knows this command's name.
    fn overlay_alias_transitions(
        arguments: tcl_registry::InvocationArguments<'_>,
    ) -> tcl_registry::StateTransitions {
        let mut transitions = tcl_registry::StateTransitions::default();
        if let Some(variable) = tcl_registry::TransitionSubject::from_argument(arguments, 0) {
            transitions.push(StateTransition::VariableCellAlias(
                tcl_registry::VariableCellAliasTransition {
                    local: variable.clone(),
                    target: VariableAliasTarget::Global { variable },
                    writes_value: false,
                    words: tcl_registry::AliasWords::same(0),
                },
            ));
        }
        transitions
    }

    /// A one-command overlay spec named `bindglobal`, available on `surface`.
    fn overlay_alias_spec(
        surface: &'static [tcl_dialect::model::SpecSurface],
    ) -> tcl_registry::CommandSpec {
        tcl_registry::CommandSpec {
            name: "bindglobal",
            surface: Some(surface),
            arity: tcl_registry::Arity::any(),
            arg_roles: &[(0, tcl_registry::ArgRole::VarWrite)],
            assigns_variable_at: Some(0),
            state_transitions: Some(tcl_registry::StateTransitionDescriptor {
                resolver: Some(overlay_alias_transitions),
                ..tcl_registry::StateTransitionDescriptor::EMPTY
            }),
            ..tcl_registry::CommandSpec::DEFAULT
        }
    }

    /// `dialect`'s cached registry plus the `bindglobal` overlay, keyed so the
    /// two surfaces never share a cache generation.
    fn overlay_registry(
        dialect: &str,
        key: u64,
        surface: &'static [tcl_dialect::model::SpecSurface],
    ) -> std::sync::Arc<CommandRegistry> {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        tcl_registry::registry_for_profile_with_overlay(profile, key, move |registry| {
            registry.insert(overlay_alias_spec(surface));
        })
    }

    /// The module the tests scan: a procedure aliases the top level's `n`
    /// through the overlay command, then reassigns it. A scan that misses
    /// `n` tells the top-level SCCP build `n` never escapes, which licenses
    /// folding the final read to the stale literal `1`.
    const OVERLAY_SOURCE: &str = "set g 4\nproc helper {} { bindglobal g\nset g 17 }\nputs $g\n";

    #[test]
    fn scan_uses_the_callers_registry_not_a_default_one() {
        // Availability everywhere, so only "which registry" can explain a
        // difference.
        let reg = overlay_registry(
            "tcl9.0",
            0x1788_0001,
            tcl_dialect::model::SpecSurface::ALL_TCL,
        );
        let c = CompilationUnit::build_for(OVERLAY_SOURCE, &reg, false);

        let names = scan_module_global_names(&c.ir_module, &reg);
        assert!(
            names.contains("g"),
            "the caller's registry declares `bindglobal`'s global alias, so `g` \
             must escape: {names:?}",
        );

        // Control: the registry the defect hardcoded cannot see this
        // command at all, so it answers the unsound empty set. This is the
        // difference the test turns on.
        let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let baseline_names = scan_module_global_names(&c.ir_module, baseline);
        assert!(
            !baseline_names.contains("g"),
            "control: a plain tcl8.6 registry must not know `bindglobal`: {baseline_names:?}",
        );
    }

    #[test]
    fn scan_follows_the_resolved_release_profile() {
        // The same authored transition, gated to Tcl 9.0+. The scan must
        // answer per the release the unit resolved to.
        let on = overlay_registry(
            "tcl9.0",
            0x1788_0002,
            tcl_dialect::model::SpecSurface::TCL90_PLUS,
        );
        let off = overlay_registry(
            "tcl8.6",
            0x1788_0002,
            tcl_dialect::model::SpecSurface::TCL90_PLUS,
        );

        let on_unit = CompilationUnit::build_for(OVERLAY_SOURCE, &on, false);
        let on_names = scan_module_global_names(&on_unit.ir_module, &on);
        assert!(
            on_names.contains("g"),
            "tcl9.0 is inside the declared surface, so `g` escapes: {on_names:?}",
        );

        let off_unit = CompilationUnit::build_for(OVERLAY_SOURCE, &off, false);
        let off_names = scan_module_global_names(&off_unit.ir_module, &off);
        assert!(
            !off_names.contains("g"),
            "tcl8.6 is outside the declared surface, so nothing aliases `g`: {off_names:?}",
        );
    }

    #[test]
    fn scan_default_tcl9_behaviour_is_unchanged() {
        // The shipped answer for plain `global` is release-invariant: the
        // threading must not move Tcl 9.0.4 (or any other profile) off it.
        let src = "set n 1\nproc ::p {} { global n\nset n 2 }\np\nputs $n";
        for dialect in [
            "tcl9.0",
            "tcl9.1",
            "tcl8.6",
            "tcl8.5",
            "tcl8.4",
            "f5-irules",
        ] {
            let reg = tcl_registry::model::ingress::static_context_for(dialect).commands();
            let c = CompilationUnit::build_for(src, reg, false);
            let names = scan_module_global_names(&c.ir_module, reg);
            assert!(names.contains("n"), "{dialect}: {names:?}");
            assert_eq!(names.len(), 1, "{dialect}: {names:?}");
        }
    }

    /// Caller 1 — `CompilationUnit`'s `ModuleWideFacts`. The top-level SCCP
    /// lattice must treat `g` as externally mutable because the *registry*
    /// says `bindglobal` aliases it, the same protection
    /// `top_level_var_touched_by_callee_global_is_overdefined` pins for the
    /// core `global` command.
    #[test]
    fn top_level_sccp_respects_a_registry_declared_alias() {
        let reg = overlay_registry(
            "tcl9.0",
            0x1788_0001,
            tcl_dialect::model::SpecSurface::ALL_TCL,
        );
        let cu = CompilationUnit::build_for(OVERLAY_SOURCE, &reg, false);
        let sym = cu
            .top_level
            .ssa
            .var_symbol("g")
            .expect("top-level `g` should be interned");
        let lattice: Vec<_> = cu
            .top_level
            .sccp
            .values
            .iter()
            .filter(|((s, _), _)| *s == sym)
            .collect();
        assert!(
            lattice
                .iter()
                .all(|(_, lv)| !matches!(lv, crate::analyses::LatticeValue::Const(_))),
            "`g` is aliased by a registry-declared transition, so no lattice \
             entry may be Const: {lattice:?}",
        );
    }

    /// Caller 2 — `optimiser::propagation::run`. Its own
    /// `top_level_extra_escaping` must come from the unit's registry, or the
    /// pass proposes rewriting `puts $g` to the stale literal `puts 4`.
    #[test]
    fn propagation_does_not_fold_a_registry_declared_alias_target() {
        let reg = overlay_registry(
            "tcl9.0",
            0x1788_0001,
            tcl_dialect::model::SpecSurface::ALL_TCL,
        );
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let folds: Vec<_> =
            crate::optimiser::optimise_raw_for_profile(OVERLAY_SOURCE, &reg, Some(profile))
                .into_iter()
                .filter(|o| matches!(o.code.as_str(), "O100" | "O102"))
                .map(|o| (o.code.to_string(), o.span.start(), o.replacement))
                .collect();
        assert!(
            folds.is_empty(),
            "`g` may be reassigned through the registry-declared alias, so the \
             final read must not be forwarded: {folds:?}",
        );

        // Control: a registry without that command has no reason to hold
        // back, and does propose the (for this unit, wrong) literal — so the
        // assertion above is about the registry, not about propagation
        // happening to be silent here.
        let baseline = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
        let baseline_folds: Vec<_> =
            crate::optimiser::optimise_raw_for_profile(OVERLAY_SOURCE, baseline, Some(profile))
                .into_iter()
                .filter(|o| matches!(o.code.as_str(), "O100" | "O102"))
                .collect();
        assert!(
            !baseline_folds.is_empty(),
            "control: a registry that cannot see `bindglobal` does fold",
        );
    }

    /// A `global` an arm of an opaque `switch` holds binds its name in this
    /// frame whenever that arm runs, and the arms stay inside the statement:
    /// the name is marked from the switch on, and a name no arm binds is not.
    #[test]
    fn a_global_bound_in_an_opaque_switch_arm_marks_the_name() {
        let c = cu(
            "proc ::p {s} { set x 1\nswitch -glob -- $s { q* { global g; set g 2 } }\nputs $g }",
        );
        let fu = c.function("::p").unwrap();
        let reg = registry();
        let obs = analyse_var_observability(&fu.cfg, &fu.ssa, &reg);
        assert!(obs.escaping_var_names().contains("g"));
        assert!(!obs.escaping_var_names().contains("x"));
    }
}
