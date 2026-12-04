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

// Completion-boundary integration tests for the public minifier API.

use std::sync::Arc;
use tcl_cli_support::minify::minify_with_analysis;
use tcl_cli_support::minify::{minify_tcl, minify_tcl_aggressive, minify_tcl_compact};
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_dialect::DialectProfile;
use tcl_ide_format::minify::{MinifyOptions, MinifyRefusal, MinifyTier, SymbolMap};
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

fn min(source: &str) -> String {
    minify_tcl(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        CommandRegistry::build_default().facts(),
    )
}

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    Analyser::new().analyse(source, dialect).clone()
}

fn agg(source: &str) -> String {
    aggressive_min(source, DialectProfile::find("tcl8.6").unwrap())
}

fn aggressive(source: &str) -> String {
    agg(source)
}

fn aggressive_no_abbrev(source: &str) -> String {
    minify_tcl_aggressive(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        true,
        CommandRegistry::build_default().facts(),
    )
    .source
}

fn check(source: &str, expected: &str) {
    assert_eq!(min(source), expected, "{source:?}");
}

fn min_compact(source: &str) -> String {
    minify_tcl_compact(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        false,
        CommandRegistry::build_default().facts(),
    )
    .0
}

fn min_compact_isolated(source: &str) -> String {
    minify_tcl_compact(
        source,
        DialectProfile::find("tcl8.6").unwrap(),
        true,
        CommandRegistry::build_default().facts(),
    )
    .0
}

fn min_dialect(source: &str, profile: &'static DialectProfile) -> String {
    minify_tcl(source, profile, CommandRegistry::build_default().facts())
}

fn aggressive_min(source: &str, profile: &'static DialectProfile) -> String {
    minify_tcl_aggressive(
        source,
        profile,
        false,
        CommandRegistry::build_default().facts(),
    )
    .source
}

/// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} maybe
/// {} if` makes `maybe` run `if`; `rename if maybe` moves it and leaves
/// `if` gone; a top-level `proc if …` takes the name over.
fn body_was_minified(source: &str) -> bool {
    !min(source).contains("# c")
}

const BODY_CALL: &str = " {$x} {\n    # c\n    puts a\n}\n";

fn lexical_default(source: &str, analysis: &AnalysisResult) -> Result<String, MinifyRefusal> {
    let result = minify_with_analysis(source, analysis, MinifyOptions::default());
    if let Some(refusal) = result.refusals.first() {
        Err(*refusal)
    } else {
        Ok(result.source)
    }
}

