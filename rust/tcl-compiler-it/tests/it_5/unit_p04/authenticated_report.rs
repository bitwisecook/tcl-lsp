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

//! Moved from `tcl-compiler/src/analyser/authenticated_report.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::AnalysisReportComparison;
use tcl_compiler::analyser::AnalysisReportUnavailable;
use tcl_compiler::analyser::AuthenticatedAnalysisReport;
use tcl_compiler::analyser::*;
mod capture_controls {
    use std::sync::Arc;
    use std::sync::Mutex;
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::AnalysisReportComparison;
    use tcl_compiler::analyser::AnalysisReportUnavailable;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::AuthenticatedAnalysisReport;
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::authenticated_report::body_correspondence::ReportBodyCorrespondence;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::authenticated_report::body_correspondence::ReportBodyInventory;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::authenticated_report::*;
    use tcl_compiler::analyser::*;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::command_binding::OriginalSourceAnalysisOwner;
    use tcl_compiler::command_binding::RetainedSourceModuleBindings;
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_compiler::compilation_unit::OriginalOptimiserSourceOrigin;
    use tcl_lexer::SourceImage;
    use tcl_registry::CommandRegistry;
    use tcl_registry::RegistrySnapshot;

    #[cfg(any())] // P04-TODO
    fn actual_report() -> AuthenticatedAnalysisReport {
        let report = Analyser::new().analyse_for_report("set value VALUE", "tcl8.6");
        assert!(
            report.current_capture().is_ok(),
            "a genuine diagnostics CU is required"
        );
        report
    }

