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

use tcl_core_types::{DiagCode, Severity};
use tcl_ide_sslictcl::diagnostics;
use tcl_model::diagnostic::Producer;

const THREE_ERRORS: &str = "sslictcl 1\n\
                            endpoint /Common/a {\n\
                                hostname a.example.test\n\
                                hsts {\n\
                                    enabled maybe\n\
                                    nonsense 1\n\
                                }\n\
                                chain missing-chain\n\
                            }\n";

fn codes(source: &str) -> Vec<String> {
    diagnostics(source)
        .into_iter()
        .map(|d| d.code.as_str().to_owned())
        .collect()
}

#[test]
fn independent_errors_are_all_reported() {
    let codes = codes(THREE_ERRORS);
    for expected in ["SSLIC1007", "SSLIC1009", "SSLIC1011"] {
        assert!(
            codes.contains(&expected.to_owned()),
            "{expected}: {codes:?}"
        );
    }
}

#[test]
fn every_finding_carries_the_loader_span_and_the_sslictcl_producer() {
    use tcl_ide_diagnostics::diagnostic_policy::{PolicyBuilder, PolicyLayer, Reason, apply};
    let findings = diagnostics(THREE_ERRORS);
    assert!(findings.iter().all(|f| f.producer == Producer::SslicTcl));
    assert!(
        findings
            .iter()
            .all(|f| f.fixes.is_empty() && f.data.is_none())
    );
    let span = findings
        .iter()
        .find(|f| f.code == DiagCode::Sslic1009)
        .expect("the out-of-domain value is reported")
        .span;
    assert_eq!(
        &THREE_ERRORS[span.start() as usize..span.end() as usize],
        "maybe"
    );
    // Nothing is filtered here; the policy step does that.
    let policy = PolicyBuilder::new()
        .layer(
            PolicyLayer::Editor,
            &serde_json::json!({ "diagnostics": { "SSLIC1009": false } }),
        )
        .build();
    let report = apply(findings, &policy);
    assert_eq!(
        report.reason_for(DiagCode::Sslic1009, span),
        Some(Reason::Disabled(PolicyLayer::Editor))
    );
    assert!(
        report
            .shown()
            .any(|s| s.finding.code == DiagCode::Sslic1007)
    );
}

#[test]
fn severities_follow_the_loader() {
    let notice = "sslictcl 1\nunknown-declaration {a b}\n";
    let lifted = diagnostics(notice);
    let hint = lifted
        .iter()
        .find(|d| d.code.as_str() == "SSLIC1101")
        .expect("the unknown top-level declaration is a notice");
    assert_eq!(hint.severity, Severity::Hint);
}
