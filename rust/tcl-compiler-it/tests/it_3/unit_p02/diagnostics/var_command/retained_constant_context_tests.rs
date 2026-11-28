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

//! Moved from `tcl-compiler/src/analyser/diagnostics/var_command/retained_constant_context_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::super::support::reports;
use tcl_core_types::DiagCode;

#[test]
fn array_constant_harvest_uses_retained_operand_grammar_over_catalogue_profile() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original source-value advice; no executed store or Native argv claim.
    // `\U0001F600` is a code point escape from Tcl 9.0 and the literal text
    // `U0001F600` before, so the harvested command name differs by grammar:
    // the procedure named `U0001F600` is the callee only under 8.4.
    let source =
        "proc U0001F600 {a} {}\narray set state \"callback \\U0001F600\"\n$state(callback) hi";
    assert!(!reports(source, "tcl8.4", DiagCode::W307));
    assert!(reports(source, "tcl9.0", DiagCode::W307));
}
