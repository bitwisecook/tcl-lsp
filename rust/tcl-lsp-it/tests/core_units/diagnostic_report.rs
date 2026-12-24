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

use std::collections::BTreeSet;
use std::sync::Arc;
use tcl_cli_support::diagnostics::{StandaloneDocument, standalone_findings};
use tcl_cli_support::optimise::optimise_under_policy;
use tcl_cli_support::optimise::optimise_under_policy_from_analysis;
use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::DialectProfile;
use tcl_ide_diagnostics::diagnostic_policy::{
    Directives, Finding, OptimiserPolicy, Outcome, Policy, PolicyBuilder, PolicyLayer, Reason,
    Report, apply,
};
use tcl_ide_diagnostics::diagnostic_report::{
    DocumentSource, SourcePass, brace_expr_hints, document_report, document_report_with_analysis,
    document_report_with_sources,
};
use tcl_lexer::{LexerConfig, Span};
use tcl_model::diagnostic::Producer;
use tcl_registry::CommandRegistry;
fn test_optimiser_input(
    registry: &Arc<CommandRegistry>,
    profile: &'static DialectProfile,
) -> tcl_model::input::ResolvedAnalysisInput {
    let context = tcl_registry::model::resolve_environment(profile.name)
        .default_context_registry()
        .with_command_store(Arc::clone(registry));
    tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context),
        LexerConfig::for_profile(Some(profile)),
    )
}
fn tcl9() -> &'static DialectProfile {
    tcl_catalogue::profile_for_dialect("tcl9.0")
}
fn tcl_doc(text: &str) -> DocumentSource<'_> {
    DocumentSource {
        text,
        analysis_text: text,
        decode: None,
        dialect: tcl9(),
        pass: SourcePass::Tcl { line_length: 120 },
    }
}
fn supplied_source_analysis(
    source: &str,
    context: Arc<tcl_registry::model::ContextRegistry>,
) -> AnalysisResult {
    let profile = DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        LexerConfig {
            strict_quoting: true,
            ..LexerConfig::for_profile(Some(profile))
        },
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}
fn codes(report: &Report) -> Vec<DiagCode> {
    report.shown().map(|s| s.finding.code).collect()
}

#[test]
fn a_file_directive_gap_is_declared() {
    super::install_surfaces();
    let text = "# tcl-lsp: disable=W210\nputs $y\n";
    let base = PolicyBuilder::new().build();
    let skip = base
        .production_skip()
        .iter()
        .map(ToString::to_string)
        .collect();
    let analysis = Analyser::with_disabled_diagnostics(skip).analyse(text, "tcl9.0");
    let policy = PolicyBuilder::new()
        .directives(Directives::from_analysis(&analysis, text))
        .build();
    let produced: Vec<Finding> = analysis
        .diagnostics
        .iter()
        .cloned()
        .map(Finding::from)
        .collect();
    let mut report = document_report(&tcl_doc(text), produced, &policy);
    assert!(
        report.iter().all(|(f, _)| f.code != DiagCode::W210),
        "the analyser never computed W210: {report:?}"
    );
    assert_eq!(report.reason_for(DiagCode::W210, Span::new(0, 0)), None);
    report.declare_analyser_skip(&policy);
    assert_eq!(
        report.reason_for(DiagCode::W210, Span::new(0, 0)),
        Some(Reason::FileDirective)
    );
}

#[test]
fn a_file_directive_reaches_the_style_pass_through_the_report() {
    super::install_surfaces();
    let text = "# tcl-lsp: disable=W112\nset x 1   \n";
    let policy = PolicyBuilder::new()
        .directives(Directives::scan(text, tcl9()))
        .build();
    let report = document_report(&tcl_doc(text), Vec::new(), &policy);
    assert_eq!(codes(&report), [] as [tcl_core_types::DiagCode; 0]);
    let w112 = report
        .iter()
        .find(|(f, _)| f.code == DiagCode::W112)
        .map(|(_, o)| *o);
    assert_eq!(w112, Some(Outcome::Suppressed(Reason::FileDirective)));
}

