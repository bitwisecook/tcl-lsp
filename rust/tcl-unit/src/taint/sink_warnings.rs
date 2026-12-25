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

//! Sink warnings for one function: classification, the per-statement and branch-condition emitters and the sink-specific checks.

use super::withdrawn_writes::withdrawn_world_writes;
use super::{
    BlockId, CfgFunction, CommandHeadContext, HashMap, HashSet, SinkWarningContext, Span,
    SsaFunction, TaintCtx, TaintLattice, TaintReplayAnalysis, TaintReplaySourceSnapshot,
    TaintSourceContext, TaintWarning, TaintWarningReport, UnavailableTaintReplay,
    UnavailableTaintReplayReason, ValueKey, cfg_order,
};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_registry::facts::FactView;

mod branch_conditions;
mod classification;
mod command_heads;
mod double_encode;
mod isolated_scripts;
mod numeric_coercion;
mod option_injection;
mod pattern_operands;
mod sink_emission;
mod sink_wrappers;
mod source_reads;
mod statement_warnings;
mod validators;
mod withdrawn_replay;

pub(super) use branch_conditions::emit_branch_condition_warnings;
pub(super) use command_heads::static_word_expr_value;
#[cfg(test)]
pub(super) use isolated_scripts::global_heads_name_one_command;
#[cfg(test)]
pub(super) use numeric_coercion::collect_coercion_operands;
pub(super) use option_injection::arg_index_span;
#[cfg(test)]
pub(super) use sink_emission::sink_colour_mitigated;
pub(super) use source_reads::{SourceWarningMetadata, original_scalar_reference_name};
pub(super) use statement_warnings::emit_statement_warnings;

/// Source shadowing from a body retained by this actual compilation unit.
/// Unknown namespace, publication or issuer ownership refuses the projection.
#[must_use]
pub fn shadowed_builtin_names_for_module_function(
    function: &crate::compilation_unit::FunctionUnit,
    unit: &crate::compilation_unit::CompilationUnit,
    registry: FactView<'_>,
) -> Option<HashSet<String>> {
    use tcl_names::namespace::SourceNamespaceKey;
    fn path(context: &SourceNamespaceKey) -> Option<tcl_core_types::ByteNamespacePath> {
        context.exact_native_path().cloned().or_else(|| {
            let authored = context.advisory_key()?;
            Some(tcl_core_types::ByteNamespacePath::from_segments(
                tcl_syntax::naming::key_segments(&authored),
            ))
        })
    }
    if !unit
        .all_body_function_units()
        .any(|owned| std::ptr::eq(owned, function))
    {
        return None;
    }
    let module = &unit.ir_module;
    let namespace = if let Some(id) = function.body_id {
        module.procedure_ids.owns(id).then_some(())?;
        if let Some(procedure) = module
            .procedures
            .get(&id)
            .or_else(|| module.body_lowering(&id))
        {
            path(procedure.body.namespace_context.as_deref()?)?
        } else {
            let method = module.methods.get(&id)?;
            match &method.execution_namespace {
                tcl_binding::command_binding::ir::ExecutionNamespace::SourceContext(context) => {
                    path(context)?
                }
                tcl_binding::command_binding::ir::ExecutionNamespace::Exact(context) => {
                    path(&SourceNamespaceKey::authored(context))?
                }
                tcl_binding::command_binding::ir::ExecutionNamespace::RuntimeSelected => {
                    return None;
                }
            }
        }
    } else {
        std::ptr::eq(function, std::ptr::from_ref(&unit.top_level)).then_some(())?;
        if let Some(context) = module.top_level_namespace_context.as_ref() {
            path(context)?
        } else if module.source_entry().metadata_context.is_standalone() {
            tcl_core_types::ByteNamespacePath::root()
        } else {
            return None;
        }
    };
    let mut shadowed = HashSet::new();
    for (id, procedure) in &module.procedures {
        module.procedure_ids.owns(*id).then_some(())?;
        // An event handler, a lambda and a namespace script are bodies with
        // no command slot, so they shadow nothing.
        if matches!(
            procedure.body_kind,
            tcl_binding::command_binding::ir::ProcedureBodyKind::Event
                | tcl_binding::command_binding::ir::ProcedureBodyKind::Lambda
                | tcl_binding::command_binding::ir::ProcedureBodyKind::NamespaceScript
        ) {
            continue;
        }
        let slot = procedure.publication.as_ref()?.slot();
        if slot.namespace == namespace || slot.namespace.is_root() {
            let tail = slot.simple.try_utf8().ok()?;
            if registry
                .get_for_surface(tail, registry.own_surface_query())
                .is_some()
            {
                shadowed.insert(tail.to_owned());
            }
        }
    }
    Some(shadowed)
}

