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

//! Moved from `tcl-compiler/src/body_analysis_capsule/readonly_authored_coverage.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::compilation_unit::CompilationUnit;

fn fixture() -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = context.commands().profile().unwrap();
    let unit = CompilationUnit::build_with_options(
        "proc kept {x} {set value $x; return $value}\nproc other {} {return OTHER}\n",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            dialect: Some(profile),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
    );
    (context, unit)
}

#[test]
fn readonly_authored_coverage_preserves_both_actual_analysis_inventories() {
    crate::install_surfaces();
    let (_context, unit) = fixture();
    let module = &unit.ir_module;
    assert_eq!(
        module.facts.original_authored_declaration_body_units.len(),
        2
    );
    assert_eq!(module.installed_procedure_body_units.len(), 2);
    // One analysis unit per evaluated `proc`, each carrying its Installed
    // lowering: four lowerings, two units.
    assert_eq!(module.body_units.len(), 2);
    assert_eq!(module.carried_installed_lowerings.len(), 2);
    assert_eq!(module.body_lowerings().count(), 4);
    assert_eq!(unit.body_units.len(), 2);
    assert_eq!(unit.carried_installed_lowerings.len(), 2);
    assert_eq!(unit.body_lowering_functions().count(), 4);
    for &installed in module.installed_procedure_body_units.keys() {
        assert!(!module.body_units.contains_key(&installed));
        assert!(
            module
                .body_lowering(&installed)
                .unwrap()
                .body
                .executed_source
                .is_some()
        );
    }
    assert!(module.source_metadata_input.is_none());
    assert!(module.source_entry().native_entry.is_none());
    assert_eq!(module.installed_procedure_body_units.len(), 2);
    assert_eq!(
        module.facts.original_authored_declaration_body_units.len(),
        2
    );
}
