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

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::json;
use tcl_core_types::{DiagCode, Severity};
use tcl_diagnostics::analyser::{self, FILE_SUPPRESS_KEY};
use tcl_dialect::DialectProfile;
use tcl_ide_diagnostics::diagnostic_policy::{
    CodeDecision, Directives, DocumentGates, Finding, OptimiserPolicy, Outcome, Overlap,
    OverlapOwner, OverlapScope, Policy, PolicyBuilder, PolicyLayer, Reason, Report,
    WHOLE_FILE_CODES, apply, dialect_overlaps,
};
use tcl_ide_diagnostics::source_style::{
    DEFAULT_LINE_ENDING, DEFAULT_LINE_LENGTH, StyleDiagnostic, style_diagnostics,
};
use tcl_ide_diagnostics_fixtures::diagnostic_policy::truth_table::{
    Expect, Observed, ObservedState, ROWS, Row, Surface, Want, check, core_report,
};
use tcl_lexer::{LineIndex, Span};
use tcl_model::diagnostic::Producer;
use tcl_optimiser::{Optimisation, profiles::OptimisationProfile};

#[test]
fn default_off_codes_match_the_catalogue() {
    let expected: BTreeSet<_> = DiagCode::ALL
        .iter()
        .copied()
        .filter(|code| !code.is_optimisation() && !code.default_on())
        .collect();
    assert_eq!(PolicyBuilder::new().build().disabled_codes(), expected);
}

#[test]
fn severity_settings_are_case_insensitive_and_reject_unknown_values() {
    let code = DiagCode::W210;
    let span = Span::new(4, 9);
    for (setting, expected) in [
        ("Error", Severity::Error),
        ("WARNING", Severity::Warning),
        ("information", Severity::Info),
        ("info", Severity::Info),
        ("hint", Severity::Hint),
        ("default", Severity::Warning),
        ("", Severity::Warning),
        ("loud", Severity::Warning),
        ("suggestion", Severity::Warning),
    ] {
        let settings = json!({ "diagnosticSeverity": { "W210": setting } });
        let policy = PolicyBuilder::new()
            .layer(PolicyLayer::Global, &settings)
            .build();
        let finding =
            analyser::Diagnostic::new(code, span, "Variable read before set", Severity::Warning);
        let report = apply(vec![Finding::from(finding)], &policy);
        assert_eq!(
            report.shown().next().map(|shown| shown.severity),
            Some(expected),
            "{setting:?}"
        );
    }
}

/// A per-code key turns one code on or off, read case-insensitively and
/// after the `disabled` list, so it wins over `disabled` in the same file —
/// and a project file's `true` turns back on what the global file disabled,
/// which `disabled =` alone could never say.
#[test]
fn a_per_code_key_turns_a_code_on_or_off() {
    use tcl_session::config_ini::{Layer, settings_from_ini};

    let ini = "[diagnostics]\ndisabled = W111\nW242 = true\nw111 = true\n";
    let s = settings_from_ini(ini, Layer::Project);
    assert_eq!(s["diagnostics"], json!({ "W111": true, "W242": true }));

    let global = settings_from_ini("[diagnostics]\ndisabled = W112\n", Layer::Global);
    let project = settings_from_ini("[diagnostics]\nW112 = true\n", Layer::Project);
    let policy = PolicyBuilder::new()
        .layer(PolicyLayer::Global, &global)
        .layer(PolicyLayer::Project, &project)
        .build();
    assert_eq!(policy.code_reason(DiagCode::W112), None);
}

fn optimiser_off() -> Policy {
    let mut policy = Policy::default();
    policy.optimiser.enabled = false;
    policy
}

fn tcl9() -> &'static DialectProfile {
    tcl_catalogue::profile_for_dialect("tcl9.0")
}

fn shown_codes(report: &Report) -> Vec<DiagCode> {
    report.shown().map(|s| s.finding.code).collect()
}

fn outcomes(report: &Report) -> Vec<(DiagCode, Outcome)> {
    report.iter().map(|(f, o)| (f.code, *o)).collect()
}

