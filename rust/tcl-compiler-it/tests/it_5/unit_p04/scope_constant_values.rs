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

//! Moved from `tcl-compiler/src/analyser/scope/constant_values.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod unentered_body_tests {

    /// tclsh 8.4.20 and 9.1.0: after `ns::p 1`, `$::ns::v` is 2: `set $n 2`
    /// wrote `v`, not `other`, so the name is not the constant `other`.
    #[test]
    fn a_body_the_analysis_cannot_enter_withdraws_the_constants_before_it() {
        crate::install_surfaces();
        let source = "namespace eval ::ns {\n    variable v 1\n    proc p {c} { set n other ; if {$c} { set n v } ; variable v ; set $n 2 }\n}\n";
        let result = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        let resolved = result
            .dynamic_variable_names
            .iter()
            .map(|site| site.resolved.clone())
            .collect::<Vec<_>>();
        assert_eq!(resolved, [None]);
    }
}
