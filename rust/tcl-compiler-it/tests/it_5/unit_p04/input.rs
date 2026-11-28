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

//! Moved from `tcl-compiler/src/analyser/input.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::analyser::*;

use tcl_compiler::analyser::Analyser;

fn input() -> ResolvedAnalysisInput {
    let mut profile = tcl_registry::model::ingress::resolve_environment("tcl8.4")
        .unit_profile()
        .clone();
    profile.name = "tcl9.0";
    let profile = profile.intern();
    ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_source_domain_keeps_authored_simulation_and_actual_native_entry_separate() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_some()
    );
    assert!(input.has_logical_source_name_context());
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse("expr $a + $b", profile.name);
    assert_eq!(
        analysis
            .retained_command_realm()
            .unwrap()
            .source_bindings_ref()
            .original_logical_source_name_advice_input(),
        Some(&input)
    );
    for native in ["tcl8.4", "tcl8.6", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(native).unit_profile();
        let actual = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            input.lexer_config(),
        );
        assert!(!actual.has_logical_source_name_context(), "{native}");
        let mixed = ResolvedAnalysisInput::new(
            input.analyser_profile(),
            profile,
            input.context_registry(),
            input.lexer_config(),
        );
        assert!(!mixed.has_logical_source_name_context());
    }
    let lexical_point = tcl_dialect::DialectProfile::projected_from_point(
        "explicit-logical-jim-grammar",
        &[],
        "Explicit Logical grammar",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    let lexical = ResolvedAnalysisInput::new(
        lexical_point,
        lexical_point,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(lexical_point)),
    );
    assert!(
        tcl_native_model::InvocationDialect::of_profile(lexical_point)
            .core_point
            .is_some()
    );
    assert!(lexical.has_logical_source_name_context());
    let source = "missing 1 2";
    let analysis = Analyser::new()
        .with_resolved_input(lexical.clone())
        .analyse(source, lexical_point.name);
    assert_eq!(
        analysis
            .retained_command_realm()
            .unwrap()
            .source_bindings_ref()
            .original_logical_source_name_advice_input(),
        Some(&lexical)
    );
    let hosted = tcl_dialect::DialectProfile::irules();
    let actual = ResolvedAnalysisInput::new(
        hosted,
        hosted,
        tcl_registry::model::ingress::context_for_profile(hosted),
        input.lexer_config(),
    );
    assert!(!actual.has_logical_source_name_context());
}

fn advice_entry_points(
    input: &ResolvedAnalysisInput,
) -> Vec<tcl_compiler::analyser::AnalysisResult> {
    let source = "proc p {} {global x; puts $x}";
    let profile = input.analyser_profile();
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    );
    let analyser = || Analyser::new().with_resolved_input(input.clone());
    vec![
        analyser().analyse(source, profile.name),
        analyser().analyse_per_item(source, profile.name),
        analyser()
            .analyse_chunked(source, vec![commands.clone()], profile.name)
            .0,
        analyser().analyse_commands(source, &commands, profile.name, true),
    ]
}

#[test]
fn logical_declaration_advice_uses_actual_input_at_each_analysis_entry() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    // naming.core.original-declaration-navigation
    // docs/design/analysis/name-resolution-proofs/core-original-declaration-navigation.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_some()
    );
    for analysis in advice_entry_points(&input) {
        assert!(analysis.allows_retained_logical_declaration_advice());
        assert_eq!(analysis.resolved_input.as_ref(), Some(&input));
    }
    assert!(
        !tcl_compiler::analyser::AnalysisResult::default()
            .allows_retained_logical_declaration_advice()
    );
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let actual = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        for analysis in advice_entry_points(&actual) {
            assert!(!analysis.allows_lexical_declaration_advice(), "{dialect}");
            assert!(
                !analysis.allows_retained_logical_declaration_advice(),
                "{dialect}"
            );
        }
    }
    let native_profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let mixed = ResolvedAnalysisInput::new(
        profile,
        native_profile,
        input.context_registry(),
        input.lexer_config(),
    );
    assert!(
        advice_entry_points(&mixed)
            .iter()
            .all(|analysis| !analysis.allows_retained_logical_declaration_advice())
    );
}

