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
use std::sync::Arc;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::compilation_unit::*;
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_registry::CommandRegistry;

fn assert_original_taint_owner_withdrawals(
    unit: &CompilationUnit,
    registry: &CommandRegistry,
    analysis: &InterproceduralAnalysis,
    body: tcl_compiler::command_binding::ir::ProcedureId,
    profile: &'static tcl_dialect::DialectProfile,
    source: &str,
) {
    let mut missing = unit.clone();
    missing.ir_module.facts.retained_source_bindings = None;
    assert!(
        missing
            .original_interproc_taints_for_body(Some(body), registry.facts(), analysis)
            .is_none()
    );
    let mut missing = unit.clone();
    missing.ir_module.source_metadata_input = None;
    assert!(
        missing
            .original_interproc_taints_for_body(Some(body), registry.facts(), analysis)
            .is_none()
    );
    let mut missing = unit.clone();
    missing.top_level.source_metadata_input = None;
    assert!(
        missing
            .original_interproc_taints_for_body(None, registry.facts(), analysis)
            .is_none()
    );
    let mut changed = unit.clone();
    changed.ir_module.source = tcl_lexer::SourceImage::document(&format!("{source}; puts CHANGED"));
    assert!(
        changed
            .original_interproc_taints_for_body(Some(body), registry.facts(), analysis)
            .is_none()
    );
    let mut foreign_registry = registry.project_for_profile(profile);
    let mut extra = registry.get("puts").unwrap().clone();
    extra.name = "taint_source_owner_control";
    foreign_registry.insert(extra);
    assert!(
        unit.original_interproc_taints_for_body(Some(body), foreign_registry.facts(), analysis)
            .is_none()
    );
    let mut missing_analysis = analysis.clone();
    missing_analysis.global_instance_class_owner = None;
    assert!(
        unit.original_interproc_taints_for_body(Some(body), registry.facts(), &missing_analysis)
            .is_none()
    );
}

#[test]
fn original_module_taint_replay_preserves_receivers_and_refuses_foreign_owners() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tk").default_context_registry();
    let registry = context.commands();
    let profile = tcl_registry::model::ingress::resolve_environment("tk").unit_profile();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&context),
        config,
    );
    let source = "entry .e; proc danger {} {set value [.e get]; exec $value}";
    let build = |source| {
        CompilationUnit::build_with_analysis_input(
            source,
            UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        )
    };
    let unit = build(source);
    let body = *unit
        .ir_module
        .original_source_procedure_bodies()
        .next()
        .unwrap()
        .0;
    let direct = unit
        .clone()
        .with_interprocedural(registry.facts(), Some(profile));
    let analysis = direct.interproc.as_ref().unwrap();
    assert!(analysis.global_instance_classes[&body].contains_key(".e"));
    let expected = direct.function_for_body(Some(body)).unwrap();
    assert!(expected.taints.values().any(|taint| taint.is_tainted()));
    assert_eq!(
        unit.original_interproc_taints_for_body(Some(body), registry.facts(), analysis),
        Some(expected.taints.as_ref().clone()),
    );
    let mut observed = 0;
    let memoised = unit.clone().with_interprocedural_memoized(
        registry.facts(),
        Some(profile),
        &mut |actual_body, _, _| {
            assert_eq!(actual_body, body);
            observed += 1;
            None
        },
    );
    assert_eq!(observed, 1);
    assert_eq!(memoised.top_level.taints, direct.top_level.taints);
    assert_eq!(
        memoised.function_for_body(Some(body)).unwrap().taints,
        expected.taints
    );

    let other = build("entry .other; proc danger {} {set value [.other get]; exec $value}");
    let foreign_body = *other
        .ir_module
        .original_source_procedure_bodies()
        .next()
        .unwrap()
        .0;
    assert!(
        unit.original_interproc_taints_for_body(Some(foreign_body), registry.facts(), analysis)
            .is_none()
    );
    let other = other.with_interprocedural(registry.facts(), Some(profile));
    assert!(
        unit.original_interproc_taints_for_body(
            Some(body),
            registry.facts(),
            other.interproc.as_ref().unwrap()
        )
        .is_none()
    );
    assert_original_taint_owner_withdrawals(&unit, registry, analysis, body, profile, source);
}
