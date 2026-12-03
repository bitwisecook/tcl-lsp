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

//! Moved from `tcl-compiler/src/semantic_analysis/source_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::dispatch_proof::DispatchEntryAssumption;
use tcl_compiler::registry_invocation::InvocationMetadataContext;
use tcl_compiler::semantic_analysis::SemanticAnalysisBundle;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn conditional_source_metadata_keeps_input_and_refuses_changed_original_carriers() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
    let unit = CompilationUnit::build_with_analysis_input(
        "puts VALUE",
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    let metadata = unit.top_level.semantic_facts.conditional_source_metadata();
    assert_eq!(metadata.source_input(), Some(&input));
    let calls = metadata.invocations().collect::<Vec<_>>();
    let [call] = calls.as_slice() else {
        panic!("actual original source occurrence");
    };
    assert_eq!(call.descriptor_key().label(), "puts");
    assert_eq!(call.span(), unit.ir_module.top_level.statements[0].span());
    assert!(call.direct_written_arguments());
    assert!(
        !unit
            .top_level
            .semantic_facts
            .executable()
            .invocations()
            .any(|invocation| {
                matches!(
                    invocation.resolution,
                    tcl_compiler::executable_ir::InvocationResolution::Resolved(_)
                )
            })
    );

    let mut changed = unit.ir_module.top_level.clone();
    changed.statements[0].tokens_mut().unwrap().argv_texts[0] = "set".to_owned();
    let mut missing = unit.ir_module.top_level.clone();
    missing.statements[0]
        .tokens_mut()
        .unwrap()
        .facts
        .source_binding = None;
    for body in [changed, missing] {
        let refused = SemanticAnalysisBundle::build_for_interactive_analysis_with_metadata_context(
            registry.facts(),
            InvocationMetadataContext::for_analysis_input(registry.facts(), &input),
            &body,
            DispatchEntryAssumption::UnknownWorld,
        );
        assert!(
            refused
                .conditional_source_metadata()
                .invocations()
                .next()
                .is_none()
        );
    }
    let absent = SemanticAnalysisBundle::build_for_interactive_analysis_with_metadata_context(
        registry.facts(),
        None,
        &unit.ir_module.top_level,
        DispatchEntryAssumption::UnknownWorld,
    );
    assert!(
        absent
            .conditional_source_metadata()
            .source_input()
            .is_none()
    );
    assert!(
        absent
            .conditional_source_metadata()
            .invocations()
            .next()
            .is_none()
    );
}