#[test]
fn a_noqa_reaches_every_line_of_the_command_it_precedes() {
    super::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let input = test_optimiser_input(&registry, tcl9());
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    let marked = "# noqa: O101\nproc p {} {\n    return [expr {1 + 2}]\n}\nputs [p]\n";
    let out = optimise_under_policy(marked, registry.facts(), Some(&input), 1, &policy);
    assert!(out.text.contains("return [expr {1 + 2}]"), "{}", out.text);
    let plain = "proc p {} {\n    return [expr {1 + 2}]\n}\nputs [p]\n";
    let out = optimise_under_policy(plain, registry.facts(), Some(&input), 1, &policy);
    assert!(out.text.contains("return 3"), "{}", out.text);
}

#[test]
fn an_integrity_only_document_carries_the_bidi_finding() {
    super::install_surfaces();
    let text = "ltm rule /Common/r {\n # \u{202e}hidden\n}\n";
    let doc = DocumentSource {
        pass: SourcePass::IntegrityOnly,
        ..tcl_doc(text)
    };
    let report = document_report(&doc, Vec::new(), &PolicyBuilder::new().build());
    assert_eq!(codes(&report), [DiagCode::W305]);
}

#[test]
fn an_unavailable_overlay_is_not_a_successfully_empty_report() {
    super::install_surfaces();
    // naming.diagnostic.typed-subject-reporting
    // docs/design/analysis/name-resolution-proofs/diagnostic-typed-subject-reporting.md
    // A missing generation is reported as typed input refusal before any source walk.
    let source = "proc should_not_be_walked {} {}\n";
    let registry = tcl_catalogue::registry_for_dialect("tcl9.0");
    let standalone = standalone_findings(
        &StandaloneDocument {
            source,
            file_path: None,
            dialect: tcl9(),
            registry: registry.facts(),
            pack_overlay: u64::MAX,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &BTreeSet::new(),
    );
    assert_eq!(
        standalone.produced,
        [] as [tcl_ide_diagnostics::diagnostic_policy::Finding; 0]
    );
    assert!(standalone.analysis.all_procs.is_empty());
    let miss = standalone
        .analysis
        .analysis_context_unavailable
        .as_ref()
        .unwrap();
    assert_eq!(miss.overlay, u64::MAX);
    let report = document_report_with_analysis(
        &tcl_doc(source),
        standalone.produced,
        &Policy::unrestricted(),
        Some(&standalone.analysis),
    );
    assert_eq!(report.analysis_context_unavailable(), Some(miss));
    assert_eq!(
        report.analysis_context_status_data().unwrap()["overlay"],
        u64::MAX
    );
    let successful = standalone_findings(
        &StandaloneDocument {
            source: "",
            file_path: None,
            dialect: tcl9(),
            registry: registry.facts(),
            pack_overlay: 0,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &BTreeSet::new(),
    );
    assert!(successful.analysis.resolved_input.is_some());
    let empty = document_report_with_analysis(
        &tcl_doc(""),
        successful.produced,
        &Policy::unrestricted(),
        Some(&successful.analysis),
    );
    assert!(empty.analysis_context_unavailable().is_none());
    assert!(empty.analysis_context_status_data().is_none());
}

#[test]
fn o127_optimise_under_policy_never_applies_half_a_group() {
    super::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let input = test_optimiser_input(&registry, tcl_catalogue::profile_for_dialect("tcl8.6"));
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    let marked = "proc p {y} {\n    set x [llength $y]\n    # noqa\n    puts $x\n}\n";
    let out = optimise_under_policy(marked, registry.facts(), Some(&input), 1, &policy);
    assert!(out.text.contains("set x [llength $y]"), "{}", out.text);
    assert!(
        !out.applied.iter().any(|o| o.code == DiagCode::O127),
        "{:?}",
        out.applied
    );
    // Positive control: without the directive the pair applies whole.
    let plain = "proc p {y} {\n    set x [llength $y]\n    puts $x\n}\n";
    let out = optimise_under_policy(plain, registry.facts(), Some(&input), 1, &policy);
    assert_eq!(
        out.applied
            .iter()
            .filter(|o| o.code == DiagCode::O127)
            .count(),
        2,
        "{:?}",
        out.applied
    );
}

#[test]
fn optimise_under_policy_never_applies_half_a_group() {
    super::install_surfaces();
    let mut analyser = Analyser::new();
    let input = analyser.prepare_analysis_input("tcl8.6").unwrap();
    let registry = input.borrowed_context_registry().commands();
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    let marked = "proc f {flag} {set x 1; if {$flag} {\n# noqa: O125\nputs $x} else {puts no}}\n";
    let out = optimise_under_policy(marked, registry.facts(), Some(&input), 1, &policy);
    assert!(out.text.contains("set x 1"), "{}", out.text);
    assert!(
        !out.applied.iter().any(|o| o.code == DiagCode::O125),
        "{:?}",
        out.applied
    );
    // Positive control: without the directive the pair applies whole.
    let plain = "proc f {flag} {set x 1; if {$flag} {\nputs $x} else {puts no}}\n";
    let out = optimise_under_policy(plain, registry.facts(), Some(&input), 1, &policy);
    assert_eq!(
        out.applied
            .iter()
            .filter(|o| o.code == DiagCode::O125)
            .count(),
        2,
        "{:?}",
        out.applied
    );
}

#[test]
fn optimise_under_policy_skips_a_rewrite_a_directive_silences() {
    super::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let input = test_optimiser_input(&registry, tcl9());
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    let plain = "set x [expr {1 + 2}]\n";
    let folded = optimise_under_policy(plain, registry.facts(), Some(&input), 1, &policy);
    assert!(folded.text.contains("set x 3"), "{}", folded.text);
    assert!(folded.applied.iter().any(|o| o.code == DiagCode::O101));

    let marked = "# noqa: O101\nset x [expr {1 + 2}]\n";
    let kept = optimise_under_policy(marked, registry.facts(), Some(&input), 1, &policy);
    assert_eq!(
        kept.text, marked,
        "a `# noqa` on the command keeps the rewrite off"
    );
    assert_eq!(kept.applied, [] as [tcl_optimiser::Optimisation; 0]);

    let whole = "# tcl-lsp: disable=*\nset x [expr {1 + 2}]\n";
    let untouched = optimise_under_policy(whole, registry.facts(), Some(&input), 5, &policy);
    assert_eq!(untouched.text, whole);

    let mut off = policy.clone();
    off.optimiser.enabled = false;
    let switched = optimise_under_policy(plain, registry.facts(), Some(&input), 5, &off);
    assert_eq!(switched.text, plain, "the master switch reaches a rewrite");
}

#[test]
fn original_standalone_candidates_keep_the_shared_unit_and_source_currency() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional source candidates preserve their separate edit obligations.
    let source = "proc subject {} {if {1} {puts retained} else {puts omitted}}";
    let profile = DialectProfile::plain_tcl();
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "originalCandidateStoreMarker",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let mut findings = standalone_findings(
        &StandaloneDocument {
            source,
            file_path: Some("original-candidates.tcl"),
            dialect: profile,
            registry: registry.facts(),
            pack_overlay: 0,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &BTreeSet::new(),
    );
    assert!(
        findings
            .analysis
            .resolved_registry()
            .unwrap()
            .get("originalCandidateStoreMarker")
            .is_some()
    );
    let candidates = findings.optimisation_candidates(source);
    let branch = candidates
        .iter()
        .find(|row| row.code == DiagCode::O112)
        .expect("the shared current Logical unit produces branch advice");
    assert!(source.get(branch.span.as_range()).is_some());
    assert!(branch.replacement.contains("retained"));
    assert!(!branch.replacement.contains("omitted"));
    assert_eq!(
        findings.optimisation_candidates(&source.replace("retained", "changed")),
        [] as [tcl_optimiser::Optimisation; 0]
    );
    let original = findings.analysis.clone();
    findings.analysis.resolved_input = None;
    assert_eq!(
        findings.optimisation_candidates(source),
        [] as [tcl_optimiser::Optimisation; 0]
    );
    findings.analysis = original.clone();
    findings.analysis.body_lexer_config = None;
    assert_eq!(
        findings.optimisation_candidates(source),
        [] as [tcl_optimiser::Optimisation; 0]
    );
    findings.analysis = original.clone();
    findings.analysis.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl".to_owned(),
        overlay: u64::MAX - 436,
    });
    assert_eq!(
        findings.optimisation_candidates(source),
        [] as [tcl_optimiser::Optimisation; 0]
    );
    findings.analysis = original;
    assert_eq!(findings.optimisation_candidates(source), candidates);
}

