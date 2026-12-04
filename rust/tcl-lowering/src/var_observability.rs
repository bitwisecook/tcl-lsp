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
//! The trace half is a view over the binding trace owner
//! ([`tcl_binding::command_binding::trace_registrations::TracedNames`]).
//!
//! Distinct from `tcl_compiler::var_escape`, which answers the *codegen*
//! slot-resolution question (`Local` vs `Frame`) — this is the
//! optimiser-soundness lattice (the
//! foundation for an applicable O104 string-build fold and flow-
//! sensitive alias/trace reasoning in memory-SSA / SCCP / GVN).  The
//! current O104 is hint-only, so this lattice has no optimiser
//! consumer yet; it is the foundation those consumers need.
//!
//! As with [`tcl_binding::command_binding`], predecessors come from
//! [`CfgFunction::block_successors`].  That canonical successor view includes
//! analysis-only `try` exception edges, so handler entry conservatively joins
//! alias and trace state that may have been established before the exception.

use std::collections::HashMap;
use tcl_registry::facts::FactView;

use bitflags::bitflags;
use tcl_registry::{CallerFrameSelection, VariableAliasTarget};

use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction};
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::trace_registrations::TracedNames;
use tcl_syntax::naming::normalise_var_name_braced;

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
        /// A same-frame alias can write this target without naming it.
        const SAME_FRAME_TARGET = 1 << 3;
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
}

/// A per-variable flag map; absent names default to `EscapeFlag::empty()`.
///
/// `pub(crate)` so [`crate::cfg_builder::global_write_info`] can thread the
/// same state type through its own flow-insensitive whole-body walk (it
/// reuses [`stmt_gen_with_metadata_context`] for `global`/`variable`/
/// `upvar` recognition logic).
pub(crate) type State = HashMap<String, EscapeFlag>;

fn mark_name(state: &mut State, name: &str, flag: EscapeFlag) {
    let name = normalise_var_name_braced(name, true);
    *state.entry(name.to_owned()).or_default() |= flag;
}

