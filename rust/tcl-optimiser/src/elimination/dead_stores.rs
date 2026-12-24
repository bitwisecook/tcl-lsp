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

//! O109 dead stores, O126 unused assignments and the O108 transitive
//! dead-code (ADCE) fixpoint over them.

use super::{
    EffectCtx, PurityCtx, RaiseProof, assignment_safe_to_delete_with_effect, unreachable_blocks,
};
use crate::helpers::spans::{line_delete_span, original_statement_rewrite_span};
use crate::{Optimisation, PassContext};
use std::collections::{HashMap, HashSet};
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_core_types::DiagCode;
use tcl_lowering::def_use::DefKind;
use tcl_registry::facts::FactView;
use tcl_unit::api::{CompilationUnit, FunctionUnit};

/// A dead store the optimiser determined eliminable (**O109**) — exposed so
/// tools can show dead stores from where Rust *actually* computes them
/// (the optimiser's SSA def-use pass, with its purity / scope-alias /
/// place-model / cross-event suppression), rather than a naive SSA
/// re-derivation that would over-report. Used by the compiler explorer's
/// `cfgPostSsa` analysis block, dead-store callouts, and `stats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadStore {
    /// The owning function's qualified name (`::top`, `::add`, …).
    pub function: String,
    /// Retained owning body identity, independent of its display name.
    pub body_id: Option<tcl_binding::command_binding::ir::ProcedureId>,
    /// Whether the actual compilation root produced this row.
    pub is_top_level: bool,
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
    key: (tcl_names::variable::VariableCellKey, u32),
    block: String,
    statement_index: i32,
}

/// Emit O109 (dead store) + O126 (unused variable) for each
/// dead SSA def in `fu.def_use`. Returns the set of SSA value
/// keys that were reported — the ADCE pass uses it as the
/// "already eliminated" seed for its fixpoint.
/// The runtime consumes a write to `tcl_precision` (8.x), `auto_path`,
/// `env` and kin even when the script never reads it back.
fn store_is_externally_read(
    unit: &CompilationUnit,
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
) -> bool {
    fu.def_use
        .symbol(&fu.ssa, chain.key.0)
        .and_then(|symbol| fu.ssa.cell_key(symbol))
        .is_some_and(|cell| {
            fu.writes_externally_read_special_variable(
                &chain.definition,
                cell,
                unit.ir_module.resolved_registry(),
                ctx.dialect.map(tcl_dialect::DialectProfile::surface_query),
            )
        })
}

