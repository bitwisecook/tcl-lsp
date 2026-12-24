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

//! The published report: codes, policy, style and XC findings.

use super::*;

/// A policy with every optimisation on and nothing configured — what the
/// old lifts took as `optimiser_enabled = true` and empty sets.
fn open_policy() -> core_policy::Policy {
    let mut policy = core_policy::PolicyBuilder::new().build();
    policy.optimiser = core_policy::OptimiserPolicy::all_on();
    policy
}

#[test]
fn report_publication_retains_unavailable_generation_status() {
    // naming.diagnostic.typed-subject-reporting
    // docs/design/analysis/name-resolution-proofs/diagnostic-typed-subject-reporting.md
    // The publication adapter carries an explicit refused input, independently of message text.
    let mut analysis = AnalysisResult::default();
    analysis.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl9.0".to_owned(),
        overlay: u64::MAX,
    });
    let mut report = core_policy::apply(Vec::new(), &open_policy());
    report.retain_analysis_context(&analysis);
    let rows = lift_report("", &report);
    assert_eq!(rows.len(), 1);
    assert!(has_code(&rows, "ANALYSIS_CONTEXT_UNAVAILABLE"));
    let data = rows[0].data.as_ref().unwrap();
    assert_eq!(data["kind"], "analysisContextUnavailable");
    assert_eq!(data["environment"], "tcl9.0");
    assert_eq!(data["overlay"], u64::MAX);
    assert_eq!(
        lift_report("", &core_policy::apply(Vec::new(), &open_policy())),
        [] as [tower_lsp_server::ls_types::Diagnostic; 0]
    );
}

/// W110 owns the string-comparison site it shares with O120: the report
/// keeps one squiggle where the two coincide and both where they do not.
#[test]
fn the_report_keeps_one_squiggle_where_w110_and_o120_coincide() {
    use tcl_lexer::Span;
    let finding = |code: DiagCode, span: Span, producer: tcl_model::diagnostic::Producer| {
        core_policy::Finding {
            diagnostic: tcl_model::diagnostic::Diagnostic {
                code,
                span,
                severity: tcl_core_types::Severity::Warning,
                message: code.to_string(),
                fixes: Vec::new(),
                producer,
                reference: None,
            },
            data: None,
        }
    };
    let same = Span::new(2, 4);
    let other = Span::new(10, 12);
    let policy = open_policy();
    let report = core_policy::apply(
        vec![
            finding(
                DiagCode::W110,
                same,
                tcl_model::diagnostic::Producer::Analyser,
            ),
            finding(
                DiagCode::O120,
                same,
                tcl_model::diagnostic::Producer::Optimiser,
            ),
            finding(
                DiagCode::O120,
                other,
                tcl_model::diagnostic::Producer::Optimiser,
            ),
        ],
        &policy,
    );
    let codes: Vec<String> = report.shown().map(|s| s.finding.code.to_string()).collect();
    assert_eq!(codes, ["W110", "O120"]);
    let alone = core_policy::apply(
        vec![finding(
            DiagCode::O120,
            same,
            tcl_model::diagnostic::Producer::Optimiser,
        )],
        &policy,
    );
    assert_eq!(alone.shown().count(), 1, "O120 survives without W110");
}

/// A disabled fact code is computed and suppressed, never skipped:
/// the session's analyser skip leaves W100 out, while `getEffectiveConfig`
/// and the INI export still list it as disabled — they report what the
/// configuration turns off, not what the analyser skips.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_disabled_fact_code_is_reported_disabled_but_computed() {
    let backend = test_backend();
    backend
        .apply_global_config(&serde_json::json!({ "diagnostics": { "W100": false } }))
        .await
        .unwrap();
    assert!(
        !backend.disabled_diagnostics.lock().await.contains("W100"),
        "the analyser computes W100 for O111",
    );
    let effective = backend
        .get_effective_config_command(&[serde_json::json!("file:///fact.tcl")])
        .await
        .expect("effective config")
        .expect("config payload");
    assert_eq!(
        effective["disabled_diagnostics"],
        serde_json::json!(["IRULE2102", "W100", "W242"]),
        "{effective}"
    );
    assert!(backend.render_config_ini().await.contains("W100 = false"));
}

#[cfg(test)]
mod check_payload_wire_tests {
    use super::*;
    use tcl_ide_diagnostics::check_payload::CheckPayloadData;
    use tcl_ide_diagnostics_fixtures::check_payload::family_fixtures;

    /// Implementation contract: every compiler-check family's payload
    /// survives the LSP `Diagnostic.data` field, as JSON text, without the message.
    #[test]
    fn every_check_family_payload_survives_lsp_diagnostic_data() {
        let fixtures = family_fixtures();
        let source = "x".repeat(64);
        let report = core_policy::Report::new(
            fixtures
                .iter()
                .cloned()
                .map(|diagnostic| {
                    (
                        core_policy::Finding::from(diagnostic),
                        core_policy::Outcome::Shown {
                            severity: tcl_diagnostics::analyser::Severity::Warning,
                            tag: None,
                        },
                    )
                })
                .collect(),
        );
        let lifted = lift_report(&source, &report);
        assert_eq!(lifted.len(), fixtures.len());
        for diagnostic in lifted {
            let text = serde_json::to_string(&diagnostic).unwrap();
            let parsed: tower_lsp_server::ls_types::Diagnostic =
                serde_json::from_str(&text).unwrap();
            let Some(tower_lsp_server::ls_types::NumberOrString::String(code)) = &parsed.code
            else {
                panic!("string code: {text}");
            };
            let decoded = CheckPayloadData::from_value(parsed.data.as_ref().unwrap(), code)
                .unwrap_or_else(|| panic!("{code}: {text}"));
            let original = fixtures
                .iter()
                .find(|fixture| fixture.code.as_str() == code)
                .unwrap();
            assert!(decoded.describes(&original.evidence.payload), "{text}");
        }
    }
}
