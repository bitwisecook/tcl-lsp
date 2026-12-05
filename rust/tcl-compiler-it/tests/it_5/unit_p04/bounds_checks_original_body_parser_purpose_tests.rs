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

//! Moved from `tcl-compiler/src/analyser/bounds_checks/original_body_parser_purpose_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;

fn w241(source: &str, dialect: &str) -> bool {
    Analyser::new()
        .analyse(source, dialect)
        .diagnostics
        .iter()
        .any(|d| d.code == DiagCode::W241)
}

/// A leading BOM in an extracted loop body or step is command content, not
/// whitespace: `\u{feff}incr` is not an increment, so the counter's write
/// is unproven. (Rewritten from
/// `original_loop_body_and_step_parsers_keep_bom_as_command_content`, which
/// called the private `body_increment` and `sole_command`; the observation
/// is W241.)
#[test]
fn original_loop_body_and_step_parsers_keep_bom_as_command_content() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Retained conditional schema/body syntax; no executed loop/cell effect proof.
    assert!(w241(
        "proc p {} {set counter 0; while {$counter < 10} {incr counter -1}}",
        "tcl9.1"
    ));
    assert!(!w241(
        "proc p {} {set counter 0; while {$counter < 10} {\u{feff}incr counter -1}}",
        "tcl9.1"
    ));
}

/// The same at each depth of the body walk: `\u{feff}break` is not `break`.
/// (Rewritten from `original_body_walk_keeps_leading_bom_as_command_content_at_each_depth`,
/// which called the private `body_may_exit`.)
#[test]
fn original_body_walk_keeps_leading_bom_as_command_content_at_each_depth() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Retained available schema plus lexical body topology, no entered loop/exit.
    assert!(!w241("while 1 {break}", "tcl9.1"));
    assert!(w241("while 1 {\u{feff}break}", "tcl9.1"));
    assert!(w241("while 1 {if 1 {\u{feff}break}}", "tcl9.1"));
    assert!(!w241("while 1 {if 1 {break}}", "tcl9.1"));
}
