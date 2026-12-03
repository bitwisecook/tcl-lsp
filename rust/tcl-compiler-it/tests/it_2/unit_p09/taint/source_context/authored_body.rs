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

mod controls {
    use self::src_scope::*;
    use tcl_compiler::command_binding::ir_facts::ModuleBinding;
    mod src_scope {
        pub use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit};

        pub use tcl_registry::CommandRegistry;
    }

    const SOURCE: &str = "proc do_eval {x} { eval $x }\nset data [read $fd]\ndo_eval $data\n";

    fn fixture(source: &str, registry: &CommandRegistry) -> CompilationUnit {
        CompilationUnit::build_standalone_for(source, registry.facts(), false)
    }

    fn function(unit: &CompilationUnit) -> &FunctionUnit {
        let body = *unit
            .ir_module
            .facts
            .original_authored_declaration_body_units
            .keys()
            .next()
            .unwrap();
        unit.function_for_body(Some(body)).unwrap()
    }

    #[test]
    fn original_sinking_helper_uses_only_current_authored_may_schema() {
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let unit = fixture(SOURCE, registry);
        assert!(unit.ir_module.source_entry().native_entry.is_none());
        assert!(function(&unit).body_id.is_some());
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        // Dialect build with a defined channel: tclsh errors on an undefined `$fd`.
        let channel = format!("set fd stdin\n{SOURCE}");
        let unit = CompilationUnit::build_for_dialect(&channel, registry.facts(), false, "tcl8.6");
        let warnings =
            tcl_compiler::taint::find_taint_warnings_for_cu(&unit, registry.facts(), Some(dialect));
        assert!(
            warnings
                .iter()
                .any(|warning| warning.code == tcl_core_types::DiagCode::T100
                    && warning.sink_command == "eval")
        );
    }
}