fn analyser(code: DiagCode, start: u32, end: u32) -> Finding {
    finding(code, Span::new(start, end), Producer::Analyser)
}

fn finding(code: DiagCode, span: Span, producer: Producer) -> Finding {
    Finding {
        diagnostic: tcl_model::diagnostic::Diagnostic {
            code,
            span,
            severity: Severity::Warning,
            message: format!("{code}"),
            fixes: Vec::new(),
            producer,
            reference: None,
        },
        data: None,
    }
}

#[test]
fn a_gap_reason_follows_the_step_order() {
    crate::install_surfaces();
    let mut abstaining = Policy::default();
    abstaining.document.abstain = true;
    assert_eq!(
        abstaining.gap_reason(DiagCode::W210),
        Some(Reason::EncodingAbstention)
    );
    assert_eq!(
        abstaining.gap_reason(DiagCode::W109),
        None,
        "an integrity code survives abstention"
    );

    let text = "# tcl-lsp: disable=W210\nputs $y\n";
    let mut directed = Policy {
        directives: Directives::scan(text, tcl9()),
        ..Policy::default()
    };
    directed.codes.insert(
        DiagCode::W210,
        CodeDecision {
            enabled: false,
            layer: PolicyLayer::Global,
        },
    );
    assert_eq!(
        directed.gap_reason(DiagCode::W210),
        Some(Reason::FileDirective),
        "the file directive is step 3, ahead of the per-code decision"
    );
    assert_eq!(
        directed.gap_reason(DiagCode::W242),
        Some(Reason::DefaultOff)
    );

    directed.document.reporting = false;
    directed.document.abstain = true;
    assert_eq!(
        directed.gap_reason(DiagCode::W210),
        Some(Reason::ReportingOff),
        "reporting off answers before everything"
    );
}

/// A code declared both by name (the analyser's skip holds every code
/// the file directive names) and as a code of a producer the surface did
/// not run is the producer's, whichever is declared first.
#[test]
fn a_producer_not_run_explains_its_codes_in_either_order() {
    crate::install_surfaces();
    let text = "# tcl-lsp: disable=O120\nputs ok\n";
    let policy = Policy {
        directives: Directives::scan(text, tcl9()),
        ..optimiser_off()
    };
    assert!(policy.analyser_skip().contains(&DiagCode::O120));
    let mut analyser_first = apply(Vec::new(), &policy);
    analyser_first.declare_analyser_skip(&policy);
    analyser_first.declare_optimiser_skip(&policy);
    let mut optimiser_first = apply(Vec::new(), &policy);
    optimiser_first.declare_optimiser_skip(&policy);
    optimiser_first.declare_analyser_skip(&policy);
    assert_eq!(analyser_first, optimiser_first);
    assert!(
        !analyser_first
            .gaps()
            .any(|(code, _)| code == DiagCode::O120),
        "O120 is the optimiser's row's, not a gap of its own"
    );
    assert!(
        analyser_first
            .not_run()
            .iter()
            .any(|row| row.reason == Reason::FileDirective && row.codes == [DiagCode::O120])
    );
}

/// A producer the surface did not run is one row per reason: a code an
/// earlier step decides — the file directive here — leaves the switch's
/// row for a row of its own, and a code some finding carries is in
/// neither.
#[test]
fn a_producer_not_run_is_one_row_per_reason() {
    crate::install_surfaces();
    let text = "# tcl-lsp: disable=O120\nputs ok\n";
    let policy = Policy {
        directives: Directives::scan(text, tcl9()),
        ..optimiser_off()
    };
    let mut report = apply(
        vec![finding(
            DiagCode::O101,
            Span::new(0, 1),
            Producer::Optimiser,
        )],
        &policy,
    );
    report.declare_optimiser_skip(&policy);
    let rows = report.not_run();
    let row = |reason: Reason| {
        rows.iter()
            .find(|row| row.reason == reason)
            .unwrap_or_else(|| panic!("no {reason} row: {rows:?}"))
    };
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(row(Reason::FileDirective).codes, vec![DiagCode::O120]);
    let switched = &row(Reason::OptimiserOff).codes;
    assert!(!switched.contains(&DiagCode::O120), "{switched:?}");
    assert!(
        !switched.contains(&DiagCode::O101),
        "a code a finding carries is no row's: {switched:?}"
    );
    assert_eq!(
        report.reason_for(DiagCode::O120, Span::new(0, 1)),
        Some(Reason::FileDirective)
    );
}

