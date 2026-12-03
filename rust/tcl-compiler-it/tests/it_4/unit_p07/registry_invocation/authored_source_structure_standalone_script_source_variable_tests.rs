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

use tcl_compiler::command_binding::ir_facts::ModuleBinding;

#[test]
fn possible_root_script_sink_uses_original_argv_without_execution_grant() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "set x [read $fd]\neval $x",
        registry.facts(),
        false,
    );
    let warnings = tcl_compiler::taint::find_taint_warnings_for_cu(
        &unit,
        registry.facts(),
        registry.profile(),
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.code.to_string() == "T100"
                && warning.sink_command == "eval"
                && warning.variable == "x")
    );
    assert!(unit.ir_module.source_entry().native_entry.is_none());
    assert!(unit.ir_module.source_metadata_input.is_none());
}
#[test]
fn literal_script_write_and_unknown_rhs_keep_distinct_advisory_taint() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (text, tainted) in [
        ("set x VALUE\neval $x", false),
        ("set x [read $fd]\neval $x", true),
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            text,
            registry.facts(),
            false,
        );
        let warnings = tcl_compiler::taint::find_taint_warnings_for_cu(
            &unit,
            registry.facts(),
            registry.profile(),
        );
        assert_eq!(
            warnings.iter().any(|warning| {
                warning.code.to_string() == "T100"
                    && warning.sink_command == "eval"
                    && warning.variable == "x"
            }),
            tainted,
            "{text}"
        );
        assert!(unit.ir_module.source_entry().native_entry.is_none());
    }
}