/// Emit taint sink warnings (`T100` family) for one function.
///
/// For each SSA use of a tainted variable in a sink statement, emits
/// one `TaintWarning`. Iterates blocks in `cfg_order` for deterministic
/// diagnostic ordering (matching the other shimmer/taint passes).
///
/// This is the per-function sink scan; the whole-unit `dataflow` / `diag`
/// aggregation calls it over the top level and every procedure unit. The
/// other warning kinds (setter-constraint / uri-split / path-concat /
/// destructive-file) are not emitted here yet.
///
/// `shadowed_builtins` (see [`shadowed_builtin_names_for_module_function`]) lists the bare
/// command names that resolve to a user proc rather than the registry
/// builtin from this function's namespace — those are skipped by the
/// registry-driven sink/source/pattern checks below.
#[must_use]
pub fn find_taint_warnings<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    shadowed_builtins: &HashSet<String, H>,
) -> Vec<TaintWarning> {
    taint_warning_report_impl(
        cfg,
        ssa,
        taints,
        executable_blocks,
        &SinkWarningContext {
            registry,
            dialect,
            source: TaintSourceContext::standalone(registry, dialect),
            shadowed_builtins,
            original_module: None,
            unavailable_replays: None,
            withdrawn_writes: None,
        },
        None,
    )
    .warnings
}

/// Emit taint sink warnings for one complete compiler function unit.
///
/// Unlike [`find_taint_warnings`], this form can settle a whole-word variable
/// command head (`$command`) from its phase-correct reaching constant
/// definitions. Metadata uses the function's retained input; the scalar dialect
/// parameter does not restore missing availability. The value-provenance walk is shared with constant-dispatch
/// navigation and remains conservative across traces, frame aliases, dynamic
/// writes, and unprovable joins.
#[must_use]
pub fn find_taint_warnings_for_function<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    fu: &crate::compilation_unit::FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    _dialect: Option<&'static tcl_dialect::DialectProfile>,
    shadowed_builtins: &HashSet<String, H>,
    module_traces: tcl_analysis::trace_facts::ModuleTraceFacts<'_>,
) -> Vec<TaintWarning> {
    find_taint_warnings_for_function_with_identities(
        fu,
        taints,
        executable_blocks,
        registry,
        TaintSourceContext::for_function(registry, fu),
        shadowed_builtins,
        module_traces,
        tcl_binding::realm::CommandBindingRealm::none(),
    )
}

/// Emit conditional sink warnings from a function in its original module.
/// The shared module/function owner validates availability, source profiles
/// and each retained lexer configuration. Missing agreement stays unavailable.
#[must_use]
pub fn find_taint_warnings_for_module_function<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    fu: &crate::compilation_unit::FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    module: &tcl_binding::command_binding::ir::Module,
    shadowed_builtins: &HashSet<String, H>,
    module_traces: tcl_analysis::trace_facts::ModuleTraceFacts<'_>,
) -> Vec<TaintWarning> {
    find_taint_warnings_for_function_with_identities(
        fu,
        taints,
        executable_blocks,
        registry,
        TaintSourceContext::for_module_function(registry, module, fu),
        shadowed_builtins,
        module_traces,
        tcl_binding::realm::CommandBindingRealm::none(),
    )
}

