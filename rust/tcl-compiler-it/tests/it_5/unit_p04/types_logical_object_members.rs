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

//! Moved from `tcl-compiler/src/analyser/types/logical_object_members.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_compiler::analyser::types::*;

#[test]
fn logical_object_names_and_masks_require_the_current_selected_state() {
    crate::install_surfaces();
    let source = "oo::class create C {method masked {} {}}; set o [C new]; oo::objdefine $o {method {$own} {} {}; export {$own}; unexport masked}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let state = analysis.object_member_state["o"].last().unwrap();
    let view = analysis
        .logical_source_object_member_state(state)
        .expect("current original per-object source");
    let method = &state.methods["$own"];
    assert_eq!(view.source_word(method).as_deref(), Some("{$own}"));
    assert_eq!(view.export_names().collect::<Vec<_>>(), vec!["$own"]);
    assert_eq!(view.unexport_names().collect::<Vec<_>>(), vec!["masked"]);
    assert!(view.name_operand(&method.clone()).is_none());
    assert!(
        analysis
            .logical_source_object_member_state(&state.clone())
            .is_none()
    );
    let mut changed = analysis.clone();
    changed
        .object_member_state
        .get_mut("o")
        .unwrap()
        .last_mut()
        .unwrap()
        .unexports
        .clear();
    let state = changed.object_member_state["o"].last().unwrap();
    assert!(changed.logical_source_object_member_state(state).is_none());
    let mut changed = analysis.clone();
    changed.resolved_input = None;
    let state = changed.object_member_state["o"].last().unwrap();
    assert!(changed.logical_source_object_member_state(state).is_none());
}

#[test]
fn logical_object_source_preserves_prior_operands_and_refuses_open_mutations() {
    crate::install_surfaces();
    let prefix = "oo::class create C {}; set o [C new]; oo::objdefine $o {method first {} {}};";
    let source = format!("{prefix} oo::objdefine $o {{method second {{}} {{}}}}");
    let analysis = Analyser::new().analyse(&source, "tcl");
    let state = analysis.object_member_state["o"].last().unwrap();
    let view = analysis.logical_source_object_member_state(state).unwrap();
    for name in ["first", "second"] {
        assert_eq!(
            view.source_word(&state.methods[name]).as_deref(),
            Some(name)
        );
    }
    for suffix in [
        "oo::objdefine $o {renamemethod first moved}",
        "oo::objdefine $o {unexport $computed}",
        "oo::objdefine [pick] {unexport first}",
    ] {
        let source = format!("{prefix} {suffix}");
        let analysis = Analyser::new().analyse(&source, "tcl");
        let state = analysis.object_member_state["o"].last().unwrap();
        assert!(analysis.logical_source_object_member_state(state).is_none());
    }
}

#[test]
fn objdefine_receiver_keeps_literal_sigils_separate_from_scalar_references() {
    crate::install_surfaces();
    let source = "oo::class create C {}; C create {$literal}; C create literal; oo::objdefine {$literal} {method own {} {}}; oo::objdefine literal {method other {} {}}; set o [C new]; oo::objdefine \"$o\" {method quoted {} {}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let literal = analysis.object_member_state["$literal"].last().unwrap();
    assert!(literal.methods.contains_key("own"));
    assert!(!literal.methods.contains_key("other"));
    let bare = analysis.object_member_state["literal"].last().unwrap();
    assert!(bare.methods.contains_key("other"));
    assert!(!bare.methods.contains_key("own"));
    let variable = analysis.object_member_state["o"].last().unwrap();
    assert!(variable.methods.contains_key("quoted"));
}