#[test]
fn logical_declaration_advice_requires_its_retained_input_after_copying_metadata() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let source = "proc lexical {} {}; set ordinary 1";
    let logical = Analyser::new().analyse(source, "tcl");
    assert!(logical.allows_lexical_declaration_advice());
    assert!(logical.allows_retained_logical_declaration_advice());
    let mut missing = logical.clone();
    missing.resolved_input = None;
    assert!(!missing.allows_lexical_declaration_advice());
    assert!(!missing.allows_retained_logical_declaration_advice());
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
    ] {
        let original = Analyser::new().analyse(source, dialect);
        let mut copied = logical.clone();
        copied.resolved_input = original.resolved_input;
        assert!(!copied.allows_lexical_declaration_advice(), "{dialect}");
        assert!(
            !copied.allows_retained_logical_declaration_advice(),
            "{dialect}"
        );
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_declaration_advice_keeps_native_entry_and_recipe_as_independent_barriers() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let native_profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let recipe = tcl_compiler::command_binding::SourceAnalysisEntry {
        execution_name_policy: Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
            tcl_syntax::naming::NamePolicyProtocol::for_native_point(
                tcl_registry::model::ingress::default_execution_point_for_profile(native_profile)
                    .expect("actual known native environment execution point"),
            )
            .unwrap(),
        )),
        ..Default::default()
    };
    let (_owner, native) =
        tcl_compiler::environment_ingress::captured_native_entry_with_owner(native_profile);
    let actual = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(Arc::new(native)),
        ..Default::default()
    };
    for entry in [recipe, actual] {
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .with_source_analysis_entry(Arc::new(entry))
            .analyse("proc p {} {}", profile.name);
        assert!(
            analysis
                .resolved_input
                .as_ref()
                .unwrap()
                .has_logical_source_name_context()
        );
        assert!(!analysis.allows_lexical_declaration_advice());
        assert!(!analysis.allows_retained_logical_declaration_advice());
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn retained_input_keeps_release_and_variable_grammar_across_body_analysis() {
    crate::install_surfaces();
    let input = input();
    let source = "set \"::a{b\" 7\nset {::a{b}c} 8\nproc p {} {return ${::a{b}c}}\np\n";
    let full = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "tcl9.0");
    let per_item = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse_per_item(source, "tcl9.0");
    tcl_compiler::analyser::types::assert_analysis_results_eq(&full, &per_item, "full != per_item");
    assert_eq!(full.body_lexer_config, Some(input.lexer_config()));
    let first_close = full.global_scope.variables.get("::a{b").unwrap();
    let nested_close = full.global_scope.variables.get("::a{b}c").unwrap();
    assert!(
        first_close.references.len() > nested_close.references.len(),
        "{full:?}"
    );
    let canonical = Analyser::new().analyse(source, "tcl9.0");
    let first_close = canonical.global_scope.variables.get("::a{b").unwrap();
    let nested_close = canonical.global_scope.variables.get("::a{b}c").unwrap();
    assert!(
        nested_close.references.len() > first_close.references.len(),
        "{canonical:?}"
    );
}

#[test]
fn retained_input_survives_reuse_and_snapshot_restore() {
    crate::install_surfaces();
    let input = input();
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.analyse("proc p {} {return 1}", "presentation-only");
    let snapshot = analyser.snapshot();
    let mut restored = Analyser::new();
    restored.restore(snapshot);
    assert_eq!(restored.resolved_analysis_input(), input);
    let reused = restored.analyse("proc q {} {return 2}", "tcl9.0");
    assert_eq!(reused.body_lexer_config, Some(input.lexer_config()));
    assert_eq!(
        restored.profile.core_point,
        input.analyser_profile().core_point
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn input_cache_identity_retains_the_exact_generation() {
    crate::install_surfaces();
    let input = input();
    assert_eq!(input, input.clone());
    let other = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::new(
            input
                .context
                .with_command_store(Arc::clone(input.context_registry().commands())),
        ),
        input.lexer_config(),
    );
    assert_ne!(input, other);
}

#[cfg(any())] // P04-TODO
#[test]
fn original_file_ingress_keeps_supplied_bom_configuration_and_default_source_policy() {
    crate::install_surfaces();
    // Implementation contract: naming.consumer.original-ilx-method-source-candidates
    // docs/design/analysis/name-resolution-proofs/original-ilx-method-source-candidates.md
    // Source syntax correspondence only; no native source or event entry.
    for profile in [
        tcl_dialect::DialectProfile::irules(),
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
    ] {
        let context = tcl_registry::model::ingress::context_for_profile(profile);
        for leading_bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
            let config = tcl_lexer::LexerConfig {
                leading_bom,
                ..tcl_lexer::LexerConfig::for_profile(Some(profile))
            };
            let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
            let mut analyser = Analyser::new().with_resolved_input(input);
            assert_eq!(analyser.file_lexer_config(), config);
            let source = "\u{feff}set name value";
            let analysis = analyser.analyse(source, profile.name);
            assert_eq!(analysis.body_lexer_config, Some(config));
            assert!(
                analysis.matches_original_source_image(
                    &tcl_lexer::SourceImage::document(source),
                    config,
                )
            );
            if profile.is_irules() {
                let retained_set = analysis.original_vendor_source_names().any(|row| {
                    row.name_input()
                        .literal_units(tcl_syntax::naming::VendorSourceNamePurpose::SourceName)
                        == Some(b"set".as_slice())
                });
                assert_eq!(retained_set, leading_bom == tcl_lexer::LeadingBom::Skip);
            }
        }
        let mut default = Analyser::new();
        default.resolve_walk_environment(profile.name);
        assert_eq!(
            default.file_lexer_config().leading_bom,
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar).leading_bom
        );
    }
}
