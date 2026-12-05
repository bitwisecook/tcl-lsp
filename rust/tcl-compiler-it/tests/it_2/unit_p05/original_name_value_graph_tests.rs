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

use tcl_binding::command_binding::SourceAnalysisOptions;
use tcl_binding::command_binding::SourceCommandBindings;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;

fn analyse(
    source: &str,
    dialect: tcl_native_model::InvocationDialect,
) -> (SourceCommandBindings, tcl_lexer::LexerConfig) {
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (bindings, config)
}

fn tokens(
    source: &str,
    config: tcl_lexer::LexerConfig,
    offset: u32,
) -> tcl_binding::command_binding::ir::CommandTokens {
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let segment = segments
        .iter()
        .find(|segment| segment.span.start() == offset)
        .unwrap();
    tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        segment,
    )
}

fn dialects() -> impl Iterator<Item = tcl_native_model::InvocationDialect> {
    tcl_dialect::TclVersion::ALL
        .into_iter()
        .map(tcl_native_model::InvocationDialect::for_version)
        .chain([tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::of_dialect_name(Some("jim")).unwrap(),
        )])
}

#[test]
fn logical_original_word_geometry_includes_genuine_declaration_vectors() {
    crate::install_surfaces();
    let source = "namespace eval N {variable x FIRST; set x AGAIN; puts $x}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    let realm = analysis.retained_command_realm().unwrap();
    let config = analysis.body_lexer_config.unwrap();
    let image = tcl_lexer::SourceImage::document(source);
    let start = u32::try_from(source.find("set x AGAIN").unwrap() + "set ".len()).unwrap();
    let span = tcl_lexer::Span::new(start, start + 1);
    let (word, head) = realm
        .original_written_word_at_span_in_source(&image, span, config)
        .unwrap();
    assert_eq!(head, start - 4);
    assert_eq!(&image.bytes()[word.span().as_range()], b"x");
    assert!(
        realm
            .original_written_word_at_span_in_source(
                &tcl_lexer::SourceImage::document(&format!("{source} ")),
                span,
                config,
            )
            .is_none()
    );
    let mut changed = config;
    changed.strict_quoting = !changed.strict_quoting;
    assert!(
        realm
            .original_written_word_at_span_in_source(&image, span, changed)
            .is_none()
    );
}

#[test]
fn logical_receiver_word_geometry_and_write_card_keep_exact_source_currency() {
    crate::install_surfaces();
    let source = "namespace eval N {variable x FIRST; set x AGAIN; puts $x}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    let realm = analysis.retained_command_realm().unwrap();
    let image = tcl_lexer::SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let head = u32::try_from(source.find("set x AGAIN").unwrap()).unwrap();
    let span = tcl_lexer::Span::new(head + 4, head + 5);
    let original = realm
        .original_written_word_at_span_in_source(&image, span, config)
        .unwrap();
    assert_eq!(original.1, head);
    assert_eq!(&image.bytes()[original.0.span().as_range()], b"x");
    let card = analysis
        .original_variable_write_advice
        .iter()
        .find(|card| card.span() == span)
        .unwrap();
    assert!(analysis.logical_original_word_input_matches_source(
        &image,
        config,
        span,
        card.original_name_input()
    ));
    let stale = tcl_lexer::SourceImage::document(&source.replace("AGAIN", "OTHER"));
    assert!(
        realm
            .original_written_word_at_span_in_source(&stale, span, config)
            .is_none()
    );
    assert!(!analysis.logical_original_word_input_matches_source(
        &stale,
        config,
        span,
        card.original_name_input()
    ));
    let mut changed = config;
    changed.strict_quoting = !changed.strict_quoting;
    assert!(
        realm
            .original_written_word_at_span_in_source(&image, span, changed)
            .is_none()
    );
    assert!(!analysis.logical_original_word_input_matches_source(
        &image,
        changed,
        span,
        card.original_name_input()
    ));
}

