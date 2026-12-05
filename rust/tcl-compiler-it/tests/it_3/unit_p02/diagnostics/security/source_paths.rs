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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security/source_paths.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::analyser::Diagnostic;
use tcl_diagnostics::analyser::DiagnosticSubject;
use tcl_diagnostics::analyser::Severity;
use tcl_model::input::ResolvedAnalysisInput;

fn input(context: Arc<tcl_registry::model::ContextRegistry>) -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    input
}
fn current_input(dialect: &str) -> ResolvedAnalysisInput {
    input(tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry())
}
fn analyse(source: &str, input: &ResolvedAnalysisInput) -> Analyser {
    let mut analyser = Analyser::new().with_resolved_input(input.clone());
    analyser.result = analyser.analyse(source, "tcl");
    analyser
}
fn findings(result: &AnalysisResult, code: DiagCode) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|finding| finding.code == code)
        .collect()
}
#[test]
fn original_path_advice_keeps_alias_captures_literal_modes_and_unicode_spans() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let input = current_input("tcl8.6");
    for (source, code, argument, written, operand) in [
        (
            "interp alias {} channel {} open; channel \"pré $path\"",
            DiagCode::W103,
            0,
            Some(0),
            "\"pré $path\"",
        ),
        (
            "interp alias {} channel {} open {|literal}; channel $mode",
            DiagCode::W103,
            0,
            None,
            "{|literal}",
        ),
        (
            "interp alias {} load {} source -encoding utf-8; load \"rép/$path\"",
            DiagCode::W300,
            2,
            Some(0),
            "\"rép/$path\"",
        ),
        (
            "rename source Held; Held $path",
            DiagCode::W300,
            0,
            Some(0),
            "$path",
        ),
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, code);
        assert_eq!(
            diagnostics.len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        assert_eq!(&source[diagnostics[0].span.as_range()], operand);
        assert_eq!(
            diagnostics[0].severity,
            if written.is_none() {
                Severity::Hint
            } else {
                Severity::Warning
            }
        );
        let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
            panic!("original typed path subject")
        };
        assert_eq!(subject.argument(), Some(argument));
        assert_eq!(subject.written_argument(), written);
    }
    for (source, code) in [
        ("open {|literal} $mode", DiagCode::W103),
        ("open {literal.txt} $mode", DiagCode::W103),
        ("socket $host 80", DiagCode::W103),
        ("source -encoding $encoding literal.tcl", DiagCode::W300),
    ] {
        let diagnostics = analyse(source, &input);
        let expected = usize::from(source.starts_with("open {|"));
        assert_eq!(
            findings(&diagnostics.result, code).len(),
            expected,
            "{source}"
        );
        if expected == 1 {
            assert_eq!(
                findings(&diagnostics.result, code)[0].severity,
                Severity::Hint
            );
        }
    }
}