/// Retain original Module correspondence and command-head replay availability.
/// Stored callbacks are included by the whole-unit report. `solved` is the
/// interprocedural solve the taints came from, whose return summaries judge an
/// inline procedure call in a sink operand.
#[must_use]
pub fn taint_warning_report_for_module_function<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    fu: &crate::compilation_unit::FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    (module, solved): (
        &tcl_binding::command_binding::ir::Module,
        Option<&crate::taint_interproc::InterprocTaintResult>,
    ),
    shadowed_builtins: &HashSet<String, H>,
    module_traces: tcl_analysis::trace_facts::ModuleTraceFacts<'_>,
) -> TaintWarningReport {
    taint_warning_report_for_function_with_identities(
        fu,
        taints,
        executable_blocks,
        registry,
        TaintSourceContext::for_module_function(registry, module, fu)
            .with_procedure_summaries(solved.map(|solved| &solved.summaries)),
        shadowed_builtins,
        (
            module_traces,
            tcl_binding::realm::CommandBindingRealm::none(),
            Some(module),
        ),
    )
}

#[allow(clippy::too_many_arguments)]
fn find_taint_warnings_for_function_with_identities<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    fu: &crate::compilation_unit::FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    shadowed_builtins: &HashSet<String, H>,
    module_traces: tcl_analysis::trace_facts::ModuleTraceFacts<'_>,
    identities: &tcl_binding::realm::CommandBindingRealm,
) -> Vec<TaintWarning> {
    taint_warning_report_for_function_with_identities(
        fu,
        taints,
        executable_blocks,
        registry,
        source,
        shadowed_builtins,
        (module_traces, identities, None),
    )
    .warnings
}

pub(super) fn taint_warning_report_for_function_with_identities<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    fu: &crate::compilation_unit::FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    shadowed_builtins: &HashSet<String, H>,
    (module_traces, identities, original_module): (
        tcl_analysis::trace_facts::ModuleTraceFacts<'_>,
        &tcl_binding::realm::CommandBindingRealm,
        Option<&tcl_binding::command_binding::ir::Module>,
    ),
) -> TaintWarningReport {
    taint_warning_report_impl(
        &fu.cfg,
        &fu.ssa,
        taints,
        executable_blocks,
        &SinkWarningContext {
            registry,
            dialect: source.dialect,
            source,
            shadowed_builtins,
            original_module,
            unavailable_replays: None,
            withdrawn_writes: None,
        },
        Some(CommandHeadContext {
            fu,
            module_traces,
            identities,
        }),
    )
}

impl<H> SinkWarningContext<'_, H> {
    /// The document's lexer grammar, read off the resolved profile — the
    /// expression AST's `Raw` fallback text is re-lexed under it.
    pub(super) fn grammar(&self) -> tcl_dialect::LexerGrammar {
        self.source.config.grammar_over(
            self.dialect
                .map_or_else(tcl_dialect::LexerGrammar::default, |profile| {
                    profile.grammar
                }),
        )
    }
    fn unavailable_replay(
        &self,
        span: Span,
        reason: UnavailableTaintReplayReason,
        command_head: Option<CommandHeadContext<'_>>,
    ) {
        let Some(out) = self.unavailable_replays else {
            return;
        };
        let span = command_head.map_or(span, |owner| owner.fu.abs_span(span));
        let residual = UnavailableTaintReplay {
            span,
            reason,
            source: self
                .original_module
                .map(TaintReplaySourceSnapshot::for_module),
        };
        let mut out = out.borrow_mut();
        if !out.contains(&residual) {
            out.push(residual);
        }
    }
}