fn alias_flag(
    target: &VariableAliasTarget,
    normal: &tcl_binding::registry_invocation::NormalTransferInvocation,
) -> EscapeFlag {
    match target {
        VariableAliasTarget::Global { .. } => EscapeFlag::GLOBAL,
        VariableAliasTarget::CurrentNamespace { .. } | VariableAliasTarget::Namespace { .. } => {
            EscapeFlag::NAMESPACE
        }
        VariableAliasTarget::CallerSelectedFrame { frame, .. } => match frame {
            CallerFrameSelection::Explicit(level)
                if level.literal().is_some_and(|_| {
                    normal
                        .variable_alias_frame_level(frame)
                        .is_some_and(tcl_registry::frame_effect::FrameLevel::is_global_frame)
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

fn standalone_observability_context(
    registry: FactView<'_>,
) -> Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>> {
    registry
        .profile()
        .map(tcl_registry::model::semantic::SemanticContext::for_profile)
        .map(Into::into)
}

/// Visit `stmt`, or each statement of an opaque `switch` arm, under supplied
/// availability. Missing or foreign metadata visits nothing.
fn for_each_gen_statement<'a>(
    stmt: &Statement,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
    visit: &mut dyn FnMut(
        &Statement,
        tcl_binding::registry_invocation::InvocationMetadataContext<'a>,
    ),
) {
    let Some(context) = context.filter(|context| context.matches_registry(registry)) else {
        return;
    };
    // Opaque switch arms remain in the statement. Their original declarations
    // contribute possible hazards under the same retained availability.
    if matches!(stmt, Statement::Switch { .. }) {
        for script in tcl_binding::ir_helpers::nested_bodies(stmt) {
            tcl_binding::command_binding::ir::for_each_statement(script, &mut |inner| {
                for_each_gen_statement(inner, registry, Some(context), visit);
            });
        }
        return;
    }
    visit(stmt, context);
}

/// Apply original alias hazards under supplied availability, not labels.
/// Missing or foreign metadata grants no declaration or physical-store closure.
pub(crate) fn stmt_gen_with_metadata_context(
    stmt: &Statement,
    state: &mut State,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) {
    for_each_gen_statement(stmt, registry, context, &mut |stmt, context| {
        alias_gen(stmt, state, registry, context);
    });
}

/// The alias state and the owner's traced names at one point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PointState {
    aliases: State,
    traced: TracedNames,
}

impl PointState {
    fn join(&mut self, other: &Self) -> bool {
        join_into(&mut self.aliases, &other.aliases) | self.traced.join(&other.traced)
    }

    fn apply(
        &mut self,
        stmt: &Statement,
        registry: FactView<'_>,
        context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
    ) {
        for_each_gen_statement(stmt, registry, context, &mut |stmt, context| {
            alias_gen(stmt, &mut self.aliases, registry, context);
            self.traced.record_statement(stmt, registry, Some(context));
        });
    }

    fn escaping(&self) -> impl Iterator<Item = &String> {
        self.aliases
            .iter()
            .filter_map(|(name, flags)| (!flags.is_empty()).then_some(name))
            .chain(self.traced.names())
    }
}

fn alias_gen(
    stmt: &Statement,
    state: &mut State,
    registry: FactView<'_>,
    context: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
) {
    if let Some(normal) = stmt.tokens().and_then(|tokens| {
        tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
            registry,
            Some(context),
            tokens,
        )
    }) {
        for alias in normal.variable_alias_transitions() {
            if let Some(local) = alias.local.literal() {
                mark_name(state, local, alias_flag(&alias.target, &normal));
            }
            if let VariableAliasTarget::CallerSelectedFrame {
                frame: frame @ CallerFrameSelection::Explicit(_),
                variable,
            } = &alias.target
                && normal
                    .variable_alias_frame_level(frame)
                    .is_some_and(tcl_registry::frame_effect::FrameLevel::is_current_frame)
                && let Some(target) = variable.literal()
            {
                mark_name(state, target, EscapeFlag::SAME_FRAME_TARGET);
            }
        }
    }
    // A retained receiver candidate contributes alias hazards only. It does
    // not prove an object namespace, native completion or a physical link.
    if let Some(binding) = stmt.tokens().and_then(|tokens| tokens.source_binding())
        && let Some(candidates) = binding.receiver_self_builtin_candidates(registry)
        && let Some(operation) = candidates.operation()
    {
        for name in binding
            .evaluated_argument_words
            .iter()
            .skip(1)
            .filter_map(|word| word.as_registry_word().literal())
        {
            if operation.accepts_variable_link_name(name) {
                mark_name(state, name, EscapeFlag::NAMESPACE);
            }
        }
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

/// Result of the alias/observability analysis for one function.
pub struct VarObservability<'a> {
    block_entry: HashMap<BlockId, PointState>,
    ordered_blocks: Vec<BlockId>,
    cfg: &'a CfgFunction,
    registry: FactView<'a>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
}

impl VarObservability<'_> {
    fn state_at(&self, block: BlockId, stmt_idx: usize) -> PointState {
        let mut state = self.block_entry.get(&block).cloned().unwrap_or_default();
        if let Some(blk) = self.cfg.blocks.get(&block) {
            for stmt in blk.statements.iter().take(stmt_idx) {
                state.apply(stmt, self.registry, self.context);
            }
        }
        state
    }

    /// The alias flags of `name` when `block::stmt_idx` executes.
    #[must_use]
    pub fn flag_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> EscapeFlag {
        self.state_at(block, stmt_idx)
            .aliases
            .get(normalise_var_name_braced(name, true))
            .copied()
            .unwrap_or_default()
    }

    /// True when `name` is aliased or traced at this point.
    #[must_use]
    pub fn is_escaping_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> bool {
        let state = self.state_at(block, stmt_idx);
        state.traced.contains(name)
            || state
                .aliases
                .get(normalise_var_name_braced(name, true))
                .is_some_and(|flags| !flags.is_empty())
    }

    /// Original dependency names marked aliased or traced at this exact
    /// point. Physical consumers must resolve these through their retained
    /// source environment; display labels are not storage identities.
    #[must_use]
    pub fn escaping_var_names_at(
        &self,
        block: BlockId,
        stmt_idx: usize,
    ) -> std::collections::HashSet<String> {
        self.state_at(block, stmt_idx).escaping().cloned().collect()
    }

    /// True when the trace owner says `name` may be traced at this point.
    #[must_use]
    pub fn is_traced_at(&self, block: BlockId, stmt_idx: usize, name: &str) -> bool {
        self.state_at(block, stmt_idx).traced.contains(name)
    }

    /// Every point state of the body, in order.
    fn for_each_point(&self, visit: &mut dyn FnMut(&PointState)) {
        for block in &self.ordered_blocks {
            let mut state = self.block_entry.get(block).cloned().unwrap_or_default();
            visit(&state);
            if let Some(blk) = self.cfg.blocks.get(block) {
                for stmt in &blk.statements {
                    state.apply(stmt, self.registry, self.context);
                    visit(&state);
                }
            }
        }
    }

    /// Whole-function union: every name that is ever aliased or traced
    /// at any point in the body.  The flow-insensitive view.
    #[must_use]
    pub fn escaping_var_names(&self) -> std::collections::HashSet<String> {
        self.escaping_var_names_with_owned(None)
    }

    /// A transfer run may own a caller-linked name, but writes through a
    /// same-frame alias still bypass that name's SSA definitions.
    #[must_use]
    pub fn escaping_var_names_with_owned(
        &self,
        owned: Option<&std::collections::HashSet<String>>,
    ) -> std::collections::HashSet<String> {
        let mut names = std::collections::HashSet::new();
        self.for_each_point(&mut |state| {
            names.extend(
                state
                    .escaping()
                    .filter(|name| {
                        owned.is_none_or(|owned| !owned.contains(*name))
                            || state
                                .aliases
                                .get(*name)
                                .is_some_and(|flags| flags.contains(EscapeFlag::SAME_FRAME_TARGET))
                    })
                    .cloned(),
            );
        });
        names
    }

    /// Whole-function union of the names the trace owner says may be traced
    /// at any point in the body, excluding untraced aliases.
    #[must_use]
    pub fn traced_var_names(&self) -> std::collections::HashSet<String> {
        let mut names = std::collections::HashSet::new();
        self.for_each_point(&mut |state| names.extend(state.traced.names().cloned()));
        names
    }
}

/// Whole-module scan: every (normalised) variable name declared via a
/// literal `global NAME …` statement anywhere in the module — the
/// top-level script, every procedure, every `TclOO` method body, and every
/// synthetic body unit (`apply` lambda / `namespace eval` body).
///
/// The per-function escaping-set computed by [`analyse_var_observability`]
/// (and consulted by `tcl_compiler::sccp::sccp`) answers "is this name aliased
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
    ir_module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> std::collections::HashSet<String> {
    use tcl_binding::command_binding::ir::{Script, Statement, for_each_statement};
    let mut names = std::collections::HashSet::new();
    let Some(context) =
        tcl_binding::registry_invocation::retained_module_metadata_context(registry, ir_module)
    else {
        return names;
    };
    let mut visit = |script: &Script| {
        for_each_statement(script, &mut |stmt| {
            let (Statement::Call { .. } | Statement::Barrier { .. }) = stmt else {
                return;
            };
            let Some(possible) = stmt.tokens().and_then(|tokens| {
                tcl_binding::registry_invocation::possible_variable_alias_transitions_in_context(
                    &context, tokens,
                )
            }) else {
                return;
            };
            for alias in possible.aliases() {
                if matches!(alias.target, VariableAliasTarget::Global { .. })
                    && let Some(local) = alias.local.literal()
                {
                    let name = normalise_var_name_braced(local, true);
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
    for (_, body) in ir_module.body_lowerings() {
        visit(&body.body);
    }
    names
}

/// Compute the flow-sensitive alias/observability lattice for `cfg`.
///
/// `registry` resolves the variable-trace grammar (`Traits::
/// ESTABLISHES_VARIABLE_TRACE` + `ArgRole::VarWrite`), so the same
/// dialect the caller lowered `cfg` under must be passed — a mismatched
/// registry could silently miss (or misidentify) a trace-target
/// position.
#[must_use]
pub fn analyse_var_observability<'a>(
    cfg: &'a CfgFunction,
    registry: FactView<'a>,
) -> VarObservability<'a> {
    analyse_var_observability_with_metadata_context(
        cfg,
        registry,
        standalone_observability_context(registry),
    )
}

/// [`analyse_var_observability`] over the blocks `executable` admits.
#[must_use]
pub fn analyse_executable_var_observability<'a>(
    cfg: &'a CfgFunction,
    registry: FactView<'a>,
    executable: &dyn Fn(&BlockId) -> bool,
) -> VarObservability<'a> {
    analyse_var_observability_in(
        cfg,
        registry,
        standalone_observability_context(registry),
        executable,
    )
}

/// Alias and trace hazards under one retained metadata generation.
/// The same context is retained for point queries and whole-function replay.
/// Missing or foreign metadata supplies no unobserved-cell or execution proof.
#[must_use]
pub fn analyse_var_observability_with_metadata_context<'a>(
    cfg: &'a CfgFunction,
    registry: FactView<'a>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
) -> VarObservability<'a> {
    analyse_var_observability_in(cfg, registry, context, &|_| true)
}

/// [`analyse_var_observability_with_metadata_context`] over the blocks
/// `executable` admits. A block that never runs aliases and traces nothing:
/// it is skipped, and its exit state reaches no successor.
#[must_use]
pub fn analyse_var_observability_in<'a>(
    cfg: &'a CfgFunction,
    registry: FactView<'a>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'a>>,
    executable: &dyn Fn(&BlockId) -> bool,
) -> VarObservability<'a> {
    let mut preds: HashMap<BlockId, Vec<BlockId>> =
        cfg.blocks.keys().map(|id| (*id, Vec::new())).collect();
    for &id in cfg.blocks.keys().filter(|id| executable(id)) {
        for succ in cfg.block_successors(id) {
            if let Some(v) = preds.get_mut(&succ) {
                v.push(id);
            }
        }
    }

    let mut order = cfg.reverse_postorder();
    order.retain(|id| executable(id));
    let mut block_entry: HashMap<BlockId, PointState> = cfg
        .blocks
        .keys()
        .map(|id| (*id, PointState::default()))
        .collect();
    let mut block_exit = block_entry.clone();

    // Monotonic forward fixpoint: the per-name lattice is a finite
    // bitset and the union join only rises, so RPO iteration terminates.
    let mut changed = true;
    while changed {
        changed = false;
        for &id in &order {
            let mut entry = PointState::default();
            if let Some(ps) = preds.get(&id) {
                for p in ps {
                    entry.join(&block_exit[p]);
                }
            }
            block_entry.insert(id, entry.clone());
            let mut exit_state = entry;
            if let Some(blk) = cfg.blocks.get(&id) {
                for stmt in &blk.statements {
                    exit_state.apply(stmt, registry, context);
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
        context,
    }
}
