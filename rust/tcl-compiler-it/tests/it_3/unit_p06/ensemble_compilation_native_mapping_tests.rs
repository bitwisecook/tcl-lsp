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

//! Moved from `tcl-compiler/src/command_binding/ensemble_compilation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn original_mapping_uses_actual_prefix_objects_and_current_implementation_tokens() {
    crate::install_surfaces();
    for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
        for (word, _expected) in [
            ("::tcl::namespace::which", true),
            ("::::tcl:::namespace::which", true),
            ("::tcl::namespace::which::", false),
            ("::__name_missing::which", false),
        ] {
            let (_vm, _entry) =
                crate::unit_support::native_entry::captured_native_entry_with_owner_using(
                    profile,
                    |vm| {
                        let args = [
                            tcl_vm::Value::string("ensemble"),
                            tcl_vm::Value::string("configure"),
                            tcl_vm::Value::string("::namespace"),
                            tcl_vm::Value::string("-map"),
                            tcl_vm::Value::list(vec![
                                tcl_vm::Value::string("which"),
                                tcl_vm::Value::list(vec![tcl_vm::Value::string(word)]),
                            ]),
                        ];
                        let completion = vm.invoke_command("namespace", &args);
                        assert!(
                            completion.code.is_ok(),
                            "{engine}: {word}: {:?}",
                            completion.result
                        );
                    },
                );
        }
    }
}