#[test]
fn a_producer_owns_the_document_without_a_finding_of_its_own() {
    crate::install_surfaces();
    let policy = Policy {
        overlaps: dialect_overlaps(
            tcl_catalogue::profile_for_dialect("sslictcl"),
            tcl_ide_sslictcl::FINDING_SOURCES,
        ),
        ..Policy::default()
    };
    let findings = vec![
        analyser(DiagCode::W123, 0, 4),
        analyser(DiagCode::E003, 5, 9),
    ];
    let report = apply(findings, &policy);
    assert_eq!(
        report.reason_for(DiagCode::W123, Span::new(0, 4)),
        Some(Reason::Overlap {
            owner: OverlapOwner::Producer(Producer::SslicTcl)
        })
    );
    assert_eq!(shown_codes(&report), vec![DiagCode::E003]);
}

#[test]
fn abstention_keeps_the_integrity_codes_and_beats_a_directive() {
    crate::install_surfaces();
    let text = "# noqa\nset x 1   \n";
    let findings = vec![
        finding(DiagCode::W109, Span::new(0, 0), Producer::SourceDecode),
        finding(DiagCode::W107, Span::new(0, 3), Producer::SourceDecode),
        analyser(DiagCode::W305, 0, 1),
        finding(DiagCode::W112, Span::new(14, 17), Producer::SourceStyle),
        analyser(DiagCode::W210, 7, 10),
    ];
    let policy = Policy {
        document: DocumentGates {
            abstain: true,
            ..DocumentGates::default()
        },
        directives: Directives::scan(text, tcl9()),
        ..Policy::default()
    };
    let report = apply(findings, &policy);
    assert_eq!(
        shown_codes(&report),
        vec![DiagCode::W109, DiagCode::W107, DiagCode::W305]
    );
    // The `# noqa` covers line 1 too, but abstention is the reason.
    assert_eq!(
        report.reason_for(DiagCode::W210, Span::new(7, 10)),
        Some(Reason::EncodingAbstention)
    );
    assert_eq!(
        report.reason_for(DiagCode::W112, Span::new(14, 17)),
        Some(Reason::EncodingAbstention)
    );
}

#[test]
fn directives_beat_the_layers_and_the_inline_one_is_reported_first() {
    crate::install_surfaces();
    // Line 0 carries the file directive for W112; line 2 (`puts $y`)
    // carries an inline `# noqa` for W210; the project layer enables
    // both codes and the global layer disables W111.
    let text = "# tcl-lsp: disable=W112\n# noqa: W210\nputs $y\nset z 1   \n";
    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Global,
            &json!({"diagnostics": {"W111": false}}),
        )
        .layer(
            PolicyLayer::Project,
            &json!({"diagnostics": {"W210": true, "W112": true}}),
        )
        .directives(Directives::scan(text, tcl9()))
        .build();
    let findings = vec![
        analyser(DiagCode::W210, 37, 44),
        finding(DiagCode::W112, Span::new(52, 55), Producer::SourceStyle),
        finding(DiagCode::W111, Span::new(45, 55), Producer::SourceStyle),
    ];
    let report = apply(findings, &policy);
    assert_eq!(
        outcomes(&report),
        vec![
            (
                DiagCode::W210,
                Outcome::Suppressed(Reason::InlineDirective { line: 2 })
            ),
            (DiagCode::W112, Outcome::Suppressed(Reason::FileDirective)),
            (
                DiagCode::W111,
                Outcome::Suppressed(Reason::Disabled(PolicyLayer::Global))
            ),
        ]
    );
}

