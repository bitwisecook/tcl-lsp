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

use tcl_compiler::analyser::state::Analyser;
#[test]
fn opaque_literal_channel_keeps_its_original_call_debt() {
    crate::install_surfaces();
    let source = "proc host_old {value} { return $value }\nputs \"🧪 café\"; puts [host_old 7]\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let calls =
        tcl_compiler::registry_invocation::source_structure::source_original_procedure_calls(
            source, &analysis,
        )
        .unwrap();
    let offset = u32::try_from(source.find("host_old 7").unwrap()).unwrap();
    let call = calls
        .iter()
        .find(|call| {
            call.original_words()
                .first()
                .is_some_and(|head| head.span().start() == offset)
        })
        .unwrap();
    assert_ne!(call.uncertain_operations(), []);
}
#[test]
fn quiet_root_call_advice_keeps_its_genuine_query_and_body_horizon() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0"] {
        let source = "proc host_old {value} {return $value}\nset host_marker VALUE; proc host_caller {} {return [host_old 7]}\n";
        let analysis = Analyser::new().analyse(source, dialect);
        let _input = analysis.resolved_input.as_ref().unwrap();
        let realm = analysis.retained_command_realm().unwrap();
        let _bindings = realm.source_bindings_ref();
        let offset = u32::try_from(source.find("host_old 7").unwrap()).unwrap();
        let calls =
            tcl_compiler::registry_invocation::source_structure::source_original_procedure_calls(
                source, &analysis,
            )
            .unwrap();
        assert!(calls.iter().any(|call| {
            call.original_words()
                .first()
                .is_some_and(|head| head.span().start() == offset)
                && call.uncertain_operations().is_empty()
        }));
        let foreign = Analyser::new().analyse(source, dialect);
        let _foreign_bindings = foreign
            .retained_command_realm()
            .unwrap()
            .source_bindings_ref();

        for earlier in ["puts VALUE", "set host_marker [opaque]"] {
            let source = format!(
                "proc host_old {{value}} {{return $value}}; {earlier}; proc host_caller {{}} {{return [host_old 7]}}"
            );
            let analysis = Analyser::new().analyse(&source, dialect);
            let calls =
                tcl_compiler::registry_invocation::source_structure::source_original_procedure_calls(
                    &source, &analysis,
                )
                .unwrap();
            assert!(
                !calls
                    .iter()
                    .any(|call| call.uncertain_operations().is_empty()),
                "{dialect}: {source}"
            );
        }
        let source = "proc host_old {value} {return $value}; set host_marker VALUE; proc host_caller {} {opaque; return [host_old 7]}";
        let analysis = Analyser::new().analyse(source, dialect);
        let calls =
            tcl_compiler::registry_invocation::source_structure::source_original_procedure_calls(
                source, &analysis,
            )
            .unwrap();
        assert!(
            !calls
                .iter()
                .any(|call| call.uncertain_operations().is_empty()),
            "{dialect}: body-local debt"
        );
    }
}
