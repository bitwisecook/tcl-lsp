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

//! Moved from `tcl-compiler/src/analyser/diagnostics/helpers/original_resolved_variable_advice_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn literal_variable_diagnostics_keep_defined_names_and_startup_advice_distinct() {
    crate::install_surfaces();
    // naming.diagnostics.original-resolved-variable-name-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-resolved-variable-name-advice.md
    // Genuine retained Logical analysis, not original Native read or store
    // admission. Check emitted diagnostics and exact read geometry.
    for source in [
        "puts ${$argv}",
        "set {$counter} VALUE; puts ${counter}; puts ${$counter}",
    ] {
        let mut analyser = tcl_diagnostics::analyser::Analyser::new();
        let analysis = analyser.analyse(source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        let reads: Vec<_> = analysis
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W210)
            .map(|diagnostic| &source[diagnostic.span.as_range()])
            .collect();
        let expected = if source.starts_with("puts") {
            "${$argv}"
        } else {
            "${counter}"
        };
        assert_eq!(reads, vec![expected], "{source:?}");
    }
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse("puts $argv", "tcl");
    assert!(analysis.allows_retained_logical_declaration_advice());
    assert!(
        !analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W210)
    );
}
#[test]
fn literal_scalar_parentheses_do_not_borrow_array_root_parameters() {
    crate::install_surfaces();
    // naming.diagnostics.original-resolved-variable-name-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-resolved-variable-name-advice.md
    // Retained Logical read-before-set advice only: these authored names
    // and spans do not establish a Native array kind or current element.
    for (source, expected) in [
        ("proc f {a} {puts ${a(b}}", vec!["${a(b}"]),
        ("proc f {é} {puts ${é(b}}", vec!["${é(b}"]),
        ("proc f {{$a}} {puts ${$a(b}}", vec!["${$a(b}"]),
        ("proc f {a} {puts ${a(k)}}", vec![]),
        ("proc f {é} {puts ${é(k)}}", vec![]),
        ("proc f {{$a}} {puts ${$a(k)}}", vec![]),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        let reads: Vec<_> = analysis
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W210)
            .map(|diagnostic| &source[diagnostic.span.as_range()])
            .collect();
        assert_eq!(reads, expected, "{source:?}");
    }
}