#[test]
fn original_standalone_candidates_refuse_current_foreign_availability_config_and_store() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let source = "proc subject {} {if {1} {puts retained} else {puts omitted}}";
    let profile = DialectProfile::plain_tcl();
    let registry = CommandRegistry::build_default();
    let mut findings = standalone_findings(
        &StandaloneDocument {
            source,
            file_path: None,
            dialect: profile,
            registry: registry.facts(),
            pack_overlay: 0,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &BTreeSet::new(),
    );
    assert!(
        findings
            .optimisation_candidates(source)
            .iter()
            .any(|row| row.code == DiagCode::O100)
    );
    let original = findings.analysis.clone();
    let input = original.resolved_input.as_ref().unwrap();
    let older = tcl_registry::model::resolve_environment("tcl8.4")
        .default_context_registry()
        .with_command_store(Arc::clone(input.borrowed_context_registry().commands()));
    let older_input = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::new(older),
        input.lexer_config(),
    );
    assert!(Arc::ptr_eq(
        input.borrowed_context_registry().commands(),
        older_input.borrowed_context_registry().commands()
    ));
    assert_ne!(input, &older_input);
    let mut config = input.lexer_config();
    config.strict_quoting = !config.strict_quoting;
    let changed_config = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        config,
    );
    let mut foreign_store = CommandRegistry::build_default();
    foreign_store.insert(tcl_registry::CommandSpec {
        name: "foreignCandidateStoreMarker",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert_ne!(foreign_store.snapshot(), registry.snapshot());
    let foreign_context = input
        .borrowed_context_registry()
        .with_command_store(foreign_store.snapshot().shared_registry());
    let changed_store = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::new(foreign_context),
        input.lexer_config(),
    );
    for changed in [older_input, changed_config, changed_store] {
        findings.analysis = Analyser::new()
            .with_resolved_input(changed)
            .analyse(source, profile.name);
        assert!(
            findings.optimisation_candidates(source).is_empty(),
            "a current replacement analysis cannot borrow the retained unit's owner"
        );
    }
    findings.analysis = original;
    assert!(
        findings
            .optimisation_candidates(source)
            .iter()
            .any(|row| row.code == DiagCode::O100)
    );
}

