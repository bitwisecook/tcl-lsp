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

//! Summaries keyed by issued body IDs: authored report labels, declaration receivers and refusal of foreign or changed owners.

use super::*;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

fn authored_report_unit() -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.6");
    let context = environment.default_context_registry();
    // Explicit Standalone authoring is the dialect-blind build (see
    // `original_reference_unit`); a profiled build is a fresh document.
    let unit = CompilationUnit::build_for_with_config(
        "proc p {} {return ONE}; proc p {} {return TWO}",
        context.commands().facts(),
        false,
        tcl_lexer::LexerConfig::from_grammar(environment.unit_profile().grammar),
    );
    (context, unit)
}

#[test]
fn authored_source_report_labels_keep_real_body_ids_and_current_source() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.6");
    let (context, unit) = authored_report_unit();
    let registry = context.commands();
    let module = &unit.ir_module;
    assert_eq!(
        module.facts.original_authored_declaration_body_units.len(),
        2
    );
    let ids: Vec<_> = module
        .facts
        .original_authored_declaration_body_units
        .keys()
        .copied()
        .collect();
    assert_ne!(ids[0], ids[1]);
    for &id in &ids {
        assert!(module.procedure_ids.owns(id));
        assert_eq!(
            module.original_procedure_report_label(id, registry.facts()),
            Some("::p")
        );
        let procedure = module.body_units.get(&id).unwrap();
        assert!(procedure.publication.is_none());
        assert!(procedure.body.executed_source.is_none());
        assert!(procedure.body.facts.native_compilation_admission.is_none());
    }
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_module(module, registry.facts()).unwrap();
    let analysis = build_interprocedural_analysis(
        module,
        registry.facts(),
        Some(environment.unit_profile()),
        ObjectTypeMap::none(),
        &identities,
        None,
    );
    for &id in &ids {
        assert_eq!(
            analysis
                .procedures
                .get(&id)
                .expect("actual issued body summary")
                .qualified_name,
            "::p"
        );
    }
}

#[test]
fn authored_source_report_labels_refuse_foreign_and_changed_owners() {
    crate::install_surfaces();
    let environment = tcl_compiler::environment_ingress::resolve_environment("tcl8.6");
    let (context, unit) = authored_report_unit();
    let registry = context.commands();
    let module = &unit.ir_module;
    let id = *module
        .facts
        .original_authored_declaration_body_units
        .keys()
        .next()
        .unwrap();
    let mut presentation = module.clone();
    presentation.body_units.get_mut(&id).unwrap().qualified_name = "display changed".into();
    assert_eq!(
        presentation.original_procedure_report_label(id, registry.facts()),
        Some("::p")
    );
    let mut changed = module.clone();
    changed.source = tcl_lexer::SourceImage::document("proc p {} {return CHANGED}");
    assert!(
        changed
            .original_procedure_report_label(id, registry.facts())
            .is_none()
    );
    let mut changed = module.clone();
    changed
        .body_units
        .get_mut(&id)
        .unwrap()
        .params
        .push("changed".into());
    assert!(
        changed
            .original_procedure_report_label(id, registry.facts())
            .is_none()
    );
    let mut detached = module.clone();
    detached.facts.retained_source_bindings = None;
    assert!(
        detached
            .original_procedure_report_label(id, registry.facts())
            .is_none()
    );
    // The foreign owner is the same explicit Standalone authoring build
    // (`authored_report_unit`), retained under a different unit.
    let other = CompilationUnit::build_for_with_config(
        "proc p {} {return ONE}; proc p {} {return TWO}",
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::from_grammar(environment.unit_profile().grammar),
    );
    let foreign_id = *other
        .ir_module
        .facts
        .original_authored_declaration_body_units
        .keys()
        .next()
        .unwrap();
    assert!(
        module
            .original_procedure_report_label(foreign_id, registry.facts())
            .is_none()
    );
    let foreign_registry =
        tcl_compiler::environment_ingress::resolve_environment("tcl9.0").default_context_registry();
    assert!(
        module
            .original_procedure_report_label(id, foreign_registry.commands().facts())
            .is_none()
    );
}
