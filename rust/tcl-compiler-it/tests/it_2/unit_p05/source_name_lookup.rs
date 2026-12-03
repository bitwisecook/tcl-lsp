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

//! Moved from `tcl-compiler/src/command_binding/source_name_lookup.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceInvocationBinding;

use tcl_core_types::ByteCommandSlot;
use tcl_core_types::NameBytes;

use tcl_compiler::command_binding::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
use tcl_names::word::SignatureSourceNameKey;
use tcl_syntax::word_rules::WordValueRules;

fn original(
    source: &str,
    dialect: &str,
    offset: usize,
) -> (SignatureSourceNameKey, SourceInvocationBinding) {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some(dialect)).unwrap();
    let dialect = tcl_native_model::InvocationDialect::of_point(point);
    let config = LexerConfig::from_grammar(dialect.lexer_grammar);
    let image = SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image,
        Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let word = plan
        .commands
        .iter()
        .flat_map(|command| &command.words)
        .find(|word| word.span().start() == u32::try_from(offset).unwrap())
        .unwrap();
    let policy = dialect.authored_name_policy().unwrap();
    let key = SignatureSourceNameKey::from_original_native_word(
        word,
        WordValueRules::from_config(&config),
        policy,
    )
    .unwrap();
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
        },
    );
    let binding =
        bindings.invocation_at_source(word.try_text().unwrap(), u32::try_from(offset).unwrap());
    (key, binding)
}

#[test]
fn original_autoload_uses_exact_name_and_caller_receipt() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let (key, binding) = original(r"missing\u0000tail", dialect, 0);
        assert_eq!(
            binding.original_autoload_command_candidates(&key).unwrap(),
            vec![NameBytes::from(b"missing\xc0\x80tail".as_slice())]
        );
        let (foreign, _) = original("different", dialect, 0);
        assert!(
            binding
                .original_autoload_command_candidates(&foreign)
                .is_none()
        );
        for source in ["{missing}", "\"missing\"", "::missing"] {
            let (key, binding) = original(source, dialect, 0);
            assert_eq!(
                binding
                    .original_autoload_command_candidates(&key)
                    .unwrap()
                    .first()
                    .unwrap()
                    .as_bytes(),
                b"missing"
            );
        }
    }
    let (key, binding) = original("missing", "jimtcl", 0);
    assert!(binding.original_autoload_command_candidates(&key).is_none());
}

#[test]
fn original_package_index_handlers_retain_each_genuine_registration_point() {
    crate::install_surfaces();
    // Implementation contract: naming.source.package-index-entry-values
    // docs/design/analysis/name-resolution-proofs/package-index-entry-values.md
    let cases = [
        (
            "package ifneeded p 1.0 {source p.tcl}\npackage ifneeded q 2.0 {source q.tcl}",
            "package",
            2,
            0,
        ),
        (
            "if {1} {package ifneeded p\\uD800 1.0 {source p.tcl}}\npackage ifneeded p\\uD801 2.0 {source q.tcl}",
            "package",
            2,
            0,
        ),
        (
            "set dir /package\nset {auto_index(p\\u0000tail)} [list source [file join $dir p.tcl]]\nset {auto_index( spaced )} [list source [file join $dir q.tcl]]",
            "set",
            2,
            "set dir /package\n".len(),
        ),
    ];
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let config = LexerConfig::from_grammar(dialect.lexer_grammar);
        let registry =
            tcl_registry::model::ingress::static_context_for(version.dialect_profile_name())
                .commands();
        let policy = dialect.authored_name_policy().unwrap();
        for (source, head, expected, registration_from) in cases {
            let image = SourceImage::document(source);
            let bindings =
                tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
                    source,
                    config,
                    registry.facts(),
                    tcl_compiler::command_binding::SourceAnalysisOptions {
                        invocation_dialect: Some(dialect),
                        native_compilation:
                            tcl_compiler::environment_ingress::authoring_native_compilation(),
                        ..Default::default()
                    },
                );
            let mut selected = 0;
            for (offset, _) in source
                .match_indices(head)
                .filter(|(offset, _)| *offset >= registration_from)
            {
                // Select only an independently parsed complete original
                // head word; the consumer cannot author a token vector.
                let start = u32::try_from(offset).unwrap();
                let end = start + u32::try_from(head.len()).unwrap();
                let plan =
                    tcl_lexer::native_script_words_in(image.clone(), Span::new(start, end), config)
                        .unwrap();
                let [command] = plan.commands.as_slice() else {
                    panic!("one original head extent")
                };
                let [word] = command.words.as_slice() else {
                    panic!("one complete original head word")
                };
                let key = SignatureSourceNameKey::from_original_native_word(
                    word,
                    WordValueRules::from_config(&config),
                    policy,
                )
                .unwrap();
                let binding = bindings.invocation_at_source(head, start);
                if let Some(target) = binding.original_registry_target_for_name(&key) {
                    assert_eq!(
                        registry
                            .get(target.registry_identity().unwrap())
                            .unwrap()
                            .name,
                        head
                    );
                    selected += 1;
                }
            }
            assert_eq!(selected, expected, "{version:?}: {source}");
        }
    }
}

