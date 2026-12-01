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

//! The command a sink statement really runs: constant and colon-run heads, instance receivers, bindings, aliases, renames and shadowed builtins.

#[test]
fn a_colon_run_head_still_names_its_own_global_target() {
    // tclsh 8.6/9.0/9.1: `interp alias {} :::puts {} puts` aliases `::puts`
    // onto itself and deletes it; the next `puts` is `invalid command name`.
    assert!(super::super::global_heads_name_one_command(
        "puts", ":::puts"
    ));
    assert!(super::super::global_heads_name_one_command(
        "::puts", "puts"
    ));
    assert!(!super::super::global_heads_name_one_command(
        "puts", ":puts"
    ));
    assert!(!super::super::global_heads_name_one_command(
        "puts", "ns::puts"
    ));
}
