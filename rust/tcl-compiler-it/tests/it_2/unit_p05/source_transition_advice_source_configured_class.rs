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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_configured_class.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::*;
use tcl_compiler::registry_invocation::source_structure::source_class_reference_at;
use tcl_compiler::registry_invocation::source_structure::source_configured_class_at;
fn at(source: &str, marker: &str) -> u32 {
    u32::try_from(source.find(marker).unwrap()).unwrap()
}
#[test]
fn original_configured_class_retains_moved_target_and_captured_operand() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    let source = "oo::class create C {method m {} {}}; rename C Held; interp alias {} configure {} oo::define Held; unavailable; configure {export m}";
    for profile in ["tcl", "tcl9.0"] {
        let analysis = Analyser::new().analyse(source, profile);
        let offset = at(source, "configure {export");
        let receipt = source_configured_class_at(source, &analysis, offset).unwrap();
        assert_eq!(receipt.target_input().bytes(), b"Held");
        assert_eq!(receipt.class_declaration().name_input().bytes(), b"C");
        assert_eq!(
            receipt.class_declaration().source_slot().simple.as_bytes(),
            b"Held"
        );
        assert!(
            receipt
                .obligations()
                .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
        );
        if profile == "tcl" {
            assert!(
                receipt
                    .class_declaration()
                    .logical_source_class(&analysis)
                    .is_some()
            );
            assert!(
                receipt
                    .class_declaration()
                    .source_class(&analysis)
                    .is_none()
            );
        } else {
            let native = receipt.target_input().native_input().unwrap();
            assert!(source_class_reference_at(source, &analysis, offset, native).is_some());
            assert!(
                receipt
                    .class_declaration()
                    .source_class(&analysis)
                    .is_some()
            );
            assert!(
                receipt
                    .class_declaration()
                    .logical_source_class(&analysis)
                    .is_none()
            );
        }
    }
}
#[test]
fn original_configured_class_refuses_known_barriers_and_object_targets() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    for operation in [
        "rename C {}",
        "rename C Held",
        "rename C {}; proc C {} {}",
        "interp alias {} Alias {} C",
    ] {
        let target = if operation.starts_with("interp") {
            "Alias"
        } else {
            "C"
        };
        let source = format!(
            "oo::class create C {{method m {{}} {{}}}}; {operation}; oo::define {target} {{export m}}"
        );
        for profile in ["tcl", "tcl9.0"] {
            let analysis = Analyser::new().analyse(&source, profile);
            assert!(
                source_configured_class_at(&source, &analysis, at(&source, "oo::define")).is_none(),
                "{profile}: {operation}"
            );
        }
    }
    let source = "oo::class create C {}; oo::objdefine C {export create}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    assert!(source_configured_class_at(source, &analysis, at(source, "oo::objdefine")).is_none());
}
#[test]
fn original_configured_class_keeps_full_input_and_unique_logical_metadata() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    let source = "oo::class create C {method m {} {}}; oo::define C {export m}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let offset = at(source, "oo::define");
    let receipt = source_configured_class_at(source, &analysis, offset).unwrap();
    assert!(
        receipt
            .class_declaration()
            .logical_source_class(&analysis)
            .is_some()
    );
    assert!(
        source_configured_class_at(&format!("# shifted\n{source}"), &analysis, offset).is_none()
    );
    let duplicate = analysis.all_classes.values().next().unwrap().clone();
    analysis
        .all_classes
        .insert("reported_duplicate".into(), duplicate);
    assert!(
        receipt
            .class_declaration()
            .logical_source_class(&analysis)
            .is_none()
    );
    analysis.resolved_input = None;
    assert!(source_configured_class_at(source, &analysis, offset).is_none());
}