#[test]
fn standalone_findings_keep_actual_file_boundary_for_directives_and_unit() {
    super::install_surfaces();
    let source = "\u{feff}# noqa: O101\nset x [expr {1 + 2}]\n";
    let registry = CommandRegistry::build_default();
    for profile in [tcl9(), tcl_catalogue::profile_for_dialect("tcl8.6")] {
        let findings = standalone_findings(
            &StandaloneDocument {
                source,
                file_path: Some("boundary.tcl"),
                dialect: profile,
                registry: registry.facts(),
                pack_overlay: 0,
                external_call_sites: None,
                script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
                defer_file_suppressions: false,
            },
            &BTreeSet::new(),
        );
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let input = findings.analysis.resolved_input.as_ref().unwrap();
        assert_eq!(input.lexer_config(), config);
        assert_eq!(findings.analysis.body_lexer_config, Some(config));
        let start = u32::try_from(source.find("set x").unwrap()).unwrap();
        let span = Span::new(start, start + 3);
        let mut policy = PolicyBuilder::new()
            .directives(Directives::from_analysis(&findings.analysis, source))
            .build();
        policy.optimiser = OptimiserPolicy::all_on();
        let report = apply(
            vec![Finding {
                diagnostic: tcl_model::diagnostic::Diagnostic {
                    code: DiagCode::O101,
                    span,
                    severity: Severity::Info,
                    message: "boundary directive policy control".to_owned(),
                    fixes: Vec::new(),
                    producer: Producer::Optimiser,
                    reference: None,
                },
                data: None,
            }],
            &policy,
        );
        assert_eq!(
            matches!(
                report.reason_for(DiagCode::O101, span),
                Some(Reason::InlineDirective { .. })
            ),
            profile.grammar.script_skips_leading_bom
        );
    }
}

