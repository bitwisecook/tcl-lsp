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
use std::sync::Arc;
use tcl_binding::command_binding::SourceCommandBindings;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
//
//
//
//

fn inventory(
    source: &str,
    command: &str,
) -> (
    SourceCommandBindings,
    tcl_binding::command_binding::ir::CommandTokens,
) {
    inventory_in_world(source, command, false)
}

fn inventory_in_world(
    source: &str,
    command: &str,
    unknown_entry: bool,
) -> (
    SourceCommandBindings,
    tcl_binding::command_binding::ir::CommandTokens,
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some("tcl8.6")).unwrap(),
    );
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_binding::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            unknown_entry,
            native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find(command).unwrap()).unwrap();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(command, offset, config)
            .remove(0);
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens)
}

#[test]
fn original_registry_advice_uses_uncalled_body_layout_without_normal_receipt() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, command, expected) in [
        (
            "proc p {arg} {set evenWhenWritingCode}",
            "set evenWhenWritingCode",
            "set",
        ),
        ("proc p {} \"puts hi\"", "puts hi", "puts"),
    ] {
        let (_, tokens) = inventory(source, command);
        let binding = tokens.source_binding().unwrap();
        assert!(
            binding.original_normal_result(&tokens).is_none(),
            "{source}"
        );
        assert!(
            !binding.original_invocation_completes_normally(&tokens),
            "{source}"
        );
        let transfer_available = tcl_binding::registry_invocation::normal_transfer_invocation(
            registry.facts(),
            None,
            &tokens,
        )
        .is_some();
        let advice = tcl_binding::registry_invocation::original_registry_invocation_assistance(
            registry.facts(),
            None,
            &tokens,
        )
        .expect("the original body layout supplies conditional metadata");
        assert_eq!(
            advice.unanimous_command_words().unwrap().command(),
            expected
        );
        assert_eq!(
            tcl_binding::registry_invocation::normal_transfer_invocation(
                registry.facts(),
                None,
                &tokens,
            )
            .is_some(),
            transfer_available,
            "{source}"
        );
        assert!(
            binding.original_normal_result(&tokens).is_none(),
            "{source}"
        );
        assert!(
            !binding.original_invocation_completes_normally(&tokens),
            "{source}"
        );
        let mut synthetic = tokens.clone();
        synthetic.facts.source_binding = None;
        assert!(
            tcl_binding::registry_invocation::original_registry_invocation_assistance(
                registry.facts(),
                None,
                &synthetic,
            )
            .is_none()
        );
    }
}

#[test]
fn original_registry_advice_retains_body_shadowing_and_original_word_currency() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (_, tokens) = inventory(
        "proc set args {return CUSTOM}; proc p {} {set value}",
        "set value",
    );
    assert!(
        tcl_binding::registry_invocation::original_registry_invocation_assistance(
            registry.facts(),
            None,
            &tokens,
        )
        .is_none_or(|advice| advice.unanimous_command_words().is_none())
    );
    let (_, mut changed) = inventory("proc p {} {puts hi}", "puts hi");
    changed.argv_texts[0] = "reporting-counterfactual".to_owned();
    let readonly = tcl_binding::registry_invocation::original_registry_invocation_assistance(
        registry.facts(),
        None,
        &changed,
    )
    .unwrap();
    assert_eq!(
        readonly.unanimous_command_words().unwrap().command(),
        "puts"
    );
    let tcl_source::words::WordExpr::Literal { text, .. } = &mut changed.word_exprs[0] else {
        panic!("a bare literal original head");
    };
    *text = "set".to_owned();
    assert!(
        tcl_binding::registry_invocation::original_registry_invocation_assistance(
            registry.facts(),
            None,
            &changed,
        )
        .is_none_or(|advice| advice.unanimous_command_words().is_none())
    );
}

#[test]
fn public_declaration_consumer_retains_original_authored_body_namespace() {
    crate::install_surfaces();
    let source = "rename $old decl\nproc wrap {} {\nupvar 1 other local\nreturn $local\n}\n";
    let registry = tcl_registry::CommandRegistry::build_default();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let realm = tcl_binding::realm::document_realm_bindings(source, profile, registry.facts());
    let offset = u32::try_from(source.find("upvar").unwrap()).unwrap();
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(
        "upvar 1 other local",
        offset,
        config,
    )
    .remove(0);
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let assistance = realm
        .original_declaration_assistance(&tokens, registry.facts())
        .expect("same original authored namespace and lexical declaration owner");
    assert_eq!(
        assistance.declarations,
        vec![tcl_binding::registry_invocation::DeclarationArgument {
            argument: 2,
            name: "local".to_owned(),
        },]
    );
    let binding = tokens.source_binding().unwrap();
    assert!(binding.proved_execution_target().is_none());
    let (_, original_words, original_offset) = binding
        .original_compiler_source(&tokens)
        .expect("conditional declaration retains only its original vector");
    assert_eq!(original_words, tokens.words());
    assert_eq!(original_offset, offset);
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
}

