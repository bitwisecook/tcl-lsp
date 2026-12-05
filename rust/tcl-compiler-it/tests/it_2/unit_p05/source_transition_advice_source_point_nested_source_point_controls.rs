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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_point.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_binding::registry_invocation::source_structure::original_project_source_load_at;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn nested_namespace_point_uses_the_selected_body_graph_without_normal_or_native_grants() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let source = "namespace eval ::app {source child.tcl}";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("source child").unwrap()).unwrap();
    let load = original_project_source_load_at(source, &parent, offset).unwrap();
    let point = load.source_point_entry(&parent).unwrap();
    assert!(point.matches_parent_analysis(&parent));
    assert!(!point.matches_parent_analysis(&Analyser::new().analyse(source, "tcl8.6")));
    let child = Analyser::new()
        .analyse_with_source_point_entry("proc child {} {}", "tcl8.6", &point)
        .expect("actual nested namespace source graph");
    assert!(point.matches_child_analysis(&child));
    assert!(child.all_procs.contains_key("::app::child"));
    assert!(!child.all_procs.contains_key("::child"));
    assert_ne!(point.obligations(), []);
    let source = "namespace eval ::app {set ::auto_index(unknown_writer) {source lib.tcl}; unknown_writer; source child.tcl}";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("source child").unwrap()).unwrap();
    assert!(
        original_project_source_load_at(source, &parent, offset)
            .unwrap()
            .source_point_entry(&parent)
            .is_none()
    );
}