#[test]
fn standalone_optimiser_group_keeps_actual_producer_settings() {
    super::install_surfaces();
    let source = "set x [expr {1 + 2}]\n";
    let profile = tcl_catalogue::profile_for_dialect("tcl8.6");
    let registry = tcl_catalogue::context_for_dialect_profile(profile)
        .commands()
        .clone();
    let findings = standalone_findings(
        &StandaloneDocument {
            source,
            file_path: Some("settings.tcl"),
            dialect: profile,
            registry: registry.facts(),
            pack_overlay: 0,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &BTreeSet::new(),
    );
    let rewrite = findings
        .optimisation_candidates(source)
        .into_iter()
        .find(|row| row.code == DiagCode::O101)
        .expect("actual standalone worker result");
    assert_eq!(rewrite.replacement, "set x 3");
    assert!(rewrite.original_rewrite_batch().is_some());
    let finding = Finding::from(rewrite);
    let guard =
        tcl_ide_edit::code_actions::DiagnosticEditSource::for_analysis(source, &findings.analysis)
            .unwrap();
    assert!(guard.matches_optimiser_rewrite_group(&[&finding]));
    assert_eq!(
        findings.optimisation_candidates("set x [expr {4 + 5}]\n"),
        [] as [tcl_optimiser::Optimisation; 0]
    );
}

#[test]
fn standalone_optimiser_keeps_the_supplied_leading_bom_policy_for_directives() {
    super::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let profile = tcl9();
    let context = tcl_registry::model::resolve_environment(profile.name)
        .default_context_registry()
        .with_command_store(Arc::clone(&registry));
    let source = "\u{feff}# noqa: O101\nset x [expr {1 + 2}]\n";
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();

    let skipped_bom = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context.with_command_store(Arc::clone(&registry))),
        LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Skip,
            ..LexerConfig::for_profile(Some(profile))
        },
    );
    let content_bom = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::new(context.with_command_store(Arc::clone(&registry))),
        LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Content,
            ..LexerConfig::for_profile(Some(profile))
        },
    );

    let suppressed =
        optimise_under_policy(source, registry.facts(), Some(&skipped_bom), 1, &policy);
    assert_eq!(suppressed.text, source);
    let applied = optimise_under_policy(source, registry.facts(), Some(&content_bom), 1, &policy);
    assert!(applied.text.contains("set x 3"), "{}", applied.text);
}

