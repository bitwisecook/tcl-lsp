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

//! Moved from `tcl-compiler/src/registry_invocation/authored_controls.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use

#[test]
fn authored_scalar_ssa_keeps_source_frames_separate_from_cells_and_each_other() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc first {} {set value ONE; return $value}\nproc second {} {set value TWO; return $value}\n";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_with_config(
        source,
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::default(),
    );
    let definitions = source
        .match_indices("set value")
        .map(|(offset, _)| {
            tcl_compiler::ssa_source_view::original_analysis_definition_at_unit(
                &unit,
                tcl_lexer::Span::new(
                    u32::try_from(offset).unwrap() + 4,
                    u32::try_from(offset).unwrap() + 9,
                ),
                registry.facts(),
            )
            .expect("retained authored scalar definition")
        })
        .collect::<Vec<_>>();
    assert_eq!(definitions.len(), 2);
    let identities = definitions
        .iter()
        .map(|definition| {
            let ssa = &definition.function().ssa;
            assert!(ssa.cell_key(definition.symbol()).is_none());
            ssa.source_variable_symbol(definition.symbol())
                .expect("source identity")
        })
        .collect::<Vec<_>>();
    assert_ne!(identities[0], identities[1]);
}

#[test]
fn authored_scalar_bodies_retain_real_source_definitions_without_native_admission() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc p {} {set value 123; set value TEXT; return $value}\n";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_with_config(
        source,
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::default(),
    );
    assert!(unit.ir_module.source_metadata_input.is_none());
    assert!(
        unit.ir_module
            .source_entry()
            .metadata_context
            .is_standalone()
    );
    let (&body, _) = unit
        .ir_module
        .facts
        .original_authored_declaration_body_units
        .iter()
        .next()
        .expect("genuine authored source declaration body");
    let function = unit.function_for_body(Some(body)).unwrap();
    let procedure = unit.original_procedure_for_body(body).unwrap();
    for statement in &procedure.body.statements {
        let tokens = procedure
            .body
            .retained_source_tokens_for_statement(statement)
            .unwrap();
        assert!(
            tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
                registry.facts(), None, tokens,
            )
            .is_none()
        );
        assert!(
            tcl_binding::registry_invocation::admitted_native_compiler_invocation(
                registry.facts(),
                None,
                tokens
            )
            .is_none()
        );
        let mut changed = tokens.clone();
        changed.argv_texts[0].push('_');
    }
    let definitions = source
        .match_indices("set value")
        .map(|(offset, _)| {
            tcl_compiler::ssa_source_view::original_analysis_definition_at_unit(
                &unit,
                tcl_lexer::Span::new(
                    u32::try_from(offset).unwrap() + 4,
                    u32::try_from(offset).unwrap() + 9,
                ),
                registry.facts(),
            )
            .expect("retained authored scalar definition")
        })
        .collect::<Vec<_>>();
    assert_eq!(definitions.len(), 2);
    assert!(
        definitions
            .iter()
            .all(|definition| std::ptr::eq(definition.function(), function))
    );
    assert_eq!(definitions[0].symbol(), definitions[1].symbol());
    assert_ne!(definitions[0].version(), definitions[1].version());
    let offset = u32::try_from(source.find("$value").unwrap()).unwrap();
    let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
        &unit,
        tcl_lexer::Span::new(offset, offset + 6),
        registry.facts(),
    )
    .expect("actual authored source read");
    assert!(std::ptr::eq(read.function(), function));
    assert_eq!(read.symbol(), definitions[1].symbol());
    assert_eq!(read.version(), Some(definitions[1].version()));
}

#[test]
fn authored_scalar_source_keeps_alias_array_computed_and_expanded_cases_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for source in [
        "proc p {} {set array(key) TEXT}",
        "proc p {} {set ::value TEXT}",
        "proc p {} {set $name TEXT}",
        "proc p {} {set value [helper]}",
        "proc p {} {set {*}{value TEXT}}",
        "proc p {} {global value; set value TEXT}",
        "interp alias {} setter {} set; proc p {} {setter value TEXT}",
        "proc set args {return OVERRIDE}; proc p {} {set value TEXT}",
    ] {
        let module = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
        let mut tested = 0;
        for (_, procedure) in module.original_source_procedure_bodies() {
            for statement in &procedure.body.statements {
                let Some(tokens) = procedure
                    .body
                    .retained_source_tokens_for_statement(statement)
                else {
                    continue;
                };
                if tokens
                    .argv_texts
                    .first()
                    .is_some_and(|head| head == "set" || head == "setter")
                {
                    assert!(
                        matches!(
                            statement,
                            tcl_binding::command_binding::ir::Statement::Call { .. }
                        ),
                        "{source}"
                    );
                    tested += 1;
                }
            }
        }
        assert_eq!(tested, 1, "{source}");
    }
}

#[test]
fn authored_scalar_return_refuses_combined_arrays_and_nul_names() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for source in [
        "proc p {} {return ${array(key)}}",
        "proc p {} {return ${nul\0name}}",
    ] {
        let module = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
        let bodies = module
            .original_source_procedure_bodies()
            .collect::<Vec<_>>();
        let [(_, procedure)] = bodies.as_slice() else {
            panic!("one genuine original Authored declaration");
        };
        assert_eq!(procedure.body.statements.len(), 1);
        let statement = &procedure.body.statements[0];
        assert!(matches!(
            statement,
            tcl_binding::command_binding::ir::Statement::Call { .. }
        ));
    }
}

#[test]
fn authored_control_bodies_keep_source_scope_without_execution_owners() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let module = tcl_lowering::lowering::lower_to_ir(
        "proc p {} {if {$x} {set {$literal} VALUE}; catch {set {$other} VALUE} result}",
        registry.facts(),
    );
    let (_, procedure) = module.original_source_procedure_bodies().next().unwrap();
    let tcl_binding::command_binding::ir::Statement::If { clauses, .. } =
        &procedure.body.statements[0]
    else {
        panic!("original conditional If source structure");
    };
    let child = &clauses[0].body;
    assert!(child.executed_source.is_none());
    assert_eq!(child.statements.len(), 1);
    let tokens = child
        .retained_source_tokens_for_statement(&child.statements[0])
        .unwrap();
    assert!(
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            registry.facts(),
            None,
            tokens
        )
        .is_none()
    );
    assert!(
        tcl_binding::registry_invocation::admitted_native_compiler_invocation(
            registry.facts(),
            None,
            tokens
        )
        .is_none()
    );
    assert!(matches!(
        procedure.body.statements[1],
        tcl_binding::command_binding::ir::Statement::Catch { .. }
    ));
    let top =
        tcl_lowering::lowering::lower_to_ir("if {$x} {catch {set x 1} result}", registry.facts());
    let tcl_binding::command_binding::ir::Statement::If { clauses, .. } =
        &top.top_level.statements[0]
    else {
        panic!("original top-level conditional If");
    };
    assert!(matches!(
        clauses[0].body.statements[0],
        tcl_binding::command_binding::ir::Statement::Catch { .. }
    ));
}