#[test]
fn production_skip_never_skips_a_fact_code() {
    crate::install_surfaces();
    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Editor,
            &json!({ "diagnostics": { "W100": false, "W210": false } }),
        )
        .build();
    let skip = policy.production_skip();
    assert!(!skip.contains(&DiagCode::W100), "W100 is read as a fact");
    assert!(skip.contains(&DiagCode::W210));
    assert_eq!(
        policy.code_reason(DiagCode::W100),
        Some(Reason::Disabled(PolicyLayer::Editor)),
        "the policy step still hides it"
    );
    assert!(policy.disabled_codes().contains(&DiagCode::W100));
    // A top-of-file directive the analyser folds is the analyser's own
    // skip, fact code or not.
    let text = "# tcl-lsp: disable=W100\nputs ok\n";
    let directed = Policy {
        directives: Directives::scan(text, tcl9()),
        ..Policy::default()
    };
    assert!(directed.analyser_skip().contains(&DiagCode::W100));
}

#[test]
fn the_analyser_skip_adds_the_codes_the_file_directive_names() {
    crate::install_surfaces();
    let text = "# tcl-lsp: disable=W210, *\nputs $y\n";
    let policy = Policy {
        directives: Directives::scan(text, tcl9()),
        ..Policy::default()
    };
    let production = policy.production_skip();
    let analyser = policy.analyser_skip();
    assert!(!production.contains(&DiagCode::W210));
    assert!(analyser.contains(&DiagCode::W210));
    let mut expected = production;
    expected.insert(DiagCode::W210);
    assert_eq!(
        analyser, expected,
        "`*` names no code, so it adds nothing to the skip"
    );
}

#[test]
fn the_optimiser_gates_fire_in_order_and_after_a_directive() {
    crate::install_surfaces();
    let text = "set x 1\n# noqa: O109\nset y 2\n";
    let rewrite = |code: DiagCode, start: u32, end: u32| {
        Finding::from(Optimisation::new(
            code,
            "rewrite",
            Span::new(start, end),
            "x",
        ))
    };
    let findings = vec![
        rewrite(DiagCode::O114, 0, 7),
        rewrite(DiagCode::O109, 21, 28),
        analyser(DiagCode::W210, 0, 7),
    ];
    let off = Policy {
        optimiser: OptimiserPolicy {
            enabled: false,
            ..OptimiserPolicy::for_profile(OptimisationProfile::Full)
        },
        ..Policy::default()
    };
    let report = apply(findings.clone(), &off);
    assert_eq!(
        report.reason_for(DiagCode::O114, Span::new(0, 7)),
        Some(Reason::OptimiserOff)
    );
    assert_eq!(shown_codes(&report), vec![DiagCode::W210]);

    let readability = Policy {
        optimiser: OptimiserPolicy::for_profile(OptimisationProfile::Readability),
        directives: Directives::scan(text, tcl9()),
        ..Policy::default()
    };
    let report = apply(findings, &readability);
    assert_eq!(
        report.reason_for(DiagCode::O114, Span::new(0, 7)),
        None,
        "a readability rewrite shows under the readability profile"
    );
    assert_eq!(
        report.reason_for(DiagCode::O109, Span::new(21, 28)),
        Some(Reason::InlineDirective { line: 2 }),
        "the directive is reported ahead of the profile"
    );
    let no_directive = Policy {
        directives: Directives::none(),
        ..readability
    };
    let report = apply(
        vec![Finding::from(Optimisation::new(
            DiagCode::O109,
            "dead store",
            Span::new(21, 28),
            "",
        ))],
        &no_directive,
    );
    assert_eq!(
        report.reason_for(DiagCode::O109, Span::new(21, 28)),
        Some(Reason::OptimiserProfile {
            profile: OptimisationProfile::Readability
        })
    );
}

