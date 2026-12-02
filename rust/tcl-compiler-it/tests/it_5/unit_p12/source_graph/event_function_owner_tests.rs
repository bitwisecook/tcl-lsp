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

//! Moved from `tcl-compiler/src/source_graph.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::Module;
use tcl_compiler::Procedure;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::source_graph::*;
use tcl_core_types::ProcedureId;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;

fn build_unit(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> CompilationUnit {
    let result = build_unit_borrowed(source, &context);
    drop(context);
    result
}

fn build_unit_borrowed(
    source: &str,
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> CompilationUnit {
    let profile = tcl_dialect::DialectProfile::irules();
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let options = UnitBuildOptions {
        registry: context.commands().facts(),
        defer_top_level: false,
        config,
        dialect: Some(profile),
        external_call_sites: None,
        declared_commands: None,
    };
    CompilationUnit::build_with_context_registry(
        source,
        options,
        None,
        std::sync::Arc::clone(context),
    )
}

#[test]
fn genuine_rule_loader_events_retain_only_their_current_original_operands() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let source = "when HTTP_REQUEST {}; when CLIENT_ACCEPTED {}";
    let unit = build_unit(source, context.clone());
    let module = &unit.ir_module;
    assert_eq!(module.irules_event_bodies.len(), 2);
    assert!(module.source_entry.native_entry.is_none());
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let stale =
        tcl_lexer::SourceImage::from_bytes(b"changed source".as_slice(), module.source.channel());
    let changed_config = tcl_lexer::LexerConfig {
        strict_quoting: !module.lexer_config.strict_quoting,
        ..module.lexer_config
    };
    for (id, procedure) in &module.procedures {
        let event = event_body_for_procedure(module, id, procedure, context.commands().facts())
            .expect("genuine retained declaration body");
        let word = event
            .event_word(
                &module.source,
                module.lexer_config,
                context.commands().facts(),
            )
            .expect("original event operand is source geometry");
        assert_eq!(
            module.source.bytes().get(word.span().as_range()),
            Some(event.event().as_bytes())
        );
        assert!(
            event
                .event_word(&stale, module.lexer_config, context.commands().facts())
                .is_none()
        );
        assert!(
            event
                .event_word(&module.source, changed_config, context.commands().facts())
                .is_none()
        );
        assert!(
            event
                .event_word(
                    &module.source,
                    module.lexer_config,
                    foreign.commands().facts()
                )
                .is_none()
        );
    }
}

#[test]
fn shadowed_event_command_cannot_borrow_the_registry_event_operand() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let unit = build_unit("proc when args {}; when HTTP_REQUEST {}", context);
    assert!(unit.ir_module.irules_event_bodies.is_empty());
}

fn assert_ordinary_body_identity(
    unit: &CompilationUnit,
    ordinary_id: &ProcedureId,
    ordinary: &tcl_compiler::compilation_unit::FunctionUnit,
    original: &tcl_compiler::compilation_unit::FunctionUnit,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert!(
        hosted_procedure_body_for_function(
            &unit.ir_module,
            ordinary_id,
            ordinary,
            context.commands().facts()
        )
        .is_some()
    );
    assert!(
        event_body_for_function(
            &unit.ir_module,
            ordinary_id,
            ordinary,
            context.commands().facts()
        )
        .is_none()
    );
    assert!(
        event_body_for_function(
            &unit.ir_module,
            ordinary_id,
            original,
            context.commands().facts()
        )
        .is_none()
    );
}

fn assert_wrong_body_identity(
    wrong_body: &Module,
    ordinary_id: &ProcedureId,
    ordinary: &tcl_compiler::compilation_unit::FunctionUnit,
    saved_procedure: &Procedure,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert!(
        hosted_procedure_body_for_function(
            wrong_body,
            ordinary_id,
            ordinary,
            context.commands().facts()
        )
        .is_none()
    );
    assert!(
        hosted_procedure_body_for_procedure(
            wrong_body,
            ordinary_id,
            saved_procedure,
            context.commands().facts()
        )
        .is_none()
    );
}

fn assert_reissued_body_owners(
    unit: &CompilationUnit,
    id: &ProcedureId,
    original: &tcl_compiler::compilation_unit::FunctionUnit,
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
    source: &str,
) {
    let mut changed = unit.ir_module.clone();
    changed.source = SourceImage::document(&format!("{source} "));
    assert!(event_body_for_function(&changed, id, original, context.commands().facts()).is_none());
    let foreign = build_unit(source, context.clone());
    assert!(
        event_body_for_function(&foreign.ir_module, id, original, context.commands().facts())
            .is_none()
    );
    assert!(
        event_body_for_function(
            &unit.ir_module,
            id,
            original,
            tcl_registry::default_registry().facts()
        )
        .is_none()
    );
}

fn assert_wrong_entry(
    module: &Module,
    ordinary_id: &ProcedureId,
    ordinary: &tcl_compiler::compilation_unit::FunctionUnit,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert!(
        hosted_procedure_body_for_function(
            module,
            ordinary_id,
            ordinary,
            context.commands().facts()
        )
        .is_none()
    );
}