    #[test]
    fn recursive_call_keeps_the_unused_empty_procedures_actual_report_owner() {
        crate::install_surfaces();
        const DECLARATIONS: &str = r"proc fib {n} {
    if {$n < 2} { return $n }
    return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}]
}
proc empty {} {}
";
        for call in ["", "puts [fib 0]", "puts [fib 20]"] {
            let source = format!("{DECLARATIONS}{call}\n");
            let first = Analyser::new().analyse_for_report(&source, "tcl8.6");
            let second = Analyser::new().analyse_for_report(&source, "tcl8.6");
            assert_eq!(
                first.compare(&first),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                second.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                first.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn report_capture_self_comparison_requires_complete_current_owners() {
        crate::install_surfaces();
        let report = actual_report();
        assert_eq!(report.analysis(), report.analysis());
        assert_eq!(report.compare(&report), AnalysisReportComparison::Equal);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn actual_e003_subjects_join_their_current_diagnostic_output_owners() {
        crate::install_surfaces();
        let source = "proc retained {} {}\nretained EXTRA";
        let mut analyser = Analyser::new();
        let left = analyser.analyse_for_report(source, "tcl8.6");
        let right = analyser.analyse_for_report(source, "tcl8.6");
        assert!(
            left.analysis.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic.subject,
                Some(tcl_compiler::analyser::DiagnosticSubject::UserSourceArity(
                    _
                ))
            )),
            "genuine original user arity producer required"
        );
        assert!(left.current_capture().is_ok());
        assert!(right.current_capture().is_ok());
        assert_eq!(left.compare(&right), AnalysisReportComparison::Equal);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn e003_equal_source_foreign_diagnostic_attachment_is_unavailable() {
        crate::install_surfaces();
        let source = "proc retained {} {}\nretained EXTRA";
        let mut left = Analyser::new().analyse_for_report(source, "tcl8.6");
        let right = Analyser::new().analyse_for_report(source, "tcl8.6");
        let foreign = Analyser::new().analyse_for_report(source, "tcl8.6");
        assert!(
            !Arc::ptr_eq(
                &left.current_capture().unwrap().realm_owner,
                &foreign.current_capture().unwrap().realm_owner
            ),
            "independent actual analysis issuers required"
        );
        let subject = foreign
            .analysis
            .diagnostics
            .iter()
            .find_map(|diagnostic| match &diagnostic.subject {
                Some(tcl_compiler::analyser::DiagnosticSubject::UserSourceArity(subject)) => {
                    Some(subject.clone())
                }
                _ => None,
            })
            .expect("genuine E003 source subject");
        let target = left
            .analysis
            .diagnostics
            .iter_mut()
            .find(|diagnostic| {
                matches!(
                    &diagnostic.subject,
                    Some(tcl_compiler::analyser::DiagnosticSubject::UserSourceArity(
                        _
                    ))
                )
            })
            .unwrap();
        target.subject = Some(tcl_compiler::analyser::DiagnosticSubject::UserSourceArity(
            subject,
        ));
        assert!(
            left.current_capture().is_ok(),
            "outer output owner alone does not authenticate a transplanted subject"
        );
        assert_eq!(
            left.compare(&right),
            AnalysisReportComparison::Unavailable(
                AnalysisReportUnavailable::CompleteFieldCorrespondenceUnavailable
            )
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn genuine_hosted_event_report_retains_a_separate_actual_domain() {
        crate::install_surfaces();
        for source in [
            "when HTTP_REQUEST { set value VALUE }",
            "::when HTTP_REQUEST { set value VALUE }",
        ] {
            let report = Analyser::new().analyse_for_report(source, "f5-irules");
            let capture = report
                .current_capture()
                .expect("actual hosted diagnostics CU");
            assert!(capture.input.has_hosted_source_name_context());
            assert!(capture.bodies.hosted_domain_for_test());
            assert_eq!(report.compare(&report), AnalysisReportComparison::Equal);
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn changed_plain_report_value_is_a_difference_after_current_owners_join() {
        crate::install_surfaces();
        let left = actual_report();
        let mut right = actual_report();
        right.analysis.library_versions.tool_version = Some("VERSION".into());
        assert_eq!(
            left.compare(&right),
            AnalysisReportComparison::Different {
                field: "library_versions"
            }
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn report_capture_rejects_equal_source_foreign_output_attachment() {
        crate::install_surfaces();
        let mut report = actual_report();
        let foreign = actual_report();
        report.analysis.command_realm = foreign.analysis.command_realm;
        assert_eq!(
            report.current_capture().err(),
            Some(AnalysisReportUnavailable::CurrentOwnerUnavailable)
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn report_capture_requires_its_actual_source_build_request() {
        crate::install_surfaces();
        let mut report = actual_report();
        let foreign = actual_report();
        report.analysis.optimiser_source_origin = foreign.analysis.optimiser_source_origin;
        assert_eq!(
            report.current_capture().err(),
            Some(AnalysisReportUnavailable::CurrentOwnerUnavailable)
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn report_capture_rejects_changed_producer_facts_and_unavailable_output() {
        crate::install_surfaces();
        let mut report = actual_report();
        report
            .analysis
            .object_handle_facts
            .any_scope
            .insert("changed".into(), std::collections::HashSet::default());
        assert_eq!(
            report.current_capture().err(),
            Some(AnalysisReportUnavailable::ChangedProducedFacts)
        );
        let mut unavailable = actual_report();
        unavailable.analysis.body_lexer_config = None;
        assert_eq!(
            unavailable.current_capture().err(),
            Some(AnalysisReportUnavailable::CurrentOwnerUnavailable)
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn completed_report_request_cannot_capture_a_later_ordinary_analysis() {
        crate::install_surfaces();
        let mut analyser = Analyser::new();
        let report = analyser.analyse_for_report("set value VALUE", "tcl8.6");
        assert!(report.current_capture().is_ok());
        assert!(analyser.authenticated_report_request.is_none());
        let ordinary = analyser.analyse("set other OTHER", "tcl8.6");
        assert!(analyser.authenticated_report_request.is_none());
        assert!(report.current_capture().is_ok());
        assert!(report.analysis().resolved_input.is_some());
        assert!(!ordinary.all_variables.is_empty());
    }

    fn native_dispatch_original_prefix(command_count: Option<usize>) -> &'static str {
        let source =
            include_str!("../../../../../samples/wasm/t3-procs/35_native_dispatch_matrix.tcl");
        let config = tcl_lexer::LexerConfig::from_grammar(
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6)
                .lexer_grammar,
        );
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
        assert!(
            commands.len() > 17,
            "complete original native dispatch fixture"
        );
        let first_call = usize::try_from(commands[16].span.start()).unwrap();
        let following = usize::try_from(commands[17].span.start()).unwrap();
        assert_eq!(&source[first_call..following], "puts [fib 20]\n\n");
        let end = command_count.map_or(source.len(), |count| {
            usize::try_from(commands[count].span.start()).unwrap()
        });
        &source[..end]
    }

    #[cfg(any())] // P04-TODO
    fn assert_native_dispatch_report_owner(source: &str) {
        let report = Analyser::new().analyse_for_report(source, "tcl8.6");
        assert!(
            report.current_capture().is_ok(),
            "complete original native dispatch source needs its actual report owner: {report:?}"
        );
        assert_eq!(report.compare(&report), AnalysisReportComparison::Equal);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn native_dispatch_first_16_declarations_keep_actual_report_owners() {
        crate::install_surfaces();
        assert_native_dispatch_report_owner(native_dispatch_original_prefix(Some(16)));
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn native_dispatch_first_call_keeps_actual_report_owners() {
        crate::install_surfaces();
        assert_native_dispatch_report_owner(native_dispatch_original_prefix(Some(17)));
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn native_dispatch_complete_fixture_keeps_actual_report_owners() {
        crate::install_surfaces();
        assert_native_dispatch_report_owner(native_dispatch_original_prefix(None));
    }
}
