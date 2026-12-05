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

//! Moved from `tcl-unit/src/compiler_checks/payload_contract_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::compiler_checks::{CheckPayload, Diagnostic};
use tcl_irules::irules_checks::IrulesCheckPayload;
use tcl_irules::run_all_checks;
use tcl_unit::api::CompilationUnit;

/// End-to-end sources. The payload contract is release-invariant: Tcl
/// codes run under Tcl 9.0.4 and iRules codes under the F5 iRules dialect.
const FIXTURES: &[(DiagCode, &str, &str)] = &[
    (
        DiagCode::O100,
        "tcl9.0",
        "if {1} { set x 1 } else { set y 2 }",
    ),
    (DiagCode::O105, "tcl9.0", "llength {a b}\nllength {a b}"),
    (DiagCode::S100, "tcl9.0", "set x \"hello\"\nincr x"),
    (
        DiagCode::S101,
        "tcl9.0",
        "proc f {n} { set x 0\n while {$n} { set x \"s\"\n set x [list 1] }\n return $x }",
    ),
    (
        DiagCode::S102,
        "tcl9.0",
        "proc f {n} { set x 0\n while {$n} { set x \"s\"\n set x [list 1] }\n return $x }",
    ),
    (
        DiagCode::S103,
        "tcl9.0",
        "set a [lrepeat 1000 x]\nset b $a\nlappend b y\nputs [llength $a]",
    ),
    (
        DiagCode::S110,
        "tcl9.0",
        "proc f {} {\n  set b [binary format a* hello]\n  set u [string toupper $b]\n}",
    ),
    (DiagCode::T100, "tcl9.0", "set x [gets stdin]\neval $x"),
    (DiagCode::T101, "tcl9.0", "set x [gets stdin]\nputs $x"),
    (DiagCode::T102, "tcl9.0", "set x [read stdin]\nglob $x"),
    (
        DiagCode::T103,
        "tcl9.0",
        "set pat [read stdin]\nregexp $pat teststring",
    ),
    (
        DiagCode::T104,
        "tcl9.0",
        "set host [read stdin]\nsocket $host 80",
    ),
    (
        DiagCode::T105,
        "tcl9.0",
        "set x [gets stdin]\ninterp eval child $x",
    ),
    (
        DiagCode::W313,
        "tcl9.0",
        "set p [gets stdin]\nfile delete $p",
    ),
    (
        DiagCode::Irule1005,
        "f5-irules",
        "when HTTP_REQUEST_DATA { log local0. \"data\" }",
    ),
    (
        DiagCode::Irule1006,
        "f5-irules",
        "when HTTP_REQUEST { HTTP::payload }",
    ),
    (
        DiagCode::Irule1007,
        "f5-irules",
        "when HTTP_REQUEST { HTTP::collect 100 }",
    ),
    (
        DiagCode::Irule1008,
        "f5-irules",
        "when HTTP_REQUEST { HTTP::release }",
    ),
    (
        DiagCode::Irule1201,
        "f5-irules",
        "when HTTP_REQUEST { HTTP::respond 200 content ok; HTTP::uri /x }",
    ),
    (
        DiagCode::Irule1202,
        "f5-irules",
        "when HTTP_REQUEST { HTTP::respond 200 content x; HTTP::respond 404 content y }",
    ),
    (
        DiagCode::Irule3001,
        "f5-irules",
        "set u [HTTP::uri]\nHTTP::respond 200 content $u",
    ),
    (
        DiagCode::Irule3002,
        "f5-irules",
        "set val [HTTP::header Host]\nHTTP::header insert X-Foo $val",
    ),
    (
        DiagCode::Irule3003,
        "f5-irules",
        "set x [HTTP::uri]\nlog local0. $x",
    ),
    (
        DiagCode::Irule3004,
        "f5-irules",
        "set dest [HTTP::query]\nHTTP::redirect $dest",
    ),
    (DiagCode::Irule3101, "f5-irules", "HTTP::uri foo"),
    (
        DiagCode::Irule3103,
        "f5-irules",
        "if { [HTTP::uri] starts_with \"/api\" } { log local0. x }",
    ),
    (
        DiagCode::Irule5002,
        "f5-irules",
        "when CLIENT_ACCEPTED { drop }",
    ),
    (
        DiagCode::Irule5004,
        "f5-irules",
        "when DNS_REQUEST { DNS::return }",
    ),
];

fn diagnostics(dialect: &str, source: &str) -> Vec<Diagnostic> {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let unit = CompilationUnit::build_for_dialect(source, registry.facts(), false, dialect)
        .with_interprocedural(registry.facts(), Some(profile));
    run_all_checks(&unit, registry.facts(), Some(profile))
}

#[test]
fn every_emitted_diagnostic_carries_its_code_family_payload() {
    crate::install_surfaces();
    for (code, dialect, source) in FIXTURES {
        let found = diagnostics(dialect, source);
        assert!(
            found.iter().any(|diagnostic| diagnostic.code == *code),
            "{code} not reached by {source:?}: {:?}",
            found.iter().map(|d| d.code).collect::<Vec<_>>()
        );
        for diagnostic in &found {
            let payload = &diagnostic.evidence.payload;
            let matches_family = match payload {
                CheckPayload::Library(payload) => IrulesCheckPayload::try_from(payload)
                    .is_ok_and(|typed| typed.code() == diagnostic.code),
                _ => CheckPayload::CODES.contains(&diagnostic.code),
            };
            assert!(
                matches_family && payload.accepts(diagnostic.code),
                "{} carries {payload:?}",
                diagnostic.code
            );
        }
    }
}

#[test]
fn payload_fields_are_the_producer_subjects() {
    crate::install_surfaces();
    let taint = diagnostics("tcl9.0", "set x [gets stdin]\neval $x");
    let subject = taint
        .iter()
        .find(|d| d.code == DiagCode::T100)
        .and_then(Diagnostic::taint_subject)
        .expect("T100 taint subject");
    assert_eq!(subject.variable(), "x");
    assert_eq!(subject.sink_command(), "eval");

    let shared = diagnostics(
        "tcl9.0",
        "set a [lrepeat 1000 x]\nset b $a\nlappend b y\nputs [llength $a]",
    );
    assert!(
        shared.iter().any(|d| d.evidence.payload
            == CheckPayload::SharedCopy {
                variable: "b".to_owned(),
                shared_with: "a".to_owned(),
                command: "lappend".to_owned(),
            }),
        "{shared:?}"
    );

    let drop = diagnostics("f5-irules", "when CLIENT_ACCEPTED { drop }");
    assert!(
        drop.iter().any(|d| d.evidence.payload
            == CheckPayload::Library(
                (IrulesCheckPayload::UnguardedDrop {
                    command: "drop".to_owned(),
                })
                .library_payload()
            )),
        "{drop:?}"
    );
}
