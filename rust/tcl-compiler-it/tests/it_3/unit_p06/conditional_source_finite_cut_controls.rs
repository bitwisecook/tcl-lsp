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

//! Moved from `tcl-compiler/src/command_binding/conditional_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn a_genuine_point_cannot_replace_a_withdrawn_finite_plan() {
    crate::install_surfaces();
    let source = "source child.tcl";
    let parent = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            source, &parent, 0,
        )
        .unwrap();
    let point = load.source_point_entry(&parent).unwrap();
    assert!(point.matches_parent_analysis(&parent));
}
