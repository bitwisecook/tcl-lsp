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

use super::*;

mod tests {
    use super::*;
    #[test]
    fn body_syntax_compaction_retains_changed_handler_and_observer_refusals() {
        crate::install_surfaces();
        for source in [
            "proc if {args} {return [lindex $args 0]}\nproc example {} {if { 3 + 4 } { puts NEVER }}\nputs [example]\n",
            "proc example {x} {if {$x <= 1} { return 1 }}\nrename if native_if\nproc if {args} {return [lindex $args 0]}\nputs [example 0]\n",
            "proc witness {args} {}\ntrace add execution if enter witness\nproc example {x} {if {$x <= 1} { return 1 }}\nexample 0\n",
        ] {
            let analysis = analyse(source, "tcl8.6");
            let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
            let expected = if source.contains("{ 3 + 4 }") {
                "{ 3 + 4 }"
            } else {
                "{$x <= 1}"
            };
            assert!(
                result.source.contains(expected),
                "{source} -> {}",
                result.source
            );
        }
    }
    #[test]
    fn isolated_logical_formal_alpha_uses_general_bindings_and_preserves_defaults() {
        crate::install_surfaces();
        // naming.minifier.logical-formal-binding-alpha
        // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
        let source = "proc general {longleft {longright longleft}} {list $longleft $longright $longleft; return $longright}\n";
        let analysis =
            analysis_for_profile(source, lexical_profile(), &CommandRegistry::build_default());
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Compact,
                isolated: true,
                ..MinifyOptions::default()
            },
        );
        // Naming passes are refused until a shared transactional rename
        // planner exists: the formals keep their names and the default its text.
        assert_eq!(result.refusals, [MinifyRefusal::MissingAlphaRenameContract]);
        assert!(result.symbol_map.variables.is_empty());
        assert!(result.source.contains("$longleft"), "{}", result.source);
        assert!(
            result.source.contains("longleft}"),
            "literal default is unchanged: {}",
            result.source
        );
    }

    #[test]
    fn lexical_complete_heads_preserve_computed_body_data() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.complete-lexical-head
        // docs/design/analysis/name-resolution-proofs/minifier-complete-lexical-head.md
        let profile = lexical_profile();
        let registry = CommandRegistry::build_default();
        for head in [
            "$if",
            "if${suffix}",
            "[list if]",
            "\"$if\"",
            "\"if${suffix}\"",
        ] {
            let source = format!("{head} {{1}} {{  puts  payload  }}\n");
            let analysis = analysis_for_profile(&source, profile, &registry);
            assert!(analysis.allows_lexical_declaration_advice());
            let result = minify_with_analysis(&source, &analysis, MinifyOptions::default());
            assert!(result.refusals.is_empty(), "{head}: {:?}", result.refusals);
            assert!(
                result.source.ends_with("{  puts  payload  }"),
                "{head}: {}",
                result.source
            );
        }
    }
    #[test]
    fn lexical_complete_static_heads_keep_selected_body_roles() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.complete-lexical-head
        // docs/design/analysis/name-resolution-proofs/minifier-complete-lexical-head.md
        let profile = lexical_profile();
        let registry = CommandRegistry::build_default();
        for head in ["if", "{if}", "\"if\"", r"i\x66"] {
            let source = format!("{head} {{1}} {{  puts  payload  }}\n");
            let analysis = analysis_for_profile(&source, profile, &registry);
            let result = minify_with_analysis(&source, &analysis, MinifyOptions::default());
            assert!(result.refusals.is_empty(), "{head}: {:?}", result.refusals);
            assert!(
                result.source.ends_with("{puts payload}"),
                "{head}: {}",
                result.source
            );
        }
    }
    #[test]
    fn lexical_context_refusal_retains_source_for_every_tier() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.retained-lexical-context
        // docs/design/analysis/name-resolution-proofs/minifier-retained-lexical-context.md
        let profile = lexical_profile();
        let registry = CommandRegistry::build_default();
        let context = Arc::new(
            tcl_catalogue::context_for_dialect("tcl8.6")
                .with_command_store(registry.snapshot().shared_registry()),
        );
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            LexerConfig::for_profile(Some(profile)),
        );
        let source = "proc longname {longvar} {return $longvar}\n";
        let analysis = tcl_irules::analyser()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        assert!(analysis.allows_lexical_declaration_advice());
        for tier in [
            MinifyTier::Default,
            MinifyTier::Compact,
            MinifyTier::Aggressive,
        ] {
            let result = minify_with_analysis(
                source,
                &analysis,
                MinifyOptions {
                    tier,
                    isolated: true,
                    ..MinifyOptions::default()
                },
            );
            assert_eq!(result.source, source);
            assert_eq!(result.original_length, source.len());
            assert_eq!(result.symbol_map, SymbolMap::default());
            assert_eq!(result.optimisations_applied, 0);
            assert_eq!(
                result.refusals,
                vec![MinifyRefusal::UnsupportedLexicalContext]
            );
        }
    }
    #[test]
    fn lexical_custom_configuration_refuses_every_tier_without_fallback() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.retained-lexical-context
        // docs/design/analysis/name-resolution-proofs/minifier-retained-lexical-context.md
        let profile = lexical_profile();
        let registry = CommandRegistry::build_default();
        let context = Arc::new(
            tcl_catalogue::context_for_dialect_profile(profile)
                .with_command_store(registry.snapshot().shared_registry()),
        );
        let mut config = LexerConfig::for_profile(Some(profile));
        config.strict_quoting = !config.strict_quoting;
        let input = ResolvedAnalysisInput::new(profile, profile, context, config);
        let source = "set longname  1\n";
        let analysis = tcl_irules::analyser()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        assert!(analysis.allows_lexical_declaration_advice());
        assert!(analysis.matches_original_source_image(&SourceImage::document(source), config));
        for tier in [
            MinifyTier::Default,
            MinifyTier::Compact,
            MinifyTier::Aggressive,
        ] {
            let result = minify_with_analysis(
                source,
                &analysis,
                MinifyOptions {
                    tier,
                    isolated: true,
                    ..MinifyOptions::default()
                },
            );
            assert_eq!(result.source, source);
            assert_eq!(result.symbol_map, SymbolMap::default());
            assert_eq!(result.optimisations_applied, 0);
            assert_eq!(
                result.refusals,
                vec![MinifyRefusal::UnsupportedLexicalConfiguration]
            );
        }
    }
    #[test]
    fn lexical_intermediate_source_retains_actual_input_generation() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.retained-lexical-context
        // docs/design/analysis/name-resolution-proofs/minifier-retained-lexical-context.md
        let profile = lexical_profile();
        let registry = CommandRegistry::build_default();
        let source = "set longname  1\n";
        let analysis = analysis_for_profile(source, profile, &registry);
        let input = analysis.resolved_input.as_ref().unwrap();
        let rewritten = "set a  1\n";
        let current = analysis_with_input(rewritten, input);
        let retained = current.resolved_input.as_ref().unwrap();
        assert_eq!(retained, input);
        assert!(Arc::ptr_eq(
            &retained.context_registry(),
            &input.context_registry()
        ));
        assert!(current.matches_original_source_image(
            &SourceImage::document(rewritten),
            input.lexer_config(),
        ));
        assert!(
            !current.matches_original_source_image(
                &SourceImage::document(source),
                input.lexer_config(),
            )
        );
        assert_eq!(
            super::super::lexical_default(rewritten, &current).unwrap(),
            "set a 1"
        );
    }
    #[test]
    fn lexical_minifier_keeps_explicit_authoring_compaction_separate() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.lexical-authoring-passes
        // docs/design/analysis/name-resolution-proofs/minifier-lexical-authoring-passes.md
        let source = "proc longname {longvar} {return $longvar}\n";
        let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
        profile.name = "explicit-lexical-authoring";
        let registry = CommandRegistry::build_default();
        let analysis = analysis_for_profile(source, profile.intern(), &registry);
        assert!(analysis.allows_lexical_declaration_advice());
        assert!(!analysis.has_original_vendor_source_names());
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Compact,
                isolated: true,
                ..MinifyOptions::default()
            },
        );
        // Naming passes are refused until a shared transactional rename
        // planner exists, so the formal keeps its name.
        assert_eq!(result.refusals, [MinifyRefusal::MissingAlphaRenameContract]);
        assert!(result.symbol_map.variables.is_empty());
        assert!(result.source.contains("$longvar"), "{}", result.source);
    }

    #[test]
    fn lexical_source_header_checks_retained_input_source_and_configuration() {
        crate::install_surfaces();
        // naming.minifier.logical-source-header
        // docs/design/analysis/name-resolution-proofs/minifier-logical-source-header.md
        let registry = CommandRegistry::build_default();
        let source = "expr {1 + 2}\n";
        let analysis = analysis_for_profile(source, lexical_profile(), &registry);
        let realm = analysis.retained_command_realm().unwrap();
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        assert!(
            realm
                .lexical_source_header_unpositioned(&image, &input.clone(), "expr")
                .is_some()
        );
        assert!(
            realm
                .lexical_source_header_unpositioned(
                    &SourceImage::document("expr {2 + 3}\n"),
                    input,
                    "expr",
                )
                .is_none()
        );
        let mut wrong_config = input.lexer_config();
        wrong_config.strict_quoting = !wrong_config.strict_quoting;
        let wrong = ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            input.context_registry(),
            wrong_config,
        );
        assert!(
            realm
                .lexical_source_header_unpositioned(&image, &wrong, "expr")
                .is_none()
        );
        let foreign = ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            Arc::new(
                tcl_catalogue::context_for_dialect_profile(input.analyser_profile())
                    .with_command_store(registry.snapshot().shared_registry()),
            ),
            input.lexer_config(),
        );
        assert!(
            realm
                .lexical_source_header_unpositioned(&image, &foreign, "expr")
                .is_none()
        );
    }
    #[test]
    fn lexical_source_headers_keep_runtime_and_metadata_separate() {
        crate::install_surfaces();
        // naming.minifier.logical-source-header
        // docs/design/analysis/name-resolution-proofs/minifier-logical-source-header.md
        let registry = CommandRegistry::build_default();
        let source = "if {1} {  puts  payload  }\n";
        let analysis = analysis_for_profile(source, lexical_profile(), &registry);
        let realm = analysis.retained_command_realm().unwrap();
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        assert!(realm.invocation_at_source("if", 0).unknown);
        assert_eq!(
            realm
                .lexical_source_header_unpositioned(&image, input, "if")
                .as_deref(),
            Some("if"),
        );
        let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
        assert_eq!(result.refusals, [] as [MinifyRefusal; 0]);
        assert_eq!(result.source, "if {1} {puts payload}");
        // This readonly projection did not replace the retained execution fact.
        assert!(realm.invocation_at_source("if", 0).unknown);
    }
    #[test]
    fn lexical_source_headers_refuse_dynamic_argv_and_prior_mutations() {
        crate::install_surfaces();
        // naming.minifier.logical-source-header
        // docs/design/analysis/name-resolution-proofs/minifier-logical-source-header.md
        let registry = CommandRegistry::build_default();
        for source in [
            "if $condition {  puts  payload  }\n",
            "mystery; if {1} {  puts  payload  }\n",
            "proc if {c b} {return $b}; if {1} {  puts  payload  }\n",
            "rename if old; if {1} {  puts  payload  }\n",
        ] {
            let analysis = analysis_for_profile(source, lexical_profile(), &registry);
            let realm = analysis.retained_command_realm().unwrap();
            let input = analysis.resolved_input.as_ref().unwrap();
            assert!(
                    realm
                        .lexical_source_header_unpositioned(
                            &SourceImage::document(source),
                            input,
                            "if",
                        )
                        .is_none(),
                    "{source}"
                );
        }
        let native = tcl_catalogue::profile_for_dialect("tcl8.6");
        let source = "if {1} {puts payload}\n";
        let analysis = analysis_for_profile(source, native, &registry);
        assert!(
            analysis
                .retained_command_realm()
                .unwrap()
                .lexical_source_header_unpositioned(
                    &SourceImage::document(source),
                    analysis.resolved_input.as_ref().unwrap(),
                    "if",
                )
                .is_none()
        );
    }

    #[test]
    fn logical_formal_alpha_requires_isolation_and_closed_binding_observability() {
        crate::install_surfaces();
        // naming.minifier.logical-formal-binding-alpha
        // docs/design/analysis/name-resolution-proofs/logical-formal-binding-alpha.md
        let source =
            "proc general {longleft longright} {list $longleft $longright; return $longleft}";
        let analysis =
            analysis_for_profile(source, lexical_profile(), &CommandRegistry::build_default());
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Compact,
                isolated: false,
                ..MinifyOptions::default()
            },
        );
        assert!(result.symbol_map.variables.is_empty());
        for body in [
            "mystery $longleft",
            "info locals; return $longleft",
            "global longleft; return $longleft",
            "trace add variable longleft read hook; return $longleft",
            "set longleft changed; return $longleft",
        ] {
            let source = format!("proc general {{longleft longright}} {{{body}}}");
            let analysis = analysis_for_profile(
                &source,
                lexical_profile(),
                &CommandRegistry::build_default(),
            );
            let result = minify_with_analysis(
                &source,
                &analysis,
                MinifyOptions {
                    tier: MinifyTier::Compact,
                    isolated: true,
                    ..MinifyOptions::default()
                },
            );
            assert!(
                result.symbol_map.variables.is_empty(),
                "{body}: {}",
                result.source
            );
            assert!(result.source.contains("longleft"));
        }
    }
    #[test]
    fn logical_render_roles_refuse_detached_and_changed_original_regions() {
        crate::install_surfaces();
        let source = "if 1 { expr { 1 + 2 } }";
        let result = min_dialect(source, lexical_profile());
        assert!(result.contains("{expr {1+2}}"), "{result}");
    }
    #[test]
    fn logical_render_roles_retain_effective_alias_prefix_and_original_body() {
        crate::install_surfaces();
        let source = "interp alias {} choose {} if 1; choose { puts   yes }";
        let output = min_dialect(source, lexical_profile());
        assert!(output.ends_with("choose {puts yes}"), "{output}");
        let source = "interp alias {} choose {} switch --; choose $value { a { puts   yes } default { puts   no } }";
        let output = min_dialect(source, lexical_profile());
        assert!(output.contains("{puts yes}"), "{output}");
        assert!(output.contains("{puts no}"), "{output}");
    }
    #[test]
    fn native_compaction_uses_fixed_formal_owner_and_original_edit_coverage() {
        crate::install_surfaces();
        let source = "proc p {unused longVariable} {return $longVariable}";
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let registry = tcl_registry::CommandRegistry::build_default();
        let analysis = super::analysis_for_profile(source, profile, &registry);
        assert!(!analysis.allows_lexical_declaration_advice());
        let result = super::minify_with_analysis(
            source,
            &analysis,
            super::MinifyOptions {
                tier: super::MinifyTier::Compact,
                ..super::MinifyOptions::default()
            },
        );
        assert_eq!(result.source, "proc p {unused a} {return $a}");
        let changed = format!("{source}\ninfo args p");
        let analysis = super::analysis_for_profile(&changed, profile, &registry);
        let result = super::minify_with_analysis(
            &changed,
            &analysis,
            super::MinifyOptions {
                tier: super::MinifyTier::Compact,
                ..super::MinifyOptions::default()
            },
        );
        assert!(result.source.contains("longVariable"));
        assert!(
            result
                .refusals
                .contains(&super::MinifyRefusal::MissingAlphaRenameContract)
        );
    }
    #[test]
    fn native_compaction_uses_original_local_store_and_complete_edit_coverage() {
        crate::install_surfaces();
        let source = "proc p {} {set longVariable VALUE; return $longVariable}";
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let registry = tcl_registry::CommandRegistry::build_default();
        let analysis = super::analysis_for_profile(source, profile, &registry);
        assert!(!analysis.allows_lexical_declaration_advice());
        let result = super::minify_with_analysis(
            source,
            &analysis,
            super::MinifyOptions {
                tier: super::MinifyTier::Compact,
                ..super::MinifyOptions::default()
            },
        );
        assert_eq!(result.source, "proc p {} {set a VALUE;return $a}");
    }
    #[test]
    fn native_minifier_uses_separate_authentic_body_syntax_without_native_word_admission() {
        crate::install_surfaces();
        let source = "proc fact {n} {\n# base case\nif {$n <= 1} { return 1 }\nreturn [expr {$n * [fact [expr {$n - 1}]]}]\n}\nputs [fact 5]\n";
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let registry = tcl_registry::CommandRegistry::build_default();
        let analysis = super::analysis_for_profile(source, profile, &registry);
        assert!(!analysis.allows_lexical_declaration_advice());
        let result =
            super::minify_with_analysis(source, &analysis, super::MinifyOptions::default());
        assert_eq!(
            result.source,
            "proc fact {n} {if {$n<=1} {return 1};return [expr {$n*[fact [expr {$n-1}]]}]};puts [fact 5]"
        );
    }
    #[test]
    fn native_static_quote_edits_keep_whole_script_word_boundaries() {
        crate::install_surfaces();
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let registry = tcl_registry::CommandRegistry::build_default();
        for (source, expected) in [
            ("proc p {} \"return\"", "proc p {} return"),
            ("puts \"\\u0042\"", "puts \\u0042"),
            ("puts \"café\"", "puts café"),
            ("puts \"﻿42\"", "puts \"﻿42\""),
            ("puts \"42\"", "puts 42"),
            ("puts \"\"", "puts \"\""),
            ("puts \"a;b\"", "puts \"a;b\""),
            ("puts \"two words\"", "puts \"two words\""),
            ("puts \"#comment\"", "puts \"#comment\""),
            ("puts \"{data}\"", "puts \"{data}\""),
            ("puts \"$dynamic\"", "puts \"$dynamic\""),
            ("puts \"[list 42]\"", "puts \"[list 42]\""),
            ("puts {*}\"42\"", "puts {*}\"42\""),
            ("puts \"42", "puts \"42"),
        ] {
            let analysis = if source == "puts \"\u{feff}42\"" {
                // The refusal control must actually select whole-input BOM skipping.
                // Content is exercised independently by the positive control below.
                let config = tcl_lexer::LexerConfig {
                    leading_bom: tcl_lexer::LeadingBom::Skip,
                    ..tcl_lexer::LexerConfig::for_profile(Some(profile))
                };
                let generation = tcl_catalogue::context_for_dialect_profile(profile);
                let context = std::sync::Arc::new(
                    generation.with_command_store(registry.snapshot().shared_registry()),
                );
                let input =
                    tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
                super::analysis_with_input(source, &input)
            } else {
                super::analysis_for_profile(source, profile, &registry)
            };
            assert!(!analysis.allows_lexical_declaration_advice());
            let result =
                super::minify_with_analysis(source, &analysis, super::MinifyOptions::default());
            assert_eq!(result.source, expected, "{source}");
        }
    }
    #[test]
    fn native_static_quote_edits_retain_the_actual_bom_configuration() {
        crate::install_surfaces();
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let config = tcl_lexer::LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Content,
            ..tcl_lexer::LexerConfig::for_profile(Some(profile))
        };
        let context = tcl_registry::model::ingress::context_for_profile(profile);
        let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
        let source = "puts \"\u{feff}42\"";
        let analysis = super::analysis_with_input(source, &input);
        assert!(!analysis.allows_lexical_declaration_advice());
        let result =
            super::minify_with_analysis(source, &analysis, super::MinifyOptions::default());
        assert_eq!(result.source, "puts \u{feff}42");
    }
    #[test]
    fn native_syntax_compaction_uses_selected_original_expression_gaps() {
        crate::install_surfaces();
        // Decision 2026-10-22T13:17Z: syntax gaps need no pure-value rewrite.
        let registry = tcl_registry::CommandRegistry::build_default();
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        for (source, expected) in [
            ("expr { 1 + 2 * 3 }\n", "expr {1+2*3}"),
            ("expr {(1 + 2) * 3}\n", "expr {(1+2)*3}"),
            ("expr {1 / 0}\n", "expr {1/0}"),
            ("expr {1 +}\n", "expr {1 +}"),
            ("expr {$a + 1}\n", "expr {$a+1}"),
            ("expr {abs( 1 )}\n", "expr {abs(1)}"),
            (
                "trace add execution expr enter callback; expr {1 + 2}\n",
                "trace add execution expr enter callback;expr {1 + 2}",
            ),
        ] {
            let analysis = super::analysis_for_profile(source, profile, &registry);
            let result =
                super::minify_with_analysis(source, &analysis, super::MinifyOptions::default());
            assert_eq!(result.source, expected, "{source}");
        }
    }
    #[test]
    fn original_hosted_minifier_keeps_source_syntax_without_native_alpha_permission() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-naming-permission
        // docs/design/analysis/name-resolution-proofs/minifier-original-naming-permission.md
        let source = "proc longname {longvar} {return $longvar}\n";
        let analysis = analyse(source, "f5-irules");
        assert!(analysis.has_original_vendor_source_names());
        assert!(!analysis.allows_lexical_declaration_advice());
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Compact,
                isolated: true,
                ..MinifyOptions::default()
            },
        );
        assert_eq!(result.source, "proc longname {longvar} {return $longvar}");
        assert_eq!(
            result.refusals,
            vec![MinifyRefusal::MissingAlphaRenameContract]
        );
        assert_eq!(result.symbol_map, SymbolMap::default());
    }
    #[test]
    fn original_hosted_syntax_compaction_preserves_zero_gap_word_and_bracket_boundaries() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-syntax-correspondence
        // docs/design/analysis/name-resolution-proofs/minifier-original-syntax-correspondence.md
        let source = "  {list}{A}{}[list {C}{D}{}]\n";
        let analysis = analyse(source, "f5-irules");
        let config = analysis.body_lexer_config.unwrap();
        assert!(config.irules_brace_separator);
        assert!(analysis.has_original_vendor_source_names());
        assert!(!analysis.allows_lexical_declaration_advice());
        let original = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert_eq!(original.commands[0].words.len(), 4);
        assert_eq!(
            original.commands[0].words[0].span().end(),
            original.commands[0].words[1].span().start()
        );
        assert_eq!(
            original.commands[0].words[2].span().end(),
            original.commands[0].words[3].span().start()
        );
        let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
        assert!(result.refusals.is_empty(), "{:?}", result.refusals);
        assert_eq!(result.source, "{list} {A} {} [list {C} {D} {}]");
        let again = minify_with_analysis(
            &result.source,
            &analyse(&result.source, "f5-irules"),
            MinifyOptions::default(),
        );
        assert!(again.refusals.is_empty(), "{:?}", again.refusals);
        assert_eq!(again.source, result.source);
    }
    #[test]
    fn original_minifier_declines_stale_images_full_configuration_changes_and_malformed_tail() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-syntax-correspondence
        // docs/design/analysis/name-resolution-proofs/minifier-original-syntax-correspondence.md
        let source = "set café 1\nputs $café\n";
        let mut analysis = analyse(source, "tcl8.6");
        let stale = format!("# changed\n{source}");
        let result = minify_with_analysis(&stale, &analysis, MinifyOptions::default());
        assert_eq!(result.source, stale);
        assert_eq!(result.refusals, vec![MinifyRefusal::StaleSource]);
        let mut config = analysis.body_lexer_config.unwrap();
        config.strict_quoting = !config.strict_quoting;
        analysis.body_lexer_config = Some(config);
        assert_eq!(
            minify_with_analysis(source, &analysis, MinifyOptions::default()).refusals,
            vec![MinifyRefusal::StaleSource]
        );
        let malformed = "puts first\nset x {\n";
        let result = minify_with_analysis(
            malformed,
            &analyse(malformed, "tcl8.6"),
            MinifyOptions::default(),
        );
        assert_eq!(result.source, malformed);
        assert!(
            result
                .refusals
                .contains(&MinifyRefusal::IncompleteOriginalSyntax)
        );
    }
    #[test]
    fn original_minifier_holds_custom_profile_and_registry_instead_of_resolving_its_label() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-syntax-correspondence
        // docs/design/analysis/name-resolution-proofs/minifier-original-syntax-correspondence.md
        let mut profile = tcl_catalogue::profile_for_dialect("tcl8.4").clone();
        profile.name = "f5-irules";
        let profile = profile.intern();
        let registry = CommandRegistry::build_default();
        let source = "puts { spaced  data }\n";
        let analysis = analysis_for_profile(source, profile, &registry);
        assert_eq!(
            analysis.resolved_profile().unwrap().cache_key(),
            profile.cache_key()
        );
        assert_eq!(
            analysis.resolved_registry().unwrap().snapshot(),
            registry.snapshot()
        );
        assert!(!analysis.allows_lexical_declaration_advice());
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Compact,
                ..MinifyOptions::default()
            },
        );
        assert_eq!(result.source, "puts { spaced  data }");
        assert_eq!(
            result.refusals,
            vec![MinifyRefusal::MissingAlphaRenameContract]
        );
    }
    #[test]
    fn original_minifier_refuses_naming_insertion_and_keywords_without_promoting_isolation() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-naming-permission
        // docs/design/analysis/name-resolution-proofs/minifier-original-naming-permission.md
        let source = "proc longname {longvar} {return $longvar}\nset existing 1\ntrace add variable existing write observe\nlongname 7\n";
        let mut analysis = analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.global_scope.variables.clear();
        analysis.dialect = "f5-irules".to_owned();
        for isolated in [false, true] {
            let result = minify_with_analysis(
                source,
                &analysis,
                MinifyOptions {
                    tier: MinifyTier::Aggressive,
                    isolated,
                    abbreviations: true,
                },
            );
            assert_eq!(result.symbol_map, SymbolMap::default());
            assert_eq!(result.optimisations_applied, 0);
            assert_eq!(
                result.refusals,
                vec![
                    MinifyRefusal::MissingAlphaRenameContract,
                    MinifyRefusal::MissingAliasInsertionContract,
                    MinifyRefusal::MissingSemanticRewriteContract,
                    MinifyRefusal::MissingKeywordSelectionContract
                ]
            );
            assert!(
                result
                    .source
                    .starts_with("proc longname {longvar} {return $longvar};set existing 1;")
            );
            assert!(!result.source.starts_with("set a "));
        }
    }
    #[test]
    fn original_minifier_refuses_unavailable_context_with_retained_source_and_input() {
        crate::install_surfaces();
        let source = "expr { 3 + 4 }\n";
        let analysis = analyse(source, "tcl8.6");
        let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
        assert_ne!(result.source, source);

        let mut unavailable = analysis.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl8.6".into(),
            overlay: u64::MAX - 405,
        });
        let result = minify_with_analysis(source, &unavailable, MinifyOptions::default());
        assert_eq!(result.source, source);
        assert_eq!(result.refusals, vec![MinifyRefusal::MissingAnalysisContext]);
    }
    #[test]
    fn original_recursive_minification_uses_only_current_authenticated_script_regions() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-syntax-correspondence
        // docs/design/analysis/name-resolution-proofs/minifier-original-syntax-correspondence.md
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let source = "proc p {argument} {\n    set literal {  # data  }\n    if {1} {\n        return [list  $argument  $literal]\n    }\n}\np VALUE\n";
            let mut analysis = analyse(source, dialect);
            analysis.all_procs.clear();
            analysis.command_invocations.clear();
            let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
            assert!(
                result.refusals.is_empty(),
                "{dialect}: {:?}",
                result.refusals
            );
            assert_eq!(
                result.source,
                "proc p {argument} {set literal {  # data  };if {1} {return [list $argument $literal]}};p VALUE",
                "{dialect}"
            );
            let shadowed = "proc if {args} {}\nif {1} {\n  set opaque  1\n}\n";
            let result = minify_with_analysis(
                shadowed,
                &analyse(shadowed, dialect),
                MinifyOptions::default(),
            );
            assert!(
                result.refusals.is_empty(),
                "{dialect}: {:?}",
                result.refusals
            );
            assert_eq!(
                result.source, "proc if {args} {};if {1} {\n  set opaque  1\n}",
                "{dialect}"
            );
            let quoted = r#"proc p {} "set local \u0031""#;
            let result =
                minify_with_analysis(quoted, &analyse(quoted, dialect), MinifyOptions::default());
            assert_eq!(
                result.source, quoted,
                "noncontiguous cooked body remains unchanged for {dialect}"
            );
        }
    }
    #[test]
    fn original_scalar_minification_declines_observers_stores_and_open_source() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-scalar-body-alpha
        // docs/design/analysis/name-resolution-proofs/minifier-original-scalar-body-alpha.md
        for source in [
            "proc p {longargument} {return [info locals]}\n",
            "proc p {longargument} {set local $longargument; return $local}\n",
            "proc p {longargument} {upvar 0 longargument alias; return $alias}\n",
            "proc p {longargument} {trace add variable longargument read callback; return $longargument}\n",
            "proc p {longargument} {return x$longargument}\n",
            "proc p {{longargument DEFAULT}} {return $longargument}\n",
            "proc p {args} {return $args}\n",
            "proc p {longargument} {return $longargument}\ninfo args p\n",
            "proc p {longargument} {return $longargument}\nproc return {args} {}\n",
        ] {
            let analysis = analyse(source, "tcl8.6");
            let result = minify_with_analysis(
                source,
                &analysis,
                MinifyOptions {
                    tier: MinifyTier::Compact,
                    ..MinifyOptions::default()
                },
            );
            assert!(
                result
                    .refusals
                    .contains(&MinifyRefusal::MissingAlphaRenameContract),
                "{source}"
            );
            assert_eq!(result.symbol_map, SymbolMap::default(), "{source}");
            assert_eq!(result.optimisations_applied, 0, "{source}");
        }
    }
    #[test]
    fn original_scalar_minification_keeps_isolation_and_other_pass_permissions_separate() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-scalar-body-alpha
        // docs/design/analysis/name-resolution-proofs/minifier-original-scalar-body-alpha.md
        // Implementation contract: naming.minifier.original-naming-permission
        // docs/design/analysis/name-resolution-proofs/minifier-original-naming-permission.md
        let source = "proc publicname {longargument} {return $longargument}\n";
        let analysis = analyse(source, "tcl8.6");
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Aggressive,
                isolated: true,
                abbreviations: true,
            },
        );
        assert_eq!(result.source, "proc publicname {a} {return $a}");
        assert_eq!(result.optimisations_applied, 1);
        assert!(result.symbol_map.procs.is_empty());
        assert_eq!(
            result.refusals,
            vec![
                MinifyRefusal::MissingAlphaRenameContract,
                MinifyRefusal::MissingAliasInsertionContract,
                MinifyRefusal::MissingSemanticRewriteContract,
                MinifyRefusal::MissingKeywordSelectionContract
            ]
        );
    }
    #[test]
    fn original_scalar_minification_requires_equivalence_and_complete_edit_geometry() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-scalar-body-alpha
        // docs/design/analysis/name-resolution-proofs/minifier-original-scalar-body-alpha.md
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            for name in ["longargument", "longé😀"] {
                let read = if name.is_ascii() {
                    format!("${name}")
                } else {
                    format!("${{{name}}}")
                };
                let source = format!("proc publicname {{{name}}} {{return {read}}}\n");
                let mut analysis = analyse(&source, dialect);
                analysis.all_procs.clear();
                analysis.global_scope.procs.clear();
                analysis.dialect = "f5-irules".to_owned();
                let declaration = analysis.original_procedure_declarations().next().unwrap();
                let receipt = analysis
                    .original_scalar_body_alpha_rename(
                        declaration,
                        b"a",
                        analysis.resolved_registry().unwrap(),
                    )
                    .unwrap_or_else(|| {
                        panic!("independent scalar equivalence missing: {dialect}: {name}")
                    });
                assert!(receipt.matches_source(
                    &SourceImage::document(&source),
                    analysis.body_lexer_config.unwrap()
                ));
                let options = MinifyOptions {
                    tier: MinifyTier::Compact,
                    ..MinifyOptions::default()
                };
                let result = minify_with_analysis(&source, &analysis, options);
                assert!(
                    result.refusals.is_empty(),
                    "{dialect}: {name}: {:?}",
                    result.refusals
                );
                let expected = if read.starts_with("${") {
                    "proc publicname {a} {return ${a}}"
                } else {
                    "proc publicname {a} {return $a}"
                };
                assert_eq!(result.source, expected);
                assert_eq!(result.optimisations_applied, 1);
                assert_eq!(result.symbol_map.variables["::publicname"][name], "a");
                assert!(result.symbol_map.procs.is_empty());
                let mut missing_geometry = analysis.clone();
                missing_geometry.original_variable_symbols.clear();
                let unavailable = minify_with_analysis(&source, &missing_geometry, options);
                assert!(
                    unavailable
                        .refusals
                        .contains(&MinifyRefusal::MissingAlphaRenameContract)
                );
                assert_eq!(unavailable.symbol_map, SymbolMap::default());
            }
        }
    }
    #[test]
    fn original_syntax_compaction_keeps_opaque_words_nested_scripts_and_expansion() {
        crate::install_surfaces();
        // Implementation contract: naming.minifier.original-syntax-correspondence
        // docs/design/analysis/name-resolution-proofs/minifier-original-syntax-correspondence.md
        let source = "# comment\n  proc p\\uD800 {} { set x  1; return $x }\n  puts  ${x}  [list {# data} café]\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let analysis = analyse(source, dialect);
            let result = minify_with_analysis(source, &analysis, MinifyOptions::default());
            assert!(
                result.refusals.is_empty(),
                "{dialect}: {:?}",
                result.refusals
            );
            assert_eq!(
                result.source,
                "proc p\\uD800 {} {set x 1;return $x};puts ${x} [list {# data} café]"
            );
            let again = minify_with_analysis(
                &result.source,
                &analyse(&result.source, dialect),
                MinifyOptions::default(),
            );
            assert_eq!(again.source, result.source);
        }
        let expansion = "  {*}{puts p\\uD800}  café\n";
        let result = minify_with_analysis(
            expansion,
            &analyse(expansion, "tcl8.6"),
            MinifyOptions::default(),
        );
        assert_eq!(result.refusals, [] as [MinifyRefusal; 0]);
        assert_eq!(result.source, "{*}{puts p\\uD800} café");
    }
}
