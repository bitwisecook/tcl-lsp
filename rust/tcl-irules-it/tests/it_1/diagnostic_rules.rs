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

//! The diagnostic contribution as observed through the public analysis entry.

#[test]
fn registered_rules_report_only_for_irules_input() {
    crate::support::install_surfaces();
    let source = "when HTTP_REQUEST { log local0. hi; set static::counter 1 }";
    let irules = tcl_irules::analyser().analyse(source, "f5-irules");
    let plain = tcl_irules::analyser().analyse(source, "tcl8.6");
    let generic = tcl_diagnostics::analyser::Analyser::new().analyse(source, "f5-irules");
    for code in ["IRULE5001", "IRULE4001"] {
        assert!(
            irules
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_str() == code),
            "registered iRules analysis should report {code}"
        );
        assert!(
            !plain
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_str() == code),
            "Tcl analysis should not report {code}"
        );
        assert!(
            !generic
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_str() == code),
            "the generic analyser should require registration for {code}"
        );
    }
}
