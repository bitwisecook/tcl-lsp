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
use tcl_compiler::command_binding::*;
//
//
//
//
use tcl_compiler::command_binding::compiler_inventory::SourceRuntimeReachability;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

fn inspect_native_root_model(
    source: &str,
    inspect: impl FnOnce(&SourceCommandBindings, &tcl_registry::CommandRegistry),
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let profile = registry.profile().unwrap();
    let (_owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    inspect(&bindings, registry);
}

#[test]
fn completed_command_values_preserve_short_circuit_mutation_order() {
    crate::install_surfaces();
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tcl-compiler/tests/data/w210-short-circuit.json"
    ))
    .unwrap();
    for case in fixtures["mutations"].as_array().unwrap() {
        let Some(expected) = case["expected_model_rhs_dispatch"].as_bool() else {
            continue;
        };
        let source = case["source"].as_str().unwrap();
        let rhs = u32::try_from(source.find("[set x 9]").unwrap() + 1).unwrap();
        inspect_native_root_model(source, |bindings, _| {
            assert_eq!(
                bindings.has_site(rhs),
                expected,
                "{}: original model RHS dispatch at {rhs}",
                case["id"]
            );
        });
    }
}

fn original(
    source: &str,
    command: &str,
    offset: usize,
) -> (
    SourceCommandBindings,
    tcl_compiler::command_binding::ir::CommandTokens,
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let profile = registry.profile().unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let source_part = command;
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(
        source_part,
        u32::try_from(offset).unwrap(),
        config,
    );
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segments[0],
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens)
}

#[test]
fn completed_source_values_keep_expression_and_admission_owners() {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
    crate::install_surfaces();

    let cases = [
        ("set x 7; if {[set x 0] && [set x 9]} {}; set x", "0"),
        ("set x 7; if {![set x 0] || [set x 9]} {}; set x", "0"),
        ("expr {[set x 1] && [set x 9]}", "1"),
        ("expr {[set x 0] || [set x 9]}", "1"),
        ("expr {![set x 0] || [set x 9]}", "1"),
        ("expr {!![set x 0] && [set x 9]}", "0"),
    ];
    for (source, expected) in cases {
        for dialect in ["tcl8.4", "tcl9.0"] {
            let mut analyser = Analyser::new();
            let _ = analyser.analyse(source, dialect);
            let input = analyser.resolved_analysis_input();
            let settings = analyser.source_compilation_settings();
            let registry = input.borrowed_context_registry().commands();
            let unit = CompilationUnit::build_with_analysis_input_and_source_settings(
                source,
                UnitBuildOptions {
                    registry: registry.facts(),
                    defer_top_level: false,
                    config: input.lexer_config(),
                    dialect: Some(input.unit_profile()),
                    external_call_sites: None,
                    declared_commands: None,
                },
                None,
                &input,
                &settings,
            );
            let body = &unit.ir_module.top_level;
            let tokens = body
                .retained_source_tokens_for_statement(body.statements.last().unwrap())
                .unwrap();
            let binding = tokens.source_binding().unwrap();
            let value = binding
                .original_normal_result(tokens)
                .map(SourceNormalResult::text);
            assert_eq!(
                unit.ir_module
                    .source_entry()
                    .execution_name_policy
                    .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
                    .map(tcl_syntax::naming::NamePolicyProtocol::authority),
                Some(tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation)
            );
            assert!(unit.ir_module.source_entry().native_entry.is_none());
            assert!(unit.ir_module.source_entry().source_point_entry.is_none());
            assert!(binding.admitted_inline_invocation().is_none());
            assert!(binding.admitted_named_invocation().is_none());
            assert!(
                value.is_none() || value == Some(expected),
                "{dialect}: {source}: {value:?}"
            );
            if source.starts_with("expr ") {
                // The existing expression owner refuses these command-bearing
                // roots; a child's completion cannot replace its own producer.
                assert!(value.is_none());
                assert!(!binding.original_invocation_completes_normally(tokens));
            } else {
                assert_eq!(value, Some(expected));
                assert!(binding.original_invocation_completes_normally(tokens));
            }
        }
    }
}

#[test]
fn conditional_expression_template_retains_grammar_without_actual_entry() {
    crate::install_surfaces();
    let source = "proc f {} {expr {7 << 1}}";
    let (_bindings, tokens) = original(source, "expr {7 << 1}", source.find("expr").unwrap());
    let binding = tokens.source_binding().unwrap();
    assert_eq!(
        binding.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert!(!binding.execution_is_unknown());
    assert_eq!(
        binding
            .proved_execution_target()
            .map(|target| target.command.as_str()),
        Some("::expr")
    );
    assert_eq!(
        binding.original_normal_result(&tokens).unwrap().text(),
        "14"
    );
    assert!(binding.original_invocation_completes_normally(&tokens));
    assert!(binding.expression_preparation(&[]).is_none());
}
