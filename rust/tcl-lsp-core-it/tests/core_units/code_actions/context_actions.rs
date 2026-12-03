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

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::SourceImage;
use tcl_lsp_core::code_actions::{
    CodeAction, ContextDiagnostic, ContextDiagnosticData, context_diagnostic_actions_in_analysis,
    profiles_action,
};

fn issued(source: &str, dialect: &str, code: &str) -> (AnalysisResult, ContextDiagnostic) {
    let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
    issued_in_analysis(source, analysis, None, code)
}

fn issued_logical(source: &str, code: &str) -> (AnalysisResult, ContextDiagnostic) {
    let mut profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-source-diagnostic-actions",
        &[],
        "Logical source diagnostic actions",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    );
    // An explicit authored C value axis in a Logical model supplies no
    // current native C or Jim naming recipe or handler entry.
    profile.runtime_base = Some(tcl_dialect::TclVersion::V8_6);
    let profile = profile.intern();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    assert!(dialect.native_name_protocol().is_none());
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        logical_source_input: Some(input.clone()),
        invocation_dialect: Some(dialect),
        ..Default::default()
    };
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(analysis.allows_retained_logical_declaration_advice());
    issued_in_analysis(source, analysis, Some(&entry), code)
}

fn issued_in_analysis(
    source: &str,
    analysis: AnalysisResult,
    entry: Option<&tcl_compiler::command_binding::SourceAnalysisEntry>,
    code: &str,
) -> (AnalysisResult, ContextDiagnostic) {
    let registry = analysis.resolved_registry().unwrap();
    let profile = analysis.resolved_profile().unwrap();
    let input = analysis
        .resolved_input
        .as_ref()
        .expect("actual retained analysis input");
    let cu = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        entry,
        input,
    )
    .with_interprocedural(registry, Some(profile));
    let diagnostics = tcl_compiler::compiler_checks::run_all_checks(&cu, registry, Some(profile));
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_str() == code)
        .unwrap_or_else(|| panic!("missing {code}: {diagnostics:?}"));
    let data = ContextDiagnosticData::from_compiler_diagnostic(diagnostic)
        .expect("original issuer context");
    let wire = data.to_value();
    let data = ContextDiagnosticData::from_value(&wire, code).expect("retained wire subject");
    let diagnostic = ContextDiagnostic {
        code: code.to_owned(),
        message: diagnostic.message.clone(),
        data: Some(data),
        range: tcl_lsp_core::definition::span_to_range(
            source,
            &tcl_lexer::LineIndex::new(source),
            diagnostic.span,
        ),
    };
    (analysis, diagnostic)
}

fn actions(
    source: &str,
    analysis: &AnalysisResult,
    diagnostic: &ContextDiagnostic,
) -> Vec<CodeAction> {
    context_diagnostic_actions_in_analysis(
        source,
        analysis,
        analysis.resolved_registry().unwrap(),
        std::slice::from_ref(diagnostic),
    )
}

#[test]
fn conditional_collection_advice_mints_one_not_preferred_bootstrap_subject() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {HTTP::payload}";
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        context.clone(),
        config,
    );
    let unit = std::sync::Arc::new(
        tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry: context.commands().facts(),
                defer_top_level: false,
                config,
                dialect: Some(environment.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        ),
    );
    let mut analyser = tcl_compiler::analyser::Analyser::new().with_resolved_input(input);
    analyser.set_cu_override(unit.clone());
    let analysis = analyser.analyse(source, environment.analyser_profile().name);
    let diagnostics = tcl_compiler::compiler_checks::run_all_checks(
        &unit,
        context.commands().facts(),
        Some(environment.unit_profile()),
    );
    let mut diagnostic = diagnostics
        .into_iter()
        .find(|row| row.code == tcl_core_types::DiagCode::Irule1006)
        .unwrap();
    let foreign = tcl_registry::model::resolve_known_environment("tcl8.6")
        .unwrap()
        .default_context_registry();
    for registry in [context.commands(), foreign.commands(), context.commands()] {
        tcl_compiler::compiler_checks::retain_diagnostic_source_context(
            &unit,
            registry.facts(),
            std::slice::from_mut(&mut diagnostic),
        );
        let data = ContextDiagnosticData::from_compiler_diagnostic(&diagnostic)
            .expect("conditional collection advice keeps a single-action subject");
        let projected = ContextDiagnostic {
            code: diagnostic.code.as_str().to_owned(),
            message: diagnostic.message.clone(),
            data: Some(data),
            range: tcl_lsp_core::definition::span_to_range(
                source,
                &tcl_lexer::LineIndex::new(source),
                diagnostic.span,
            ),
        };
        let offered = actions(source, &analysis, &projected);
        assert_eq!(offered.len(), 1, "{offered:?}");
    }
}

