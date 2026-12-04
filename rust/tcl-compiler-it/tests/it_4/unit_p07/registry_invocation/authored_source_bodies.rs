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

//! Moved from `tcl-compiler/src/registry_invocation/authored_source_bodies.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

use tcl_binding::command_binding::ir::ProcedureBodyKind;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
fn assert_unentered_authored_body(body: &tcl_binding::command_binding::ir::Script) {
    assert!(body.executed_source.is_none());
    assert!(body.facts.native_compilation_admission.is_none());
    assert!(body.facts.native_compilation_failure.is_none());
}

fn assert_bytecode_keeps_authored_bodies_unpublished(registry: &CommandRegistry, source: &str) {
    let bytecode = tcl_lowering::lowering::lower_to_ir_with(
        tcl_lowering::lowering::Lowerer::new(registry.facts()).for_bytecode_backend(),
        source,
    );
    assert!(
        bytecode
            .facts
            .original_authored_declaration_body_units
            .is_empty()
    );
    assert_ne!(
        bytecode.top_level.statements,
        [] as [tcl_binding::command_binding::ir::Statement; 0]
    );
    assert!(bytecode.top_level.statements.iter().any(|statement| {
        bytecode
            .top_level
            .retained_source_tokens_for_statement(statement)
            .is_some_and(|tokens| {
                tokens.argv_texts == ["proc", "$literal", "value", "set out $value"]
            })
    }));
}

#[test]
fn conditional_authored_scalar_geometry_cannot_supply_a_definite_ssa_definition() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "rename $old decl\nproc kept {} {set value 1; return $value}";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_with_config(
        source,
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::default(),
    );
    let write = u32::try_from(source.find("set value").unwrap()).unwrap();
    assert!(
        tcl_compiler::ssa_source_view::original_analysis_definition_at_unit(
            &unit,
            tcl_lexer::Span::new(write + 4, write + 9),
            registry.facts(),
        )
        .is_none()
    );
}

#[test]
fn authored_source_declaration_bodies_are_not_independent_executable_roots() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc subject {} {set value 1; return OK}\nset root VALUE\n";
    let module = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
    assert_eq!(
        module.facts.original_authored_declaration_body_units.len(),
        1
    );
    let roots = module.executable_script_roots();
    assert!(
        roots
            .iter()
            .any(|(script, _)| std::ptr::eq(*script, &raw const module.top_level))
    );
    for &id in module.facts.original_authored_declaration_body_units.keys() {
        assert!(module.procedure_ids.owns(id));
        let procedure = module.body_units.get(&id).unwrap();
        assert!(
            roots
                .iter()
                .all(|(script, _)| !std::ptr::eq(*script, &raw const procedure.body))
        );
        assert!(
            module
                .original_source_procedure_bodies()
                .any(|(owned, body)| { *owned == id && std::ptr::eq(body, procedure) })
        );
        assert!(procedure.publication.is_none());
        assert!(procedure.body.executed_source.is_none());
    }
}

#[test]
fn authored_declaration_cards_retain_actual_source_bodies_without_publication() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc {$literal} {value} {set out $value}";
    let module = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
    assert!(module.procedures.is_empty());
    assert!(module.source_entry().native_entry.is_none());
    assert!(module.source_metadata_input.is_none());
    assert_eq!(
        module.facts.original_authored_declaration_body_units.len(),
        1
    );
    let id = module
        .facts
        .original_authored_declaration_body_units
        .keys()
        .next()
        .unwrap();
    let procedure = module.body_units.get(id).unwrap();
    assert_eq!(procedure.name, "$literal");
    assert_eq!(procedure.params, ["value"]);
    assert!(procedure.publication.is_none());
    let body_tokens = procedure
        .body
        .retained_source_tokens_for_statement(&procedure.body.statements[0])
        .unwrap();
    assert!(
        tcl_binding::registry_invocation::normal_representation_invocation_with_metadata_context(
            registry.facts(),
            None,
            body_tokens
        )
        .is_none()
    );
    assert!(
        tcl_binding::registry_invocation::admitted_native_compiler_invocation(
            registry.facts(),
            None,
            body_tokens
        )
        .is_none()
    );
    let mut stale = body_tokens.clone();
    stale.argv_texts[1] = "different".to_owned();
    assert_unentered_authored_body(&procedure.body);
    assert!(
        module
            .original_source_procedure_bodies()
            .any(|(owned, _)| owned == id)
    );
    let mut changed = module.clone();
    changed.body_units.get_mut(id).unwrap().qualified_name = "report label only".to_owned();
    for facet in 0..8 {
        let mut changed = module.clone();
        match facet {
            0 => changed.source = tcl_lexer::SourceImage::document("different source"),
            1 => changed.body_units.get_mut(id).unwrap().body_kind = ProcedureBodyKind::Named,
            2 => changed.body_units.get_mut(id).unwrap().params_raw = "different".to_owned(),
            3 => changed
                .body_units
                .get_mut(id)
                .unwrap()
                .body
                .statements
                .clear(),
            4 => changed.registry_snapshot = None,
            5 => changed.dialect_profile = Some(tcl_dialect::DialectProfile::plain_tcl()),
            6 => changed.facts.source_entry.unknown_entry = true,
            7 => {
                changed.body_units.get_mut(id).unwrap().span =
                    Span::new(1, u32::try_from(source.len()).unwrap());
            }
            _ => unreachable!(),
        }
    }
    assert_bytecode_keeps_authored_bodies_unpublished(&registry, source);
}
