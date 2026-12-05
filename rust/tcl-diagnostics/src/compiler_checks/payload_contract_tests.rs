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

use crate::compiler_checks::{CheckPayload, Diagnostic};
use tcl_compiler::irules_checks::{IrulesCheckPayload, IrulesCheckWarning};
use tcl_compiler::shimmer::{SharingWarning, ShimmerWarning, ThunkingWarning};
use tcl_compiler::taint::TaintWarning;
use tcl_core_types::DiagCode;
use tcl_lexer::Span;
use tcl_registry::types::TclType;

fn taint(code: DiagCode) -> Diagnostic {
    Diagnostic::from_taint(&TaintWarning {
        span: Span::new(0, 1),
        variable: "v".to_owned(),
        sink_command: "sink".to_owned(),
        source_sink: None,
        code,
        message: String::new(),
        replacement: None,
        fixes: Vec::new(),
    })
}

fn irules(code: DiagCode, payload: IrulesCheckPayload) -> Diagnostic {
    Diagnostic::from_irules_check(&IrulesCheckWarning {
        span: Span::new(0, 1),
        code,
        message: String::new(),
        payload,
        replacement: None,
        fixes: Vec::new(),
    })
}

fn taint_conversions() -> Vec<Diagnostic> {
    [
        DiagCode::T100,
        DiagCode::T101,
        DiagCode::T102,
        DiagCode::T103,
        DiagCode::T104,
        DiagCode::T105,
        DiagCode::T106,
        DiagCode::W313,
        DiagCode::Irule3001,
        DiagCode::Irule3002,
        DiagCode::Irule3003,
        DiagCode::Irule3004,
        DiagCode::Irule3101,
        DiagCode::Irule3103,
    ]
    .map(taint)
    .to_vec()
}

fn irules_conversions() -> Vec<Diagnostic> {
    let protocol = || "HTTP".to_owned();
    let side = || "request".to_owned();
    vec![
        irules(
            DiagCode::Irule1005,
            IrulesCheckPayload::EventWithoutCollect {
                event: "HTTP_REQUEST_DATA".to_owned(),
                side: side(),
                collect_commands: vec!["HTTP::collect".to_owned()],
            },
        ),
        irules(
            DiagCode::Irule1006,
            IrulesCheckPayload::PayloadWithoutCollect {
                protocol: protocol(),
                side: side(),
            },
        ),
        irules(
            DiagCode::Irule1007,
            IrulesCheckPayload::CollectWithoutRelease {
                protocol: protocol(),
                side: side(),
            },
        ),
        irules(
            DiagCode::Irule1008,
            IrulesCheckPayload::ReleaseWithoutCollect {
                protocol: protocol(),
                side: side(),
            },
        ),
        irules(
            DiagCode::Irule1201,
            IrulesCheckPayload::ContextAfterResponse {
                command: "HTTP::uri".to_owned(),
                event: "HTTP_REQUEST".to_owned(),
            },
        ),
        irules(
            DiagCode::Irule1202,
            IrulesCheckPayload::RepeatedResponse {
                command: "HTTP::respond".to_owned(),
                event: "HTTP_REQUEST".to_owned(),
            },
        ),
        irules(
            DiagCode::Irule4002,
            IrulesCheckPayload::GenericStaticName {
                source_name: "static::debug".to_owned(),
                pattern_name: "debug".to_owned(),
            },
        ),
        irules(
            DiagCode::Irule4004,
            IrulesCheckPayload::HoistableAssignment {
                variable: "svc".to_owned(),
            },
        ),
        irules(
            DiagCode::Irule5002,
            IrulesCheckPayload::UnguardedDrop {
                command: "drop".to_owned(),
            },
        ),
        irules(DiagCode::Irule5004, IrulesCheckPayload::UnguardedDnsReturn),
    ]
}

/// Every contract code through its producer-to-envelope conversion,
/// including the codes no end-to-end source above reaches.
#[test]
fn every_contract_code_converts_to_its_family_payload() {
    let shimmer = |code| {
        Diagnostic::from_shimmer(&ShimmerWarning {
            span: Span::new(0, 1),
            variable: "v".to_owned(),
            from_type: TclType::String,
            to_type: TclType::Int,
            command: "incr".to_owned(),
            in_loop: code == DiagCode::S101,
            code,
            message: String::new(),
            related: Vec::new(),
        })
    };
    let redundant = |code| {
        Diagnostic::from_redundant(&tcl_compiler::gvn::RedundantComputation {
            span: Span::new(4, 5),
            first_span: Span::new(0, 1),
            expression_text: "llength $l".to_owned(),
            code,
            message: String::new(),
        })
    };
    let mut converted = vec![
        Diagnostic::from_constant_branch(&tcl_analysis::sccp::ConstantBranch {
            block: "b".to_owned(),
            condition: "1".to_owned(),
            value: true,
            taken_target: "t".to_owned(),
            not_taken_target: "n".to_owned(),
            span: None,
            kind: tcl_analysis::sccp::BranchFactKind::Applied,
        }),
        redundant(DiagCode::O105),
        redundant(DiagCode::O106),
        shimmer(DiagCode::S100),
        shimmer(DiagCode::S101),
        Diagnostic::from_thunking(&ThunkingWarning {
            span: Span::new(0, 1),
            variable: "v".to_owned(),
            type_a: TclType::List,
            type_b: TclType::String,
            code: DiagCode::S102,
            message: String::new(),
            related: Vec::new(),
        }),
        Diagnostic::from_sharing(&SharingWarning {
            span: Span::new(0, 1),
            variable: "b".to_owned(),
            shared_with: "a".to_owned(),
            command: "lappend".to_owned(),
            code: DiagCode::S103,
            message: String::new(),
            related: Vec::new(),
        }),
        shimmer(DiagCode::S110),
        Diagnostic::from_path_concat(&tcl_compiler::path_concat::PathConcatWarning {
            span: Span::new(0, 1),
            variable: "p".to_owned(),
            code: DiagCode::W201,
            message: String::new(),
            replacement: None,
        }),
    ];
    converted.extend(taint_conversions());
    converted.extend(irules_conversions());
    let codes: Vec<_> = converted.iter().map(|d| d.code).collect();
    let mut expected = CheckPayload::CODES.to_vec();
    let mut sorted = codes.clone();
    expected.sort();
    sorted.sort();
    assert_eq!(sorted, expected);
    for diagnostic in converted {
        assert!(
            diagnostic.evidence.payload.accepts(diagnostic.code),
            "{} carries {:?}",
            diagnostic.code,
            diagnostic.evidence.payload
        );
    }
    assert!(
        !CheckPayload::Irules(IrulesCheckPayload::UnguardedDnsReturn).accepts(DiagCode::Irule5002)
    );
    assert!(!CheckPayload::ConstantBranch { value: true }.accepts(DiagCode::O105));
}