pub(super) fn emit_dead_stores_and_unused(
    unit: &CompilationUnit,
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    is_top_level: bool,
    purity: PurityCtx<'_>,
    execution_namespace: Option<&tcl_binding::command_binding::ir::ExecutionNamespace>,
    proc_index: &tcl_unit::interprocedural::ProcIndex,
) -> HashSet<(tcl_names::variable::VariableCellKey, u32)> {
    // A dynamic read (`[set $name]`, `subst $tmpl`) can observe *any* store,
    // so no assignment in this function is provably dead.  Deleting one would
    // change what the program prints, so the
    // optimiser abstains toward not folding — no O109/O126, and no ADCE seed.
    // Whole-module variable-trace facts — the same
    // canonicalised (`::`-stripped) fact SCCP and O102 consult. A write
    // trace fires its callback on every store, so no store to a traced
    // name is provably dead even when the `trace add variable` lives in a
    // different proc or spells the target `::var` while the store is
    // unqualified; a dynamic trace target makes *every* name potentially
    // traced, so the whole function abstains.
    if dead_store_observation_unbounded(ctx, fu) {
        return HashSet::new();
    }
    // A file the module sources may replace `set` and then call this procedure.
    if !is_top_level && ctx.command_mutations.has_dynamic_mutation() {
        return HashSet::new();
    }
    let module_traced = ctx.ir_module.map(|m| &m.traced_variables);
    let unreachable = unreachable_blocks(&fu.cfg, &fu.sccp);
    // Alias recognition is registry-driven; a registry-less context (unit
    // tests) falls back to the cached default so `global`/`upvar` bindings
    // are still respected.
    let scan_registry = purity.registry.unwrap_or_else(|| {
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts()
    });
    let fallback_contexts;
    let point_contexts = if let Some(contexts) = &fu.ssa.point_contexts {
        contexts
    } else {
        fallback_contexts = tcl_binding::variable_bindings::build_point_resolve_contexts(
            &fu.cfg,
            &fu.name,
            scan_registry,
        );
        &fallback_contexts
    };
    let raise_proof =
        RaiseProof::new(ctx, fu, execution_namespace, is_top_level).with_source_unit(unit);
    let call_by_name = tcl_unit::interprocedural::collect_call_by_name_reads(&fu.cfg, proc_index);
    // The `def_use` builder does not scan Return-value reads or
    // embedded string-interpolation reads; do a supplementary
    // textual pass over the CFG to collect every var name that
    // appears in any source slice. Any def of a name referenced
    // textually is kept live — conservative but correct.
    let textually_referenced = dead_store_textual_reads(ctx, fu);

    // The place model: array-element writes the name-level
    // SSA mis-folds (`set a(k) 1` "overwritten" by `set a(j) 2`) but that a read
    // observes.  Shared with the analyser's W220.  Empty unless a registry is
    // bound (set by the `optimise*` entry points) and the function writes array
    // elements — so the bare test/`run_pass` path keeps its prior behaviour.
    let place_suppressed = observed_element_stores(ctx, fu, point_contexts);

    // Collect one DseEntry per dead chain then sort + emit.
    let mut entries: Vec<DseEntry> = Vec::new();

    for chain in fu.def_use.chains.values() {
        let Some(physical_key) = fu.def_use.physical_value_key(&fu.ssa, chain.key) else {
            continue;
        };
        let Some((def_block, idx, stmt)) = live_dead_chain_statement(fu, chain, &unreachable)
        else {
            continue;
        };
        let bound_writes = tcl_binding::place_bridge::def_places(
            stmt,
            point_contexts.before_statement(def_block, idx),
            scan_registry,
        );
        if dead_store_writes_observed(
            fu,
            def_block,
            idx,
            &bound_writes,
            point_contexts,
            scan_registry,
        ) {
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
            source_tokens: fu.cfg.source_tokens_at(def_block, idx),
        };
        if !assignment_safe_to_delete_with_effect(stmt, effect)
            || !raise_proof.permits_deletion(def_block, idx, stmt, &physical_key)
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
        // Skip if the variable is a scope alias — writes through
        // global / upvar are visible in other scopes. Policy sets hold
        // *base* names, so an element symbol (`a(k)`) checks its base too.

        let Some(var) = dead_store_candidate_name(fu, chain) else {
            continue;
        };
        if dead_store_alias_observed(fu, chain, var, &raise_proof.scope_aliases, &call_by_name) {
            continue;
        }
        if dead_store_name_observed(ctx, var, module_traced, is_top_level, &bound_writes) {
            continue;
        }
        if store_is_externally_read(unit, ctx, fu, chain) {
            continue;
        }
        let Some((code, msg)) = dead_chain_code(fu, chain, is_top_level, &textually_referenced)
        else {
            continue;
        };
        entries.push(DseEntry {
            // CFG statement span is relative to the unit's `base_offset`.
            span: fu.abs_span(
                stmt.source_edit_span()
                    .expect("editable dead-store statement"),
            ),
            code,
            msg,
            key: physical_key,
            block: chain.definition.block.clone(),
            statement_index: chain.definition.statement_index,
        });
    }

    emit_dse_entries(ctx, fu, is_top_level, entries)
}

fn dead_store_candidate_name<'a>(
    fu: &'a FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
) -> Option<&'a str> {
    let (cell_name, _) = &chain.key;
    let symbol = fu.def_use.symbol(&fu.ssa, *cell_name)?;
    let cell_name = fu.ssa.cell_key(symbol)?;
    // A synthetic may-def (base refresh / element fan) is not a write
    // the user made — never an O109/O126 candidate.
    if fu.ssa.is_synthetic_def(
        &chain.definition.block,
        chain.definition.statement_index,
        cell_name,
    ) {
        return None;
    }
    Some(fu.ssa.var_name(symbol))
}

fn dead_store_alias_observed(
    function: &FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
    variable: &str,
    scope_aliases: &HashSet<String>,
    call_by_name: &HashSet<String>,
) -> bool {
    let base = tcl_syntax::naming::split_element_ref(variable).map_or(variable, |(root, _)| root);
    store_is_seen_elsewhere(function, chain, scope_aliases)
        || call_by_name.contains(variable)
        || call_by_name.contains(base)
        || function.cfg.alias_observed_vars.contains(variable)
        || function.cfg.alias_observed_vars.contains(base)
}

