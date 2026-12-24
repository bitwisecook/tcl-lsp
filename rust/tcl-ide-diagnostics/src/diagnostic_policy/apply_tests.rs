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

use super::*;
use serde_json::json;
use tcl_model::diagnostic::Category;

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

fn analyser(code: DiagCode, start: u32, end: u32) -> Finding {
    finding(code, Span::new(start, end), Producer::Analyser)
}

fn shown_codes(report: &Report) -> Vec<DiagCode> {
    report.shown().map(|s| s.finding.code).collect()
}

/// A group's edits apply all-or-nothing (#2149): once a directive hides
/// one member of an O127 pair, the other is neither offered nor applied —
/// the inline without its delete runs the assignment twice.
#[test]
fn a_group_that_lost_a_member_is_neither_offered_nor_applied() {
    let text = "proc p {y} {\n    set x [llength $y]\n    # noqa\n    puts $x\n}\n";
    let at = |needle: &str| {
        let start = u32::try_from(text.find(needle).expect(needle)).unwrap();
        Span::new(start, start + u32::try_from(needle.len()).unwrap())
    };
    let mut delete = Optimisation::new(
        DiagCode::O127,
        "Inline the single-use assignment",
        at("set x [llength $y]"),
        "",
    );
    delete.group = Some(7);
    let mut inline = Optimisation::new(
        DiagCode::O127,
        "Inline the single-use assignment",
        at("$x"),
        "[llength $y]",
    );
    inline.group = Some(7);
    let findings = || vec![Finding::from(delete.clone()), Finding::from(inline.clone())];

    let mut lines: HashMap<i32, HashSet<String>> = HashMap::new();
    lines.insert(3, std::iter::once("*".to_owned()).collect());
    let directed = Policy {
        optimiser: OptimiserPolicy::all_on(),
        directives: Directives::new(lines, text),
        ..Policy::default()
    };
    let report = apply(findings(), &directed);
    assert_eq!(
        shown_codes(&report),
        vec![DiagCode::O127],
        "the directive hides the member on line 3 alone"
    );
    assert!(report.applicable_rewrites().is_empty());
    assert_eq!(report.applicable_items(vec![0, 1]), [] as [i32; 0]);

    let plain = Policy {
        optimiser: OptimiserPolicy::all_on(),
        ..Policy::default()
    };
    let report = apply(findings(), &plain);
    let rewrites = report.applicable_rewrites();
    assert_eq!(rewrites.len(), 1, "{rewrites:?}");
    assert_eq!(rewrites[0].group, Some(7));
    assert_eq!(rewrites[0].members.len(), 2);
    assert_eq!(report.applicable_items(vec![0, 1]), vec![0, 1]);
}

#[test]
fn reporting_off_then_excluded_hide_the_whole_document_with_a_reason() {
    let findings = vec![
        analyser(DiagCode::W210, 0, 3),
        analyser(DiagCode::E002, 4, 8),
    ];
    let off = Policy {
        document: DocumentGates {
            reporting: false,
            excluded: true,
            abstain: false,
        },
        ..Policy::default()
    };
    let report = apply(findings.clone(), &off);
    assert_eq!(report.len(), 2, "nothing is deleted");
    assert!(
        report
            .iter()
            .all(|(_, o)| *o == Outcome::Suppressed(Reason::ReportingOff))
    );
    let excluded = Policy {
        document: DocumentGates {
            excluded: true,
            ..DocumentGates::default()
        },
        ..Policy::default()
    };
    let report = apply(findings, &excluded);
    assert!(
        report
            .iter()
            .all(|(_, o)| *o == Outcome::Suppressed(Reason::Excluded))
    );
}

