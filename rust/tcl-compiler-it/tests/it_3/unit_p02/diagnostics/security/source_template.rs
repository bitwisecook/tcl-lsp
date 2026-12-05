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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_template.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::{AnalysisResult, DiagnosticSubject, RegistrySourceDiagnosticKind};
use tcl_model::input::ResolvedAnalysisInput;

fn input(
    context: Arc<tcl_registry::model::ContextRegistry>,
    config: tcl_lexer::LexerConfig,
) -> ResolvedAnalysisInput {
    let mut profile = tcl_dialect::DialectProfile::plain_tcl().clone();
    profile.grammar = config.grammar_over(profile.grammar);
    let profile = profile.intern();
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    assert!(input.has_logical_source_name_context());
    input
}
fn current_input(dialect: &str) -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::find(dialect).expect("authored template grammar");
    input(
        tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    )
}
fn analyse(source: &str, input: &ResolvedAnalysisInput) -> Analyser {
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.result = analyser.analyse(source, "tcl");
    analyser
}
fn findings(result: &AnalysisResult) -> Vec<&tcl_diagnostics::analyser::Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W102)
        .collect()
}
#[test]
fn original_template_diagnostics_follow_aliases_and_refuse_known_replacements() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    // Selected source advice only; no actual template value or evaluation.
    let input = current_input("tcl8.6");
    for source in [
        "::subst $tmpl",
        "rename subst Held; Held $tmpl",
        "interp alias {} render {} subst; render $tmpl",
        "interp alias {} render {} subst -nocommands; render $tmpl",
    ] {
        let analyser = analyse(source, &input);
        let warnings = findings(&analyser.result);
        assert_eq!(
            warnings.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = warnings[0].subject() else {
            panic!("typed template subject")
        };
        assert_eq!(
            subject.kind(),
            RegistrySourceDiagnosticKind::TemplateSubstitution
        );
        if source.contains("-nocommands") {
            assert!(warnings[0].message.contains("any $var"));
            assert!(!warnings[0].message.contains("[cmd]"));
            assert!(warnings[0].message.contains("Add -novariables"));
        }
    }
    for source in [
        "proc subst args {return CUSTOM}; subst $tmpl",
        "rename subst {}; subst $tmpl",
        "namespace eval custom {proc subst args {return CUSTOM}}; ::custom::subst $tmpl",
        "interp alias {} render {} subst; rename subst Held; render $tmpl",
        "interp alias {} render {} subst; proc subst args {return CUSTOM}; render $tmpl",
    ] {
        let analyser = analyse(source, &input);
        assert!(
            findings(&analyser.result).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_template_subject_keeps_captured_switches_and_whole_unicode_word() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input("tcl8.6");
    let source = "interp alias {} render {} subst -nocommands; render \"pré $tmpl\"";
    let analyser = analyse(source, &input);
    let warnings = findings(&analyser.result);
    assert_eq!(warnings.len(), 1);
    let diagnostic = warnings[0];
    assert_eq!(&source[diagnostic.span.as_range()], "\"pré $tmpl\"");
    let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostic.subject() else {
        panic!("typed captured subject")
    };
    assert_eq!(subject.argument(), Some(1));
    assert_eq!(subject.written_argument(), Some(0));
    assert_eq!(
        subject.words().arguments()[0].literal_bytes(),
        Some(b"-nocommands".as_slice())
    );
    assert_eq!(subject.span(), diagnostic.span);
    for source in [
        r"subst \$tmpl",
        "subst {pré $tmpl}",
        "subst \"pré littéral\"",
        "subst -nocommands -novariables $tmpl",
    ] {
        let analyser = analyse(source, &input);
        assert!(findings(&analyser.result).is_empty(), "{source}");
    }
}

#[test]
fn original_template_advice_keeps_actual_option_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let current = current_input("tcl9.1");
    let source = "subst -backslashes $tmpl";
    let current_analyser = analyse(source, &current);
    assert_eq!(
        findings(&current_analyser.result),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl9.0")
            .with_command_store(Arc::clone(current.context_registry().commands())),
    );
    assert!(Arc::ptr_eq(
        older.commands(),
        current.context_registry().commands()
    ));
    let older_input = input(older, current.lexer_config());
    let older_analyser = analyse(source, &older_input);
    assert!(
        older_analyser
            .result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W004)
    );
    let positive = analyse("subst -commands $tmpl", &current);
    let warnings = findings(&positive.result);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("any [cmd]"));
    assert!(
        !warnings[0].message.contains("Add "),
        "positive and negative families stay separate"
    );
}

#[test]
fn original_template_advice_follows_the_supplied_availability_generation() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut descriptor = registry.get("subst").unwrap().clone();
    descriptor.name = "template_current";
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    registry.insert(descriptor);
    let generation = Arc::new(baseline.with_command_store(Arc::new(registry)));
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(generation.commands())),
    );
    let supplied = input(
        Arc::clone(&generation),
        current_input("tcl8.6").lexer_config(),
    );
    let source = "template_current $tmpl";
    let analyser = analyse(source, &supplied);
    assert_eq!(findings(&analyser.result).len(), 1);
    let unavailable = analyse(source, &input(older, supplied.lexer_config()));
    assert_eq!(
        findings(&unavailable.result),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
}

#[test]
fn original_template_refinement_requires_matching_cu_and_selected_switch_values() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Real source CU records supplement original written values only.
    let input = current_input("tcl8.6");
    let source = "proc f {x} {set opt -novariables; subst $opt $x}";
    let analyser = analyse(source, &input);
    let warnings = findings(&analyser.result);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("any [cmd]"));
    assert!(!warnings[0].message.contains("$var"));
    assert!(warnings[0].message.contains("Add -nocommands"));
    let Some(DiagnosticSubject::RegistrySource(subject)) = warnings[0].subject() else {
        panic!("settled typed subject")
    };
    assert_eq!(
        subject.supplemental_literals(),
        &[(0, "-novariables".to_owned())]
    );
}
