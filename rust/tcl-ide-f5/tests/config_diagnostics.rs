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

use bigip_conf::validator::{ConfigDiagnostic, DiagSeverity};
use tcl_core_types::{DiagCode, Severity, UnknownDiagCode};
use tcl_ide_f5::diagnostics::configuration_finding;
use tcl_lexer::{LineIndex, Span};
use tcl_model::diagnostic::Producer;

#[test]
fn config_diagnostic_normalises_its_inclusive_end() {
    let d = ConfigDiagnostic {
        code: "BIGIP6002".to_owned(),
        message: "pool missing".to_owned(),
        severity: DiagSeverity::Warning,
        subject: bigip_conf::validator::ConfigDiagnosticSubject::IRule,
        range: bigip_conf::Range::from_offsets(
            "pool my_pool\n",
            &LineIndex::new("pool my_pool\n"),
            5,
            11,
        ),
    };
    let f = configuration_finding(&d).expect("catalogued code");
    assert_eq!(f.code, DiagCode::Bigip6002);
    assert_eq!(f.span, Span::new(5, 12));
    assert_eq!(f.producer, Producer::BigipModel);
    assert_eq!(f.severity, Severity::Warning);

    let unknown = ConfigDiagnostic {
        code: "BIGIP9999".to_owned(),
        ..d
    };
    assert_eq!(configuration_finding(&unknown), Err(UnknownDiagCode));
}