#[test]
fn a_layer_names_itself_and_the_seed_reports_default_off() {
    let findings = vec![
        analyser(DiagCode::W242, 0, 3),
        analyser(DiagCode::W211, 4, 8),
    ];
    let seeded = apply(findings.clone(), &Policy::default());
    assert_eq!(
        seeded.reason_for(DiagCode::W242, Span::new(0, 3)),
        Some(Reason::DefaultOff)
    );
    assert_eq!(seeded.reason_for(DiagCode::W211, Span::new(4, 8)), None);
    for layer in [
        PolicyLayer::Global,
        PolicyLayer::Editor,
        PolicyLayer::Project,
    ] {
        let policy = PolicyBuilder::new()
            .layer(
                layer,
                &json!({"diagnostics": {"W242": true, "W211": false}}),
            )
            .build();
        let report = apply(findings.clone(), &policy);
        assert_eq!(shown_codes(&report), vec![DiagCode::W242], "{layer:?}");
        assert_eq!(
            report.reason_for(DiagCode::W211, Span::new(4, 8)),
            Some(Reason::Disabled(layer))
        );
    }
    // The project turns back on what the global file disabled.
    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Global,
            &json!({"diagnostics": {"W211": false}}),
        )
        .layer(
            PolicyLayer::Project,
            &json!({"diagnostics": {"W211": true}}),
        )
        .build();
    assert_eq!(shown_codes(&apply(findings, &policy)), vec![DiagCode::W211]);
}

#[test]
fn the_shimmer_switch_hides_the_family_only() {
    let findings = vec![
        finding(
            DiagCode::S100,
            Span::new(0, 3),
            Producer::CompilerCheck(Category::Shimmer),
        ),
        finding(
            DiagCode::S110,
            Span::new(4, 8),
            Producer::CompilerCheck(Category::Shimmer),
        ),
        finding(
            DiagCode::T100,
            Span::new(9, 12),
            Producer::CompilerCheck(Category::Taint),
        ),
    ];
    let policy = Policy {
        shimmer: false,
        ..Policy::default()
    };
    let report = apply(findings, &policy);
    assert_eq!(shown_codes(&report), vec![DiagCode::T100]);
    assert_eq!(
        report.reason_for(DiagCode::S100, Span::new(0, 3)),
        Some(Reason::ShimmerOff)
    );
}

#[test]
fn w110_owns_an_o120_whose_span_holds_it() {
    let w110 = analyser(DiagCode::W110, 10, 12);
    let o120_at = |start: u32, end: u32| {
        Finding::from(Optimisation::new(
            DiagCode::O120,
            "eq",
            Span::new(start, end),
            "eq",
        ))
    };
    // The analyser marks the operator, the optimiser the condition.
    let o120 = o120_at(4, 20);
    let same = o120_at(10, 12);
    let across = o120_at(11, 20);
    let elsewhere = o120_at(30, 32);
    let policy = Policy {
        optimiser: OptimiserPolicy::all_on(),
        ..Policy::default()
    };
    let owned = Some(Reason::Overlap {
        owner: OverlapOwner::Code(DiagCode::W110),
    });
    let report = apply(
        vec![w110.clone(), o120.clone(), same, across, elsewhere],
        &policy,
    );
    assert_eq!(report.reason_for(DiagCode::O120, Span::new(4, 20)), owned);
    assert_eq!(report.reason_for(DiagCode::O120, Span::new(10, 12)), owned);
    assert_eq!(
        report.reason_for(DiagCode::O120, Span::new(11, 20)),
        None,
        "W110 does not lie inside a span that starts after it"
    );
    assert_eq!(report.reason_for(DiagCode::O120, Span::new(30, 32)), None);
    // An owner that policy suppressed cannot supersede anything.
    let mut disabled = Policy {
        optimiser: OptimiserPolicy::all_on(),
        ..Policy::default()
    };
    disabled.codes.insert(
        DiagCode::W110,
        CodeDecision {
            enabled: false,
            layer: PolicyLayer::Editor,
        },
    );
    let report = apply(vec![w110, o120], &disabled);
    assert_eq!(shown_codes(&report), vec![DiagCode::O120]);
}