#[test]
fn standalone_optimiser_refuses_missing_or_foreign_analysis_context() {
    super::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let input = test_optimiser_input(&registry, tcl9());
    let source = "set x [expr {1 + 2}]\n";
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();

    let missing = optimise_under_policy(source, registry.facts(), None, 3, &policy);
    assert_eq!(missing.text, source);
    assert_eq!(missing.applied, [] as [tcl_optimiser::Optimisation; 0]);
    assert_eq!(missing.iterations, 0);

    // The retained input names a different immutable command-store
    // generation. It cannot lend directive/compiler facts to this caller.
    let mut foreign_registry = CommandRegistry::build_default();
    foreign_registry.insert(tcl_registry::CommandSpec {
        name: "luna_foreign_generation_marker",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let refused = optimise_under_policy(source, foreign_registry.facts(), Some(&input), 3, &policy);
    assert_eq!(refused.text, source);
    assert_eq!(refused.applied, [] as [tcl_optimiser::Optimisation; 0]);
    assert_eq!(refused.iterations, 0);
}

#[test]
fn supplied_policy_rewrites_keep_actual_source_config_and_refresh_directives() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Conditional Logical source rewrites receive no Native command entry.
    let context = tcl_registry::model::resolve_environment("tcl8.6").default_context_registry();
    let registry = Arc::clone(context.commands());
    let source = "proc subject {} {if {1} {puts retained} else {puts omitted}}";
    let analysis = supplied_source_analysis(source, context);
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    let result =
        optimise_under_policy_from_analysis(source, registry.facts(), &analysis, 3, &policy);
    let rewrite = result
        .applied
        .iter()
        .find(|row| row.code == DiagCode::O100)
        .expect("current Logical branch advice reaches the real rewrite loop");
    let config = analysis.body_lexer_config.unwrap();
    assert!(config.strict_quoting);
    assert!(analysis.matches_original_source_image(&tcl_lexer::SourceImage::from(source), config));
    assert_eq!(
        analysis
            .resolved_registry()
            .unwrap()
            .snapshot()
            .semantic_key(),
        registry.snapshot().semantic_key()
    );
    assert!(source.get(rewrite.span.as_range()).is_some());
    assert!(rewrite.replacement.contains("retained"));
    assert!(result.text.contains("retained"));
    assert!(!result.text.contains("omitted"));
    assert!(result.iterations >= 2);
    let marked = format!("# noqa: O100\n{source}");
    let marked_analysis = Analyser::new()
        .with_resolved_input(analysis.resolved_input.as_ref().unwrap().clone())
        .analyse(&marked, "tcl");
    let kept = optimise_under_policy_from_analysis(
        &marked,
        registry.facts(),
        &marked_analysis,
        3,
        &policy,
    );
    assert_eq!(kept.text, marked);
    assert!(kept.applied.iter().all(|row| row.code != DiagCode::O100));
    assert_eq!(
        optimise_under_policy_from_analysis(&marked, registry.facts(), &analysis, 3, &policy)
            .applied,
        [] as [tcl_optimiser::Optimisation; 0]
    );
}

#[test]
fn supplied_policy_rewrites_refuse_missing_unavailable_stale_and_foreign_input() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context = tcl_registry::model::resolve_environment("tcl8.6").default_context_registry();
    let registry = Arc::clone(context.commands());
    let source = "proc subject {} {if {1} {puts retained} else {puts omitted}}";
    let analysis = supplied_source_analysis(source, context);
    let mut policy = PolicyBuilder::new().build();
    policy.optimiser = OptimiserPolicy::all_on();
    assert_ne!(
        optimise_under_policy_from_analysis(source, registry.facts(), &analysis, 3, &policy)
            .applied,
        [] as [tcl_optimiser::Optimisation; 0]
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let mut unavailable = analysis.clone();
    unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl8.6".to_owned(),
        overlay: u64::MAX - 353,
    });
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    let mut foreign = analysis;
    foreign.resolved_input = supplied_source_analysis(
        source,
        tcl_registry::model::resolve_environment("tcl9.1").default_context_registry(),
    )
    .resolved_input;
    for refused in vec![missing, unavailable, stale, foreign].into_boxed_slice() {
        let result =
            optimise_under_policy_from_analysis(source, registry.facts(), &refused, 3, &policy);
        assert_eq!(result.text, source);
        assert_eq!(result.applied, [] as [tcl_optimiser::Optimisation; 0]);
        assert_eq!(result.iterations, 0);
    }
}

