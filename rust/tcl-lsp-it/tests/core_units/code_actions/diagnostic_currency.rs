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

use std::collections::{HashMap, HashSet};
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::{AnalysisResult, Diagnostic};
use tcl_diagnostics::compiler_checks::run_all_checks;
use tcl_ide_edit::ActionKind;
use tcl_ide_edit::code_actions::DiagnosticEditSource;
use tcl_ide_edit::code_actions::{check_diagnostic_actions, code_actions};
use tcl_ide_model::positions::LspRange;
use tcl_lexer::LexerConfig;
use tcl_lexer::{SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

fn analysis(source: &str, registry: &CommandRegistry, config: LexerConfig) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context = tcl_catalogue::context_for_dialect_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    Analyser::new()
        .with_resolved_input(ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(context),
            config,
        ))
        .analyse(source, profile.name)
}
fn report_of(rows: &[Diagnostic]) -> tcl_ide_diagnostics::diagnostic_policy::Report {
    tcl_ide_diagnostics::diagnostic_policy::apply(
        rows.iter()
            .cloned()
            .map(tcl_ide_diagnostics::diagnostic_policy::Finding::from)
            .collect(),
        &tcl_ide_diagnostics::diagnostic_policy::Policy::unrestricted(),
    )
}
fn all() -> LspRange {
    LspRange {
        start_line: 0,
        start_character: 0,
        end_line: u32::MAX,
        end_character: u32::MAX,
    }
}

#[test]
fn optimiser_groups_keep_producer_settings_and_refuse_foreign_settings() {
    crate::install_surfaces();
    let source = "set x [expr {1 + 2}]\n";
    let current = Analyser::new().analyse(source, "tcl8.6");
    let input = current.resolved_input.as_ref().unwrap();
    let registry = input.borrowed_context_registry().commands();
    let unit = current
        .original_optimiser_source_unit(source, registry.facts(), None)
        .unwrap()
        .with_interprocedural(registry.facts(), Some(input.unit_profile()));
    let rewrite =
        tcl_compiler::optimiser::optimise_unit(&unit, registry.facts(), Some(input.unit_profile()))
            .into_iter()
            .find(|row| row.code == tcl_core_types::DiagCode::O101)
            .expect("actual constant-fold worker result");
    assert_eq!(rewrite.replacement, "set x 3");
    let issuer = rewrite
        .original_rewrite_batch()
        .expect("final worker group");
    assert!(issuer.matches_source_realm(current.retained_command_realm().unwrap()));
    assert!(current.matches_optimiser_source_origin(issuer.source_origin()));
    let finding = tcl_ide_diagnostics::diagnostic_policy::Finding::from(rewrite);
    let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
    assert!(guard.matches_optimiser_rewrite_group(&[&finding]));

    let foreign = Analyser::new()
        .with_extra_commands(HashSet::from(["extra_foreign_command".to_owned()]))
        .with_resolved_input(input.clone())
        .analyse(source, "tcl8.6");
    assert_eq!(foreign.resolved_input.as_ref(), Some(input));
    assert!(
        foreign.matches_original_source_image(&SourceImage::document(source), input.lexer_config())
    );
    let foreign_guard = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
    assert!(!foreign_guard.matches_optimiser_rewrite_group(&[&finding]));
    let stale_source = "set x [expr {4 + 5}]\n";
    assert!(DiagnosticEditSource::for_analysis(stale_source, &current).is_none());
    let changed = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(stale_source, "tcl8.6");
    let changed_guard = DiagnosticEditSource::for_analysis(stale_source, &changed).unwrap();
    assert!(!changed_guard.matches_optimiser_rewrite_group(&[&finding]));
}

