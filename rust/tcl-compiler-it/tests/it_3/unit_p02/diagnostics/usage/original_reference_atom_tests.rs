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

//! Moved from `tcl-compiler/src/analyser/diagnostics/usage/original_reference_atom_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_core_types::DiagCode;
#[test]
fn nested_expression_fix_retains_current_whole_word_geometry_and_configuration() {
    crate::install_surfaces();
    let source = "set { with space } 7; expr {[expr {${ with space }}] + 1}";
    let result = Analyser::new().analyse(source, "tcl8.6");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagCode::W114)
        .expect("actual original expression role and nested expression source");
    assert_eq!(diagnostic.fixes.len(), 1);
    assert_eq!(diagnostic.fixes[0].new_text, "${ with space }");
    assert_eq!(
        &source[diagnostic.fixes[0].span.as_range()],
        "[expr {${ with space }}]"
    );
    assert_eq!(
        diagnostic.fixes[0].safety,
        tcl_compiler::irules_checks::FixSafety::RequiresReview
    );
}