#[test]
fn logical_namespace_point_operands_use_independent_original_frame_recipes() {
    use tcl_names::namespace::SignatureNamespaceScope;
    crate::install_surfaces();
    for (source, home) in [
        ("namespace eval Target {}", None),
        ("namespace eval N {namespace eval Target {}}", Some("N")),
        (
            "namespace eval N {proc p {} {namespace eval Target {}}}",
            Some("N"),
        ),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        let bindings = analysis
            .retained_command_realm()
            .unwrap()
            .source_bindings_ref();
        let config = analysis.body_lexer_config.unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let start = u32::try_from(source.find("Target").unwrap()).unwrap();
        let span = tcl_lexer::Span::new(start, start + 6);
        let operand = bindings
            .original_namespace_operand_at_span_in_source(&image, span, config)
            .unwrap_or_else(|| panic!("genuine source namespace recipe: {source}"));
        assert_eq!(operand.name_input().bytes(), b"Target");
        let SignatureNamespaceScope::C(namespace) = operand.context() else {
            panic!("Logical C source recipe");
        };
        assert_eq!(
            namespace.as_segments(),
            home.into_iter()
                .map(tcl_core_types::NameBytes::from)
                .collect::<Vec<_>>()
        );
        assert!(
            bindings
                .original_namespace_operand_at_span_in_source(
                    &tcl_lexer::SourceImage::document(&format!("{source} ")),
                    span,
                    config,
                )
                .is_none()
        );
        let mut changed = config;
        changed.strict_quoting = !changed.strict_quoting;
        assert!(
            bindings
                .original_namespace_operand_at_span_in_source(&image, span, changed)
                .is_none()
        );
    }
    for source in [
        "namespace eval $unknown {namespace eval Target {}}",
        "oo::class create C {method m {} {namespace eval Target {}}}",
        "set inert {namespace eval Target {}}",
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        let config = analysis.body_lexer_config.unwrap();
        let start = u32::try_from(source.find("Target").unwrap()).unwrap();
        assert!(
            analysis
                .retained_command_realm()
                .unwrap()
                .source_bindings_ref()
                .original_namespace_operand_at_span_in_source(
                    &tcl_lexer::SourceImage::document(source),
                    tcl_lexer::Span::new(start, start + 6),
                    config,
                )
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_word_issuers_require_the_complete_current_compatibility_vector() {
    crate::install_surfaces();
    // naming.source.original-direct-token-owner
    // docs/design/analysis/name-resolution-proofs/original-direct-token-owner.md
    for dialect in dialects() {
        let source = "list ONE";
        let (bindings, config) = analyse(source, dialect);
        let original = tokens(source, config, 0);
        let binding = bindings.invocation_at_source("list", 0);
        assert_eq!(
            binding.original_lexer_config_for_tokens(&original),
            Some(config)
        );
        assert!(binding.original_written_name_input(&original, 1).is_some());
        assert!(binding.original_head_name_input(&original).is_some());
        for axis in 0..4 {
            let mut changed = original.clone();
            match axis {
                0 => changed.argv_texts[1] = "OTHER".to_owned(),
                1 => {
                    changed.argv_texts.pop();
                }
                2 => {
                    changed.word_exprs.pop();
                }
                _ => {
                    let source = changed.word_exprs[1].source().clone();
                    changed.word_exprs[1] = tcl_source::words::WordExpr::Opaque {
                        text: "OTHER".to_owned(),
                        source,
                        reason: tcl_source::words::WordOpacity::LossySnapshot,
                    };
                }
            }
            assert!(
                binding.original_lexer_config_for_tokens(&changed).is_none(),
                "axis={axis}"
            );
            assert!(
                binding.original_written_name_input(&changed, 1).is_none(),
                "axis={axis}"
            );
            assert!(
                binding.original_head_name_input(&changed).is_none(),
                "axis={axis}"
            );
        }
    }
}

#[test]
fn original_frozen_list_result_keeps_native_units_and_full_vector_owner() {
    crate::install_surfaces();
    let source = r"list [list p\u0000tail p\uD800]";
    for dialect in dialects() {
        let (bindings, config) = analyse(source, dialect);
        let original = tokens(source, config, 0);
        let binding = bindings.invocation_at_source("list", 0);
        let input = binding
            .original_written_name_input(&original, 1)
            .expect("exact nested List result");
        assert!(input.original_word_key().is_none());
        assert!(input.bytes().starts_with(
            if dialect.authored_name_policy().unwrap().recipe()
                == tcl_syntax::naming::NativeNameProtocol::Jim084
            {
                b"p\0tail".as_slice()
            } else {
                b"p\xc0\x80tail".as_slice()
            }
        ));
        let shortened = tokens("list", config, 0);
        assert!(binding.original_written_name_input(&shortened, 0).is_none());
    }
}

#[test]
fn original_retained_span_input_requires_exact_image_config_and_word() {
    crate::install_surfaces();
    // Implementation contract: naming.source.readonly-original-operand-projections (docs/design/analysis/name-resolution-proofs/readonly-original-operand-projections.md).
    let source = "set name {::A}; list $name";
    for dialect in dialects() {
        let (bindings, config) = analyse(source, dialect);
        let offset = u32::try_from(source.rfind("list").unwrap()).unwrap();
        let original = tokens(source, config, offset);
        let binding = bindings.invocation_at_source("list", offset);
        let expected = binding.original_written_name_input(&original, 1).unwrap();
        let span = original.words()[1].source().span;
        let image = tcl_lexer::SourceImage::document(source);
        assert!(bindings.matches_original_source_image(&image, config));
        assert!(!bindings.matches_original_source_image(
            &tcl_lexer::SourceImage::native(source.as_bytes()),
            config,
        ));
        assert!(!bindings.matches_original_source_image(
            &image,
            tcl_lexer::LexerConfig {
                strict_quoting: !config.strict_quoting,
                ..config
            },
        ));
        let input = bindings
            .original_written_name_input_at_span_in_source(&image, span, config)
            .unwrap();
        assert_eq!(input, expected);
        assert!(input.original_word_key().is_none());
        assert_eq!(input.bytes(), b"::A");
        assert!(
            bindings
                .original_written_name_input_at_span_in_source(
                    &tcl_lexer::SourceImage::native(source.as_bytes()),
                    span,
                    config,
                )
                .is_none()
        );
        assert!(
            bindings
                .original_written_name_input_at_span_in_source(
                    &tcl_lexer::SourceImage::document(&source.replace("::A", "::B")),
                    span,
                    config,
                )
                .is_none()
        );
        assert!(
            bindings
                .original_written_name_input_at_span(
                    span,
                    tcl_lexer::LexerConfig {
                        strict_quoting: !config.strict_quoting,
                        ..config
                    },
                )
                .is_none()
        );
        assert!(
            bindings
                .original_written_name_input_at_span(
                    tcl_lexer::Span::new(span.start() + 1, span.end()),
                    config,
                )
                .is_none()
        );
    }
}

#[test]
fn logical_point_names_keep_original_source_words_and_strict_native_purpose() {
    crate::install_surfaces();
    let source = "namespace eval N {variable x FIRST; set x AGAIN; puts $x}";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    let realm = analysis.retained_command_realm().unwrap();
    let bindings = realm.source_bindings_ref();
    let config = analysis.body_lexer_config.unwrap();
    let image = tcl_lexer::SourceImage::document(source);
    let offset = u32::try_from(source.find("set x AGAIN").unwrap()).unwrap();
    let span = tcl_lexer::Span::new(offset + 4, offset + 5);
    let input = bindings
        .original_written_name_input_at_span_in_source(&image, span, config)
        .expect("original static Logical point name");
    assert_eq!(input.bytes(), b"x");
    assert_eq!(
        input.policy().authority(),
        tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
    );
    assert_eq!(
        input.original_word_key().unwrap().original_word().span(),
        span
    );
    assert!(
        bindings
            .original_written_name_input_at_span_in_source(
                &tcl_lexer::SourceImage::document(&format!("{source} ")),
                span,
                config,
            )
            .is_none()
    );
    assert!(
        bindings
            .original_written_name_input_at_span_in_source(
                &tcl_lexer::SourceImage::native(source.as_bytes()),
                span,
                config,
            )
            .is_none()
    );
    let mut changed = config;
    changed.strict_quoting = !changed.strict_quoting;
    assert!(
        bindings
            .original_written_name_input_at_span_in_source(&image, span, changed)
            .is_none()
    );
}

#[test]
fn logical_recorded_name_operands_use_the_checked_source_purpose() {
    crate::install_surfaces();
    let source = "proc f {value} {return $value}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
    let realm = analysis.retained_command_realm().unwrap();
    let binding = realm.invocation_at_source("", 0);
    let mut tokens = tokens(source, analysis.body_lexer_config.unwrap(), 0);
    tokens.facts.source_binding = Some(binding.clone());
    let input = binding.original_written_name_input(&tokens, 1).unwrap();
    assert_eq!(input.bytes(), b"f");
    assert_eq!(
        input.policy().authority(),
        tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
    );
    let mut changed = tokens.clone();
    changed.argv_texts[1] = "other".to_owned();
    assert!(binding.original_written_name_input(&changed, 1).is_none());
}

#[test]
fn expanded_dispatch_head_uses_its_original_written_extent() {
    crate::install_surfaces();
    for dialect in dialects() {
        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
        if !config.expand_syntax {
            continue;
        }
        for source in ["{*}{list value} extra", "{*}{} {*}{list value} extra"] {
            let (bindings, config) = analyse(source, dialect);
            let original = tokens(source, config, 0);
            let binding = bindings.invocation_at_source("list", 0);
            assert!(binding.original_head_name_input(&original).is_some());
            let mut stale = original.clone();
            stale.argv_texts[0].push('x');
            assert!(binding.original_head_name_input(&stale).is_none());
            let foreign = tokens("{*}{puts value} extra", config, 0);
            assert!(binding.original_head_name_input(&foreign).is_none());
        }
    }
}

#[test]
fn original_effective_head_keeps_computed_and_expanded_producers() {
    crate::install_surfaces();
    // Implementation contract: naming.source.readonly-original-operand-projections (docs/design/analysis/name-resolution-proofs/readonly-original-operand-projections.md).
    for dialect in dialects() {
        let source = "set head list; $head VALUE";
        let (bindings, config) = analyse(source, dialect);
        let offset = u32::try_from(source.find("$head").unwrap()).unwrap();
        let original = tokens(source, config, offset);
        let binding = bindings.invocation_at_source("list", offset);
        let input = binding.original_head_name_input(&original).unwrap();
        assert_eq!(input.bytes(), b"list");
        assert!(input.original_word_key().is_none());
        if !config.expand_syntax {
            continue;
        }
        let source = "{*}{} {*}{list} VALUE";
        let (bindings, config) = analyse(source, dialect);
        let original = tokens(source, config, 0);
        let binding = bindings.invocation_at_source("list", 0);
        let input = binding.original_head_name_input(&original).unwrap();
        assert_eq!(input.bytes(), b"list");
        assert!(input.original_word_key().is_none());
        let container = input.original_static_list_container().unwrap();
        assert_eq!(container.ordinals(), &[0]);
        assert_eq!(
            container.parent_word().span(),
            tcl_binding::registry_invocation::original_native_compiler_words(
                &tcl_lexer::SourceImage::document(source),
                original.words(),
                0,
                config,
            )
            .unwrap()[1]
                .span()
        );
    }
}