fn observed_element_stores(
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    contexts: &tcl_binding::variable_bindings::PointResolveContexts,
) -> HashSet<(String, i32)> {
    ctx.registry.map_or_default(|registry| {
        tcl_binding::place_bridge::element_writes_observed_with_contexts(
            &fu.cfg, contexts, registry,
        )
    })
}

/// Unbounded name reads or variable observers can consume every contents store.
fn dead_store_observation_unbounded(ctx: &PassContext<'_>, fu: &FunctionUnit) -> bool {
    fu.cfg.has_opaque_native_accesses()
        || (fu.ssa.point_contexts.is_none()
            && (fu.dynamic_names.reads
                || ctx.ir_module.is_some_and(|m| m.has_dynamic_variable_trace)))
}

/// Supplementary reads retained when the SSA model cannot represent the
/// corresponding interpolation or nested read-modify-write invocation.
fn dead_store_textual_reads(ctx: &PassContext<'_>, fu: &FunctionUnit) -> HashSet<String> {
    let Some(registry) = ctx.registry else {
        return fu.ssa.var_names().iter().cloned().collect();
    };
    let metadata = ctx.ir_module.map_or_else(
        || fu.invocation_metadata_context(registry),
        |module| fu.invocation_metadata_context_for_module(registry, module),
    );
    let mut reads =
        tcl_unit::source_reads::original_hidden_reads(fu, registry, metadata).possible_names(fu);
    reads.extend(tcl_unit::source_reads::collect_textual_var_references(
        ctx.source, fu, registry,
    ));
    reads
}

/// Select an actual assignment from an executable block; synthetic and
/// unreachable definitions have no reportable source statement.
fn live_dead_chain_statement<'a>(
    fu: &'a FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
    unreachable: &HashSet<tcl_binding::command_binding::cfg::BlockId>,
) -> Option<(
    tcl_binding::command_binding::cfg::BlockId,
    usize,
    &'a Statement,
)> {
    if has_running_use(fu, chain) || chain.definition.kind != DefKind::Statement {
        return None;
    }
    let block_id = fu.cfg.block_id(&chain.definition.block)?;
    if unreachable.contains(&block_id) {
        return None;
    }
    let block = fu.cfg.blocks.get(&block_id)?;
    let index = usize::try_from(chain.definition.statement_index).ok()?;
    let statement = block.statements.get(index)?;
    fu.cfg.statement_source_edit_span(block_id, index)?;
    Some((block_id, index, statement))
}

/// Place callbacks and unknown accesses retain a store even when SSA has no use.
fn dead_store_writes_observed(
    fu: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    writes: &[tcl_names::place::Place],
    contexts: &tcl_binding::variable_bindings::PointResolveContexts,
    registry: FactView<'_>,
) -> bool {
    writes.iter().any(|written| {
        written.dynamic
            || written.observed
            || written.kind == tcl_names::place::PlaceKind::Unknown
            || tcl_binding::place_bridge::write_observed_by_unknown_access(
                &fu.cfg, block, index, written, contexts, registry,
            )
    })
}

/// Text-based external-observation policies are separate from canonical SSA identity.
fn dead_store_name_observed(
    ctx: &PassContext<'_>,
    var: &str,
    module_traced: Option<&std::collections::BTreeSet<String>>,
    is_top_level: bool,
    writes: &[tcl_names::place::Place],
) -> bool {
    // The SSA name is decoded literal naming data, not a `$` reference.
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let base = tcl_syntax::naming::split_element_ref(var).map_or(var, |(root, _)| root);
    writes.iter().any(|written| {
        written.kind == tcl_names::place::PlaceKind::UpvarAlias
            || written.kind == tcl_names::place::PlaceKind::InstanceVar
            || (!is_top_level && written.ns != tcl_names::place::LOCAL_NS)
    }) || module_traced.is_some_and(|names| {
        tcl_binding::command_binding::trace_registrations::name_may_be_observed(
            names,
            base,
            false,
            tcl_binding::command_binding::trace_registrations::ObservationPolicy::Module,
        )
    }) || tcl_syntax::naming::is_absolute(var)
        || ctx.cross_event_vars.contains(var)
        || ctx.cross_event_vars.contains(base)
        // A callback runs at the global frame, so at the top level a name it
        // reads is this store's variable: `set x 5; after 0 {puts $x};
        // update; set x 6` prints 5 (#2308).
        || is_top_level
            && ctx.ir_module.is_some_and(|module| {
                module.deferred_writes.reads_any
                    || tcl_binding::command_binding::trace_registrations::name_may_be_observed(
                        &module.deferred_writes.reads,
                        base,
                        false,
                        tcl_binding::command_binding::trace_registrations::ObservationPolicy::Module,
                    )
            })
}

