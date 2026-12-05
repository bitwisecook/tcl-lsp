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

use serde_json::Value;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Severity;
use tcl_diagnostics::analyser::{Diagnostic, DiagnosticSubject};
use tcl_ide_diagnostics::diagnostic_subject::{DiagnosticSubjectData, diagnostic_subject_data};
use tcl_syntax::naming::NamePolicyProtocol;

fn package(bytes: &[u8]) -> Diagnostic {
    Diagnostic::new(
        DiagCode::W120,
        tcl_lexer::Span::new(0, 1),
        "same message",
        Severity::Hint,
    )
    .with_subject(DiagnosticSubject::RequiredPackage(
        tcl_registry::native_package::NativePackageNameKey::from_native_units(
            bytes,
            NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6),
        ),
    ))
}

#[test]
fn package_transport_ignores_message_and_fixes_but_retains_opaque_bytes() {
    // Proof naming.diagnostic.typed-subject-reporting:
    // docs/design/analysis/name-resolution-proofs/diagnostic-typed-subject-reporting.md
    let mut diagnostic = package(b"quoted'pkg\xc0\x80\xed\xa0\x80");
    let first = diagnostic_subject_data(&diagnostic).unwrap();
    diagnostic.message = "different wording and unrelated quoted names".to_owned();
    diagnostic.fixes.clear();
    assert_eq!(diagnostic_subject_data(&diagnostic), Some(first.clone()));
    let decoded = DiagnosticSubjectData::from_value(&first, "W120").unwrap();
    assert_eq!(
        decoded.package_bytes(),
        Some(b"quoted'pkg\xc0\x80\xed\xa0\x80".as_slice())
    );
    assert_ne!(diagnostic_subject_data(&package(b"other")), Some(first));
}

#[test]
fn absent_malformed_future_or_wrong_code_payload_never_recreates_subject() {
    // Proof naming.diagnostic.typed-subject-reporting:
    // docs/design/analysis/name-resolution-proofs/diagnostic-typed-subject-reporting.md
    let mut diagnostic = package(b"Tk");
    diagnostic.evidence.subject = None;
    assert!(diagnostic_subject_data(&diagnostic).is_none());
    assert!(DiagnosticSubjectData::from_value(&Value::Null, "W120").is_none());
    let mut payload = diagnostic_subject_data(&package(b"Tk")).unwrap();
    assert!(DiagnosticSubjectData::from_value(&payload, "W123").is_none());
    payload["code"] = "W123".into();
    assert!(DiagnosticSubjectData::from_value(&payload, "W123").is_none());
    payload["code"] = "W120".into();
    payload["version"] = 2.into();
    assert!(DiagnosticSubjectData::from_value(&payload, "W120").is_none());
}
