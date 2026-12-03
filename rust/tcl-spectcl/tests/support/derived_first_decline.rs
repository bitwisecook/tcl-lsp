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

//! OFF-TREE public observations for the unchanged original `pack_source` fixtures.
//! Call once after `build_for_dialect` and before `clear_host` in `proved_under`.
//! No evaluator invocation, fallback, new source analysis, or authority grant.

use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::registry_invocation::{
    InvocationMetadataContext, normal_transfer_invocation_with_metadata_context,
    resolved_tokens_invocation_with_metadata_context,
};

pub(super) fn report(
    dialect: &str,
    call: &str,
    registry: &tcl_registry::CommandRegistry,
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
) {
    let input = unit.ir_module.source_metadata_input.as_ref();
    let metadata =
        input.and_then(|input| InvocationMetadataContext::for_analysis_input(registry, input));
    report_inventory(unit);
    let original_count = unit
        .ir_module
        .procedures
        .iter()
        .chain(unit.ir_module.body_lowerings())
        .filter(|(id, body)| {
            body.qualified_name == "::p"
                && unit
                    .original_procedure_for_body(**id)
                    .is_some_and(|original| std::ptr::eq(original, *body))
        })
        .count();
    eprintln!(
        "N17G2 dialect={dialect} call={call:?} original-p-count={original_count} retained-input={} exact-metadata={} host={}",
        input.is_some(),
        metadata.is_some(),
        tcl_registry::pack_hooks::has_host()
    );
    for (id, body) in unit
        .ir_module
        .procedures
        .iter()
        .chain(unit.ir_module.body_lowerings())
    {
        if body.qualified_name != "::p"
            || !unit
                .original_procedure_for_body(*id)
                .is_some_and(|original| std::ptr::eq(original, body))
        {
            continue;
        }
        let function = unit.function_for_body(Some(*id));
        eprintln!(
            "N17G2 owner-id={} analysis={} body-id-rejoin={}",
            unit.ir_module.procedure_ids.owns(*id),
            function.is_some(),
            function.is_some_and(|function| function.body_id == Some(*id))
        );
        if let Some(function) = function {
            report_ssa(function);
            report_held_barriers(unit, function);
            if let Some(symbol) = function.ssa.var_symbol("known") {
                let mut versions: Vec<_> = function
                    .sccp
                    .values
                    .iter()
                    .filter(|((actual, _), _)| *actual == symbol)
                    .map(|((_, version), value)| (*version, value))
                    .collect();
                versions.sort_by_key(|(version, _)| *version);
                eprintln!(
                    "N17G2 known-all-versions={versions:?} sccp-route-count={}",
                    function.sccp.explanations.len()
                );
            } else {
                eprintln!("N17G2 known-symbol=absent");
            }
        }
        for statement in &body.body.statements {
            report_statement(registry, input, metadata, statement);
        }
    }
}

fn report_inventory(unit: &tcl_compiler::compilation_unit::CompilationUnit) {
    let named_count = unit.ir_module.procedures.len();
    let lowered_count = unit.ir_module.body_lowerings().count();
    eprintln!(
        "N17G3 inventory named={named_count} lowerings={lowered_count} analysed_named={} analysed_body={} carried_installed={} top_statements={}",
        unit.procedures.len(),
        unit.body_units.len(),
        unit.carried_installed_lowerings.len(),
        unit.ir_module.top_level.statements.len(),
    );
    for (store, id, body) in unit
        .ir_module
        .procedures
        .iter()
        .map(|(id, body)| ("named", id, body))
        .chain(
            unit.ir_module
                .body_lowerings()
                .map(|(id, body)| ("lowering", id, body)),
        )
    {
        let original = unit.original_procedure_for_body(*id);
        let function = if store == "named" {
            unit.procedures.get(id)
        } else {
            unit.body_lowering_function(*id)
        };
        eprintln!(
            "N17G3 body store={store} id={id:?} owned={} kind={:?} label={:?} span={:?} original={} original_same_body={} analysis={} body_id_rejoin={}",
            unit.ir_module.procedure_ids.owns(*id),
            body.body_kind,
            body.qualified_name,
            body.span,
            original.is_some(),
            original.is_some_and(|original| std::ptr::eq(original, body)),
            function.is_some(),
            function.is_some_and(|function| function.body_id == Some(*id)),
        );
    }
}

