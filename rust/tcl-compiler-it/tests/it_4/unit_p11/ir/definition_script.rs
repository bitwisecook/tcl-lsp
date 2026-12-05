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

//! Moved from `tcl-compiler/src/ir/definition_script.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::ModuleDefinitionScripts;
use tcl_binding::command_binding::ir::*;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_lexer::SourceImage;

fn original_module(source: &str) -> Module {
    let analysis = Analyser::new().analyse(source, "tcl");
    let input = analysis.resolved_input.as_ref().unwrap();
    let registry = input.borrowed_context_registry().commands();
    CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    )
    .ir_module
}

#[test]
fn original_definition_script_retains_issued_whole_source_without_body_or_frame_publication() {
    crate::install_surfaces();
    let source = "oo::class create C {method m {} {return VALUE}}";
    let module = original_module(source);
    let registry = module.resolved_registry();
    let method = module
        .methods
        .values()
        .next()
        .expect("actual selected method");
    let id = method.definition_scope.unwrap();
    let record = module
        .original_definition_script_source(id, registry)
        .expect("actual definition allocator source");
    assert!(module.procedure_ids.owns(id));
    assert!(!module.procedures.contains_key(&id));
    assert!(!module.body_units.contains_key(&id));
    assert_eq!(
        &source[record.content_span().as_range()],
        "method m {} {return VALUE}"
    );
    assert_eq!(record.original_words().len(), 4);
    assert_eq!(record.family(), tcl_registry::definer::DefinerFamily::TclOo);

    let mut moved = module.clone();
    let issued = moved.procedure_ids.allocate();
    moved.facts.original_definition_scripts.insert(
        issued,
        module.facts.original_definition_scripts[&id].clone(),
    );
    assert!(
        moved
            .original_definition_script_source(issued, registry)
            .is_none()
    );
    let mut foreign = original_module(source);
    foreign
        .facts
        .original_definition_scripts
        .insert(id, module.facts.original_definition_scripts[&id].clone());
    assert!(
        foreign
            .original_definition_script_source(id, registry)
            .is_none()
    );
    let mut changed = module.clone();
    changed.source = SourceImage::document(&source.replace("VALUE", "OTHER"));
    assert!(
        changed
            .original_definition_script_source(id, registry)
            .is_none()
    );
    let mut changed = module.clone();
    changed.facts.source_entry.unknown_entry = true;
    assert!(
        changed
            .original_definition_script_source(id, registry)
            .is_none()
    );
    let mut changed = module.clone();
    changed.source_metadata_input = None;
    assert!(
        changed
            .original_definition_script_source(id, registry)
            .is_none()
    );
}