fn assert_wrong_kind(
    module: &Module,
    ordinary_id: &ProcedureId,
    ordinary: &tcl_compiler::compilation_unit::FunctionUnit,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert!(
        hosted_procedure_body_for_function(
            module,
            ordinary_id,
            ordinary,
            context.commands().facts()
        )
        .is_none()
    );
}

fn assert_forged_event_label(
    unit: &CompilationUnit,
    id: &ProcedureId,
    forged: &tcl_compiler::compilation_unit::FunctionUnit,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert_eq!(
        event_body_for_function(&unit.ir_module, id, forged, context.commands().facts())
            .unwrap()
            .event(),
        "HTTP_REQUEST"
    );
}

fn assert_removed_body(
    module: &Module,
    ordinary_id: &ProcedureId,
    saved_procedure: &Procedure,
    context: &tcl_registry::model::ContextRegistry,
) {
    assert!(
        hosted_procedure_body_for_procedure(
            module,
            ordinary_id,
            saved_procedure,
            context.commands().facts()
        )
        .is_none()
    );
}

fn assert_foreign_registry_body(
    unit: &CompilationUnit,
    ordinary_id: &ProcedureId,
    ordinary: &tcl_compiler::compilation_unit::FunctionUnit,
) {
    assert!(
        hosted_procedure_body_for_function(
            &unit.ir_module,
            ordinary_id,
            ordinary,
            tcl_registry::default_registry().facts()
        )
        .is_none()
    );
}

#[test]
fn event_function_owner_uses_actual_body_identity_and_ignores_report_names() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let source =
        "proc ordinary {} {set static::fake 1}\nwhen HTTP_REQUEST {set static::counter 1}\n";
    let unit = build_unit(source, std::sync::Arc::clone(&context));
    let (id, original) = unit
        .procedures
        .iter()
        .find(|(id, _)| unit.ir_module.irules_event_bodies.contains_key(id))
        .unwrap();
    let event =
        event_body_for_function(&unit.ir_module, id, original, context.commands().facts()).unwrap();
    assert_eq!(event.event(), "HTTP_REQUEST");
    let mut forged = original.clone();
    forged.name = "::when::RULE_INIT".into();
    assert_forged_event_label(&unit, id, &forged, &context);
    let (ordinary_id, ordinary) = unit
        .body_units
        .iter()
        .find(|(id, _)| {
            unit.ir_module
                .original_hosted_declaration_body_units
                .contains_key(id)
        })
        .unwrap();
    assert_ordinary_body_identity(&unit, ordinary_id, ordinary, original, &context);
    let mut ordinary = ordinary.clone();
    ordinary.name = "::when::RULE_INIT".into();
    assert!(
        hosted_procedure_body_for_function(
            &unit.ir_module,
            ordinary_id,
            &ordinary,
            context.commands().facts()
        )
        .is_some()
    );
    assert!(
        event_body_for_function(
            &unit.ir_module,
            ordinary_id,
            &ordinary,
            context.commands().facts()
        )
        .is_none()
    );
    let mut wrong_entry = unit.ir_module.clone();
    wrong_entry.source_entry.invocation_realm =
        tcl_dialect::model::InvocationRealm::InterpreterRuntime;
    assert_wrong_entry(&wrong_entry, ordinary_id, &ordinary, &context);
    let saved_procedure = unit.ir_module.body_units.get(ordinary_id).unwrap();
    let mut removed_body = unit.ir_module.clone();
    removed_body.body_units.remove(ordinary_id);
    assert_removed_body(&removed_body, ordinary_id, saved_procedure, &context);
    let mut wrong_body = unit.ir_module.clone();
    wrong_body
        .body_units
        .get_mut(ordinary_id)
        .unwrap()
        .body
        .statements
        .clear();
    assert_wrong_body_identity(
        &wrong_body,
        ordinary_id,
        &ordinary,
        saved_procedure,
        &context,
    );
    let mut wrong_kind = unit.ir_module.clone();
    wrong_kind
        .body_units
        .get_mut(ordinary_id)
        .unwrap()
        .body_kind = tcl_compiler::ir::ProcedureBodyKind::Named;
    assert_wrong_kind(&wrong_kind, ordinary_id, &ordinary, &context);
    assert!(
        hosted_procedure_body_for_function(
            &unit.ir_module,
            id,
            &ordinary,
            context.commands().facts()
        )
        .is_none()
    );
    assert_foreign_registry_body(&unit, ordinary_id, &ordinary);
    ordinary.original_hosted_procedure_body = ordinary
        .original_hosted_procedure_body
        .map(|card| std::sync::Arc::from(card.as_ref().clone()));
    assert!(
        hosted_procedure_body_for_function(
            &unit.ir_module,
            ordinary_id,
            &ordinary,
            context.commands().facts()
        )
        .is_none()
    );
    forged.irules_event_body = forged
        .irules_event_body
        .map(|event| std::sync::Arc::from(event.as_ref().clone()));
    assert!(
        event_body_for_function(&unit.ir_module, id, &forged, context.commands().facts()).is_none()
    );
    assert_reissued_body_owners(&unit, id, original, &context, source);
}
