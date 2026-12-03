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
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

use std::sync::Arc;

use tcl_compiler::command_binding::OriginalInvocationSourcePurpose;
use tcl_compiler::command_binding::SourceAnalysisEntry;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::registry_invocation::InvocationMetadataContext;
use tcl_compiler::registry_invocation::OwnedInvocationMetadataContext;
use tcl_compiler::registry_invocation::normal_transfer_invocation_in_context;
use tcl_compiler::registry_invocation::original_logical_operation_invocation_with_metadata_context;
use tcl_model::input::ResolvedAnalysisInput;
fn from_entry(
    source: &str,
    input: ResolvedAnalysisInput,
    entry: SourceAnalysisEntry,
    owner: Option<tcl_vm::Vm>,
) -> Fixture {
    let image = tcl_lexer::SourceImage::document(source);
    let config = input.lexer_config();
    let registry = input.borrowed_context_registry().commands();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        entry.options(),
    );
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .pop()
            .unwrap();
    let mut tokens = CommandTokens::from_segmented(&image.source_map(), config, &segment);
    bindings.stamp_original_tokens(&mut tokens);
    Fixture {
        input,
        _entry: entry,
        _bindings: bindings,
        tokens,
        _owner: owner,
    }
}

fn native(source: &str, environment: &str) -> Fixture {
    let environment = tcl_registry::model::ingress::resolve_known_environment(environment).unwrap();
    let profile = environment.unit_profile();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let (owner, held) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = SourceAnalysisEntry {
        metadata_context: OwnedInvocationMetadataContext::for_source_input(Some(&input)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        native_entry: Some(Arc::new(held)),
        ..Default::default()
    };
    from_entry(source, input, entry, Some(owner))
}

struct Fixture {
    input: ResolvedAnalysisInput,
    _entry: SourceAnalysisEntry,
    _bindings: SourceCommandBindings,
    tokens: CommandTokens,
    _owner: Option<tcl_vm::Vm>,
}

#[test]
fn original_native_jim_source_advice_cannot_borrow_raw_logical_input_eligibility() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual held source purpose only, independently of execution permission.
    let fixture = native("if {1} {set value VALUE}", "jimtcl");
    let registry = fixture.input.borrowed_context_registry().commands();
    let metadata =
        InvocationMetadataContext::for_analysis_input(registry.facts(), &fixture.input).unwrap();
    assert!(metadata.permits_logical_source_names());
    let binding = fixture.tokens.source_binding().unwrap();
    assert_eq!(
        binding.original_source_advice_purpose(&fixture.tokens, metadata, registry.facts()),
        Some(OriginalInvocationSourcePurpose::Execution)
    );
    assert!(
        original_logical_operation_invocation_with_metadata_context(
            registry.facts(),
            metadata,
            &fixture.tokens,
        )
        .is_none()
    );
}

#[test]
fn original_native_unentered_declaration_keeps_geometry_without_invocation_permission() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // A Native request's lexical layout remains distinct from actual entry.
    let fixture = native("return DONE; if {1} {set value VALUE}", "tcl8.4");
    let registry = fixture.input.borrowed_context_registry().commands();
    let metadata =
        InvocationMetadataContext::for_analysis_input(registry.facts(), &fixture.input).unwrap();
    let binding = fixture.tokens.source_binding().unwrap();
    assert!(binding.invocation_site().is_some());
    assert!(
        binding
            .original_invocation_metadata_for_input(
                &fixture.tokens,
                &fixture.input,
                registry.facts(),
            )
            .is_none()
    );
    assert_eq!(
        binding.original_source_advice_purpose(&fixture.tokens, metadata, registry.facts()),
        Some(OriginalInvocationSourcePurpose::Execution)
    );
    assert!(binding.proved_execution_target().is_none());
    assert!(binding.proved_handler_target().is_none());
    assert!(
        normal_transfer_invocation_in_context(
            fixture.input.borrowed_context_registry(),
            &fixture.tokens,
        )
        .is_none()
    );
}
