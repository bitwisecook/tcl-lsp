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
fn finite_continuation_joins_same_parent_child_and_reuses_only_live_actual_owners() {
    crate::install_surfaces();
    let source = "source child.tcl; set after ONE; source next.tcl";
    let parent = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            source, &parent, 0,
        )
        .unwrap();
    let point = load.source_point_entry(&parent).unwrap();
    let child = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", &point)
        .unwrap();
    let continuation = load.conditional_continuation(&parent, &child).unwrap();
    assert_eq!(
        load.conditional_continuation(&parent, &child),
        Some(continuation.clone())
    );
    assert!(continuation.matches_parent_analysis(&parent.clone()));
    assert!(continuation.matches_child_analysis(&child.clone()));
    let foreign_child = tcl_compiler::analyser::Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", &point)
        .unwrap();
    assert!(!continuation.matches_child_analysis(&foreign_child));
    assert_ne!(
        load.conditional_continuation(&parent, &foreign_child),
        Some(continuation)
    );
    let foreign_parent = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    assert!(
        load.conditional_continuation(&foreign_parent, &child)
            .is_none()
    );
    for unknown in ["unknown_writer", "error STOP", "return VALUE"] {
        let child = tcl_compiler::analyser::Analyser::new()
            .analyse_with_source_point_entry(unknown, "tcl8.6", &point)
            .unwrap();
        assert!(
            load.conditional_continuation(&parent, &child).is_none(),
            "{unknown}"
        );
    }
}
