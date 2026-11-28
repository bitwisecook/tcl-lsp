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

//! Moved from `tcl-compiler/src/command_binding/original_missing_command.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use

fn w128_count(source: &str) -> usize {
    crate::unit_support::builders::analyse(source, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "W128")
        .count()
}

#[test]
fn original_missing_mutated_slot_requires_current_complete_source() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    assert_eq!(w128_count("proc old {} {}; rename old {}; old"), 1);
    assert_eq!(w128_count("proc old {} {}; rename old {}; other"), 0);
}

#[test]
fn source_absence_does_not_turn_external_or_dynamic_heads_into_rebound_slots() {
    crate::install_surfaces();
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    for source in [
        "proc old {} {}; rename old {}; external",
        "proc old {} {}; rename old {}; $head",
        "proc old {} {}; rename old {}; proc old {} {}; old",
        "proc old {} {}; rename $name {}; old",
        "proc old {} {}; rename old {}; old [proc old {} {}]",
    ] {
        assert_eq!(w128_count(source), 0, "{source}");
    }
}
