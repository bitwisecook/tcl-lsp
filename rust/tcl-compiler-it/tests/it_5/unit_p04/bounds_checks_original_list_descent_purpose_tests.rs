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

//! Moved from `tcl-compiler/src/analyser/bounds_checks/original_list_descent_purpose_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;

fn w231(source: &str) -> bool {
    Analyser::new()
        .analyse(source, "tcl9.0")
        .diagnostics
        .iter()
        .any(|d| d.code == DiagCode::W231)
}

/// The list length `lset` is checked against comes from the most recent
/// `set` in the same body; a file's leading BOM is skipped, an extracted
/// body's is command content. (Rewritten from
/// `original_list_descent_keeps_file_bom_and_extracted_body_marks_distinct`,
/// which called the private `infer_list_length_from_recent_set`; the
/// observation is W231, and the braced-variable lexer-config half is not
/// observable through a dialect name.)
#[test]
fn original_list_descent_keeps_file_bom_and_extracted_body_marks_distinct() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // This lexical list-length projection grants no getter, store or frame.
    assert!(w231("\u{feff}set xs {a b}; lset xs 9 v"));
    assert!(!w231("if 1 {\u{feff}set xs {a b}; lset xs 9 v}"));
    assert!(w231("if 1 {set xs {a b}; lset xs 9 v}"));
}
