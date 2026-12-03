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

//! Moved from `tcl-compiler/src/place_bridge/original_read_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::ir::SyntheticMarker;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::registry_invocation::OwnedInvocationMetadataContext;
use tcl_model::input::ResolvedAnalysisInput;

/// Native CFG controls retain actual selected availability independently
/// from their complete caller-supplied lexical configuration.
fn native_source_input(config: tcl_lexer::LexerConfig) -> ResolvedAnalysisInput {
    let environment = tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
        .expect("selected native CFG source environment");
    ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        environment.default_context_registry(),
        config,
    )
}

fn supplied_unit(
    source: &str,
    input: &ResolvedAnalysisInput,
    entry: Option<&tcl_compiler::command_binding::SourceAnalysisEntry>,
) -> CompilationUnit {
    CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: input.borrowed_context_registry().commands().facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        entry,
        input,
    )
}

#[test]
fn original_cfg_argument_phase_without_metadata_clobbers_its_consumers() {
    crate::install_surfaces();
    // naming.variable.invocation-caller-ssa-frame
    // docs/design/analysis/name-resolution-proofs/variable-invocation-caller-ssa-frame.md
    // Genuine CFG argv producer; unknown liveness is Quoted, never a definite read.
    let config = tcl_lexer::LexerConfig::from_grammar(
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap().grammar,
    );
    let input = native_source_input(config);
    let registry = input.borrowed_context_registry().commands();
    let profile = input.unit_profile();
    let (_native_owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = supplied_unit(
        "set retained LIVE; foreach x {A} {puts $x}",
        &input,
        Some(&entry),
    );
    let function = &unit.top_level;
    let (&block, index, statement) = function
        .cfg
        .blocks
        .iter()
        .find_map(|(block, body)| {
            body.statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    statement
                        .tokens()
                        .is_some_and(|tokens| {
                            tokens.synthetic == Some(SyntheticMarker::EvaluatedArguments)
                        })
                        .then_some((block, index, statement))
                })
        })
        .expect("actual foreach argv boundary");
    let mut withdrawn = function.cfg.clone();
    withdrawn.facts.metadata_context = OwnedInvocationMetadataContext::Unavailable;
    let points = tcl_compiler::variable_bindings::build_point_resolve_contexts(
        &withdrawn,
        &withdrawn.name,
        registry.facts(),
    );
    assert!(
        tcl_compiler::place_bridge::read_places_at(
            statement,
            block,
            index,
            &points,
            registry.facts()
        )
        .iter()
        .any(|place| place.kind == tcl_names::place::PlaceKind::Unknown)
    );
    let ssa = tcl_compiler::ssa::build_ssa_with_config(&withdrawn, registry.facts(), config);
    assert!(ssa.has_opaque_native_accesses());
    let scalar = &ssa.blocks[&block].statements[index];
    let retained = ssa
        .var_symbol("retained")
        .expect("original reaching variable");
    assert!(scalar.uses.contains_key(&retained));
    assert!(scalar.quoted_uses.contains(&retained));
    let cells =
        tcl_compiler::cell_state_ssa::build_cell_state_ssa(&withdrawn, &points, registry.facts())
            .unwrap();
    assert!(cells.operations().iter().any(|operation| matches!(
        operation,
        tcl_compiler::state_ssa::StateOp::Clobber(_)
    ) && operation.location().kind
        == tcl_names::place::PlaceKind::Unknown));
}

#[test]
fn original_return_argument_source_is_retained_at_the_return_point() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let config = tcl_lexer::LexerConfig::from_grammar(
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap().grammar,
    );
    let input = native_source_input(config);
    let profile = input.unit_profile();
    let (_native_owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = supplied_unit("proc p {} {return [list VALUE]}; p", &input, Some(&entry));
    let function = unit.function("::p").expect("genuine procedure body");
    let (block, tokens) = function
        .cfg
        .blocks
        .iter()
        .find_map(|(&block, body)| match &body.terminator {
            Some(tcl_compiler::command_binding::cfg::Terminator::Return {
                tokens: Some(tokens),
                value: Some(_),
                ..
            }) => Some((block, tokens)),
            _ => None,
        })
        .expect("retained original return payload");
    let points = function.ssa.point_contexts.as_ref().unwrap();
    assert_eq!(
        points.source_tokens_at(block, usize::MAX),
        Some(tokens.as_ref())
    );
}