#[test]
fn a_same_span_overlap_claims_only_the_span_it_shares() {
    let owner = analyser(DiagCode::W110, 10, 12);
    let superseded = |start: u32, end: u32| {
        Finding::from(Optimisation::new(
            DiagCode::O120,
            "eq",
            Span::new(start, end),
            "eq",
        ))
    };
    let policy = Policy {
        optimiser: OptimiserPolicy::all_on(),
        overlaps: vec![Overlap {
            owner: OverlapOwner::Code(DiagCode::W110),
            superseded: DiagCode::O120,
            scope: OverlapScope::SameSpan,
        }],
        ..Policy::default()
    };
    let report = apply(vec![owner, superseded(10, 12), superseded(4, 20)], &policy);
    assert_eq!(
        report.reason_for(DiagCode::O120, Span::new(10, 12)),
        Some(Reason::Overlap {
            owner: OverlapOwner::Code(DiagCode::W110)
        })
    );
    assert_eq!(
        report.reason_for(DiagCode::O120, Span::new(4, 20)),
        None,
        "a span that only holds the owner's is not the same span"
    );
}

#[test]
fn a_shown_finding_carries_the_override_and_the_tag() {
    let findings = vec![
        analyser(DiagCode::W214, 0, 1),
        analyser(DiagCode::W210, 2, 3),
    ];
    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Editor,
            &json!({"diagnosticSeverity": {"W214": "error"}}),
        )
        .build();
    let report = apply(findings, &policy);
    let shown: Vec<(DiagCode, Severity, Option<DiagTag>)> = report
        .shown()
        .map(|s| (s.finding.code, s.severity, s.tag))
        .collect();
    assert_eq!(
        shown,
        vec![
            (DiagCode::W214, Severity::Error, Some(DiagTag::Unnecessary)),
            (DiagCode::W210, Severity::Warning, None),
        ]
    );
}

#[test]
fn the_report_keeps_the_producers_order() {
    let findings = vec![
        analyser(DiagCode::W211, 9, 10),
        analyser(DiagCode::W210, 0, 1),
        analyser(DiagCode::E002, 5, 6),
    ];
    let expected: Vec<DiagCode> = findings.iter().map(|f| f.code).collect();
    let report = apply(findings, &Policy::default());
    let got: Vec<DiagCode> = report.iter().map(|(f, _)| f.code).collect();
    assert_eq!(got, expected);
}

#[test]
fn code_reason_is_the_per_code_decision_and_the_family_gates() {
    let mut policy = Policy::default();
    assert_eq!(policy.code_reason(DiagCode::W210), None);
    assert_eq!(policy.code_reason(DiagCode::W242), Some(Reason::DefaultOff));
    policy.codes.insert(
        DiagCode::W210,
        CodeDecision {
            enabled: false,
            layer: PolicyLayer::Project,
        },
    );
    assert_eq!(
        policy.code_reason(DiagCode::W210),
        Some(Reason::Disabled(PolicyLayer::Project))
    );
    policy.optimiser.enabled = false;
    assert_eq!(
        policy.code_reason(DiagCode::O100),
        Some(Reason::OptimiserOff)
    );
    policy.shimmer = false;
    assert_eq!(policy.code_reason(DiagCode::S100), Some(Reason::ShimmerOff));
}