#[test]
fn the_style_pass_through_apply_keeps_the_orchestrator_rules() {
    crate::install_surfaces();
    // What the style pass used to decide for itself: a line-0 `*`
    // hides the line-0 W112 but never the file-level W118; a file
    // directive hides a named code; a disabled set hides a code.
    let src = "set x 1   \r\n";
    let style = style_diagnostics(src, DEFAULT_LINE_LENGTH, DEFAULT_LINE_ENDING, None, tcl9());
    let codes: Vec<DiagCode> = style.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec![DiagCode::W112, DiagCode::W118]);
    let line_index = LineIndex::new_lsp(src);
    let findings = |style: &[StyleDiagnostic]| -> Vec<Finding> {
        style
            .iter()
            .cloned()
            .map(|d| Finding::from_style(d, src, &line_index))
            .collect()
    };

    let mut inline: HashMap<i32, HashSet<String>> = HashMap::new();
    inline.insert(0, std::iter::once("*".to_owned()).collect());
    let policy = Policy {
        directives: Directives::new(inline, src),
        ..Policy::default()
    };
    let report = apply(findings(&style), &policy);
    assert_eq!(shown_codes(&report), vec![DiagCode::W118]);

    let mut file: HashMap<i32, HashSet<String>> = HashMap::new();
    file.insert(
        FILE_SUPPRESS_KEY,
        std::iter::once("W112".to_owned()).collect(),
    );
    let policy = Policy {
        directives: Directives::new(file, src),
        ..Policy::default()
    };
    assert_eq!(
        shown_codes(&apply(findings(&style), &policy)),
        vec![DiagCode::W118]
    );

    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Editor,
            &json!({"diagnostics": {"W118": false}}),
        )
        .build();
    let report = apply(findings(&style), &policy);
    assert_eq!(shown_codes(&report), vec![DiagCode::W112]);
    assert_eq!(
        report.reason_for(DiagCode::W118, Span::new(0, 0)),
        Some(Reason::Disabled(PolicyLayer::Editor))
    );
}

#[test]
fn the_wildcard_reaches_both_directive_spellings() {
    crate::install_surfaces();
    let inline = "# noqa\nset x 1   \n";
    let report = apply(
        vec![
            analyser(DiagCode::W210, 7, 10),
            finding(DiagCode::W112, Span::new(14, 17), Producer::SourceStyle),
        ],
        &Policy {
            directives: Directives::scan(inline, tcl9()),
            ..Policy::default()
        },
    );
    assert!(report.shown().next().is_none(), "{:?}", outcomes(&report));
    let file = "# tcl-lsp: disable=*\nset x 1   \n";
    let report = apply(
        vec![
            analyser(DiagCode::W210, 21, 24),
            finding(DiagCode::W118, Span::new(0, 0), Producer::SourceStyle),
        ],
        &Policy {
            directives: Directives::scan(file, tcl9()),
            ..Policy::default()
        },
    );
    assert!(
        report
            .iter()
            .all(|(_, o)| *o == Outcome::Suppressed(Reason::FileDirective))
    );
}

#[test]
fn directives_answer_inline_before_file_and_skip_inline_for_whole_file_codes() {
    crate::install_surfaces();
    let text = "# tcl-lsp: disable=W112\n# noqa\nset x 1   \nputs $y\n";
    let directives = Directives::scan(text, tcl_catalogue::profile_for_dialect("tcl9.0"));
    // `set x 1   ` is line 2, bytes 31..41; `puts $y` is line 3, 42..49.
    assert_eq!(
        directives.reason_for(DiagCode::W210, Span::new(31, 41)),
        Some(Reason::InlineDirective { line: 2 })
    );
    // Both directives cover W112 on line 2; the inline one is reported.
    assert_eq!(
        directives.reason_for(DiagCode::W112, Span::new(38, 41)),
        Some(Reason::InlineDirective { line: 2 })
    );
    assert_eq!(
        directives.reason_for(DiagCode::W112, Span::new(42, 49)),
        Some(Reason::FileDirective)
    );
    assert_eq!(
        directives.reason_for(DiagCode::W210, Span::new(42, 49)),
        None
    );
    // A whole-file code ignores the inline bucket and honours the file one.
    let mut lines: HashMap<i32, HashSet<String>> = HashMap::new();
    lines.insert(0, std::iter::once("*".to_owned()).collect());
    let inline_only = Directives::new(lines.clone(), "a\r\nb\r\n");
    assert_eq!(
        inline_only.reason_for(DiagCode::W118, Span::new(0, 0)),
        None
    );
    assert_eq!(
        inline_only.reason_for(DiagCode::W111, Span::new(0, 0)),
        Some(Reason::InlineDirective { line: 0 })
    );
    lines.insert(
        FILE_SUPPRESS_KEY,
        std::iter::once("W118".to_owned()).collect(),
    );
    let with_file = Directives::new(lines, "a\r\nb\r\n");
    assert_eq!(
        with_file.reason_for(DiagCode::W118, Span::new(0, 0)),
        Some(Reason::FileDirective)
    );
    for code in WHOLE_FILE_CODES {
        assert!(!code.is_optimisation(), "{code}");
    }
}