#[test]
fn the_brace_expr_hint_follows_every_w100_the_analyser_finds() {
    super::install_surfaces();
    // The analyser's findings, the hints over them, and the directive map
    // the analyser read.
    let produce = |text: &str| {
        let analysis = Analyser::new().analyse(text, "tcl9.0");
        let mut produced: Vec<Finding> = analysis
            .diagnostics
            .iter()
            .cloned()
            .map(Finding::from)
            .collect();
        let hints = brace_expr_hints(&produced);
        produced.extend(hints);
        (produced, Directives::from_analysis(&analysis, text))
    };
    let spans = |report: &Report, code: DiagCode| -> Vec<Span> {
        report
            .iter()
            .filter(|(f, _)| f.code == code)
            .map(|(f, _)| f.span)
            .collect()
    };
    let decided = |layer: serde_json::Value, directives: Directives| {
        let mut policy = PolicyBuilder::new()
            .layer(PolicyLayer::Editor, &layer)
            .directives(directives)
            .build();
        policy.optimiser = OptimiserPolicy::all_on();
        policy
    };

    let text = "set a 1\nif [expr $a + 1] { puts x }\n";
    let (produced, directives) = produce(text);
    let hints: Vec<&Finding> = produced
        .iter()
        .filter(|f| f.code == DiagCode::O111)
        .collect();
    assert!(!hints.is_empty(), "the fixture must carry a W100");
    for hint in &hints {
        assert_eq!(hint.producer, Producer::Optimiser);
        assert_eq!(hint.severity, Severity::Info);
        assert_ne!(hint.message, "");
    }
    let shown = apply(
        produced.clone(),
        &decided(serde_json::json!({}), directives.clone()),
    );
    assert_eq!(spans(&shown, DiagCode::O111), spans(&shown, DiagCode::W100));
    let w100 = spans(&shown, DiagCode::W100)[0];
    let o111_shows = |report: &Report, at: Span| {
        matches!(
            report.outcome_for(DiagCode::O111, at),
            Some(Outcome::Shown { .. })
        )
    };
    assert!(o111_shows(&shown, w100), "{shown:?}");

    // A layer that turns W100 off leaves O111 standing.
    let off = apply(
        produced.clone(),
        &decided(
            serde_json::json!({ "diagnostics": { "W100": false } }),
            directives.clone(),
        ),
    );
    assert_eq!(
        off.reason_for(DiagCode::W100, w100),
        Some(Reason::Disabled(PolicyLayer::Editor))
    );
    assert!(o111_shows(&off, w100), "{off:?}");

    // So does a `# noqa: W100` over the command.
    let marked = "set a 1\n# noqa: W100\nif [expr $a + 1] { puts x }\n";
    let (marked_produced, marked_directives) = produce(marked);
    let noqa = apply(
        marked_produced,
        &decided(serde_json::json!({}), marked_directives),
    );
    let marked_w100 = spans(&noqa, DiagCode::W100)[0];
    assert!(
        matches!(
            noqa.reason_for(DiagCode::W100, marked_w100),
            Some(Reason::InlineDirective { .. })
        ),
        "{noqa:?}"
    );
    assert!(o111_shows(&noqa, marked_w100), "{noqa:?}");

    // The optimiser's switch reaches O111 as it reaches every O-code.
    let mut switched_off = decided(serde_json::json!({}), directives);
    switched_off.optimiser.enabled = false;
    let gated = apply(produced, &switched_off);
    assert_eq!(
        gated.reason_for(DiagCode::O111, w100),
        Some(Reason::OptimiserOff)
    );
    assert!(
        matches!(
            gated.outcome_for(DiagCode::W100, w100),
            Some(Outcome::Shown { .. })
        ),
        "{gated:?}"
    );
}