#[test]
fn original_package_index_unknown_entry_value_cannot_close_registration_argv() {
    crate::install_surfaces();
    // Implementation contract: naming.source.package-index-entry-values
    // docs/design/analysis/name-resolution-proofs/package-index-entry-values.md
    let source = "set {auto_index(p\\u0000tail)} [list source [file join $dir p.tcl]]";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = LexerConfig::from_grammar(registry.profile().unwrap().grammar);
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        config,
        registry.facts(),
    );
    assert!(bindings.original_completed_command_world().is_none());
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).remove(0);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &SourceImage::document(source).source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    assert!(
        tcl_compiler::registry_invocation::normal_transfer_invocation(
            registry.facts(),
            None,
            &tokens
        )
        .is_none()
    );
    // Braced source retains the ASCII escape spelling in its array index;
    // it is a different producer from an evaluated counted-NUL name.
    let native = tcl_compiler::registry_invocation::original_native_compiler_words(
        &SourceImage::document(source),
        tokens.words(),
        0,
        config,
    )
    .unwrap();
    let name = SignatureSourceNameKey::from_original_native_word(
        &native[1],
        WordValueRules::from_config(&config),
        tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap())
            .authored_name_policy()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(name.bytes(), b"auto_index(p\\u0000tail)");
}

#[test]
fn original_receiver_lookup_searches_object_helpers_then_global() {
    crate::install_surfaces();
    // tclsh 8.6, 9.0, 9.1: a method, constructor or destructor body runs in
    // the object's namespace with `namespace path ::oo::Helpers`; the
    // class's own or declaring namespace is never searched, for simple and
    // relative qualified words alike. `my` (and `myclass` on 9.x) is in
    // the object namespace itself, so its lookup stops there.
    let slot = |namespace: &[&str], simple: &str| {
        ByteCommandSlot::new(
            tcl_core_types::ByteNamespacePath::from_segments(namespace.iter().copied()),
            NameBytes::from(simple.as_bytes()),
        )
    };
    let cases = [
        (
            "oo::class create C {method m {} {helper}}",
            "helper",
            0,
            Some(vec![
                slot(&["oo", "Helpers"], "helper"),
                slot(&[], "helper"),
            ]),
            true,
        ),
        (
            "namespace eval ::ns {oo::class create C {constructor {} {helper}}}",
            "helper",
            0,
            Some(vec![
                slot(&["oo", "Helpers"], "helper"),
                slot(&[], "helper"),
            ]),
            true,
        ),
        (
            "oo::class create C {destructor {a::x}}",
            "a::x",
            0,
            Some(vec![slot(&["oo", "Helpers", "a"], "x"), slot(&["a"], "x")]),
            true,
        ),
        (
            "oo::class create C {method m {} {::abs}}",
            "::abs",
            0,
            Some(vec![slot(&[], "abs")]),
            false,
        ),
        (
            "oo::class create C {method m {} {my x}}",
            "my",
            0,
            Some(vec![]),
            true,
        ),
        ("proc p {} {helper}", "helper", 0, None, false),
    ];
    for version in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(version).commands();
        let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some(version)).unwrap();
        let dialect = tcl_native_model::InvocationDialect::of_point(point);
        let config = LexerConfig::from_grammar(dialect.lexer_grammar);
        for (source, word, nth, expected, local) in &cases {
            let start = u32::try_from(source.match_indices(word).nth(*nth).unwrap().0).unwrap();
            let plan = tcl_lexer::native_script_words_in(
                SourceImage::document(source),
                Span::new(start, start + u32::try_from(word.len()).unwrap()),
                config,
            )
            .unwrap();
            let key = SignatureSourceNameKey::from_original_native_word(
                &plan.commands[0].words[0],
                WordValueRules::from_config(&config),
                dialect.authored_name_policy().unwrap(),
            )
            .unwrap();
            let bindings =
                tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
                    source,
                    config,
                    registry.facts(),
                    tcl_compiler::command_binding::SourceAnalysisOptions {
                        invocation_dialect: Some(dialect),
                        ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
                    },
                );
            let binding = bindings.invocation_at_source(word, start);
            let lookup = binding
                .original_static_command_lookup(&key)
                .filter(|_| binding.original_receiver_namespace_commands().is_some());
            assert_eq!(
                lookup.as_ref().map(|lookup| lookup.candidates().to_vec()),
                expected.clone().map(|expected| vec![expected]),
                "{version}: {source}"
            );
            assert_eq!(
                lookup
                    .as_ref()
                    .and_then(OriginalCommandLookup::receiver_namespace_commands),
                local.then_some(&["my", "myclass"][..]),
                "{version}: {source}"
            );
        }
    }
}