fn analysis_for_profile(
    source: &str,
    profile: &'static DialectProfile,
    registry: &CommandRegistry,
) -> AnalysisResult {
    let context = Arc::new(
        tcl_catalogue::context_for_dialect_profile(profile)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn analysis_with_input(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> AnalysisResult {
    Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.unit_profile().name)
}

fn lexical_profile() -> &'static DialectProfile {
    let mut profile = tcl_catalogue::profile_for_dialect("f5-irules").clone();
    profile.name = "explicit-lexical-authoring";
    profile.intern()
}

mod source_contract_tests;

mod original {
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
            let analysis = Analyser::new()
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
            let analysis = Analyser::new()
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
            assert!(!current.matches_original_source_image(
                &SourceImage::document(source),
                input.lexer_config(),
            ));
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
                    let input = tcl_model::input::ResolvedAnalysisInput::new(
                        profile, profile, context, config,
                    );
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
            let input =
                tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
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
                let result = minify_with_analysis(
                    quoted,
                    &analyse(quoted, dialect),
                    MinifyOptions::default(),
                );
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
}
mod tests {
    use super::*;
    #[test]
    fn a_non_bare_braced_name_keeps_its_braces() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for release in ["tcl9.0", "tcl8.6"] {
            let out = minify_tcl(
                "set {a b} 1\nputs ${a b}\n",
                tcl_registry::model::ingress::resolve_environment(release).analyser_profile(),
                registry.facts(),
            );
            assert!(
                out.contains("${a b}"),
                "a name with a space must stay braced on {release}: {out}"
            );
        }
        // A plain name still sheds them.
        let out = minify_tcl(
            "set plain 1\nputs ${plain}\n",
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry.facts(),
        );
        assert!(out.contains("$plain"), "{out}");
        assert!(!out.contains("${plain}"), "{out}");
    }
    #[test]
    fn abbreviates_ensemble_subcommand_in_irules() {
        crate::install_surfaces();
        assert_eq!(
            min_dialect("string length $x\n", tcl_dialect::DialectProfile::irules()),
            "string le $x"
        );
        // `info e` would also prefix `info errorstack` (Tcl 8.6+) — reading
        // the abbreviation from `info`'s own registry table (rather than a
        // hand-kept copy that only knew of `exists`) surfaces that and picks
        // the shortest spelling actually safe against the whole table:
        // `ex`, not the old table's `e`.
        assert_eq!(
            min_dialect("info exists $x\n", tcl_dialect::DialectProfile::irules()),
            "info ex $x"
        );
    }
    #[test]
    fn aggressive_aliases_avoid_live_variable_names() {
        crate::install_surfaces();
        // The alias generator must not claim a name the
        // script reads through a name-taking command (`[set a]` has no
        // `$a` spelling anywhere).  tclsh 9.0.4: with `a` pre-set to
        // SENTINEL, an alias preamble `set a mylongcmd` changes what
        // `[set a]` returns.
        let out = agg("mylongcmd x\nmylongcmd y\nmylongcmd z\nputs [set a]\n");
        assert!(
            !out.contains("set a mylongcmd"),
            "alias clobbered live variable `a`: {out}"
        );
        assert!(out.contains("puts [set a]"), "{out}");
    }
    #[test]
    fn aggressive_runs_optimise_compact_minify() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let src = "proc greet {name} {\n    set message \"hi $name\"\n    return $message\n}\n";
        let res = minify_tcl_aggressive(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry.facts(),
        );
        // With no applicable optimisations this equals the compact tier
        // (proc name preserved — public identity).
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            res.source,
            "proc greet {name} {set message \"hi $name\";return $message}"
        );
        assert_eq!(res.original_length, src.len());
        assert_eq!(res.minified_length(), res.source.len());
        assert!(res.savings_pct() > 0.0);
    }
    #[test]
    fn apply_lambda_body_minifies() {
        crate::install_surfaces();
        check(
            "apply {dir {\n    # a comment\n    puts    $dir\n}} /tmp\n",
            "apply {dir {puts $dir}} /tmp",
        );
    }
    #[test]
    fn apply_lambda_body_with_backslash_escape_decodes() {
        crate::install_surfaces();
        check(r"apply {{} puts\ hi}", "apply {{} {puts hi}}");
    }
    #[test]
    fn apply_lambda_multi_word_param_list_keeps_its_braces() {
        crate::install_surfaces();
        check(
            "apply {{x y} {\n    return [expr {$x + $y}]\n}} 1 2",
            "apply {{x y} {return [expr {$x+$y}]}} 1 2",
        );
    }
    #[test]
    fn bare_dollar_in_quoted_string_not_brace_wrapped() {
        crate::install_surfaces();
        // Minifying a lone `$` inside a double-quoted string
        // must keep it literal, not emit `{$}`.
        let out = min("puts \"cost: $\"\n");
        assert!(out.contains("\"cost: $\""), "{out:?}");
        assert!(!out.contains("{$}"), "bare $ was brace-wrapped: {out:?}");
    }
    #[test]
    fn collapses_commands_to_semicolons() {
        crate::install_surfaces();
        check("set x 1\nset y 2\n", "set x 1;set y 2");
    }
    #[test]
    fn collapses_intra_command_whitespace() {
        crate::install_surfaces();
        check("set    x     1\n", "set x 1");
    }
    #[test]
    fn compact_isolated_keeps_procs_when_reflection_present() {
        crate::install_surfaces();
        // `info procs` reflects proc names (registry
        // REFLECTS_COMMAND_NAMES), so even `isolated` must keep them.
        // tclsh 9.0.4: renaming only the definition+call leaves
        // `info procs longprocedure` returning an empty list — an
        // observable change.
        let out = min_compact_isolated(
            "proc longprocedure {} {return ok}\nputs [info procs longprocedure]\nputs [longprocedure]\n",
        );
        assert!(out.contains("proc longprocedure {}"), "{out}");
        assert!(out.contains("info procs longprocedure"), "{out}");
    }
    #[test]
    fn compact_keeps_locals_when_info_exists_present() {
        crate::install_surfaces();
        // `info exists NAME` reads a variable by bare name; renaming the
        // `set` site but not the introspection flips the result 1 → 0.
        let out = min_compact("proc f {} {\n    set myvar 1\n    return [info exists myvar]\n}\n");
        assert_eq!(out, "proc f {} {set myvar 1;return [info exists myvar]}");
    }
    #[test]
    fn compact_keeps_locals_when_info_locals_present() {
        crate::install_surfaces();
        // `info locals` reflects local variable names (registry
        // INTROSPECTS_BY_NAME), so the scope must not be renamed.
        // tclsh 9.0.4: the original prints `longvariable`; a compacted
        // `set a 1` would print `a`.
        let out = min_compact("proc f {} {\n    set longvariable 1\n    return [info locals]\n}\n");
        assert_eq!(out, "proc f {} {set longvariable 1;return [info locals]}");
    }
    #[test]
    fn compact_never_renames_array_members() {
        crate::install_surfaces();
        // Array member names are Tcl DATA, not private symbols: `array
        // get` / `array names` / traces / serialisation observe them, so
        // no tier may rename them.  tclsh 9.0.4: the original prints
        // `longmember 1`, so a compaction that renames the key prints `a 1`
        // instead.
        let out = min_compact(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
        // And even in isolated mode — observability does not depend on
        // the closed-world assertion.
        let out = min_compact_isolated(
            "proc f {} {\n    set arr(longmember) 1\n    return [array get arr]\n}\nputs [f]\n",
        );
        assert!(out.contains("arr(longmember)"), "{out}");
    }
    #[test]
    fn compact_never_splits_unset_from_its_variable() {
        crate::install_surfaces();
        // `unset myvar` names the variable as a bare argument the
        // analyser does not link as a reference, so `myvar` must be
        // left unrenamed everywhere (renaming only the `set` site
        // would unset a different variable).  Unrelated locals still
        // compact.
        let out = min_compact(
            "proc f {} {\n    set myvar 1\n    unset myvar\n    set other 2\n    return $other\n}\n",
        );
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            out,
            "proc f {} {set myvar 1;unset myvar;set other 2;return $other}"
        );
    }
    #[test]
    fn compact_non_isolated_keeps_global_vars() {
        crate::install_surfaces();
        assert_eq!(
            min_compact("set globalvar 1\nputs $globalvar\n"),
            "set globalvar 1;puts $globalvar"
        );
    }
    #[test]
    fn compact_renames_param_name_not_other_defaults() {
        crate::install_surfaces();
        // Renaming param `x` must touch only its NAME, not a
        // literal `x` sitting in another param's default value. Here `{y x}`
        // gives `y` the default string `x`; that `x` must survive the `x`→…
        // rename, otherwise the proc's default silently changes.
        let out =
            min_compact("proc f {{alpha 1} {beta alpha}} {\n    return [list $alpha $beta]\n}\n");
        // The name `alpha` is renamed; `beta`'s default literal `alpha` is
        // left intact (it is the string value `alpha`, not the parameter).
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert!(out.contains("{alpha 1}"), "alpha name kept: {out:?}");
        assert!(out.contains("{beta alpha}"), "beta default intact: {out:?}");
    }
    #[test]
    fn compact_renames_refs_inside_expr_and_command_subst() {
        crate::install_surfaces();
        // The `$value` ref lives inside `[expr {...}]`; it must be
        // renamed in lock-step with the param declaration (relies on
        // the analyser tracking expr/command-subst references).  Proc
        // names stay — public identities in the non-isolated tier.
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            min_compact(
                "proc helper {value} {\n    return [expr {$value * 2}]\n}\nproc main {} {\n    set result [helper 21]\n    puts $result\n}\n"
            ),
            "proc helper {value} {return [expr {$value*2}]};proc main {} {set result [helper 21];puts $result}",
        );
    }
    #[test]
    fn compact_symbol_map_has_no_array_member_section() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let (_, sym) = minify_tcl_compact(
            "proc f {} {\n    set config(database) 1\n    puts $config(database)\n}\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            false,
            registry.facts(),
        );
        assert!(!sym.format().contains("Array members"), "{}", sym.format());
    }
    #[test]
    fn compact_two_namespace_same_proc_name_is_deterministic_and_intact() {
        crate::install_surfaces();
        // Two namespaces define a `dup` proc.  `::a::dup` has a local
        // (`collidevar`) whose name equals `::b::dup`'s *parameter*.  Keying the
        // proc by simple name matched whichever `dup` came first in `HashMap`
        // order, so `rename_params_in_list` was handed the wrong declaration's
        // parameter region — renaming one proc's `$use` sites while leaving its
        // definition (or the colliding local) under the other proc's name.  The
        // corruption surfaced non-deterministically, so drive it many times and
        // require every run to produce the same intact output.
        let registry = CommandRegistry::build_default();
        let src = "namespace eval a {\n    proc dup {arg} { set collidevar [expr {$arg + 1}]; return $collidevar }\n}\nnamespace eval b {\n    proc dup {collidevar} { return $collidevar }\n}\n";
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name and keyword stays as written.
        let expected = "namespace eval a {proc dup {arg} {set collidevar [expr {$arg+1}];return $collidevar}};namespace eval b {proc dup {collidevar} {return $collidevar}}";
        for _ in 0..32 {
            let res = minify_tcl_aggressive(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                false,
                registry.facts(),
            );
            assert_eq!(res.source, expected, "collision corrupted the output");
        }
    }
    #[test]
    fn compact_upvar_blocks_all_scopes() {
        crate::install_surfaces();
        // `upvar` aliases a caller frame chosen at runtime (registry
        // ALIASES_CALLER_FRAME): any proc could be the caller, so no
        // scope may rename its locals while one exists.  tclsh 9.0.4:
        // renaming `callervar` in `use` breaks `get`'s upvar target.
        let out = min_compact(
            "proc get {} {\n    upvar 1 callervar m\n    return $m\n}\nproc use {} {\n    set callervar 5\n    return [get]\n}\n",
        );
        assert!(out.contains("set callervar 5"), "{out}");
    }
    #[test]
    fn compact_variable_reads_keep_original_braced_names_and_current_source() {
        crate::install_surfaces();
        let source =
            "proc helper {} {set longVariable VALUE; puts ${longVariable}; puts $longVariable}";
        // Naming passes are refused until a shared transactional rename
        // planner exists, so every name stays as written.
        assert_eq!(
            min_compact(source),
            "proc helper {} {set longVariable VALUE;puts ${longVariable};puts $longVariable}"
        );
    }
    #[test]
    fn compresses_expr_whitespace() {
        crate::install_surfaces();
        check("if {$a == 1} {\n    puts hi\n}\n", "if {$a==1} {puts hi}");
    }
    #[test]
    fn conservative_collision_candidates_keep_configured_reads_and_insertion_separate() {
        crate::install_surfaces();
        let source = "# $Ω $café ${braced name}\nfoo --long-argument;foo --long-argument\n";
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
        let registry = CommandRegistry::build_default();
        let analysis = analysis_for_profile(source, profile, &registry);
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        // Native Tcl keeps the non-ASCII suffix outside its bare reference.
        let unicode = source.find("$Ω").unwrap();
        assert!(
            tcl_lexer::scan_var_ref(source.as_bytes(), unicode, config)
                .unwrap()
                .is_none()
        );
        let mixed = source.find("$café").unwrap();
        assert_eq!(
            tcl_lexer::scan_var_ref(source.as_bytes(), mixed, config)
                .unwrap()
                .unwrap()
                .name,
            b"caf"
        );
        let result = minify_with_analysis(
            source,
            &analysis,
            MinifyOptions {
                tier: MinifyTier::Aggressive,
                isolated: true,
                abbreviations: true,
            },
        );
        assert!(
            result
                .refusals
                .contains(&MinifyRefusal::MissingAliasInsertionContract)
        );
        assert!(result.symbol_map.command_aliases.is_empty());
        assert!(result.symbol_map.argument_aliases.is_empty());
        assert_eq!(result.source, "foo --long-argument;foo --long-argument");
    }
    #[test]
    fn deeply_nested_if_survives_minify() {
        const DEPTH: usize = 2000;
        crate::install_surfaces();
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("set done 1\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        let _ = min(&src);
    }
    #[test]
    fn default_tier_never_introduces_variables() {
        crate::install_surfaces();
        // Template deduplication would emit a `set a {…}` preamble +
        // `[subst $a]` — a real variable write that clobbers any live `a`
        // (tclsh 9.0.4: `puts [set a]` then stops printing the pre-existing
        // value), fires traces, and changes `info vars`.  The default tier
        // must stay frame-transparent: no `set`, no `subst`, strings
        // verbatim.
        check(
            "puts \"value is $longvariablename here\"\nputs \"value is $longvariablename here\"\nputs [set a]\n",
            "puts \"value is $longvariablename here\";puts \"value is $longvariablename here\";puts [set a]",
        );
    }
    #[test]
    fn empty_source_minifies_to_empty() {
        crate::install_surfaces();
        check("\n\n# only a comment\n", "");
    }
    #[test]
    fn expr_comparison_inversion() {
        crate::install_surfaces();
        check("if {!($a == $b)} {puts x}\n", "if {$a!=$b} {puts x}");
        check("if {!($a != $b)} {puts x}\n", "if {$a==$b} {puts x}");
    }
    #[test]
    fn expr_de_morgan_forward() {
        crate::install_surfaces();
        check("if {!($a && $b)} {puts x}\n", "if {!$a||!$b} {puts x}");
    }
    #[test]
    fn expr_de_morgan_reverse() {
        crate::install_surfaces();
        check("if {!$a || !$b} {puts x}\n", "if {!$a||!$b} {puts x}");
    }
    #[test]
    fn expr_double_negation_not_folded() {
        crate::install_surfaces();
        // `!!x → x` is unsound outside a top-level boolean condition (it drops
        // the 0/1 coercion), and the minifier can't tell the context apart, so
        // `!!$x` is left intact rather than risk changing a value-context result.
        check("if {!!$x} {puts x}\n", "if {!!$x} {puts x}");
    }
    #[test]
    fn expr_no_change_when_already_minimal() {
        crate::install_surfaces();
        check("if {$a < $b} {puts x}\n", "if {$a<$b} {puts x}");
    }
    #[test]
    fn expr_ordered_comparison_inversion_is_declined() {
        crate::install_surfaces();
        check("if {!($a < $b)} {puts x}\n", "if {!($a<$b)} {puts x}");
        check("if {!($a <= $b)} {puts x}\n", "if {!($a<=$b)} {puts x}");
        check("if {!($a > $b)} {puts x}\n", "if {!($a>$b)} {puts x}");
        check("if {!($a >= $b)} {puts x}\n", "if {!($a>=$b)} {puts x}");
    }
    #[test]
    fn expr_redundant_parentheses_are_dropped() {
        crate::install_surfaces();
        check(
            "if {($a * $b) + (($c))} {puts x}\n",
            "if {$a*$b+$c} {puts x}",
        );
        check("if {$a - ($b - $c)} {puts x}\n", "if {$a-($b-$c)} {puts x}");
    }
    #[test]
    fn expr_shrink_nested_in_command_subst() {
        crate::install_surfaces();
        check(
            "set y [expr {!($a==1 && $b==2)}]\n",
            "set y [expr {$a!=1||$b!=2}]",
        );
    }
    #[test]
    fn expr_string_and_membership_inversion_still_applies() {
        crate::install_surfaces();
        // 13:17 whitespace decision; pinned C/Jim wordop controls. The
        // inversion expectations remain independent and unchanged.
        check("if {!($a eq \"x\")} {puts x}\n", "if {$a ne\"x\"} {puts x}");
        check("if {!($a ne \"x\")} {puts x}\n", "if {$a eq\"x\"} {puts x}");
        check("if {!($a in $b)} {puts x}\n", "if {$a ni$b} {puts x}");
        check("if {!($a ni $b)} {puts x}\n", "if {$a in$b} {puts x}");
    }

    #[test]
    fn expression_minification_preserves_original_array_index_name_data() {
        crate::install_surfaces();
        for label in ["tcl8.6", "tcl9.1"] {
            let profile =
                tcl_registry::model::ingress::resolve_environment(label).analyser_profile();
            for reference in ["$arr(a + b)", "$arr($key + 1)", "${$literal}", "${}"] {
                let source = format!("expr {{{reference} + 1}}");
                let output = min_dialect(&source, profile);
                assert!(output.contains(reference), "{label}: {output}");
            }
        }
    }
    #[test]
    fn guarded_body_keeps_collision_candidates_but_not_absence_authority() {
        crate::install_surfaces();
        let body = format!(
            "# $retained_candidate {}\nmystery {{set a 1}}\n",
            "x".repeat(270_000)
        );
        let command = "repeatedlyLongCommandName";
        let source = format!("proc p {{}} {{{body}}}\n{command} x;{command} x;{command} x\n");
        let result = aggressive_min(&source, DialectProfile::find("tcl8.6").unwrap());
        assert!(result.contains(command));
    }
    #[test]
    fn keeps_braces_before_namespace_separator() {
        crate::install_surfaces();
        // `${x}::y` unbraced reads variable `x::y`, not `$x` + literal `::y`.
        let out = min("set x 1\nputs \"${x}::y\"\n");
        assert!(
            out.contains("${x}::y"),
            "`::` after ${{x}} must keep braces:\n{out}"
        );
    }
    #[test]
    fn keeps_braces_before_paren_in_quoted_word() {
        crate::install_surfaces();
        // `"${x}(k)"` must not become `"$x(k)"` (array element).
        let out = min("set x 1\nputs \"${x}(k)\"\n");
        assert!(
            out.contains("${x}(k)"),
            "`(` after ${{x}} must keep braces (array-element hazard):\n{out}"
        );
    }
    #[test]
    fn keeps_braces_when_next_token_extends_bare_word() {
        crate::install_surfaces();
        // A bare word `${a}jumps` must keep its braces — dropping
        // them yields `$ajumps`, reading a different variable.
        let out = min("set a 1\nputs ${a}jumps\n");
        assert!(
            out.contains("${a}jumps"),
            "bare-word ${{a}}jumps was unbraced unsafely:\n{out}"
        );
        assert!(
            !out.contains("$ajumps"),
            "unsafe unbrace produced $ajumps:\n{out}"
        );
    }
    #[test]
    fn keeps_quotes_when_needed() {
        crate::install_surfaces();
        check("puts \"hello world\"\n", "puts \"hello world\"");
    }
    #[test]
    fn keeps_tip461_word_operator_spacing() {
        crate::install_surfaces();
        check(
            "if {$a lt $b} {\n    puts hi\n}\n",
            "if {$a lt $b} {puts hi}",
        );
    }
    #[test]
    fn keeps_word_operator_spacing() {
        crate::install_surfaces();
        // User decision 2026-10-22T13:17Z: remove every safe gap. Pinned
        // C8.4-9.1/Jim controls (wordop-manual-oracle-20261022.json) prove
        // the space before eq is required here while eq->$b is removable.
        check(
            "if {$a eq $b} {\n    puts hi\n}\n",
            "if {$a eq$b} {puts hi}",
        );
    }
    #[test]
    fn keyword_abbreviation_follows_an_aliased_head() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let aliased = minify_tcl_aggressive(
            "interp alias {} str {} string\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            registry.facts(),
        );
        assert!(
            aliased.source.contains("str tou "),
            "an alias of `string` must abbreviate against `string`'s subcommand \
                 table; got {:?}",
            aliased.source
        );
        // Guard: an unbound `str` has no subcommand table, so `toupper` is
        // ordinary data and must survive untouched.
        let unbound = minify_tcl_aggressive(
            "set y 1\nstr toupper $::env(HOME)\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            true,
            registry.facts(),
        );
        assert!(
            unbound.source.contains("str toupper"),
            "{:?}",
            unbound.source
        );
    }
    #[test]
    fn minifies_switch_case_bodies() {
        crate::install_surfaces();
        check(
            "switch $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a {puts 1} b {puts 2}}",
        );
    }
    #[test]
    fn minify_abstains_for_a_builtin_shadowed_by_a_user_proc() {
        crate::install_surfaces();
        assert!(
            !body_was_minified(&format!("proc if {{c b}} {{return 1}}\nif{BODY_CALL}")),
            "a user `proc if` takes the name over; its braced word is opaque data"
        );
        // Guard: the unshadowed built-in still descends.
        assert!(body_was_minified(&format!("set y 1\nif{BODY_CALL}")));
    }
    #[test]
    fn minify_abstains_for_a_dynamic_binding() {
        crate::install_surfaces();
        assert!(
            !body_was_minified(&format!("rename $old maybe\nmaybe{BODY_CALL}")),
            "a dynamic rename must not give `maybe` a body grammar"
        );
        assert!(
            body_was_minified(&format!("rename $old maybe\nif{BODY_CALL}")),
            "a dynamic rename must not take `if`'s body grammar away either"
        );
    }
    #[test]
    fn minify_follows_a_renamed_body_command() {
        crate::install_surfaces();
        assert!(body_was_minified(&format!(
            "rename if maybe\nmaybe{BODY_CALL}"
        )));
        assert!(
            !body_was_minified(&format!("rename if maybe\nif{BODY_CALL}")),
            "a renamed-away `if` must not keep the built-in's body grammar"
        );
    }
    #[test]
    fn minify_follows_an_aliased_body_command() {
        crate::install_surfaces();
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\nmaybe{BODY_CALL}"
        )));
        // The `::`-qualified spelling of the alias classifies alike.
        assert!(body_was_minified(&format!(
            "interp alias {{}} maybe {{}} if\n::maybe{BODY_CALL}"
        )));
        // Guard: an unbound `maybe` has no body argument to descend into.
        assert!(!body_was_minified(&format!("set y 1\nmaybe{BODY_CALL}")));
    }
    #[test]
    fn moderately_nested_if_still_minifies() {
        crate::install_surfaces();
        let out = min("if {1} {\nif {2} {\nset x 1\n}\n}\n");
        assert!(out.contains("set x 1"), "{out:?}");
    }
    #[test]
    fn nested_body_recursion() {
        crate::install_surfaces();
        check(
            "proc f {} {\n    if {$x} {\n        set y 1\n    }\n}\n",
            "proc f {} {if {$x} {set y 1}}",
        );
    }
    #[test]
    fn no_subcommand_abbreviation_in_plain_tcl() {
        crate::install_surfaces();
        assert_eq!(
            min_dialect(
                "string length $x\n",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            "string length $x"
        );
    }
    #[test]
    fn quote_stripping_follows_the_documents_dialect() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let src = "puts \"${a{b}c}\"\n";
        let nine = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry.facts(),
        );
        let eight = minify_tcl(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            registry.facts(),
        );
        assert!(
            !nine.contains('"'),
            "9.x reads one reference, so the quotes may go: {nine}"
        );
        assert!(
            eight.contains('"'),
            "8.x leaves a bare `c}}`, so the quotes must stay: {eight}"
        );
    }

    #[test]
    fn recurses_into_command_substitution() {
        crate::install_surfaces();
        check("set y [ expr {1 + 2} ]\n", "set y [expr {1+2}]");
    }
    #[test]
    fn recurses_into_proc_body() {
        crate::install_surfaces();
        check(
            "proc f {} {\n    # c\n    set x 1\n}\n",
            "proc f {} {set x 1}",
        );
    }

    #[test]
    fn renamed_switch_lookalike_user_command_untouched() {
        crate::install_surfaces();
        // A same-named USER command in a namespace (`::my::switch`) is not
        // the registry `switch`; its braced arg is not a case list.  The
        // registry lookup is by resolved head, so the qualified spelling
        // does not match and the argument body is left as an opaque word.
        let out = min("my::switch x {\n    # {puts matched}\n}\n");
        assert!(out.contains("# {puts matched}"), "{out}");
    }

    #[test]
    fn still_unbraces_when_safe() {
        crate::install_surfaces();
        // A following non-extending char (`.`) is safe to unbrace.
        let out = min("set a 1\nputs ${a}.txt\n");
        assert!(
            out.contains("$a.txt"),
            "safe unbrace did not happen:\n{out}"
        );
    }

    #[test]
    fn strips_comments() {
        crate::install_surfaces();
        check("# a comment\nputs hi\n", "puts hi");
    }
    #[test]
    fn strips_redundant_quotes() {
        crate::install_surfaces();
        check("puts \"hello\"\n", "puts hello");
    }
    #[test]
    fn switch_backslash_escaped_pattern_survives_verbatim() {
        crate::install_surfaces();
        // A bare element with backslash escapes (`a\ b` — one pattern
        // word containing a space) must be re-emitted exactly as
        // written, not decoded or re-quoted.
        check(
            "switch $x {\n    a\\ b {puts one}\n    default {puts two}\n}\n",
            "switch $x {a\\ b {puts one} default {puts two}}",
        );
    }
    #[test]
    fn switch_braced_and_quoted_multiword_patterns_keep_delimiters() {
        crate::install_surfaces();
        // A braced `{a b}` / quoted `"c d"` pattern must keep its
        // delimiters so the case list stays balanced and re-parses as one word
        // per pattern.  Dropping the quotes turned `"c d"` into two bare words.
        check(
            "switch $x {\n  {a b} { puts one }\n  \"c d\" { puts two }\n  default { puts def }\n}\n",
            "switch $x {{a b} {puts one} \"c d\" {puts two} default {puts def}}",
        );
    }
    #[test]
    fn switch_dynamic_case_list_not_treated_as_case_list() {
        crate::install_surfaces();
        // A non-braced final arg (`$cases`) is not the braced clause-list
        // form; nothing to recurse into.
        check("switch $x $cases\n", "switch $x $cases");
    }
    #[test]
    fn switch_fallthrough_preserved() {
        crate::install_surfaces();
        check(
            "switch $x {\n    a -\n    b {\n        puts 2\n    }\n}\n",
            "switch $x {a - b {puts 2}}",
        );
    }
    #[test]
    fn switch_hash_pattern_is_not_a_comment() {
        crate::install_surfaces();
        // A braced case list is a Tcl LIST, so `#` is an ordinary pattern
        // there, never a comment.  tclsh 9.0.4: `switch # { # {puts matched}
        // default {puts default} }` prints `matched`, so a minifier that
        // drops the `#` arm changes the output to `default`.
        check(
            "switch # {\n    # {puts matched}\n    default {puts default}\n}\n",
            "switch # {# {puts matched} default {puts default}}",
        );
    }
    #[test]
    fn switch_hash_prefixed_pattern_and_semicolon_pattern_survive() {
        crate::install_surfaces();
        // `#foo` and `;` are ordinary list elements too.
        check(
            "switch $x {\n    #foo {puts a}\n    {;} {puts b}\n    default {puts c}\n}\n",
            "switch $x {#foo {puts a} {;} {puts b} default {puts c}}",
        );
    }
    #[test]
    fn switch_odd_length_case_list_preserved_verbatim() {
        crate::install_surfaces();
        // An odd-length list is a runtime error ("extra switch pattern
        // with no body") whose message quotes the original text — the
        // minifier must not restructure it.
        check(
            "switch $x {\n    a {puts 1}\n    b\n}\n",
            "switch $x {\n    a {puts 1}\n    b\n}",
        );
    }
    mod abbreviations {
        use super::*;
        #[test]
        fn a_boolean_value_definition_keeps_its_bytes() {
            crate::install_surfaces();
            // `set flag true` is a value-definition site: `$flag` may later meet
            // `eq "true"`, so `t` and `true` are not interchangeable.
            let out = aggressive("set flag true\nputs $flag\n");
            assert!(out.contains("true"), "{out}");
        }
        #[test]
        fn a_keyword_with_no_shorter_unique_spelling_is_left_alone() {
            crate::install_surfaces();
            // `trim` is a proper prefix of `trimleft`/`trimright`, so it can only
            // be written in full.
            let out = aggressive("puts [string trim $x]\n");
            assert!(out.contains("string trim"), "{out}");
        }
        #[test]
        fn a_prefix_a_later_release_makes_ambiguous_is_not_emitted_for_an_older_target() {
            crate::install_surfaces();
            // `string compare` is `co` in 8.5 but `string cat` (8.6.2) collides
            // at `c`; the emitter checks every later core-Tcl table, so whatever
            // it emits must still resolve to `compare` under 9.0.
            let registry = tcl_registry::model::ingress::static_context_for("tcl8.5").commands();
            let out = minify_tcl_aggressive(
                "puts [string compare $a $b]\n",
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
                false,
                registry.facts(),
            )
            .source;
            let emitted = out.split_whitespace().find(|w| "compare".starts_with(*w));
            if let Some(word) = emitted {
                let t90 = tcl_registry::model::ingress::static_context_for("tcl9.0")
                    .commands()
                    .get("string")
                    .expect("string in 9.0")
                    .subcommand_table(None, None, None);
                assert_eq!(
                    t90.resolve(word).unique(),
                    Some("compare"),
                    "emitted {word:?} is not `compare` under Tcl 9.0: {out}"
                );
            }
        }
        #[test]
        fn command_names_are_never_abbreviated() {
            crate::install_surfaces();
            // Tcl does not prefix-match command names.
            let out = aggressive("puts hello\n");
            assert!(out.contains("puts"), "{out}");
            assert!(!out.contains("put "), "{out}");
        }
        #[test]
        fn dynamic_and_expanded_words_are_never_abbreviated() {
            crate::install_surfaces();
            for src in ["puts [string $sub $x]\n", "puts [string {*}$words $x]\n"] {
                let out = aggressive(src);
                assert!(!out.contains("string le"), "{src} -> {out}");
            }
        }
        #[test]
        fn option_words_shorten_too() {
            crate::install_surfaces();
            let out = aggressive("puts [string equal -nocase $a $b]\n");
            assert!(out.contains("-n "), "{out}");
            assert!(!out.contains("-nocase"), "{out}");
        }
        #[test]
        fn subcommand_words_shorten_to_their_minimal_unique_prefix() {
            crate::install_surfaces();
            let out = aggressive("puts [string length $x]\n");
            assert!(out.contains("string le "), "{out}");
            assert!(!out.contains("string length"), "{out}");
        }
        #[test]
        fn the_emitter_can_be_turned_off() {
            crate::install_surfaces();
            let out = aggressive_no_abbrev("puts [string length $x]\n");
            assert!(out.contains("string length"), "{out}");
        }
    }
}

mod authored_compact_candidate_tests;
mod original_alias_phase_tests;
#[path = "minify/variable_spelling.rs"]
mod variable_spelling;