fn report_statement(
    registry: &tcl_registry::CommandRegistry,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    metadata: Option<InvocationMetadataContext<'_>>,
    statement: &Statement,
) {
    let category = match statement {
        Statement::AssignValue { .. } => "AssignValue",
        Statement::AssignConst { .. } => "AssignConst",
        Statement::AssignExpr { .. } => "AssignExpr",
        Statement::Call { .. } => "Call",
        Statement::NativeCall { .. } => "NativeCall",
        Statement::Barrier { .. } => "Barrier",
        _ => "other",
    };
    eprintln!(
        "N17G2 actual-parent category={category} span={:?}",
        statement.span()
    );
    report_parent_call(statement);
    let Some(tokens) = statement.tokens() else {
        eprintln!("N17G2 first-public-decline=parent-retained-tokens");
        return;
    };
    // Missing actual metadata stops production before any catalogue query.
    let strict = metadata.and_then(|metadata| {
        resolved_tokens_invocation_with_metadata_context(registry, Some(metadata), tokens)
    });
    let normal = metadata.and_then(|metadata| {
        normal_transfer_invocation_with_metadata_context(registry, Some(metadata), tokens)
    });
    let stored = tokens.source_binding.as_ref().and_then(|binding| {
        normal
            .as_ref()?
            .stored_value_operand(&binding.variable_context, registry)
    });
    let selected_site = stored
        .and_then(|(_, word)| word.sole_command_substitution())
        .map(|(_, site)| site);
    let first = if metadata.is_none() {
        "exact-source-metadata"
    } else if normal.is_none() {
        "parent-normal-transfer"
    } else if stored.is_none() {
        "parent-unobserved-bounded-store"
    } else if selected_site.is_none() {
        "stored-original-sole-substitution"
    } else {
        "child-complete-inventory-and-retained-fold-private-unobserved"
    };
    eprintln!(
        "N17G2 first-public-decline={first} strict={} normal={} stored={} selected-site={:?} synthetic={:?}",
        strict.is_some(),
        normal.is_some(),
        stored.is_some(),
        selected_site.map(|site| site.span),
        tokens.synthetic
    );
    if let Some(binding) = tokens.source_binding.as_ref() {
        let places = normal
            .as_ref()
            .map(|normal| normal.mutation_places(&binding.variable_context, registry));
        let bounded: Option<Vec<_>> = places.as_ref().map(|places| {
            places
                .iter()
                .map(|place| {
                    (
                        place.observed,
                        place.dynamic,
                        place.kind == tcl_names::place::PlaceKind::Unknown,
                    )
                })
                .collect()
        });
        eprintln!(
            "N17G2 parent admission={:?} structured={} execution={} handler={} args-normal={} invocation-normal={} known-normal-result={} execution-unknown={} execution-maybe-absent={} binding-phase={:?} stored-argument={:?} places-observed-dynamic-unknown={bounded:?}",
            binding.native_compilation_admission_selection(),
            binding.original_structured_compilation(tokens).is_some(),
            binding.proved_execution_target().is_some(),
            binding.proved_handler_target().is_some(),
            binding.original_arguments_complete_normally(tokens),
            binding.original_invocation_completes_normally(tokens),
            binding.original_normal_result(tokens).is_some(),
            binding.execution_is_unknown(),
            binding.execution_may_be_absent(),
            normal.as_ref().map(
                tcl_compiler::registry_invocation::NormalTransferInvocation::variable_binding_phase
            ),
            normal.as_ref().and_then(
                tcl_compiler::registry_invocation::NormalTransferInvocation::stored_value_argument
            )
        );
    }
    let Some(input) = input else {
        return;
    };
    report_children(registry, input, metadata, tokens);
}

