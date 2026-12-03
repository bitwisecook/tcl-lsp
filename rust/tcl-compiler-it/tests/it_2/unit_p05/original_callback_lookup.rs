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

//! Moved from `tcl-compiler/src/command_binding/original_callback_lookup.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_registry::AppendedArity;
use tcl_registry::ScriptLookupScope;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;

fn bindings(
    source: &str,
    dialect: tcl_native_model::InvocationDialect,
    registry: &tcl_registry::CommandRegistry,
) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_callback_invocation_rows_retain_readonly_scope_lookup() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    let result = tcl_compiler::analyser::Analyser::new()
        .analyse("lsort -command {::cmp fixed} {b a}", "tcl8.6");
    let callback = result
        .command_invocations
        .iter()
        .find(|invocation| invocation.callback_arity.is_some())
        .unwrap();
    assert_eq!(
        callback.original_name_input.as_ref().unwrap().bytes(),
        b"::cmp"
    );
    assert_eq!(callback.callback_baked_args, 1);
    assert_eq!(
        callback
            .original_lookup
            .as_ref()
            .unwrap()
            .callback_lookup_scope(),
        Some(ScriptLookupScope::InvokingFrame)
    );
    assert!(!callback.rename_safe);
}

/// The source's first command as tokens built from its own text, carrying
/// the analysis's retained proofs.
fn recorded_tokens(
    bindings: &SourceCommandBindings,
    source: &str,
    config: tcl_lexer::LexerConfig,
) -> tcl_compiler::command_binding::ir::CommandTokens {
    let image = tcl_lexer::SourceImage::document(source);
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &image.source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    tokens
}

fn prefix(
    source: &str,
    written: usize,
    dialect: tcl_native_model::InvocationDialect,
    registry: &tcl_registry::CommandRegistry,
) -> Option<OriginalCallbackPrefix> {
    let bindings = bindings(source, dialect, registry);
    let binding = bindings.invocation_at_source("", 0);
    let mut tokens = recorded_tokens(
        &bindings,
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    );
    tokens.facts.source_binding = Some(binding.clone());
    binding.original_callback_prefix(&tokens, written, registry.facts())
}

#[test]
fn original_callback_heads_keep_selected_operand_evaluator_and_frame_scope() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some(environment)).unwrap();
        let dialect = tcl_native_model::InvocationDialect::of_point(point);
        let registry = tcl_registry::model::ingress::static_context_for(environment).commands();
        let callback = prefix("lsort -command {::cmp fixed} {b a}", 2, dialect, registry)
            .unwrap_or_else(|| panic!("{environment}: original lsort prefix"));
        assert_eq!(callback.name_input().bytes(), b"::cmp");
        assert!(callback.name_input().original_word_key().is_none());
        assert_eq!(callback.appended_arity(), Some(AppendedArity::Exactly(2)));
        assert_eq!(callback.baked_argument_count(), 1);
        assert_eq!(callback.scope(), Some(ScriptLookupScope::InvokingFrame));
        let lookup = callback.lookup().unwrap();
        assert_eq!(
            lookup.callback_lookup_scope(),
            Some(ScriptLookupScope::InvokingFrame)
        );
        assert_eq!(lookup.candidates()[0][0].simple.as_bytes(), b"cmp");
        assert!(prefix("lsort -command {::cmp fixed} {b a}", 3, dialect, registry).is_none());
        let literal = prefix(
            "lsort -command {::cmp {$not_substituted}} {b a}",
            2,
            dialect,
            registry,
        )
        .unwrap();
        assert_eq!(literal.baked_argument_count(), 1);
        let deferred = prefix("after idle {::later fixed}", 2, dialect, registry).unwrap();
        assert_eq!(deferred.name_input().bytes(), b"::later");
        assert_eq!(deferred.appended_arity(), None);
        assert_eq!(deferred.scope(), Some(ScriptLookupScope::GlobalFrame));
        assert_eq!(
            deferred.lookup().unwrap().callback_lookup_scope(),
            Some(ScriptLookupScope::GlobalFrame)
        );
        assert!(prefix("after idle {::later; ::other}", 2, dialect, registry).is_none());
        assert!(prefix("after cancel ::later", 2, dialect, registry).is_none());
        if point.family() != tcl_dialect::model::Family::Tcl {
            continue;
        }
        for (kind, operations) in [
            ("variable", "write"),
            ("command", "rename"),
            ("execution", "enter"),
        ] {
            let source = format!("trace add {kind} v {operations} {{::trace_cb fixed}}");
            let callback = prefix(&source, 5, dialect, registry).unwrap();
            assert_eq!(callback.name_input().bytes(), b"::trace_cb");
            assert_eq!(callback.scope(), Some(ScriptLookupScope::TriggerFrame));
            let lookup = callback.lookup().expect("absolute source target geometry");
            assert_eq!(
                lookup.callback_lookup_scope(),
                Some(ScriptLookupScope::TriggerFrame)
            );
            assert!(
                lookup.original_naming_scope().is_none(),
                "the actual triggering frame is still unknown"
            );
            assert_eq!(lookup.candidates()[0][0].simple.as_bytes(), b"trace_cb");
            let relative = source.replace("::trace_cb", "trace_cb");
            assert!(
                prefix(&relative, 5, dialect, registry)
                    .unwrap()
                    .lookup()
                    .is_none()
            );
            let removed = source.replacen(" add ", " remove ", 1);
            assert!(prefix(&removed, 5, dialect, registry).is_none());
            let script = format!("trace add {kind} v {operations} {{$head fixed}}");
            assert!(prefix(&script, 5, dialect, registry).is_none());
            let script = format!("trace add {kind} v {operations} {{::trace_cb; ::other}}");
            assert!(prefix(&script, 5, dialect, registry).is_none());
        }
    }
}

#[test]
fn original_callback_scope_refuses_foreign_vectors_and_installer_head_lookup() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    let dialect = tcl_native_model::InvocationDialect::of_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    );
    let registry = tcl_registry::CommandRegistry::build_default();
    let source = "lsort -command {::cmp fixed} {b a}";
    let owner = bindings(source, dialect, &registry);
    let binding = owner.invocation_at_source("", 0);
    let mut tokens = recorded_tokens(
        &owner,
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    );
    tokens.facts.source_binding = None;
    assert!(
        binding
            .original_callback_prefix(&tokens, 2, registry.facts())
            .is_none()
    );
    tokens.facts.source_binding = Some(binding.clone());
    let callback = binding
        .original_callback_prefix(&tokens, 2, registry.facts())
        .unwrap();
    assert!(
        binding
            .original_command_lookup(&tokens, callback.name_input())
            .is_none()
    );
    let mut shortened = tokens.clone();
    shortened.word_exprs.pop();
    assert!(
        binding
            .original_callback_prefix(&shortened, 2, registry.facts())
            .is_none()
    );
}
