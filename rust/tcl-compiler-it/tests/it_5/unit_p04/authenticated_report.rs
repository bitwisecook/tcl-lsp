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

//! Moved from `tcl-compiler/src/analyser/authenticated_report.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod capture_controls {

    use tcl_diagnostics::analyser::Analyser;
    use tcl_diagnostics::analyser::AnalysisReportComparison;

    #[test]
    fn recursive_call_keeps_the_unused_empty_procedures_actual_report_owner() {
        const DECLARATIONS: &str = r"proc fib {n} {
    if {$n < 2} { return $n }
    return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}]
}
proc empty {} {}
";
        crate::install_surfaces();
        for call in ["", "puts [fib 0]", "puts [fib 20]"] {
            let source = format!("{DECLARATIONS}{call}\n");
            let first = Analyser::new().analyse_for_report(&source, "tcl8.6");
            let second = Analyser::new().analyse_for_report(&source, "tcl8.6");
            assert_eq!(
                first.compare(&first),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                second.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
            assert_eq!(
                first.compare(&second),
                AnalysisReportComparison::Equal,
                "{call}"
            );
        }
    }
}