fn report_children(
    registry: &tcl_registry::CommandRegistry,
    input: &tcl_model::input::ResolvedAnalysisInput,
    metadata: Option<InvocationMetadataContext<'_>>,
    tokens: &tcl_compiler::command_binding::ir::CommandTokens,
) {
    // Written word is only a candidate when parent-store proof declined.
    let written_candidate = tokens
        .words()
        .get(2)
        .and_then(|word| word.sole_command_substitution())
        .map(|(_, site)| site);
    let calls = tcl_compiler::word_subst::lifted_calls(Some(tokens), input.lexer_config().nested());
    eprintln!(
        "N17G2 public-child-candidates={} completeness=UNOBSERVABLE written-candidate={:?}",
        calls.len(),
        written_candidate.map(|site| site.span)
    );
    for child in calls {
        let matches_written = written_candidate.is_some_and(|site| site.span == child.span);
        let Some(child_tokens) = child.tokens.as_ref() else {
            continue;
        };
        let Some(binding) = child_tokens.source_binding.as_ref() else {
            continue;
        };
        let child_normal = metadata.and_then(|metadata| {
            normal_transfer_invocation_with_metadata_context(registry, Some(metadata), child_tokens)
        });
        eprintln!(
            "N17G2 child candidate-span={:?} matches-written-span={} admission={:?} structured={} execution-registry={} handler-registry={} normal={} args-normal={} invocation-normal={} known-normal-result={} execution-unknown={} realm={:?}",
            child.span,
            matches_written,
            binding.native_compilation_admission_selection(),
            binding
                .original_structured_compilation(child_tokens)
                .is_some(),
            binding
                .proved_execution_target()
                .is_some_and(|target| target.registry_backed),
            binding
                .proved_handler_target()
                .is_some_and(|target| target.registry_backed),
            child_normal.is_some(),
            binding.original_arguments_complete_normally(child_tokens),
            binding.original_invocation_completes_normally(child_tokens),
            binding.original_normal_result(child_tokens).is_some(),
            binding.execution_is_unknown(),
            binding.invocation_realm()
        );
    }
}

fn report_ssa(function: &tcl_compiler::compilation_unit::FunctionUnit) {
    use tcl_compiler::command_binding::ir::Statement;
    if std::env::var("TCL_LSP_TRACE_N17_FOLD").as_deref() != Ok("first-gate-v1") {
        return;
    }
    for (block, body) in &function.ssa.blocks {
        for (index, statement) in body.statements.iter().enumerate() {
            let (category, head, synthetic) = match &statement.statement {
                Statement::Call {
                    command, tokens, ..
                } => (
                    "Call",
                    command.as_str(),
                    tokens.as_ref().map(|tokens| &tokens.synthetic),
                ),
                Statement::Barrier { .. } => ("Barrier", "", None),
                Statement::UpFrame { .. } => ("UpFrame", "", None),
                Statement::AssignValue { .. } => ("AssignValue", "", None),
                Statement::AssignConst { .. } => ("AssignConst", "", None),
                Statement::AssignExpr { .. } => ("AssignExpr", "", None),
                _ => ("other", "", None),
            };
            eprintln!(
                "N17G2 ssa block={block:?} index={index} category={category} head={head:?} synthetic={synthetic:?} span={:?} defs={:?} uses={:?} may-defs={:?}",
                statement.statement.span(),
                statement.defs,
                statement.uses,
                statement.may_defs
            );
        }
    }
}

fn report_parent_call(statement: &tcl_compiler::command_binding::ir::Statement) {
    if std::env::var("TCL_LSP_TRACE_N17_FOLD").as_deref() != Ok("first-gate-v1") {
        return;
    }
    let tcl_compiler::command_binding::ir::Statement::Call { defs, reads, .. } = statement else {
        return;
    };
    eprintln!("N17G2 parent-call defs={defs:?} reads={reads:?}");
}

fn report_held_barriers(
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
    function: &tcl_compiler::compilation_unit::FunctionUnit,
) {
    if std::env::var("TCL_LSP_TRACE_N17_FOLD").as_deref() != Ok("first-gate-v1") {
        return;
    }
    let module = &unit.ir_module;
    eprintln!(
        "N17G2 held-barriers body={:?} entry={:?} dynamic={:?} caller-frame={:?} module-dynamic-variable-trace={} deferred-any={} retained-module-input={} module-native-input={:?}",
        function.body_id,
        function.cfg.entry,
        function.dynamic_names,
        function.cfg.caller_frame_barrier,
        module.has_dynamic_variable_trace,
        module.deferred_writes.any,
        module.source_metadata_input.is_some(),
        module.source_metadata_input.as_ref().map(|input| {
            tcl_native_model::InvocationDialect::of_profile(input.unit_profile())
                .native_name_protocol()
                .is_some()
        }),
    );
    let Some(statement) = function
        .ssa
        .blocks
        .get(&function.cfg.entry)
        .and_then(|block| block.statements.first())
    else {
        return;
    };
    for symbol in statement.defs.keys() {
        let name = function.ssa.var_name(*symbol);
        eprintln!(
            "N17G2 held-first-def symbol={symbol:?} name={name:?} qualified={} source-only={} physical-key={} module-traced={} module-deferred={}",
            name.starts_with("::"),
            function.ssa.source_variable_symbol(*symbol).is_some(),
            function.ssa.cell_key(*symbol).is_some(),
            module.traced_variables.contains(name),
            module.deferred_writes.names.contains(name),
        );
    }
}
