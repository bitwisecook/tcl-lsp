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

//! Moved from `tcl-compiler/src/optimiser/elimination/source_purity.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn original_substitution_purity_keeps_alias_prefixes_and_target_barriers() {
    crate::install_surfaces();
    // An unused assignment is removed only when its substitution is pure as
    // written, following aliases to their target and stopping at rebinding.
    for (prefix, value, pure) in [
        ("", "[string length VALUE]", true),
        (
            "interp alias {} len {} string length; ",
            "[len VALUE]",
            true,
        ),
        (
            "rename string moved; interp alias {} len {} moved length; ",
            "[len café]",
            true,
        ),
        (
            "proc string args {puts CHANGED}; ",
            "[string length VALUE]",
            false,
        ),
        (
            "interp alias {} len {} string length; rename string moved; ",
            "[len VALUE]",
            false,
        ),
        (
            "interp alias {} add {} dict set data; ",
            "[add key VALUE]",
            false,
        ),
        ("", "[puts VALUE]", false),
        ("", "[expr {[puts VALUE]}]", false),
        ("", "[expr {[string length VALUE]}]", true),
    ] {
        let source = format!("{prefix}proc p {{}} {{set unused {value}; return}}");
        assert_eq!(
            crate::unit_p07::optimiser::observe::removes(&source, "set unused"),
            pure,
            "{source}"
        );
    }
}

#[test]
fn literal_assignment_purity_keeps_no_evaluation_without_metadata() {
    crate::install_surfaces();
    // A braced value is data, not a command substitution.
    assert!(crate::unit_p07::optimiser::observe::removes(
        "proc p {} {set unused {[puts VALUE]}; return}",
        "set unused"
    ));
}