fn assert_diagnostic_actions_require_matching_source(source: &str, current: &AnalysisResult) {
    let report = report_of(&current.diagnostics);
    assert_eq!(
        code_actions(
            "set y [foo\n# tail",
            all(),
            Some(current),
            &report,
            crate::edit_host::analyse_after
        ),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    assert_eq!(
        code_actions(
            &format!("{source} "),
            all(),
            Some(current),
            &report,
            crate::edit_host::analyse_after
        ),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    assert_eq!(
        code_actions(
            source,
            all(),
            Some(&AnalysisResult::default()),
            &report,
            crate::edit_host::analyse_after
        ),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
}

#[test]
fn original_diagnostic_actions_require_current_whole_source_and_owned_fixes() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    let source = "set x [foo\n# tail";
    let current = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        current
            .diagnostics
            .iter()
            .any(|row| row.code == tcl_core_types::DiagCode::E201
                && row
                    .fixes
                    .iter()
                    .any(|fix| fix.span == Span::new(10, 10) && fix.new_text == "]")),
        "the real comment-boundary issuer supplies the exact closer insertion"
    );
    let actions = code_actions(
        source,
        all(),
        Some(&current),
        &report_of(&current.diagnostics),
        crate::edit_host::analyse_after,
    );
    let fixes: Vec<_> = actions
        .iter()
        .filter(|action| action.kind == ActionKind::QuickFix)
        .collect();
    assert!(
        !fixes.is_empty(),
        "a genuine issued close-bracket fix is retained"
    );
    assert!(fixes.iter().all(|action| {
        action
            .edits
            .iter()
            .all(|edit| edit.range.start_line == 0 && edit.range.end_line == 0)
    }));
    assert_diagnostic_actions_require_matching_source(source, &current);
    let mut published = current.diagnostics.clone();
    for row in &mut published {
        row.message = "counterfactual presentation".to_owned();
    }
    let changed_titles = code_actions(
        source,
        all(),
        Some(&current),
        &report_of(&published),
        crate::edit_host::analyse_after,
    );
    assert_eq!(
        changed_titles
            .iter()
            .filter(|a| a.kind == ActionKind::QuickFix)
            .flat_map(|a| &a.edits)
            .collect::<Vec<_>>(),
        fixes.iter().flat_map(|a| &a.edits).collect::<Vec<_>>()
    );
    let mut foreign = published;
    for row in &mut foreign {
        for fix in &mut row.fixes {
            fix.new_text = "foreign edit".to_owned();
        }
    }
    assert!(
        !code_actions(
            source,
            all(),
            Some(&current),
            &report_of(&foreign),
            crate::edit_host::analyse_after
        )
        .iter()
        .any(|a| a.kind == ActionKind::QuickFix)
    );
    let mut changed_config = current.clone();
    changed_config
        .body_lexer_config
        .as_mut()
        .unwrap()
        .expand_syntax = false;
    assert_eq!(
        code_actions(
            source,
            all(),
            Some(&changed_config),
            &report_of(&current.diagnostics),
            crate::edit_host::analyse_after
        ),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
}

fn logical_check_issuer(
    source: &str,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> (AnalysisResult, CompilationUnit) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::resolve_environment("tcl8.6")
        .default_context_registry()
        .with_command_store(registry.snapshot().shared_registry());
    let input = ResolvedAnalysisInput::new(profile, profile, std::sync::Arc::new(context), config);
    let current = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, profile.name);
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    (current, unit)
}

#[test]
fn original_check_actions_require_the_issuers_source_config_and_registry() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    let source = "set x hello
incr x
";
    let registry = CommandRegistry::build_default();
    let config = LexerConfig::default();
    let (current, unit) = logical_check_issuer(source, &registry, config);
    let checks = run_all_checks(&unit, registry.facts(), None);
    assert!(
        checks
            .iter()
            .any(|row| row.code == tcl_diagnostics::compiler_checks::DiagCode::S100)
    );
    let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
    let disabled = HashSet::new();
    let suppressed: HashMap<i32, HashSet<String>> = HashMap::new();
    let actions = check_diagnostic_actions(&guard, all(), &checks, &disabled, &suppressed);
    let suppress = actions
        .iter()
        .find(|a| a.title == "Suppress S100 with a noqa comment")
        .unwrap();
    assert_eq!(
        suppress.edits[0].new_text,
        "# noqa: S100
"
    );
    assert_eq!(suppress.edits[0].range.start_line, 1);
    assert_eq!(suppress.edits[0].range.start_character, 0);
    assert_eq!(suppress.edits[0].range.end_line, 1);
    assert_eq!(suppress.edits[0].range.end_character, 0);
    let foreign_source = "set x other
incr x
";
    let foreign = analysis(foreign_source, &registry, config);
    let other = DiagnosticEditSource::for_analysis(foreign_source, &foreign).unwrap();
    assert_eq!(
        check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let mut foreign_config = config;
    foreign_config.expand_syntax = !config.expand_syntax;
    let foreign = analysis(source, &registry, foreign_config);
    let other = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
    assert_eq!(
        check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let mut foreign_registry = CommandRegistry::build_default();
    foreign_registry.load_irules();
    let foreign = analysis(source, &foreign_registry, config);
    let other = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
    assert_eq!(
        check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let mut absent = checks.clone();
    for row in &mut absent {
        row.evidence.source_context = None;
    }
    assert_eq!(
        check_diagnostic_actions(&guard, all(), &absent, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let mut prose = checks;
    for row in &mut prose {
        row.message = "another title".to_owned();
    }
    assert_eq!(
        check_diagnostic_actions(&guard, all(), &prose, &disabled, &suppressed),
        actions
    );
}

#[test]
fn original_check_currency_refuses_same_store_changed_availability_and_missing_input() {
    crate::install_surfaces();
    // naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    // This conditional source warning supplies no physical frame or Normal effect.
    let source = "set x hello\nincr x\n";
    let registry = CommandRegistry::build_default();
    let config = LexerConfig::default();
    let (current, unit) = logical_check_issuer(source, &registry, config);
    let input = current.resolved_input.as_ref().unwrap();
    let profile = input.unit_profile();
    let checks = run_all_checks(&unit, registry.facts(), None);
    assert!(
        checks
            .iter()
            .any(|row| row.code == tcl_diagnostics::compiler_checks::DiagCode::S100)
    );
    let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
    let disabled = HashSet::new();
    let suppressed: HashMap<i32, HashSet<String>> = HashMap::new();
    assert_ne!(
        check_diagnostic_actions(&guard, all(), &checks, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let older_context = tcl_registry::model::resolve_environment("tcl8.4")
        .default_context_registry()
        .with_command_store(registry.snapshot().shared_registry());
    let older_input =
        ResolvedAnalysisInput::new(profile, profile, std::sync::Arc::new(older_context), config);
    assert!(std::sync::Arc::ptr_eq(
        input.borrowed_context_registry().commands(),
        older_input.borrowed_context_registry().commands(),
    ));
    assert_ne!(input, &older_input);
    let older = Analyser::new()
        .with_resolved_input(older_input)
        .analyse(source, profile.name);
    let older_guard = DiagnosticEditSource::for_analysis(source, &older).unwrap();
    assert_eq!(
        check_diagnostic_actions(&older_guard, all(), &checks, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
    let mut missing_unit = unit.clone();
    missing_unit.ir_module.source_metadata_input = None;
    let mut missing = checks.clone();
    tcl_diagnostics::compiler_checks::retain_diagnostic_source_context(
        &missing_unit,
        registry.facts(),
        &mut missing,
    );
    assert!(
        missing
            .iter()
            .all(|row| row.evidence.source_context.is_none())
    );
    assert_eq!(
        check_diagnostic_actions(&guard, all(), &missing, &disabled, &suppressed),
        [] as [tcl_ide_edit::CodeAction; 0]
    );
}

#[test]
fn original_diagnostic_source_extents_require_actual_byte_boundaries_and_channel() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    let source = r#"set x "🦀""#;
    let current = Analyser::new().analyse(source, "tcl8.6");
    let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
    let start = u32::try_from(source.find('🦀').unwrap()).unwrap();
    assert!(guard.contains_span(Span::new(start, start + 4)));
    assert!(!guard.contains_span(Span::new(start + 1, start + 4)));
    let end = u32::try_from(source.len()).unwrap();
    assert!(guard.contains_span(Span::new(end, end)));
    assert!(!guard.contains_span(Span::new(end, end + 1)));
    assert!(!current.matches_original_source_image(
        &SourceImage::native(source.as_bytes().to_vec()),
        current.body_lexer_config.unwrap()
    ));
}