#[test]
fn hosted_helper_publication_keeps_unknown_name_geometry_unavailable() {
    crate::install_surfaces();
    let body = "when HTTP_REQUEST {set x [HTTP::query]; HTTP::respond 200 content $x}\n";
    for name in [
        "::html_encode",
        "::::html_encode",
        "N::other",
        ":other",
        "other\\u0061",
    ] {
        let source = format!("proc {{{name}}} {{value}} {{return $value}}\n{body}");
        let (analysis, diagnostic) = issued(&source, "f5-irules", "IRULE3001");
        assert!(
            actions(&source, &analysis, &diagnostic).is_empty(),
            "{name}"
        );
    }
    let source = format!("proc ::other {{value}} {{return $value}}\n{body}");
    let (analysis, diagnostic) = issued(&source, "f5-irules", "IRULE3001");
    assert_eq!(
        actions(&source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}

#[test]
fn original_bootstrap_actions_use_current_selected_handler_and_payload_metadata() {
    crate::install_surfaces();
    for (source, code) in [
        (
            "when HTTP_REQUEST_DATA {set value [HTTP::payload]}\n",
            "IRULE1005",
        ),
        (
            "when HTTP_RESPONSE {set marker 😀; HTTP::payload}\n",
            "IRULE1006",
        ),
    ] {
        let (analysis, mut diagnostic) = issued(source, "f5-irules", code);
        let expected = actions(source, &analysis, &diagnostic);
        assert!(!expected.is_empty(), "{code}");
        assert!(
            expected
                .iter()
                .all(|action| action.edits[0].new_text.contains("HTTP::collect"))
        );
        diagnostic.message = "TCP::collect in an unrelated event; counterfactual prose".to_owned();
        assert_eq!(actions(source, &analysis, &diagnostic), expected);
        assert_eq!(
            context_diagnostic_actions_in_analysis(
                source,
                &analysis,
                tcl_lsp_core::registry_for_dialect("tcl8.6").facts(),
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

#[test]
fn original_context_diagnostic_currency_keeps_the_complete_availability_owner() {
    crate::install_surfaces();
    // naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    // A real source-only taint issuer supplies no Normal or Native effect grant.
    let source = "set x [gets stdin]\nsubst $x\n";
    let (analysis, diagnostic) = issued_logical(source, "T100");
    assert_ne!(
        actions(source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    let input = analysis.resolved_input.as_ref().unwrap();
    let older_context = tcl_registry::model::resolve_environment("tcl8.4")
        .default_context_registry()
        .with_command_store(std::sync::Arc::clone(
            input.borrowed_context_registry().commands(),
        ));
    let older_input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        std::sync::Arc::new(older_context),
        input.lexer_config(),
    );
    assert!(std::sync::Arc::ptr_eq(
        input.borrowed_context_registry().commands(),
        older_input.borrowed_context_registry().commands(),
    ));
    assert_ne!(input, &older_input);
    let older = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(older_input)
        .analyse(source, input.analyser_profile().name);
    assert!(
        older.matches_original_source_image(&SourceImage::document(source), input.lexer_config())
    );
    assert_eq!(
        actions(source, &older, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}

#[test]
fn original_diagnostic_actions_keep_typed_sink_and_source_when_prose_changes() {
    crate::install_surfaces();
    let source = "set x [gets stdin]\nset out [subst $x]\n";
    let (analysis, mut diagnostic) = issued_logical(source, "T100");
    let expected = actions(source, &analysis, &diagnostic);
    assert_eq!(expected.len(), 1, "{expected:?}");
    assert_eq!(expected[0].edits[0].new_text, " -nocommands");
    diagnostic.message = "Tainted $other flows into eval; presentation changed".to_owned();
    assert_eq!(actions(source, &analysis, &diagnostic), expected);
    diagnostic.data = None;
    assert_eq!(
        actions(source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}

#[test]
fn original_diagnostic_actions_refuse_stale_source_configuration_registry_and_range() {
    crate::install_surfaces();
    let source = "set x [gets stdin]\nsubst $x\n";
    let (mut analysis, diagnostic) = issued_logical(source, "T100");
    assert_ne!(
        actions(source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    assert_eq!(
        actions(&format!("{source}# changed\n"), &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    let mut moved = diagnostic.clone();
    moved.range.start_character += 1;
    assert_eq!(
        actions(source, &analysis, &moved),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    let mut forged = diagnostic.data.as_ref().unwrap().to_value();
    forged["kind"] = serde_json::json!("arbitrary source subject");
    assert!(ContextDiagnosticData::from_value(&forged, "T100").is_none());
    assert!(
        ContextDiagnosticData::from_value(&diagnostic.data.as_ref().unwrap().to_value(), "T101")
            .is_none()
    );
    assert_eq!(
        context_diagnostic_actions_in_analysis(
            source,
            &analysis,
            tcl_lsp_core::registry_for_dialect("tcl9.1").facts(),
            std::slice::from_ref(&diagnostic)
        ),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    assert_eq!(
        actions(source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}

#[test]
fn original_native_taint_wrappers_do_not_infer_missing_evaluation_permission() {
    crate::install_surfaces();
    let source = "set x [gets stdin]\nputs $x\n";
    let (analysis, diagnostic) = issued(source, "tcl8.6", "T101");
    assert!(diagnostic.data.is_some());
    assert_eq!(
        actions(source, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}

#[test]
fn original_profile_actions_use_selected_context_and_ignore_reporting_names() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {HTTP::respond 200 content ok}\n";
    let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "f5-irules");
    let registry = analysis
        .resolved_registry()
        .unwrap()
        .snapshot()
        .shared_registry();
    let expected =
        profiles_action(source, &analysis, registry.facts()).expect("actual HTTP source metadata");
    for invocation in &mut analysis.command_invocations {
        invocation.name = "SSL::counterfactual".to_owned();
    }
    analysis.all_procs.clear();
    assert_eq!(
        profiles_action(source, &analysis, registry.facts()),
        Some(expected)
    );
    assert!(profiles_action(&format!("{source}# changed"), &analysis, registry.facts()).is_none());
    assert!(
        profiles_action(
            source,
            &analysis,
            tcl_lsp_core::registry_for_dialect("f5-tmsh").facts()
        )
        .is_none()
    );
}

#[test]
fn original_vendor_taint_helpers_use_declarations_instead_of_comments_or_proc_text() {
    crate::install_surfaces();
    let body = "when HTTP_REQUEST {set x [HTTP::query]; HTTP::respond 200 content $x}\n";
    let commented = format!("# proc html_encode is only a comment\n{body}");
    let (analysis, diagnostic) = issued(&commented, "f5-irules", "IRULE3001");
    // An inserted helper called as `[::html_encode $x]` is a direct proc
    // call (IRULE5005: iRules procs are invoked with `call`), and hosted
    // generation purposes remain unavailable, so nothing is offered.
    assert_eq!(
        actions(&commented, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
    let occupied = format!("proc {{html_encode}} {{value}} {{return $value}}\n{body}");
    let (analysis, diagnostic) = issued(&occupied, "f5-irules", "IRULE3001");
    assert_eq!(
        actions(&occupied, &analysis, &diagnostic),
        [] as [tcl_lsp_core::code_actions::CodeAction; 0]
    );
}
