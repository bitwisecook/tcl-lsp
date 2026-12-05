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

//! Moved from `tcl-compiler/src/analyser/handlers/tests/classes/static_provenance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

#[test]
fn original_if_conditions_keep_selected_grammar_and_unknown_evaluation_boundaries() {
    crate::install_surfaces();
    // Branch selection is observed through I230. tclsh8.6.18/9.0.4:
    // `1 + 2 * 3` takes then, `0` takes else, `1 / 0` raises divide by
    // zero, `$unknown` / `[unknown]` raise; `1_0` is an invalid bareword on
    // 8.6.18 and true on 9.0.4. `abs(1)` and `"1"` are true, but the
    // analysis may abstain on them, so they are not constrained.
    for (dialect, condition, decided) in [
        ("tcl8.6", "1 + 2 * 3", true),
        ("tcl8.6", "0", true),
        ("tcl8.6", "1 / 0", false),
        ("tcl8.6", "$unknown", false),
        ("tcl8.6", "[unknown]", false),
        ("tcl8.6", "1_0", false),
        ("tcl9.0", "1_0", true),
    ] {
        let source = format!("if {{{condition}}} {{set x 1}} else {{set x 2}}");
        let result = Analyser::new().analyse(&source, dialect);
        let i230 = result
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "I230");
        assert_eq!(
            i230, decided,
            "{dialect}: {source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn original_if_branches_use_clause_order_and_complete_original_bodies() {
    crate::install_surfaces();
    // Which body runs is observed through the read after the `if`
    // (tclsh8.6.18/9.0.4): a selected body that sets `x` leaves no W210 on
    // `puts $x`; a selected body that does not set it, or no body, leaves
    // the read unbound; a raising condition leaves the read unreached.
    for (source, unbound) in [
        ("if {1} {set x 1} else {set y 2}\nputs $x\n", false),
        (
            "if {0} {set y 1} elseif {1} {set x 2} else {set y 3}\nputs $x\n",
            false,
        ),
        ("if {0} {set x 1}\nputs $x\n", true),
        ("if {0} {set x 1} else {set y 1}\nputs $x\n", true),
        (
            "if {1} {set x 1} elseif {1 / 0} {set y 2}\nputs $x\n",
            false,
        ),
        ("if {$unknown} {set x 1} else {set y 2}\nputs $x\n", false),
        ("if {1 / 0} {set x 1}\nputs $x\n", false),
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        let w210 = result
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "W210" && d.message.contains("'x'"));
        assert_eq!(w210, unbound, "{source}: {:?}", result.diagnostics);
    }
}