#[test]
fn directives_scan_reads_both_directive_spellings() {
    crate::install_surfaces();
    let text = "# tcl-lsp: disable=W111, O114\nset a 1\n# noqa: W210\nputs $b\n";
    let directives = Directives::scan(text, tcl_catalogue::profile_for_dialect("tcl9.0"));
    let file = &directives.lines()[&FILE_SUPPRESS_KEY];
    assert!(file.contains("W111") && file.contains("O114"));
    assert!(directives.lines()[&3].contains("W210"));
    assert_eq!(
        directives.file_reason(DiagCode::W111),
        Some(Reason::FileDirective)
    );
    assert_eq!(directives.file_reason(DiagCode::W112), None);
    let span = Span::new(51, 58);
    assert_eq!(
        directives.reason_for(DiagCode::W210, span),
        Some(Reason::InlineDirective { line: 3 })
    );
    let analysis = analyser::Analyser::new().analyse(text, "tcl9.0");
    let from_analysis = Directives::from_analysis(&analysis, text);
    assert_eq!(
        from_analysis.reason_for(DiagCode::W210, span),
        Some(Reason::InlineDirective { line: 3 })
    );
    assert_eq!(
        from_analysis.file_reason(DiagCode::W111),
        Some(Reason::FileDirective)
    );
    assert_eq!(Directives::none().reason_for(DiagCode::W210, span), None);
}

#[test]
fn the_overlap_table_follows_the_dialect() {
    crate::install_surfaces();
    let plain = dialect_overlaps(
        tcl_catalogue::profile_for_dialect("tcl9.0"),
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    assert_eq!(plain, Policy::default().overlaps);
    assert_eq!(
        plain[0],
        Overlap {
            owner: OverlapOwner::Code(DiagCode::W110),
            superseded: DiagCode::O120,
            scope: OverlapScope::WithinSpan,
        }
    );
    let sslic = dialect_overlaps(
        tcl_catalogue::profile_for_dialect("sslictcl"),
        tcl_ide_sslictcl::FINDING_SOURCES,
    );
    assert!(sslic.contains(&Overlap {
        owner: OverlapOwner::Producer(Producer::SslicTcl),
        superseded: DiagCode::W123,
        scope: OverlapScope::Document,
    }));
    let built = PolicyBuilder::new()
        .dialect(
            tcl_catalogue::profile_for_dialect("sslictcl"),
            tcl_ide_sslictcl::FINDING_SOURCES,
        )
        .build();
    assert_eq!(built.overlaps, sslic);
}

#[test]
fn w153_uses_file_and_editor_suppression_policy() {
    crate::install_surfaces();
    let source = "# tcl-lsp: stub db_eval {sql script:body}\n";
    let analysis = analyser::Analyser::new().analyse(source, "tcl8.6");
    let finding = Finding::from(
        analysis
            .diagnostics
            .into_iter()
            .find(|diagnostic| diagnostic.code == DiagCode::W153)
            .expect("unbounded stub emits W153"),
    );
    assert_eq!(
        apply(vec![finding.clone()], &Policy::default())
            .shown()
            .count(),
        1
    );

    let editor = PolicyBuilder::new()
        .layer(
            PolicyLayer::Editor,
            &json!({"diagnostics": {"W153": false}}),
        )
        .build();
    assert_eq!(
        apply(vec![finding.clone()], &editor)
            .suppressed()
            .next()
            .map(|(_, reason)| reason),
        Some(Reason::Disabled(PolicyLayer::Editor)),
    );

    let prefix = "# tcl-lsp: disable=W153\n";
    let directed_source = format!("{prefix}{source}");
    let mut directed_finding = finding;
    let offset = u32::try_from(prefix.len()).unwrap();
    directed_finding.span = Span::new(
        directed_finding.span.start() + offset,
        directed_finding.span.end() + offset,
    );
    let file = PolicyBuilder::new()
        .directives(Directives::scan(
            &directed_source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        ))
        .build();
    assert_eq!(
        apply(vec![directed_finding], &file)
            .suppressed()
            .next()
            .map(|(_, reason)| reason),
        Some(Reason::FileDirective),
    );
    assert!(
        !analyser::Analyser::new()
            .analyse(&directed_source, "tcl8.6")
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::W153),
        "the analyser's file-level skip agrees with the policy report",
    );
}

