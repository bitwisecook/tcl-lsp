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
use tcl_compiler::command_binding::SourceCommandBindings;

fn inventory(
    source: &str,
    command: &str,
) -> (SourceCommandBindings, tcl_compiler::ir::CommandTokens) {
    inventory_in_world(source, command, false)
}

fn inventory_in_world(
    source: &str,
    command: &str,
    unknown_entry: bool,
) -> (SourceCommandBindings, tcl_compiler::ir::CommandTokens) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some("tcl8.6")).unwrap(),
    );
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry,
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            unknown_entry,
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find(command).unwrap()).unwrap();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(command, offset, config)
            .remove(0);
    let mut tokens = tcl_compiler::ir::CommandTokens::from_segmented(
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
        let binding = tokens.source_binding.as_ref().unwrap();
        assert!(
            binding.original_normal_result(&tokens).is_none(),
            "{source}"
        );
        assert!(
            !binding.original_invocation_completes_normally(&tokens),
            "{source}"
        );
        let transfer_available =
            tcl_compiler::registry_invocation::normal_transfer_invocation(registry, None, &tokens)
                .is_some();
        let advice = tcl_compiler::registry_invocation::original_registry_invocation_assistance(
            registry, None, &tokens,
        )
        .expect("the original body layout supplies conditional metadata");
        assert_eq!(
            advice.unanimous_command_words().unwrap().command(),
            expected
        );
        assert_eq!(
            tcl_compiler::registry_invocation::normal_transfer_invocation(registry, None, &tokens,)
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
        synthetic.source_binding = None;
        assert!(
            tcl_compiler::registry_invocation::original_registry_invocation_assistance(
                registry, None, &synthetic,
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
        tcl_compiler::registry_invocation::original_registry_invocation_assistance(
            registry, None, &tokens,
        )
        .is_none_or(|advice| advice.unanimous_command_words().is_none())
    );
    let (_, mut changed) = inventory("proc p {} {puts hi}", "puts hi");
    changed.argv_texts[0] = "reporting-counterfactual".to_owned();
    let readonly = tcl_compiler::registry_invocation::original_registry_invocation_assistance(
        registry, None, &changed,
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
        tcl_compiler::registry_invocation::original_registry_invocation_assistance(
            registry, None, &changed,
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
    let realm = tcl_compiler::realm::document_realm_bindings(source, profile, &registry);
    let offset = u32::try_from(source.find("upvar").unwrap()).unwrap();
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(
        "upvar 1 other local",
        offset,
        config,
    )
    .remove(0);
    let mut tokens = tcl_compiler::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let assistance = realm
        .original_declaration_assistance(&tokens, &registry)
        .expect("same original authored namespace and lexical declaration owner");
    assert_eq!(
        assistance.declarations,
        vec![tcl_compiler::registry_invocation::DeclarationArgument {
            argument: 2,
            name: "local".to_owned(),
        },]
    );
    let binding = tokens.source_binding.as_ref().unwrap();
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