fn complete_logical_declaration_tokens(
    source: &str,
    command: &str,
    context: &Arc<tcl_registry::model::ContextRegistry>,
) -> (
    SourceCommandBindings,
    tcl_binding::command_binding::ir::CommandTokens,
    tcl_model::input::ResolvedAnalysisInput,
) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input =
        tcl_model::input::ResolvedAnalysisInput::new(profile, profile, Arc::clone(context), config);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        context.commands().facts(),
        tcl_binding::command_binding::SourceAnalysisOptions::for_logical_source(&input).unwrap(),
    );
    let offset = u32::try_from(source.find(command).unwrap()).unwrap();
    let image = tcl_lexer::SourceImage::document(source);
    let part = tcl_lexer::SourceImage::document(command);
    let segments =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&part, offset, config)
            .unwrap();
    let [segment] = segments.as_slice() else {
        panic!("one original source vector");
    };
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens, input)
}

#[test]
fn original_declaration_metadata_keeps_unentered_logical_successor_source() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original declaration metadata supplies conditional source structure;
    // no reached lookup, Native frame, handler or compiled store is donated.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let source = "proc f {} {set p literal.txt; open $p}";
    for command in ["set p literal.txt", "open $p"] {
        let (_, tokens, input) = complete_logical_declaration_tokens(source, command, &context);
        let binding = tokens.source_binding().unwrap();
        assert!(binding.logical_source_name_advice_input().is_none());
        assert!(binding.proved_handler_target().is_none());
        let metadata = binding
            .original_invocation_metadata_for_input(&tokens, &input, context.commands().facts())
            .expect("same original Logical declaration source owner");
        assert_eq!(metadata.source_analysis_input(), Some(&input));
        assert!(
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                context.commands().facts(),
                metadata,
                &tokens,
            )
            .is_some(),
            "{command}"
        );
        let mut raw = tokens.clone();
        raw.facts.source_binding = None;
        assert!(raw.facts.source_binding.is_none());
    }
}

fn assert_shadowed_declaration_cannot_supply_logical_operation(
    context: &Arc<tcl_registry::model::ContextRegistry>,
    registry: &tcl_registry::CommandRegistry,
) {
    let (_, shadowed, shadow_input) = complete_logical_declaration_tokens(
        "proc metadata_store args {return CUSTOM}; proc f {} {metadata_store p VALUE}",
        "metadata_store p VALUE",
        context,
    );
    let shadow_binding = shadowed.source_binding().unwrap();
    if let Some(metadata) = shadow_binding.original_invocation_metadata_for_input(
        &shadowed,
        &shadow_input,
        registry.facts(),
    ) {
        assert!(
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                registry.facts(),
                metadata,
                &shadowed,
            )
            .is_none()
        );
    }
}

fn assert_original_declaration_metadata_refused(
    binding: &tcl_binding::command_binding::SourceInvocationBinding,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    input: &tcl_model::input::ResolvedAnalysisInput,
    registry: &tcl_registry::CommandRegistry,
) {
    assert!(
        binding
            .original_invocation_metadata_for_input(tokens, input, registry.facts())
            .is_none()
    );
}