fn taint_warning_report_impl<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    context: &SinkWarningContext<'_, H>,
    command_head_ctx: Option<CommandHeadContext<'_>>,
) -> TaintWarningReport {
    let unavailable_replays = std::cell::RefCell::new(Vec::new());
    let withdrawn_writes = withdrawn_world_writes(
        cfg,
        ssa,
        taints,
        TaintCtx {
            registry: context.registry,
            ssa,
            interproc: None,
            known_procs: None,
            dialect: context.dialect,
            source: context.source,
            taint_summaries: None,
            instance_classes: None,
            source_position: None,
            source_tokens: None,
            word_offset: None,
            source_word: None,
        },
    );
    let context = &SinkWarningContext {
        registry: context.registry,
        source: context.source,
        dialect: context.dialect,
        shadowed_builtins: context.shadowed_builtins,
        original_module: context.original_module,
        unavailable_replays: Some(&unavailable_replays),
        withdrawn_writes: withdrawn_writes.as_ref(),
    };
    let mut warnings: Vec<TaintWarning> = Vec::new();
    let guards =
        validators::ValidatorGuards::new(cfg, ssa, context.registry, context.source.config);
    let rebound = names_written_as_arguments(ssa);

    for bn in cfg_order(cfg) {
        if !executable_blocks.contains(&bn) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&bn) else {
            continue;
        };

        for (index, ssa_stmt) in ssa_block.statements.iter().enumerate() {
            let from = warnings.len();
            emit_statement_warnings(
                ssa_stmt,
                taints,
                &mut warnings,
                tcl_lowering::ssa::SsaSourceView::at_statement(ssa, bn, index),
                context,
                command_head_ctx,
            );
            retain_unrebound_advice(&ssa_stmt.statement, &rebound, &mut warnings, from);
            guards.retain_unvalidated(
                bn,
                &ssa_stmt.uses,
                context.shadowed_builtins,
                &mut warnings,
                from,
            );
        }
        let branch_ctx = BranchTaintCtx {
            ssa_block,
            ssa,
            taints,
            registry: context.registry,
            dialect: context.dialect,
            source: context.source,
        };
        emit_branch_condition_warnings(cfg, bn, &branch_ctx, &mut warnings);
    }
    withdrawn_replay::emit_withdrawn_script_warnings(
        &withdrawn_replay::ReplayedFunction {
            cfg,
            ssa,
            guards: &guards,
            rebound: &rebound,
        },
        taints,
        executable_blocks,
        context,
        command_head_ctx,
        &mut warnings,
    );

    let metadata_available =
        context.source.allows_nominal_metadata() || context.source.metadata.is_some();
    let unavailable = unavailable_replays.into_inner();
    let replays = if metadata_available {
        TaintReplayAnalysis::Analysed { unavailable }
    } else {
        TaintReplayAnalysis::Unavailable { unavailable }
    };
    TaintWarningReport { warnings, replays }
}

/// Every word a statement of this function passes as an argument. A
/// withdrawn-world head named here may have been rebound (`rename p puts`,
/// `interp alias {} puts {} p`), so it is no advice.
fn names_written_as_arguments(ssa: &SsaFunction) -> HashSet<String> {
    ssa.blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(|statement| statement.statement.tokens())
        .flat_map(|tokens| tokens.argv_texts.iter().skip(1))
        .map(|word| tcl_syntax::naming::without_leading_colons(word).to_owned())
        .collect()
}

/// The statement's withdrawn-world head, when the function may have rebound it.
fn rebound_head<'a>(
    statement: &'a tcl_binding::command_binding::ir::Statement,
    rebound: &HashSet<String>,
) -> Option<&'a str> {
    statement
        .tokens()
        .and_then(|tokens| tokens.source_binding())
        .filter(|binding| binding.unknown)
        .and_then(|binding| binding.withdrawn_world_head.as_deref())
        .map(tcl_syntax::naming::without_leading_colons)
        .filter(|head| rebound.contains(*head))
}

/// Drop the warnings a statement's withdrawn-world advice raised when the
/// function may have rebound that head.
fn retain_unrebound_advice(
    statement: &tcl_binding::command_binding::ir::Statement,
    rebound: &HashSet<String>,
    warnings: &mut Vec<TaintWarning>,
    from: usize,
) {
    let Some(head) = rebound_head(statement, rebound) else {
        return;
    };
    let mut index = from;
    while index < warnings.len() {
        if warnings[index].sink_command == head {
            warnings.remove(index);
        } else {
            index += 1;
        }
    }
}

/// Per-block context for the branch-condition taint scan, bundled so
/// [`emit_branch_condition_warnings`] / [`emit_branch_condition_nested_command_warnings`]
/// stay under the 7-argument clippy limit — mirrors [`TaintScan`] /
/// [`SinkCall`] elsewhere in this module.
pub(super) struct BranchTaintCtx<'a, S> {
    pub(super) source: TaintSourceContext<'a>,
    /// The condition's own block — `exit_versions` gives the SSA version of
    /// each condition variable reaching the terminator.
    ssa_block: &'a tcl_lowering::ssa::SsaBlock,
    pub(super) ssa: &'a SsaFunction,
    pub(super) taints: &'a HashMap<ValueKey, TaintLattice, S>,
    pub(super) registry: FactView<'a>,
    pub(super) dialect: Option<&'static tcl_dialect::DialectProfile>,
}
