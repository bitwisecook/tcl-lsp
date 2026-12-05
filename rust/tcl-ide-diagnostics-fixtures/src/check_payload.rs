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

//! Typed compiler-check payload specimens for transport tests.

use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::{CheckPayload, Diagnostic};
use tcl_irules::irules_checks::IrulesCheckPayload;
use tcl_irules::irules_checks::IrulesCheckPayload;
use tcl_registry::types::TclType;

/// One compiler-check diagnostic per payload family, with quoted, spaced,
/// qualified, control-character and non-ASCII names. Adapter crates use it to
/// test their wire output against [`tcl_ide_diagnostics::check_payload::CheckPayloadData`].
#[must_use]
pub fn family_fixtures() -> Vec<Diagnostic> {
    use tcl_diagnostics::compiler_checks::{Severity, TaintDiagnosticSubject};
    use tcl_lexer::Span;
    const QUOTED: &str = "it's \"q\" {b} [c] $d";
    const SPACED: &str = "::a b::c(d e)";
    const NON_ASCII: &str = "ñame_é\u{ff}\u{1f600}";
    const CONTROL: &str = "nul\u{0}tab\tnl\n";
    let mut payloads = vec![
        (DiagCode::O100, CheckPayload::ConstantBranch { value: true }),
        (
            DiagCode::O106,
            CheckPayload::Redundancy {
                first_span: Span::new(3, 9),
                expression: format!("llength ${QUOTED}"),
            },
        ),
        (
            DiagCode::S101,
            CheckPayload::Representation {
                variable: NON_ASCII.to_owned(),
                from_type: TclType::String,
                to_type: TclType::Int,
                command: SPACED.to_owned(),
                in_loop: true,
            },
        ),
        (
            DiagCode::S102,
            CheckPayload::Oscillation {
                variable: CONTROL.to_owned(),
                first_type: TclType::List,
                second_type: TclType::String,
            },
        ),
        (
            DiagCode::S103,
            CheckPayload::SharedCopy {
                variable: QUOTED.to_owned(),
                shared_with: NON_ASCII.to_owned(),
                command: "lappend".to_owned(),
            },
        ),
        (
            DiagCode::T100,
            CheckPayload::Taint(TaintDiagnosticSubject::new(
                SPACED.to_owned(),
                NON_ASCII.to_owned(),
            )),
        ),
        (
            DiagCode::W201,
            CheckPayload::PathConcatenation {
                variable: QUOTED.to_owned(),
            },
        ),
    ];
    payloads.extend(irules_fixture_payloads());
    payloads
        .into_iter()
        .enumerate()
        .map(|(index, (code, payload))| {
            let start = u32::try_from(index).expect("fixture index fits u32");
            tcl_diagnostics::issued::Issued {
                diagnostic: tcl_model::diagnostic::Diagnostic::new(
                    tcl_model::diagnostic::Producer::CompilerCheck(
                        tcl_model::diagnostic::Category::Taint,
                    ),
                    code,
                    Span::new(start, start + 1),
                    format!("presentation {QUOTED}"),
                    Severity::Warning,
                ),
                evidence: tcl_diagnostics::compiler_checks::CheckEvidence {
                    source_context: None,
                    payload,
                },
            }
        })
        .collect()
}

