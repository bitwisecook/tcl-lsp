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

//! Moved from `tcl-compiler/src/optimiser/elimination/source_reads.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

#[test]
fn original_hidden_read_names_keep_alias_horizons_and_literal_roots() {
    crate::install_surfaces();
    // A store read back through an alias of `set` (whatever its literal
    // name) or through `[set name]` is not removed as dead.
    for (name, read) in [
        (
            "{café(open}",
            "interp alias {} get {} set {café(open}; puts [get]",
        ),
        (
            "{$literal}",
            "interp alias {} get {} set {$literal}; puts [get]",
        ),
        ("saved", "puts [set saved]"),
    ] {
        let store = format!("set {name} 1");
        let source = format!("proc p {{}} {{{store}; {read}; return}}");
        assert!(
            !crate::unit_p07::optimiser::observe::removes(&source, &store),
            "{source}"
        );
    }
    // Control: the same store with no read is removed.
    assert!(crate::unit_p07::optimiser::observe::removes(
        "proc p {} {set saved 1; set saved 2; return}",
        "set saved 1"
    ));
}
