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
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use std::sync::Arc;
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_model::input::ResolvedAnalysisInput;
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_binding::command_binding::*;
// p05-parent-use
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::InvocationMetadataContext;
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use

fn input() -> ResolvedAnalysisInput {
    tcl_diagnostics::analyser::Analyser::new()
        .prepare_analysis_input("tcl")
        .unwrap()
}

fn original(
    source: &str,
    input: &ResolvedAnalysisInput,
) -> tcl_binding::command_binding::ir::CommandTokens {
    let image = tcl_lexer::SourceImage::document(source);
    let config = input.lexer_config();
    let bindings = SourceCommandBindings::analyse_image_in_frame_with_options(
        &image,
        &tcl_names::variable::VariableExecutionFrame::Unknown,
        config,
        input.borrowed_context_registry().commands().facts(),
        SourceAnalysisOptions::for_logical_source(input).unwrap(),
    )
    .unwrap();
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .pop()
            .unwrap();
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    tokens
}

#[test]
fn original_logical_reached_roles_lose_the_handler_under_unknown_observers_and_rebound_tokens() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = input();
    let _registry = input.borrowed_context_registry().commands();
    for source in [
        "unknown; puts {[dict size DATA]}",
        "rename puts retired; puts {[dict size DATA]}",
        "proc puts {value} {}; puts {[dict size DATA]}",
        "puts [rename puts retired; proc puts {value} {}]",
    ] {
        let tokens = original(source, &input);
        let binding = tokens.source_binding().unwrap();
        assert!(binding.proved_handler_target().is_none());
    }
}

#[test]
fn original_logical_reached_roles_keep_full_metadata_and_selected_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let input = input();
    let registry = input.borrowed_context_registry().commands();
    let tokens = original("puts {[dict size DATA]}", &input);
    let current = InvocationMetadataContext::for_analysis_input(registry.facts(), &input).unwrap();
    assert!(
        tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
            registry.facts(),
            current,
            &tokens,
        )
        .is_some()
    );
    let mut config = input.lexer_config();
    config.strict_quoting = !config.strict_quoting;
    let changed = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        config,
    );
    let changed =
        InvocationMetadataContext::for_analysis_input(registry.facts(), &changed).unwrap();
    assert!(
        tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
            registry.facts(),
            changed,
            &tokens,
        )
        .is_none()
    );
    let foreign = tcl_registry::model::ingress::resolve_known_environment("tcl8.4")
        .unwrap()
        .default_context_registry();
    let foreign = ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        foreign,
        input.lexer_config(),
    );
    assert!(InvocationMetadataContext::for_analysis_input(registry.facts(), &foreign).is_none());
}

#[test]
fn original_native_unknown_frame_cannot_borrow_logical_source_layout() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let environment = tcl_registry::model::ingress::resolve_known_environment("tcl9.0").unwrap();
    let profile = environment.unit_profile();
    let context = environment.default_context_registry();
    let (owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let config = SourceAnalysisOptions {
        native_entry: Some(&entry),
        ..Default::default()
    }
    .native_lexer_config(tcl_lexer::LexerConfig::for_file_grammar(profile.grammar));
    let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
    assert!(SourceAnalysisOptions::for_logical_source(&input).is_none());
    let image = tcl_lexer::SourceImage::document("puts {[dict size DATA]}");
    let bindings = SourceCommandBindings::analyse_image_in_frame_with_options(
        &image,
        &tcl_names::variable::VariableExecutionFrame::Unknown,
        config,
        context.commands().facts(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            metadata_context:
                tcl_binding::registry_invocation::InvocationMetadataInput::SuppliedSource(Some(
                    &input,
                )),
            ..Default::default()
        },
    )
    .unwrap();
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .pop()
            .unwrap();
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.logical_source_name_advice_input().is_none());
    assert!(binding.proved_handler_target().is_none());
    assert_eq!(entry.execution_point, environment.point());
    drop(owner);
}