fn irules_fixture_payloads() -> Vec<(DiagCode, CheckPayload)> {
    const QUOTED: &str = "it's \"q\" {b} [c] $d";
    const SPACED: &str = "::a b::c(d e)";
    const NON_ASCII: &str = "ñame_é\u{ff}\u{1f600}";
    const CONTROL: &str = "nul\u{0}tab\tnl\n";
    vec![
        (
            DiagCode::Irule3102,
            CheckPayload::Library(
                (IrulesCheckPayload::UnnormalisedGetter {
                    command: "HTTP::path".to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule5002,
            CheckPayload::Library(
                (IrulesCheckPayload::UnguardedDrop {
                    command: QUOTED.to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule5004,
            CheckPayload::Library((IrulesCheckPayload::UnguardedDnsReturn).library_payload()),
        ),
        (
            DiagCode::Irule1005,
            CheckPayload::Library(
                (IrulesCheckPayload::EventWithoutCollect {
                    event: NON_ASCII.to_owned(),
                    side: "request".to_owned(),
                    collect_commands: vec!["HTTP::collect".to_owned(), SPACED.to_owned()],
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule1006,
            CheckPayload::Library(
                (IrulesCheckPayload::PayloadWithoutCollect {
                    protocol: QUOTED.to_owned(),
                    side: "response".to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule1007,
            CheckPayload::Library(
                (IrulesCheckPayload::CollectWithoutRelease {
                    protocol: "HTTP".to_owned(),
                    side: CONTROL.to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule1008,
            CheckPayload::Library(
                (IrulesCheckPayload::ReleaseWithoutCollect {
                    protocol: NON_ASCII.to_owned(),
                    side: "request".to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule1201,
            CheckPayload::Library(
                (IrulesCheckPayload::ContextAfterResponse {
                    command: SPACED.to_owned(),
                    event: "HTTP_REQUEST".to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule1202,
            CheckPayload::Library(
                (IrulesCheckPayload::RepeatedResponse {
                    command: "HTTP::respond".to_owned(),
                    event: QUOTED.to_owned(),
                })
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule4002,
            CheckPayload::Library(
                IrulesCheckPayload::GenericStaticName {
                    source_name: format!("static::{NON_ASCII}"),
                    pattern_name: format!("{NON_ASCII}(x y)"),
                }
                .library_payload(),
            ),
        ),
        (
            DiagCode::Irule4004,
            CheckPayload::Library(
                (IrulesCheckPayload::HoistableAssignment {
                    variable: CONTROL.to_owned(),
                })
                .library_payload(),
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::family_fixtures;
    use tcl_diagnostics::compiler_checks::{CheckPayload, CheckPayloadKind};
    use tcl_ide_diagnostics::check_payload::CheckPayloadData;

    /// Implementation contract: every family's payload survives an encode,
    /// a JSON text round trip and a decode, byte for byte.
    #[test]
    fn every_family_round_trips_through_json_text() {
        let fixtures = family_fixtures();
        let mut kinds = std::collections::HashSet::new();
        for diagnostic in &fixtures {
            let value = CheckPayloadData::from_diagnostic(diagnostic)
                .unwrap()
                .to_value()
                .unwrap();
            let text = serde_json::to_string(&value).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
            let decoded = CheckPayloadData::from_value(&parsed, diagnostic.code.as_str())
                .unwrap_or_else(|| panic!("{} did not decode: {text}", diagnostic.code));
            assert!(decoded.describes(&diagnostic.evidence.payload), "{text}");
            assert_eq!(decoded.kind(), diagnostic.evidence.payload.kind());
            kinds.insert(decoded.kind());
        }
        assert_eq!(kinds.len(), 18, "one fixture per payload family");
    }

    #[test]
    fn names_travel_as_their_exact_bytes() {
        let fixture = family_fixtures()
            .into_iter()
            .find(|d| matches!(d.evidence.payload, CheckPayload::Taint(_)))
            .unwrap();
        let value = CheckPayloadData::from_diagnostic(&fixture)
            .unwrap()
            .to_value()
            .unwrap();
        let CheckPayload::Taint(subject) = &fixture.evidence.payload else {
            unreachable!()
        };
        assert_eq!(
            value["payload"]["variable"],
            serde_json::json!(subject.variable().as_bytes())
        );
        assert_eq!(
            value["payload"]["sinkCommand"],
            serde_json::json!(subject.sink_command().as_bytes())
        );
    }

    #[test]
    fn rewording_changes_no_payload_and_equal_messages_keep_distinct_payloads() {
        let fixtures = family_fixtures();
        let mut reworded = fixtures[0].clone();
        reworded.message = "entirely different 'wording'".to_owned();
        assert_eq!(
            CheckPayloadData::from_diagnostic(&reworded),
            CheckPayloadData::from_diagnostic(&fixtures[0])
        );
        assert_eq!(fixtures[1].message, fixtures[2].message);
        assert_ne!(
            CheckPayloadData::from_diagnostic(&fixtures[1]),
            CheckPayloadData::from_diagnostic(&fixtures[2])
        );
    }

    #[test]
    fn mismatched_future_or_malformed_data_stays_unknown() {
        let fixture = &family_fixtures()[0];
        let value = CheckPayloadData::from_diagnostic(fixture)
            .unwrap()
            .to_value()
            .unwrap();
        assert!(CheckPayloadData::from_value(&value, "O105").is_none());
        let mut forged = value.clone();
        forged["code"] = serde_json::json!("W201");
        assert!(CheckPayloadData::from_value(&forged, "W201").is_none());
        let mut future = value.clone();
        future["version"] = serde_json::json!(2);
        assert!(CheckPayloadData::from_value(&future, "O100").is_none());
        let mut extra = value.clone();
        extra["payload"]["guess"] = serde_json::json!("x");
        assert!(CheckPayloadData::from_value(&extra, "O100").is_none());
        assert!(CheckPayloadData::from_value(&serde_json::json!({}), "O100").is_none());
        assert!(CheckPayloadData::from_value(&value, "not-a-code").is_none());
        assert_eq!(
            CheckPayloadData::from_value(&value, "O100").unwrap().kind(),
            CheckPayloadKind::ConstantBranch
        );
    }
}
