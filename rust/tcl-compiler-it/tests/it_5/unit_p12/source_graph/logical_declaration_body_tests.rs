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

use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::source_graph::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;

const SOURCE: &str =
    "proc absent::f {n} {for {set i 0} {$i < $n} {incr i} {set copy $i}; return $n}";

fn fixture() -> (ResolvedAnalysisInput, AnalysisResult, CompilationUnit) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
            .expect("known Logical source metadata")
            .default_context_registry(),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(SOURCE, "tcl");
    let context = input.context_registry();
    let unit = CompilationUnit::build_with_analysis_input(
        SOURCE,
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    (input, analysis, unit)
}

#[test]
fn logical_declaration_body_joins_its_issued_readonly_card_without_execution() {
    crate::install_surfaces();
    let (_, analysis, unit) = fixture();
    let declaration = analysis
        .original_procedure_declarations()
        .next()
        .expect("original source declaration");
    let module = &unit.ir_module;
    assert!(module.source_entry().native_entry.is_none());
    let (id, body) = procedure_body_for_declaration(SOURCE, &analysis, module, declaration)
        .expect("the genuine current Logical card owns its readonly body");
    assert!(
        module
            .facts
            .original_logical_declaration_body_units
            .contains_key(&id)
    );
    assert!(std::ptr::eq(module.body_units.get(&id).unwrap(), body));
    assert!(body.publication.is_none());
    assert!(body.body.executed_source.is_none());
    assert!(body.body.facts.native_compilation_admission.is_none());
    assert!(
        body.body
            .namespace_context
            .as_deref()
            .unwrap()
            .native_context()
            .is_none()
    );
    let mut reporting = module.clone();
    reporting.body_units.get_mut(&id).unwrap().qualified_name = "report-only".into();
    assert!(procedure_body_for_declaration(SOURCE, &analysis, &reporting, declaration).is_some());
}

#[test]
fn logical_declaration_body_refuses_foreign_or_changed_source_owners() {
    crate::install_surfaces();
    let (input, analysis, unit) = fixture();
    let declaration = analysis.original_procedure_declarations().next().unwrap();
    let module = &unit.ir_module;
    let (id, _) = procedure_body_for_declaration(SOURCE, &analysis, module, declaration)
        .expect("current Logical source body");
    for mode in 0..8 {
        let mut changed = module.clone();
        match mode {
            0 => changed.source_metadata_input = None,
            1 => {
                let foreign = tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
                    .unwrap()
                    .default_context_registry();
                changed.source_metadata_input = Some(ResolvedAnalysisInput::new(
                    input.analyser_profile(),
                    input.unit_profile(),
                    foreign,
                    input.lexer_config(),
                ));
            }
            2 => {
                changed
                    .facts
                    .original_logical_declaration_body_units
                    .remove(&id);
            }
            3 => {
                changed
                    .body_units
                    .get_mut(&id)
                    .unwrap()
                    .body
                    .statements
                    .clear();
            }
            4 => {
                changed
                    .body_units
                    .get_mut(&id)
                    .unwrap()
                    .params
                    .push("foreign".into());
            }
            5 => {
                changed.body_units.get_mut(&id).unwrap().body_kind =
                    tcl_binding::command_binding::ir::ProcedureBodyKind::Named;
            }
            6 => {
                changed.body_units.get_mut(&id).unwrap().name = "foreign".into();
            }
            7 => {
                changed
                    .body_units
                    .get_mut(&id)
                    .unwrap()
                    .declaration_site
                    .as_mut()
                    .unwrap()
                    .offset += 1;
            }
            _ => unreachable!(),
        }
        assert!(
            procedure_body_for_declaration(SOURCE, &analysis, &changed, declaration).is_none(),
            "changed owner mode {mode}"
        );
    }
    assert!(
        procedure_body_for_declaration(&format!("{SOURCE} "), &analysis, module, declaration)
            .is_none()
    );
    let mut changed_config = module.clone();
    changed_config.lexer_config.strict_quoting = !changed_config.lexer_config.strict_quoting;
    assert!(
        procedure_body_for_declaration(SOURCE, &analysis, &changed_config, declaration).is_none()
    );
    let mut changed_analysis = analysis.clone();
    changed_analysis.resolved_input = Some(ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
            .unwrap()
            .default_context_registry(),
        input.lexer_config(),
    ));
    assert!(
        procedure_body_for_declaration(SOURCE, &changed_analysis, module, declaration).is_none()
    );
}