#[test]
fn original_path_advice_respects_known_targets_options_and_actual_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let current = current_input("tcl8.6");
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(current.context_registry().commands())),
    );
    assert!(Arc::ptr_eq(
        current.context_registry().commands(),
        older.commands()
    ));
    assert_eq!(
        findings(
            &analyse("source -encoding utf-8 $path", &current).result,
            DiagCode::W300
        )
        .len(),
        1
    );
    assert_eq!(
        findings(
            &analyse("source -encoding utf-8 $path", &input(older)).result,
            DiagCode::W300
        ),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    assert_eq!(
        findings(
            &analyse("source -nopkg $path", &current_input("tcl9.0")).result,
            DiagCode::W300
        )
        .len(),
        1
    );
    assert_eq!(
        findings(
            &analyse("source -nopkg $path", &current).result,
            DiagCode::W300
        ),
        [] as [&tcl_diagnostics::analyser::types::Diagnostic; 0]
    );
    for (source, code) in [
        ("proc open args {return CUSTOM}; open $path", DiagCode::W103),
        (
            "interp alias {} channel {} open; rename open Held; channel $path",
            DiagCode::W103,
        ),
        (
            "namespace eval custom {proc source args {return CUSTOM}}; custom::source $path",
            DiagCode::W300,
        ),
        (
            "interp alias {} load {} source; rename source {}; load $path",
            DiagCode::W300,
        ),
        ("source -enc utf-8 $path", DiagCode::W300),
        ("source $option utf-8 $path", DiagCode::W300),
        ("source {*}$paths", DiagCode::W300),
    ] {
        let analyser = analyse(source, &current);
        assert!(
            findings(&analyser.result, code).is_empty(),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
    }
}

#[test]
fn original_path_values_use_the_complete_cu_at_the_written_source_point() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input("tcl8.6");
    for (source, call, code, expected) in [
        (
            "proc f {} {set p literal.txt; open $p}",
            "open $p",
            DiagCode::W103,
            None,
        ),
        (
            "proc f {} {set p {|literal}; open $p}",
            "open $p",
            DiagCode::W103,
            Some(Severity::Hint),
        ),
        (
            "interp alias {} store {} set; proc f {} {store p lib.tcl; source $p}",
            "source $p",
            DiagCode::W300,
            None,
        ),
        (
            "interp alias {} load {} source -encoding utf-8; proc f {} {set p lib.tcl; load $p}",
            "load $p",
            DiagCode::W300,
            None,
        ),
        (
            "proc f {} {set {$p} {|literal}; open ${$p}}",
            "open ${$p}",
            DiagCode::W103,
            Some(Severity::Hint),
        ),
        (
            "proc f {} {set scalar(open {|literal}; open ${scalar(open}}",
            "open ${scalar(open}",
            DiagCode::W103,
            Some(Severity::Hint),
        ),
    ] {
        let analyser = analyse(source, &input);
        let diagnostics = findings(&analyser.result, code);
        assert_eq!(
            diagnostics.len(),
            usize::from(expected.is_some()),
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        if let Some(severity) = expected {
            assert_eq!(diagnostics[0].severity, severity);
            let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
                panic!("proven source subject")
            };
            assert_eq!(
                subject.supplemental_literals(),
                &[(0, "|literal".to_owned())]
            );
            assert_eq!(
                &source[diagnostics[0].span.as_range()],
                call.strip_prefix("open ").unwrap()
            );
        }
    }
    for source in [
        "proc f {p} {open $p}",
        "proc f {} {set p literal.txt; set p $unknown; open $p}",
        "proc set args {return CUSTOM}; proc f {} {set p literal.txt; open $p}",
    ] {
        let analyser = analyse(source, &input);
        assert_eq!(
            findings(&analyser.result, DiagCode::W103).len(),
            1,
            "{source}: {:?}",
            analyser.result.diagnostics
        );
        assert_eq!(
            findings(&analyser.result, DiagCode::W103)[0].severity,
            Severity::Warning
        );
    }
}

#[test]
fn original_source_path_warning_keeps_a_proven_option_and_unproven_filename() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input("tcl8.6");
    let source = "proc f {path} {set option -encoding; source $option utf-8 $path}";
    let analyser = analyse(source, &input);
    let diagnostics = findings(&analyser.result, DiagCode::W300);
    assert_eq!(
        diagnostics.len(),
        1,
        "a proven option retains the unproven path warning"
    );
    let Some(DiagnosticSubject::RegistrySource(subject)) = diagnostics[0].subject() else {
        panic!("selected file form")
    };
    assert_eq!(subject.argument(), Some(2));
    assert_eq!(
        subject.supplemental_literals(),
        &[(0, "-encoding".to_owned())]
    );
}

#[test]
fn original_path_advice_has_whole_source_and_per_item_value_parity() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = current_input("tcl8.6");
    for source in [
        "proc f {} {set p {|literal}; open $p}",
        "proc f {} {set p lib.tcl; source $p}",
        "interp alias {} channel {} open; proc f {p} {channel $p}",
    ] {
        let whole = analyse(source, &input);
        let mut incremental = Analyser::new().with_resolved_input(input.clone());
        let incremental = incremental.analyse_per_item(source, "tcl");
        for code in [DiagCode::W103, DiagCode::W300] {
            assert_eq!(
                findings(&whole.result, code),
                findings(&incremental, code),
                "{source}"
            );
        }
    }
}