#[test]
fn original_declaration_metadata_refuses_missing_foreign_and_changed_source_owners() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Same command store does not identify the availability owner; exact
    // source vectors and every original declaration remain prerequisites.
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let mut selected = registry.get("set").unwrap().clone();
    selected.name = "metadata_store";
    selected.surface = registry.get("dict").unwrap().surface;
    registry.insert(selected);
    let context = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let older = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let source = "proc f {} {metadata_store p VALUE; open $p}";
    let (_, tokens, input) =
        complete_logical_declaration_tokens(source, "metadata_store p VALUE", &context);
    let binding = tokens.source_binding().unwrap();
    let metadata = binding
        .original_invocation_metadata_for_input(&tokens, &input, registry.facts())
        .unwrap();
    assert!(
        tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
            registry.facts(),
            metadata,
            &tokens,
        )
        .is_some()
    );
    let (_, older_tokens, older_input) =
        complete_logical_declaration_tokens(source, "metadata_store p VALUE", &older);
    let older_binding = older_tokens.source_binding().unwrap();
    assert_original_declaration_metadata_refused(binding, &tokens, &older_input, &registry);
    if let Some(older_metadata) = older_binding.original_invocation_metadata_for_input(
        &older_tokens,
        &older_input,
        registry.facts(),
    ) {
        assert!(
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
                registry.facts(),
                older_metadata,
                &older_tokens,
            )
            .is_none()
        );
    }
    let mut foreign_registry = tcl_registry::CommandRegistry::build_default();
    foreign_registry.insert(tcl_registry::CommandSpec {
        name: "foreign_declaration_axis",
        ..registry.get("set").unwrap().clone()
    });
    let foreign = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(foreign_registry.snapshot().shared_registry()),
    );
    let changed_input = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::clone(&context),
        tcl_lexer::LexerConfig {
            strict_quoting: !input.lexer_config().strict_quoting,
            ..input.lexer_config()
        },
    );
    let foreign_input = tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        foreign,
        input.lexer_config(),
    );
    for _owner in [
        tcl_binding::registry_invocation::OwnedInvocationMetadataContext::Unavailable,
        tcl_binding::registry_invocation::OwnedInvocationMetadataContext::Supplied(Arc::clone(
            &context,
        )),
        tcl_binding::registry_invocation::OwnedInvocationMetadataContext::for_source_input(Some(
            &changed_input,
        )),
        tcl_binding::registry_invocation::OwnedInvocationMetadataContext::for_source_input(Some(
            &foreign_input,
        )),
    ] {
        let changed = tokens.clone();
        let binding = changed.source_binding().unwrap();
        assert_original_declaration_metadata_refused(binding, &changed, &input, &registry);
    }
    let missing = tokens.clone();
    assert_original_declaration_metadata_refused(
        missing.source_binding().unwrap(),
        &missing,
        &input,
        &registry,
    );
    let mut changed_vector = tokens.clone();
    changed_vector.word_exprs.pop();
    assert_original_declaration_metadata_refused(binding, &changed_vector, &input, &registry);
    assert_shadowed_declaration_cannot_supply_logical_operation(&context, &registry);
}

#[test]
fn conditional_declaration_geometry_survives_unknown_table_without_installation() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-declaration-name-publication
    // docs/design/analysis/name-resolution-proofs/original-declaration-name-publication.md
    let source = "rename $old decl\nproc wrap {arg} {upvar 1 other local; return $local}";
    let (_bindings, tokens) = inventory_in_world(
        source,
        "proc wrap {arg} {upvar 1 other local; return $local}",
        true,
    );
    assert!(
        tokens
            .source_binding()
            .unwrap()
            .proved_execution_target()
            .is_none()
    );
}

#[test]
fn nested_declared_layout_keeps_original_scope_without_entered_authority() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Alias exclusion requires complete original body ownership, not an
    // installed alias, entered variable frame or successful read.
    // Implementation binding: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    // The missing original variable stops argv before the rename and proc.
    // Their unentered suffix keeps the quiet original lookup world, while
    // its conditional declaration supplies no installed/entered frame.
    let source =
        "rename $old decl\nproc wrap {condition} {if {$condition} {info exists condition}}";
    let (_bindings, tokens) = inventory(source, "info exists condition");
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown);
    assert!(binding.proved_execution_target().is_none());
}

#[test]
fn nested_declared_layout_declines_lookup_after_unknown_variable_observers() {
    crate::install_surfaces();
    // Implementation binding: naming.source.original-registry-header-advice
    // docs/design/analysis/name-resolution-proofs/original-registry-header-advice.md
    // SourceAnalysisOptions::unknown_entry widens the original variable
    // world through ModuleCommandBindings::mark_opaque_binding_mutation
    // and ResolveContext::widen. The genuine root condition remains a
    // source layout; its unknown read observers cannot donate child lookup.
    let source = "if {$condition} {info exists condition}";
    let (_bindings, condition) = inventory_in_world(source, source, true);
    let binding = condition.source_binding().unwrap();
    assert!(binding.proved_execution_target().is_none());
    let (_, _nested) = inventory_in_world(source, "info exists condition", true);
}

#[test]
fn uninstalled_body_layout_retains_original_candidate_without_runtime_authority() {
    crate::install_surfaces();
    let source = "rename $old decl\nproc wrap {arg} {upvar 1 other local; return $local}";
    let (_bindings, tokens) = inventory_in_world(source, "upvar 1 other local", true);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown);
    assert!(binding.proved_execution_target().is_none());
    let (_, original_words, original_offset) = binding
        .original_compiler_source(&tokens)
        .expect("unchanged lexical vector is geometry, not compilation admission");
    assert_eq!(original_words, tokens.words());
    assert_eq!(
        original_offset,
        u32::try_from(source.find("upvar").unwrap()).unwrap()
    );
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
    let mut changed = tokens.clone();
    changed.word_exprs.pop();
}

#[test]
fn abrupt_prefix_retains_declaration_body_geometry_without_installation() {
    crate::install_surfaces();
    let source = "rename $old decl\nproc wrap {arg} {upvar 1 other local; return $local}";
    let (_bindings, tokens) = inventory(source, "upvar 1 other local");
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown);
    assert!(binding.proved_execution_target().is_none());
}
