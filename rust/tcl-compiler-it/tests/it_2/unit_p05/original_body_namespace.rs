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

//! Moved from `tcl-compiler/src/command_binding/original_body_namespace.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
use tcl_lexer::LexerConfig;
// p05-parent-use
use tcl_names::namespace::SourceNamespaceKey;
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::*;
use tcl_compiler::registry_invocation::OwnedInvocationMetadataContext;
use tcl_model::input::ResolvedAnalysisInput;

struct OriginalBodyFixture {
    context: Arc<tcl_registry::model::ContextRegistry>,
    input: ResolvedAnalysisInput,
    entry: SourceAnalysisEntry,
    _bindings: SourceCommandBindings,
    tokens: Vec<CommandTokens>,
    _owner: tcl_vm::Vm,
}

fn original_fixture(source: &str, environment: &str) -> OriginalBodyFixture {
    let environment = tcl_registry::model::ingress::resolve_known_environment(environment)
        .expect("actual selected native profile");
    let context = environment.default_context_registry();
    let profile = environment.unit_profile();
    let config = LexerConfig::for_profile(Some(profile));
    let input = ResolvedAnalysisInput::new(profile, profile, Arc::clone(&context), config);
    let (owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    assert_eq!(native.execution_point, environment.point());
    let entry = SourceAnalysisEntry {
        metadata_context: OwnedInvocationMetadataContext::for_source_input(Some(&input)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        native_entry: Some(Arc::new(native)),
        ..SourceAnalysisEntry::default()
    };
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        context.commands().facts(),
        entry.options(),
    );
    let image = tcl_lexer::SourceImage::document(source);
    let segments =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .expect("original whole-source segmentation");
    let tokens = segments
        .iter()
        .map(|segment| {
            let mut tokens = CommandTokens::from_segmented(&image.source_map(), config, segment);
            bindings.stamp_original_tokens(&mut tokens);
            tokens
        })
        .collect();
    OriginalBodyFixture {
        _owner: owner,
        context,
        input,
        entry,
        _bindings: bindings,
        tokens,
    }
}

#[test]
fn original_immediate_body_namespace_keeps_actual_native_conditional_and_error_prefix() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Namespace syntax is independent of a reached body, compiler child,
    // successful condition, variable frame or executable IR admission.
    let source = "if {$condition} {set result A}; if {[set condition]} {set result B}";
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let fixture = original_fixture(source, environment);
        let config = fixture.input.lexer_config();
        let expected =
            SourceNamespaceKey::from_native_entry(fixture.entry.native_entry.as_deref().unwrap())
                .unwrap();
        assert_eq!(fixture.tokens.len(), 2);
        let mut lowerer = tcl_compiler::lowering::Lowerer::with_config(
            fixture.context.commands().facts(),
            config,
        )
        .with_dialect(Some(fixture.input.unit_profile()))
        .with_resolved_analysis_input(fixture.input.clone());
        lowerer.set_source_analysis_options(fixture.entry.options());
        let module = lowerer.lower(source);
        assert_eq!(module.top_level.statements.len(), 2);
        for statement in &module.top_level.statements {
            let children = statement.child_scripts();
            let [child] = children.as_slice() else {
                panic!("each original conditional retains one body");
            };
            assert_eq!(child.namespace_context.as_deref(), Some(&expected));
            assert_eq!(child.statements.len(), 1);
            let tokens = child
                .retained_source_tokens_for_statement(&child.statements[0])
                .expect("original child vector survives namespace syntax projection");
            assert_eq!(tokens.words().len(), 3);
            assert_eq!(
                tokens
                    .source_binding()
                    .unwrap()
                    .original_lexer_config_for_tokens(tokens),
                Some(config)
            );
            assert!(
                !matches!(&child.statements[0], tcl_compiler::command_binding::ir::Statement::Barrier { reason, .. }
                if reason == "original body namespace context is unavailable")
            );
        }
    }
}