#[test]
fn production_skip_is_the_per_code_decision_and_the_seed() {
    let mut policy = Policy::default();
    policy.codes.insert(
        DiagCode::W210,
        CodeDecision {
            enabled: false,
            layer: PolicyLayer::Global,
        },
    );
    policy.shimmer = false;
    let skip = policy.production_skip();
    assert!(skip.contains(&DiagCode::W210));
    assert!(
        skip.contains(&DiagCode::W242),
        "the default-off seed is skipped"
    );
    assert!(!skip.contains(&DiagCode::W100));
    // The family gates hide these codes, but no producer that honours a
    // skip emits them, so nothing is skipped on their account.
    assert_eq!(
        policy.code_reason(DiagCode::O107),
        Some(Reason::OptimiserProfile {
            profile: DEFAULT_EDITOR_PROFILE
        }),
        "the default readability profile hides O107"
    );
    assert!(!skip.contains(&DiagCode::O107));
    assert_eq!(policy.code_reason(DiagCode::S100), Some(Reason::ShimmerOff));
    assert!(!skip.contains(&DiagCode::S100));
}

#[test]
fn a_declared_skip_explains_a_code_no_finding_carries() {
    let mut policy = Policy::default();
    policy.codes.insert(
        DiagCode::W210,
        CodeDecision {
            enabled: false,
            layer: PolicyLayer::Invocation,
        },
    );
    let mut report = apply(Vec::new(), &policy);
    report.declare_skipped([DiagCode::W210, DiagCode::W100], &policy);
    assert_eq!(
        report.reason_for(DiagCode::W210, Span::new(0, 1)),
        Some(Reason::Disabled(PolicyLayer::Invocation))
    );
    assert_eq!(
        report.reason_for(DiagCode::W100, Span::new(0, 1)),
        None,
        "a code the policy would show has no skip to declare"
    );
    assert_eq!(report.skipped().count(), 1);
}

/// A checks-emitted code can carry both a `Disabled` finding and a
/// declared skip (`Policy::production_skip` declares every catalogued
/// code the decision turns off, whichever producer emits it) —
/// `gaps()` renders only the code no finding explains.
#[test]
fn a_gap_is_a_declared_skip_no_finding_explains() {
    let mut policy = Policy::default();
    for code in [DiagCode::W210, DiagCode::T100] {
        policy.codes.insert(
            code,
            CodeDecision {
                enabled: false,
                layer: PolicyLayer::Project,
            },
        );
    }
    let mut report = apply(
        vec![finding(
            DiagCode::T100,
            Span::new(0, 1),
            Producer::CompilerCheck(Category::Taint),
        )],
        &policy,
    );
    report.declare_skipped([DiagCode::W210, DiagCode::T100], &policy);
    let gaps: Vec<DiagCode> = report.gaps().map(|(code, _)| code).collect();
    assert_eq!(gaps, vec![DiagCode::W210]);
}

/// The diagnostics surfaces' policy: the optimiser switched off.
fn optimiser_off() -> Policy {
    let mut policy = Policy::default();
    policy.optimiser.enabled = false;
    policy
}

/// The optimiser's declared skip names only the codes the optimiser
/// alone emits: the compiler checks and the O111 producer ran, so O100,
/// O105, O106 and O111 are neither a gap nor in the optimiser's row.
#[test]
fn the_optimiser_skip_leaves_out_the_codes_other_producers_emit() {
    let policy = optimiser_off();
    let mut report = apply(Vec::new(), &policy);
    report.declare_optimiser_skip(&policy);
    let rows = report.not_run();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].producer, Producer::Optimiser);
    assert_eq!(rows[0].reason, Reason::OptimiserOff);
    assert_eq!(rows[0].message(), "optimiser not run on this surface");
    let only_the_optimisers: Vec<DiagCode> = DiagCode::ALL
        .iter()
        .copied()
        .filter(|code| code.is_optimisation() && !PRODUCED_WITHOUT_THE_OPTIMISER.contains(code))
        .collect();
    assert_eq!(rows[0].codes, only_the_optimisers);
    for code in PRODUCED_WITHOUT_THE_OPTIMISER {
        assert!(code.is_optimisation(), "{code}");
        assert_eq!(
            report.reason_for(*code, Span::new(0, 1)),
            None,
            "{code} is computed without the optimiser"
        );
    }
    assert_eq!(report.gaps().count(), 0);
}