#[test]
fn the_sslictcl_projection_runs_for_its_dialect_only() {
    super::install_surfaces();
    let text = "SSLIC::unknown_thing\n";
    let sslic = DocumentSource {
        dialect: tcl_catalogue::profile_for_dialect("sslictcl"),
        ..tcl_doc(text)
    };
    let with = document_report_with_sources(
        &sslic,
        Vec::new(),
        &PolicyBuilder::new().build(),
        None,
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    let without = document_report_with_sources(
        &tcl_doc(text),
        Vec::new(),
        &PolicyBuilder::new().build(),
        None,
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    assert!(
        with.iter().any(|(f, _)| f.producer == Producer::SslicTcl),
        "{with:?}"
    );
    assert!(
        without
            .iter()
            .all(|(f, _)| f.producer != Producer::SslicTcl)
    );
}

#[test]
fn the_style_pass_and_the_produced_findings_share_one_report() {
    super::install_surfaces();
    let text = "set x 1   \nputs $y\n";
    let analysis = Analyser::new().analyse(text, "tcl9.0");
    let produced: Vec<Finding> = analysis
        .diagnostics
        .iter()
        .cloned()
        .map(Finding::from)
        .collect();
    let policy = PolicyBuilder::new()
        .directives(Directives::from_analysis(&analysis, text))
        .build();
    let report = document_report(&tcl_doc(text), produced, &policy);
    let shown = codes(&report);
    assert!(shown.contains(&DiagCode::W112), "{shown:?}");
    assert!(shown.contains(&DiagCode::W210), "{shown:?}");
}

#[test]
fn w107_sits_at_the_replacement_character_in_a_lone_cr_file() {
    super::install_surfaces();
    let (text, decode) =
        tcl_source_store::source_decode::decode_source(b"set a 1\rset b 2\rputs \"\xff bad\"\n");
    let analysis_text = tcl_lexer::normalise_lone_cr(&text);
    let doc = DocumentSource {
        text: &text,
        analysis_text: &analysis_text,
        decode: Some(&decode),
        dialect: tcl9(),
        pass: SourcePass::Tcl { line_length: 120 },
    };
    let report = document_report(&doc, Vec::new(), &PolicyBuilder::new().build());
    let at = u32::try_from(text.find('\u{fffd}').expect("a replacement character"))
        .expect("offset fits");
    let w107 = report
        .iter()
        .find(|(f, _)| f.code == DiagCode::W107)
        .map(|(f, _)| f.span);
    assert_eq!(
        w107,
        Some(Span::new(at, at + 3)),
        "W107 covers the U+FFFD, not the end of the first line: {report:?}"
    );
}

#[test]
fn an_irule_report_applies_the_directives_of_the_rule() {
    use tcl_cli_support::diagnostics::irule_source_report;
    use tcl_ide_diagnostics::diagnostic_policy::Outcome;

    tcl_catalogue::install().expect("the shipped surface set installs");
    let source = "when HTTP_REQUEST {\n    # noqa: W101\n    eval [HTTP::host]\n}\n";
    let codes = |show, ignore| {
        let report = irule_source_report(
            source,
            None,
            Some("16.1.0"),
            &Policy::default(),
            show,
            ignore,
        );
        let (shown, hidden): (Vec<_>, Vec<_>) = report
            .iter()
            .partition(|(_, outcome)| matches!(outcome, Outcome::Shown { .. }));
        (shown.len(), hidden.len())
    };
    let (shown, _) = codes(false, false);
    let (_, hidden) = codes(true, false);
    let (all, _) = codes(true, true);
    assert_eq!((shown, hidden, all), (0, 1, 1));
}