/// Whether the store `chain` defines is one the name-level SSA cannot call
/// dead: a synthetic may-def (base refresh / element fan) is no write the user
/// made; a scope alias is visible in other scopes (policy sets hold *base*
/// names, so an element symbol `a(k)` checks its base too); and a call to a
/// command the module cannot see may read the name the store leaves, as it may
/// read a `::`-qualified one.
pub(crate) fn store_is_seen_elsewhere(
    fu: &FunctionUnit,
    chain: &tcl_lowering::def_use::DefUseChain,
    scope_aliases: &HashSet<String>,
) -> bool {
    let (cell, version) = &chain.key;
    let Some(symbol) = fu.def_use.symbol(&fu.ssa, *cell) else {
        return true;
    };
    let var = fu.ssa.var_name(symbol);
    let var_base = tcl_syntax::naming::split_element_ref(var).map_or(var, |(root, _)| root);
    let Some(cell) = fu.ssa.cell_key(symbol) else {
        return true;
    };
    fu.ssa.is_synthetic_def(
        &chain.definition.block,
        chain.definition.statement_index,
        cell,
    ) || scope_aliases.contains(var)
        || scope_aliases.contains(var_base)
        || fu.ssa.is_observed_by_unseen_call(symbol, *version)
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
fn has_running_use(fu: &FunctionUnit, chain: &tcl_lowering::def_use::DefUseChain) -> bool {
    preserved_and_read(fu, chain)
        || chain.uses.iter().any(|site| {
            site.kind != tcl_lowering::def_use::UseKind::PhiIncoming
                || !over_a_closed_entry(fu, site)
        })
}

/// Whether a definition that left `chain`'s place as it was — a command that
/// raised before it reached the place, or whose outcome preserves it — is
/// read. Such a definition holds the store before it, though no use links
/// them: `lassign {x y z} a b c` raising at an array `b` leaves `c` as it was,
/// in a `try` body and in `[catch {…}]` alike, so `set c old` before it is
/// what a later read of `c` sees.
fn preserved_and_read(fu: &FunctionUnit, chain: &tcl_lowering::def_use::DefUseChain) -> bool {
    let Some(symbol) = fu.def_use.symbol(&fu.ssa, chain.key.0) else {
        return false;
    };
    fu.sccp.preserved.iter().any(|(&(var, version), &prior)| {
        var == symbol
            && prior == chain.key.1
            && fu
                .def_use
                .chain_for(chain.key.0, version)
                .is_some_and(|keeper| !keeper.is_dead())
    })
}

/// Whether the φ-incoming `site` arrives only over region entries the solver
/// left closed ([`has_running_use`]): every edge from its predecessor into a
/// block whose φ takes the value is the edge from the block before a body to
/// its handler, and none of them is executable.
fn over_a_closed_entry(fu: &FunctionUnit, site: &tcl_lowering::def_use::UseSite) -> bool {
    let (Some(pred), Some(symbol)) = (
        fu.cfg.block_id(&site.block),
        fu.def_use.symbol(&fu.ssa, site.variable),
    ) else {
        return false;
    };
    let targets: Vec<tcl_binding::command_binding::cfg::BlockId> = fu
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
    chain: &tcl_lowering::def_use::DefUseChain,
    is_top_level: bool,
    textually_referenced: &HashSet<String>,
) -> Option<(DiagCode, &'static str)> {
    let var = &chain.key.0;
    // A scalar-fact invalidation does not overwrite the executable cell.
    // Reads of its fresh version still observe the earlier store.
    if let Some(symbol) = fu.def_use.symbol(&fu.ssa, *var)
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
    if fu
        .def_use
        .symbol(&fu.ssa, *var)
        .is_some_and(|symbol| textually_referenced.contains(fu.ssa.var_name(symbol)))
    {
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
    is_top_level: bool,
    mut entries: Vec<DseEntry>,
) -> HashSet<(tcl_names::variable::VariableCellKey, u32)> {
    entries.sort_by_key(|e| e.span.start());
    let mut removed: HashSet<(tcl_names::variable::VariableCellKey, u32)> = HashSet::new();
    for e in entries {
        let Some(rewrite_span) = original_statement_rewrite_span(ctx, e.span) else {
            continue;
        };
        let rewrite_span = line_delete_span(ctx.source, rewrite_span);
        // Record O109 dead stores (not O126 unused vars) so tools can show
        // them from where Rust determines them. `run` collects these into
        // `ctx.dead_stores`.
        if e.code == DiagCode::O109 {
            ctx.dead_stores.push(DeadStore {
                function: fu.name.clone(),
                body_id: fu.body_id,
                is_top_level,
                block: e.block.clone(),
                statement_index: e.statement_index,
                variable: fu.ssa.cell_symbol(&e.key.0).map_or_else(
                    || e.key.0.compatibility_name(),
                    |symbol| fu.ssa.var_name(symbol).to_owned(),
                ),
                version: e.key.1,
            });
        }
        ctx.report(Optimisation::new(e.code, e.msg, rewrite_span, ""));
        removed.insert(e.key);
    }
    removed
}

/// Emit **O108** (transitively dead code) — the ADCE fixpoint.
pub(super) fn emit_adce(
    unit: &CompilationUnit,
    ctx: &mut PassContext<'_>,
    fu: &FunctionUnit,
    baseline: &HashSet<(tcl_names::variable::VariableCellKey, u32)>,
    purity: PurityCtx<'_>,
    top_level: bool,
    execution_namespace: Option<&tcl_binding::command_binding::ir::ExecutionNamespace>,
) {
    if dead_store_observation_unbounded(ctx, fu) {
        return;
    }
    let (consumer_stmt_keys, mut keep_forever) = build_adce_consumers(fu);
    let registry = purity.registry.unwrap_or_else(|| {
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .commands()
            .facts()
    });
    keep_forever.extend(observed_store_definitions(ctx, fu, top_level, registry));
    let stmt_to_defs = build_stmt_to_defs(fu);
    let raise_proof =
        RaiseProof::new(ctx, fu, execution_namespace, top_level).with_source_unit(unit);
    let removed = run_adce_fixpoint(
        fu,
        baseline,
        &consumer_stmt_keys,
        &keep_forever,
        &stmt_to_defs,
        EffectCtx {
            purity,
            source_tokens: None,
        },
        &raise_proof,
    );
    emit_adce_reports(ctx, fu, baseline, &removed);
}

/// A target observed outside the removable chain remains a store even after
/// its local consumers disappear. Reuse the ordinary dead-store place policy.
fn observed_store_definitions(
    ctx: &PassContext<'_>,
    fu: &FunctionUnit,
    top_level: bool,
    registry: FactView<'_>,
) -> HashSet<(tcl_names::variable::VariableCellKey, u32)> {
    let fallback_contexts;
    let contexts = if let Some(contexts) = &fu.ssa.point_contexts {
        contexts
    } else {
        fallback_contexts = tcl_binding::variable_bindings::build_point_resolve_contexts(
            &fu.cfg, &fu.name, registry,
        );
        &fallback_contexts
    };
    fu.def_use
        .chains
        .values()
        .filter_map(|chain| {
            if chain.definition.kind != DefKind::Statement {
                return None;
            }
            let block = fu.cfg.block_id(&chain.definition.block)?;
            let index = usize::try_from(chain.definition.statement_index).ok()?;
            let statement = fu.cfg.blocks.get(&block)?.statements.get(index)?;
            let writes = tcl_binding::place_bridge::def_places(
                statement,
                contexts.before_statement(block, index),
                registry,
            );
            let symbol = fu.def_use.symbol(&fu.ssa, chain.key.0)?;
            (dead_store_writes_observed(fu, block, index, &writes, contexts, registry)
                || dead_store_name_observed(
                    ctx,
                    fu.ssa.var_name(symbol),
                    ctx.ir_module.map(|module| &module.traced_variables),
                    top_level,
                    &writes,
                ))
            .then(|| fu.def_use.physical_value_key(&fu.ssa, chain.key))
            .flatten()
        })
        .collect()
}

type ConsumerMap = HashMap<(tcl_names::variable::VariableCellKey, u32), Vec<(String, usize)>>;

fn build_adce_consumers(
    fu: &FunctionUnit,
) -> (
    ConsumerMap,
    HashSet<(tcl_names::variable::VariableCellKey, u32)>,
) {
    use tcl_lowering::def_use::UseKind;
    let mut consumer_stmt_keys: ConsumerMap = HashMap::new();
    let mut keep_forever: HashSet<(tcl_names::variable::VariableCellKey, u32)> = HashSet::new();
    for chain in fu.def_use.chains.values() {
        if chain.definition.kind != DefKind::Statement {
            continue;
        }
        let Some(mut key) = fu.def_use.physical_value_key(&fu.ssa, chain.key) else {
            continue;
        };
        if let Some(symbol) = fu.ssa.cell_symbol(&key.0) {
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

type StmtDefsMap = HashMap<(String, usize), Vec<(tcl_names::variable::VariableCellKey, u32)>>;

fn build_stmt_to_defs(fu: &FunctionUnit) -> StmtDefsMap {
    let mut out: StmtDefsMap = HashMap::new();
    for chain in fu.def_use.chains.values() {
        if chain.definition.kind != DefKind::Statement {
            continue;
        }
        if let Ok(idx) = usize::try_from(chain.definition.statement_index)
            && let Some(key) = fu.def_use.physical_value_key(&fu.ssa, chain.key)
        {
            out.entry((chain.definition.block.clone(), idx))
                .or_default()
                .push(key);
        }
    }
    out
}

fn run_adce_fixpoint(
    fu: &FunctionUnit,
    baseline: &HashSet<(tcl_names::variable::VariableCellKey, u32)>,
    consumer_stmt_keys: &ConsumerMap,
    keep_forever: &HashSet<(tcl_names::variable::VariableCellKey, u32)>,
    stmt_to_defs: &StmtDefsMap,
    effect: EffectCtx<'_>,
    raise_proof: &RaiseProof<'_>,
) -> HashSet<(tcl_names::variable::VariableCellKey, u32)> {
    let unreachable = unreachable_blocks(&fu.cfg, &fu.sccp);
    let mut removed = baseline.clone();
    loop {
        let mut changed = false;
        for chain in fu.def_use.chains.values() {
            if chain.definition.kind != DefKind::Statement {
                continue;
            }
            let Some(physical_key) = fu.def_use.physical_value_key(&fu.ssa, chain.key) else {
                continue;
            };
            let key = &physical_key;
            if removed.contains(key) || keep_forever.contains(key) {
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
            let Some(stmt) = block.statements.get(idx) else {
                continue;
            };
            // O108 purity gate: a transitively-dead assignment can only be
            // removed when its RHS has no observable side effect — an
            // embedded `[cmd …]` that mutates state or escapes must keep the
            // statement live. This reuses the same `PurityCtx` /
            // `assignment_safe_to_delete` gate O109/DSE applies rather than
            // treating every assignment as pure.
            if !assignment_safe_to_delete_with_effect(
                stmt,
                EffectCtx {
                    source_tokens: fu.cfg.source_tokens_at(def_block, idx),
                    ..effect
                },
            ) || !raise_proof.permits_deletion(def_block, idx, stmt, key)
            {
                continue;
            }
            let empty: Vec<(String, usize)> = Vec::new();
            let consumers: &Vec<(String, usize)> = consumer_stmt_keys.get(key).unwrap_or(&empty);
            if consumers.is_empty() {
                continue;
            }
            let all_removed = consumers.iter().all(|pair: &(String, usize)| {
                stmt_to_defs.get(pair).is_some_and(
                    |defs: &Vec<(tcl_names::variable::VariableCellKey, u32)>| {
                        defs.iter()
                            .all(|d: &(tcl_names::variable::VariableCellKey, u32)| {
                                removed.contains(d)
                            })
                    },
                )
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
    baseline: &HashSet<(tcl_names::variable::VariableCellKey, u32)>,
    removed: &HashSet<(tcl_names::variable::VariableCellKey, u32)>,
) {
    let mut new_reports: Vec<tcl_lexer::Span> = Vec::new();
    for key in removed.difference(baseline) {
        if let Some(chain) = fu.def_use.chain_for_cell(&fu.ssa, &key.0, key.1) {
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            let Some(block) = fu.cfg.block_by_name(&chain.definition.block) else {
                continue;
            };
            if block.statements.get(idx).is_none() {
                continue;
            }
            // CFG statement span is relative to the unit's `base_offset`.
            if let Some(id) = fu.cfg.block_id(&chain.definition.block)
                && let Some(span) = fu.cfg.statement_source_edit_span(id, idx)
            {
                new_reports.push(fu.abs_span(span));
            }
        }
    }
    new_reports.sort_by_key(|s| s.start());
    for span in new_reports {
        let Some(rewrite_span) = original_statement_rewrite_span(ctx, span) else {
            continue;
        };
        ctx.report(Optimisation::new(
            DiagCode::O108,
            "Eliminate transitively dead code",
            rewrite_span,
            "",
        ));
    }
}

#[cfg(test)]
mod tests;