/// Every finding of `report` and every gap, as observations — the lines on
/// the client's line model over `text`.
fn observed_in(text: &str, report: &Report) -> Vec<Observed> {
    let line_index = LineIndex::new_lsp(text);
    let mut observed: Vec<Observed> = report
        .iter()
        .map(|(finding, outcome)| Observed {
            code: finding.code,
            line: Some(line_index.line_at(finding.span.start()) + 1),
            state: match outcome {
                Outcome::Shown { severity, .. } => ObservedState::Shown(Some(*severity)),
                Outcome::Suppressed(reason) => ObservedState::Suppressed(reason.to_string()),
            },
        })
        .collect();
    observed.extend(report.gaps().map(|(code, reason)| Observed {
        code,
        line: None,
        state: ObservedState::Suppressed(reason.to_string()),
    }));
    for row in report.not_run() {
        observed.extend(row.codes.iter().map(|&code| Observed {
            code,
            line: None,
            state: ObservedState::NotRun {
                producer: row.producer.as_str().to_owned(),
                reason: row.reason.to_string(),
            },
        }));
    }
    observed
}

#[test]
fn every_row_holds_in_the_core_report() {
    crate::install_surfaces();
    let mut failures: Vec<String> = Vec::new();
    for row in ROWS {
        let (text, report) = core_report(row, |source, dialect, registry, skip| {
            let findings = tcl_cli_support::diagnostics::standalone_findings(
                &tcl_cli_support::diagnostics::StandaloneDocument {
                    source,
                    file_path: None,
                    dialect,
                    registry,
                    pack_overlay: 0,
                    external_call_sites: None,
                    script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
                    defer_file_suppressions: false,
                },
                skip,
            );
            (findings.analysis, findings.produced)
        });
        if let Err(failure) = check(row, Surface::Core, &observed_in(&text, &report)) {
            failures.push(failure);
            continue;
        }
        // The core report keeps the typed reason, so the inline
        // directive's line is checked here too; the rendered spelling
        // leaves it to the finding's own row.
        let line_index = LineIndex::new_lsp(&text);
        for expect in holding_on(row, Surface::Core) {
            let Want::Suppressed(want) = expect.want else {
                continue;
            };
            let typed = report.suppressed().any(|(finding, reason)| {
                finding.code == expect.code
                    && Some(line_index.line_at(finding.span.start()) + 1) == expect.line
                    && reason == want
            });
            if !typed {
                failures.push(format!(
                    "row `{}`: no {} at line {:?} suppressed as {want:?}",
                    row.name, expect.code, expect.line
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The expectations that hold on `surface`: a defect's `today` where it
/// names the surface, else the row's own.
fn holding_on(row: &Row, surface: Surface) -> &'static [Expect] {
    row.defects
        .iter()
        .find(|defect| defect.surfaces.contains(&surface))
        .map_or(row.expect, |defect| defect.today)
}
