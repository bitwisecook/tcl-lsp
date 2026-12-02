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

mod editor_actions;

mod docstrings {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_lsp_core::code_actions::{CodeAction, code_actions_in_program};
    use tcl_lsp_core::definition::LspRange;
    use tcl_lsp_core::diagnostic_policy::Report;

    fn actions(
        source: &str,
        analysis: &AnalysisResult,
        line: u32,
        style: tcl_lsp_core::formatting::DocstringStyle,
    ) -> Vec<CodeAction> {
        code_actions_in_program(
            source,
            LspRange {
                start_line: line,
                start_character: 0,
                end_line: line,
                end_character: 0,
            },
            Some(analysis),
            &Report::default(),
            None,
            style,
        )
        .into_iter()
        .filter(|action| action.title.starts_with("Generate docstring for "))
        .collect()
    }

    #[test]
    // Implementation contract: naming.core.original-docstring-declaration-actions
    // docs/design/analysis/name-resolution-proofs/original-docstring-declaration-actions.md
    fn original_docstrings_keep_opaque_redefinitions_without_reporting_maps() {
        crate::install_surfaces();
        let source = "proc p\\uD800 {first} {return $first}\nproc p\\uD801 {second} {return $second}\nproc p\\uD800 {third} {return $third}\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        for (line, formal) in [(0, "first"), (1, "second"), (2, "third")] {
            let found = actions(
                source,
                &analysis,
                line,
                tcl_lsp_core::formatting::DocstringStyle::Preceding,
            );
            assert_eq!(found.len(), 1);
            assert!(found[0].edits[0].new_text.contains(formal));
            assert_eq!(found[0].edits[0].range.start_line, line);
        }
        assert_eq!(
            actions(
                &format!("# displaced\n{source}"),
                &analysis,
                1,
                tcl_lsp_core::formatting::DocstringStyle::Preceding
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        analysis.body_lexer_config = None;
        assert_eq!(
            actions(
                source,
                &analysis,
                0,
                tcl_lsp_core::formatting::DocstringStyle::Preceding
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    // Implementation contract: naming.core.original-docstring-declaration-actions
    // docs/design/analysis/name-resolution-proofs/original-docstring-declaration-actions.md
    fn original_body_docstring_requires_its_braced_word_and_rejects_computed_body() {
        crate::install_surfaces();
        let source = "proc p {value} {return $value}\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let found = actions(
            source,
            &analysis,
            0,
            tcl_lsp_core::formatting::DocstringStyle::Body,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].edits[0].range.start_line, 0);
        assert_eq!(found[0].edits[0].range.start_character, 16);
        assert_eq!(found[0].edits[0].range.end_line, 0);
        assert_eq!(found[0].edits[0].range.end_character, 16);
        assert!(found[0].edits[0].new_text.contains("value"));
        let computed = "set script {return value}\nproc computed {} $script\n";
        let analysis = Analyser::new().analyse(computed, "tcl8.6");
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_lsp_core::formatting::DocstringStyle::Preceding
            )
            .len(),
            1
        );
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_lsp_core::formatting::DocstringStyle::Body
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_lsp_core::formatting::DocstringStyle::None
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

mod expression_actions {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_lsp_core::code_actions::{CodeAction, code_actions};
    use tcl_lsp_core::definition::LspRange;
    use tcl_lsp_core::diagnostic_policy::Report;

    fn actions(source: &str, analysis: &AnalysisResult) -> Vec<CodeAction> {
        selected_actions(source, analysis, "!(1 && 0)")
    }

    fn selected_actions(
        source: &str,
        analysis: &AnalysisResult,
        selected: &str,
    ) -> Vec<CodeAction> {
        let start = u32::try_from(source.find(selected).unwrap()).unwrap();
        code_actions(
            source,
            LspRange {
                start_line: 0,
                start_character: start,
                end_line: 0,
                end_character: start + u32::try_from(selected.len()).unwrap(),
            },
            Some(analysis),
            &Report::default(),
        )
        .into_iter()
        .filter(|action| {
            matches!(
                action.title.as_str(),
                "Apply De Morgan's law" | "Invert comparison"
            )
        })
        .collect()
    }

    #[test]
    fn literal_native_operator_actions_require_a_whole_normal_unobserved_operand() {
        crate::install_surfaces();
        for (source, selected, replacement) in [
            ("if {!(1 && 0)} {}", "!(1 && 0)", "!1 || !0"),
            ("expr {!1 || !0}", "!1 || !0", "!(1 && 0)"),
            ("expr {1 == 0}", "1 == 0", "1 != 0"),
            ("expr {$a == $b}", "$a == $b", "$a != $b"),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let proposed = selected_actions(source, &analysis, selected);
            assert_eq!(proposed.len(), 1, "{source}");
            assert!(proposed[0].disabled.is_none(), "{source}");
            assert_eq!(proposed[0].edits[0].new_text, replacement, "{source}");
        }
        for (source, selected) in [
            ("if {1 == 1} {} elseif {[incr x]} {}", "1 == 1"),
            ("expr {$a < $b}", "$a < $b"),
            ("expr {1 < 2}", "1 < 2"),
            ("if {!(1 && 0)} {info frame -1}", "!(1 && 0)"),
            ("expr {1 && (2 == 3)}", "2 == 3"),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let proposed = selected_actions(source, &analysis, selected);
            assert_eq!(proposed.len(), 1, "{source}");
            assert!(proposed[0].edits.is_empty(), "{source}");
            assert!(proposed[0].disabled.is_some(), "{source}");
        }
    }

    #[test]
    // Implementation contract: naming.core.original-expression-source-selection
    // docs/design/analysis/name-resolution-proofs/original-expression-source-selection.md
    fn original_expression_actions_separate_position_from_rewrite_equivalence() {
        crate::install_surfaces();
        let source = "expr {!(1 && 0)}";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let proposed = actions(source, &analysis);
        assert_eq!(proposed.len(), 1);
        assert_eq!(proposed[0].edits.len(), 1);
        assert_eq!(proposed[0].edits[0].new_text, "!1 || !0");
        assert!(proposed[0].disabled.is_none());
        let body = "if {!(1 && 0)} {puts yes}";
        let proposed = actions(body, &Analyser::new().analyse(body, "tcl8.6"));
        assert_eq!(
            proposed[0].edits.len(),
            1,
            "a reflection-free body: {proposed:?}"
        );
        for unavailable in [
            "expr {!(1 && 0)}; info frame 0",
            "if {!(1 && 0)} {info frame -1}",
            "if {!(1 && 0)} {puts [info frame 0]}",
        ] {
            let analysis = Analyser::new().analyse(unavailable, "tcl8.6");
            let proposed = actions(unavailable, &analysis);
            assert_eq!(proposed.len(), 1, "{unavailable}");
            assert!(proposed[0].edits.is_empty(), "{unavailable}");
            assert!(
                proposed[0]
                    .disabled
                    .as_ref()
                    .unwrap()
                    .starts_with("missing-expression-operator-rewrite-permission:")
            );
        }
        analysis.command_invocations.clear();
        assert_eq!(actions(source, &analysis).len(), 1);
        assert_eq!(
            actions(&format!("#{source}"), &analysis),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        for source in [
            "set data {!(1 && 0)}",
            "# expr {!(1 && 0)}",
            "proc expr args {}; expr {!(1 && 0)}",
            "trace add execution expr enter callback; expr {!(1 && 0)}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            assert!(actions(source, &analysis).is_empty(), "{source}");
        }
    }
}

mod retained_refactor_context {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::code_actions::code_actions;
    use tcl_lsp_core::definition::LspRange;
    use tcl_lsp_core::diagnostic_policy::Report;

    #[test]
    fn original_refactor_actions_keep_document_registry_and_full_source() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-document-context
        // docs/design/analysis/name-resolution-proofs/refactor-original-document-context.md
        let source = "if {$host eq \"a.com\"} {pool web_pool} elseif {$host eq \"b.com\"} {pool web_pool} elseif {$host eq \"c.com\"} {pool web_pool}";
        let range = LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 0,
        };
        let mut plain = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            !code_actions(source, range, Some(&plain), &Report::default())
                .iter()
                .any(|action| action.data_group_definition.is_some())
        );
        plain.dialect = "f5-irules".to_owned();
        assert!(
            !code_actions(source, range, Some(&plain), &Report::default())
                .iter()
                .any(|action| action.data_group_definition.is_some())
        );
        let mut vendor = Analyser::new().analyse(source, "f5-irules");
        let actions = code_actions(source, range, Some(&vendor), &Report::default());
        assert!(
            actions
                .iter()
                .any(|action| action.data_group_definition.is_some()),
            "{actions:?}"
        );
        vendor.dialect = "tcl8.6".to_owned();
        assert!(
            code_actions(source, range, Some(&vendor), &Report::default())
                .iter()
                .any(|action| action.data_group_definition.is_some())
        );
        let displaced = format!("#{source}");
        assert_eq!(
            code_actions(&displaced, range, Some(&vendor), &Report::default()),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        vendor.body_lexer_config = None;
        assert_eq!(
            code_actions(source, range, Some(&vendor), &Report::default()),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

mod package_authoring_source {
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::{Analyser, ResolvedAnalysisInput};
    use tcl_lsp_core::code_actions::package_require_source;

    fn analysis(source: &str) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::projected_from_point(
            "package-authoring-logical",
            &[],
            "Explicit package authoring",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        )
        .intern();
        let registry = tcl_registry::CommandRegistry::build_default();
        let context = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .with_command_store(std::sync::Arc::new(registry)),
        );
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        Analyser::new()
            .with_resolved_input(ResolvedAnalysisInput::new(
                profile, profile, context, config,
            ))
            .analyse(source, profile.name)
    }

    #[test]
    fn authored_package_metacharacters_remain_one_inert_complete_word() {
        crate::install_surfaces();
        let source = "puts done\n";
        let current = analysis(source);
        for package in ["a b", "a; puts injected", "$name[command]", "a\\b"] {
            let result = package_require_source(source, &current, package)
                .expect("configured ASCII package authoring");
            assert!(!result.already_required);
            let config = current.body_lexer_config.unwrap();
            let plan = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::document(&result.source),
                tcl_lexer::Span::new(0, u32::try_from(result.source.len()).unwrap()),
                config,
            )
            .unwrap();
            assert!(plan.fatal_tail.is_none());
            assert_eq!(plan.commands.len(), 2);
            assert_eq!(plan.commands[0].words.len(), 3);
            assert_eq!(
                tcl_syntax::word_rules::original_static_word_unicode_value(
                    &plan.commands[0].words[2]
                )
                .unwrap(),
                package.as_bytes()
            );
            assert!(result.source.ends_with(source));
        }
    }

    #[test]
    fn authored_package_insertion_preserves_unicode_prologue_and_quoted_requirement() {
        crate::install_surfaces();
        let source = "#! interpreter 😀\npackage require {old name}\nputs café\n";
        let current = analysis(source);
        let result = package_require_source(source, &current, "new name").unwrap();
        assert_eq!(
            result.source,
            "#! interpreter 😀\npackage require {old name}\npackage require {new name}\nputs café\n"
        );
        let duplicate = package_require_source(source, &current, "old name").unwrap();
        assert!(duplicate.already_required);
        assert_eq!(duplicate.source, source);
    }

    #[test]
    fn package_authoring_withdraws_stale_source_full_config_and_foreign_input() {
        crate::install_surfaces();
        let source = "puts done\n";
        let current = analysis(source);
        assert!(package_require_source(source, &current, "owned").is_some());
        assert!(package_require_source("puts changed\n", &current, "owned").is_none());
        let mut changed = current.clone();
        changed.body_lexer_config.as_mut().unwrap().strict_quoting =
            !changed.body_lexer_config.unwrap().strict_quoting;
        assert!(package_require_source(source, &changed, "owned").is_none());
        let mut foreign = current.clone();
        let input = foreign.resolved_input.as_ref().unwrap();
        foreign.resolved_input = Some(ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
            input.lexer_config(),
        ));
        assert!(package_require_source(source, &foreign, "owned").is_none());
        assert!(package_require_source(source, &foreign, "café").is_none());
        let mut missing = current;
        missing.resolved_input = None;
        assert!(package_require_source(source, &missing, "owned").is_none());
    }

    #[test]
    fn package_authoring_distinguishes_unicode_values_and_unknown_coverage() {
        crate::install_surfaces();
        let source = "puts done\n";
        let unicode = package_require_source(source, &analysis(source), "café").unwrap();
        assert_eq!(unicode.source, "package require café\nputs done\n");
        let foreign = "package require {café différent}\nputs done\n";
        let inserted = package_require_source(foreign, &analysis(foreign), "café").unwrap();
        assert!(!inserted.already_required);
        assert_eq!(
            inserted.source,
            "package require {café différent}\npackage require café\nputs done\n"
        );
        let duplicate =
            package_require_source(&inserted.source, &analysis(&inserted.source), "café").unwrap();
        assert!(duplicate.already_required);
        assert_eq!(duplicate.source, inserted.source);
        let dynamic = "package require $selected\n";
        assert!(package_require_source(dynamic, &analysis(dynamic), "owned").is_none());
    }
}

mod diagnostic_currency {
    use std::collections::{HashMap, HashSet};
    use tcl_compiler::analyser::{Analyser, ResolvedAnalysisInput};
    use tcl_compiler::analyser::{AnalysisResult, Diagnostic};
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_compiler::compiler_checks::run_all_checks;
    use tcl_lexer::LexerConfig;
    use tcl_lexer::{SourceImage, Span};
    use tcl_lsp_core::code_actions::DiagnosticEditSource;
    use tcl_lsp_core::code_actions::{ActionKind, check_diagnostic_actions, code_actions};
    use tcl_lsp_core::definition::LspRange;
    use tcl_registry::CommandRegistry;

    fn analysis(source: &str, registry: &CommandRegistry, config: LexerConfig) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let context = tcl_lsp_core::context_for_dialect_profile(profile)
            .with_command_store(registry.snapshot().shared_registry());
        Analyser::new()
            .with_resolved_input(ResolvedAnalysisInput::new(
                profile,
                profile,
                std::sync::Arc::new(context),
                config,
            ))
            .analyse(source, profile.name)
    }
    fn report_of(rows: &[Diagnostic]) -> tcl_lsp_core::diagnostic_policy::Report {
        tcl_lsp_core::diagnostic_policy::apply(
            rows.iter()
                .cloned()
                .map(tcl_lsp_core::diagnostic_policy::Finding::from)
                .collect(),
            &tcl_lsp_core::diagnostic_policy::Policy::unrestricted(),
        )
    }
    fn all() -> LspRange {
        LspRange {
            start_line: 0,
            start_character: 0,
            end_line: u32::MAX,
            end_character: u32::MAX,
        }
    }

    #[test]
    fn optimiser_groups_keep_producer_settings_and_refuse_foreign_settings() {
        crate::install_surfaces();
        let source = "set x [expr {1 + 2}]\n";
        let current = Analyser::new().analyse(source, "tcl8.6");
        let input = current.resolved_input.as_ref().unwrap();
        let registry = input.borrowed_context_registry().commands();
        let unit = current
            .original_optimiser_source_unit(source, registry, None)
            .unwrap()
            .with_interprocedural(registry, Some(input.unit_profile()));
        let rewrite =
            tcl_compiler::optimiser::optimise_unit(&unit, registry, Some(input.unit_profile()))
                .into_iter()
                .find(|row| row.code == tcl_core_types::DiagCode::O101)
                .expect("actual constant-fold worker result");
        assert_eq!(rewrite.replacement, "set x 3");
        let issuer = rewrite
            .original_rewrite_batch()
            .expect("final worker group");
        assert!(issuer.matches_source_realm(current.retained_command_realm().unwrap()));
        assert!(current.matches_optimiser_source_origin(issuer.source_origin()));
        let finding = tcl_lsp_core::diagnostic_policy::Finding::from(rewrite);
        let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
        assert!(guard.matches_optimiser_rewrite_group(&[&finding]));

        let foreign = Analyser::new()
            .with_extra_commands(HashSet::from(["extra_foreign_command".to_owned()]))
            .with_resolved_input(input.clone())
            .analyse(source, "tcl8.6");
        assert_eq!(foreign.resolved_input.as_ref(), Some(input));
        assert!(
            foreign.matches_original_source_image(
                &SourceImage::document(source),
                input.lexer_config()
            )
        );
        let foreign_guard = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
        assert!(!foreign_guard.matches_optimiser_rewrite_group(&[&finding]));
        let stale_source = "set x [expr {4 + 5}]\n";
        assert!(DiagnosticEditSource::for_analysis(stale_source, &current).is_none());
        let changed = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(stale_source, "tcl8.6");
        let changed_guard = DiagnosticEditSource::for_analysis(stale_source, &changed).unwrap();
        assert!(!changed_guard.matches_optimiser_rewrite_group(&[&finding]));
    }

    #[test]
    fn original_diagnostic_actions_require_current_whole_source_and_owned_fixes() {
        crate::install_surfaces();
        // Implementation contract: naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        let source = "set x [foo\n# tail";
        let current = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            current
                .diagnostics
                .iter()
                .any(|row| row.code == tcl_core_types::DiagCode::E201
                    && row
                        .fixes
                        .iter()
                        .any(|fix| fix.span == Span::new(10, 10) && fix.new_text == "]")),
            "the real comment-boundary issuer supplies the exact closer insertion"
        );
        let actions = code_actions(
            source,
            all(),
            Some(&current),
            &report_of(&current.diagnostics),
        );
        let fixes: Vec<_> = actions
            .iter()
            .filter(|action| action.kind == ActionKind::QuickFix)
            .collect();
        assert!(
            !fixes.is_empty(),
            "a genuine issued close-bracket fix is retained"
        );
        assert!(fixes.iter().all(|action| {
            action
                .edits
                .iter()
                .all(|edit| edit.range.start_line == 0 && edit.range.end_line == 0)
        }));
        assert_eq!(
            code_actions(
                "set y [foo\n# tail",
                all(),
                Some(&current),
                &report_of(&current.diagnostics)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        assert_eq!(
            code_actions(
                &format!("{source} "),
                all(),
                Some(&current),
                &report_of(&current.diagnostics)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        assert_eq!(
            code_actions(
                source,
                all(),
                Some(&AnalysisResult::default()),
                &report_of(&current.diagnostics)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut published = current.diagnostics.clone();
        for row in &mut published {
            row.message = "counterfactual presentation".to_owned();
        }
        let changed_titles = code_actions(source, all(), Some(&current), &report_of(&published));
        assert_eq!(
            changed_titles
                .iter()
                .filter(|a| a.kind == ActionKind::QuickFix)
                .flat_map(|a| &a.edits)
                .collect::<Vec<_>>(),
            fixes.iter().flat_map(|a| &a.edits).collect::<Vec<_>>()
        );
        let mut foreign = published;
        for row in &mut foreign {
            for fix in &mut row.fixes {
                fix.new_text = "foreign edit".to_owned();
            }
        }
        assert!(
            !code_actions(source, all(), Some(&current), &report_of(&foreign))
                .iter()
                .any(|a| a.kind == ActionKind::QuickFix)
        );
        let mut changed_config = current.clone();
        changed_config
            .body_lexer_config
            .as_mut()
            .unwrap()
            .expand_syntax = false;
        assert_eq!(
            code_actions(
                source,
                all(),
                Some(&changed_config),
                &report_of(&current.diagnostics)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    fn logical_check_issuer(
        source: &str,
        registry: &CommandRegistry,
        config: LexerConfig,
    ) -> (AnalysisResult, CompilationUnit) {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let context = tcl_registry::model::resolve_environment("tcl8.6")
            .default_context_registry()
            .with_command_store(registry.snapshot().shared_registry());
        let input =
            ResolvedAnalysisInput::new(profile, profile, std::sync::Arc::new(context), config);
        let current = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        let unit = CompilationUnit::build_with_analysis_input(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry,
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        );
        (current, unit)
    }

    #[test]
    fn original_check_actions_require_the_issuers_source_config_and_registry() {
        crate::install_surfaces();
        // Implementation contract: naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        let source = "set x hello
incr x
";
        let registry = CommandRegistry::build_default();
        let config = LexerConfig::default();
        let (current, unit) = logical_check_issuer(source, &registry, config);
        let checks = run_all_checks(&unit, &registry, None);
        assert!(
            checks
                .iter()
                .any(|row| row.code == tcl_compiler::compiler_checks::DiagCode::S100)
        );
        let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
        let disabled = HashSet::new();
        let suppressed: HashMap<i32, HashSet<String>> = HashMap::new();
        let actions = check_diagnostic_actions(&guard, all(), &checks, &disabled, &suppressed);
        let suppress = actions
            .iter()
            .find(|a| a.title == "Suppress S100 with a noqa comment")
            .unwrap();
        assert_eq!(
            suppress.edits[0].new_text,
            "# noqa: S100
"
        );
        assert_eq!(suppress.edits[0].range.start_line, 1);
        assert_eq!(suppress.edits[0].range.start_character, 0);
        assert_eq!(suppress.edits[0].range.end_line, 1);
        assert_eq!(suppress.edits[0].range.end_character, 0);
        let foreign_source = "set x other
incr x
";
        let foreign = analysis(foreign_source, &registry, config);
        let other = DiagnosticEditSource::for_analysis(foreign_source, &foreign).unwrap();
        assert_eq!(
            check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut foreign_config = config;
        foreign_config.expand_syntax = !config.expand_syntax;
        let foreign = analysis(source, &registry, foreign_config);
        let other = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
        assert_eq!(
            check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut foreign_registry = CommandRegistry::build_default();
        foreign_registry.load_irules();
        let foreign = analysis(source, &foreign_registry, config);
        let other = DiagnosticEditSource::for_analysis(source, &foreign).unwrap();
        assert_eq!(
            check_diagnostic_actions(&other, all(), &checks, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut absent = checks.clone();
        for row in &mut absent {
            row.source_context = None;
        }
        assert_eq!(
            check_diagnostic_actions(&guard, all(), &absent, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut prose = checks;
        for row in &mut prose {
            row.message = "another title".to_owned();
        }
        assert_eq!(
            check_diagnostic_actions(&guard, all(), &prose, &disabled, &suppressed),
            actions
        );
    }

    #[test]
    fn original_check_currency_refuses_same_store_changed_availability_and_missing_input() {
        crate::install_surfaces();
        // naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        // This conditional source warning supplies no physical frame or Normal effect.
        let source = "set x hello\nincr x\n";
        let registry = CommandRegistry::build_default();
        let config = LexerConfig::default();
        let (current, unit) = logical_check_issuer(source, &registry, config);
        let input = current.resolved_input.as_ref().unwrap();
        let profile = input.unit_profile();
        let checks = run_all_checks(&unit, &registry, None);
        assert!(
            checks
                .iter()
                .any(|row| row.code == tcl_compiler::compiler_checks::DiagCode::S100)
        );
        let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
        let disabled = HashSet::new();
        let suppressed: HashMap<i32, HashSet<String>> = HashMap::new();
        assert_ne!(
            check_diagnostic_actions(&guard, all(), &checks, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let older_context = tcl_registry::model::resolve_environment("tcl8.4")
            .default_context_registry()
            .with_command_store(registry.snapshot().shared_registry());
        let older_input = ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(older_context),
            config,
        );
        assert!(std::sync::Arc::ptr_eq(
            input.borrowed_context_registry().commands(),
            older_input.borrowed_context_registry().commands(),
        ));
        assert_ne!(input, &older_input);
        let older = Analyser::new()
            .with_resolved_input(older_input)
            .analyse(source, profile.name);
        let older_guard = DiagnosticEditSource::for_analysis(source, &older).unwrap();
        assert_eq!(
            check_diagnostic_actions(&older_guard, all(), &checks, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut missing_unit = unit.clone();
        missing_unit.ir_module.source_metadata_input = None;
        let mut missing = checks.clone();
        tcl_compiler::compiler_checks::retain_diagnostic_source_context(
            &missing_unit,
            &registry,
            &mut missing,
        );
        assert!(missing.iter().all(|row| row.source_context.is_none()));
        assert_eq!(
            check_diagnostic_actions(&guard, all(), &missing, &disabled, &suppressed),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_diagnostic_source_extents_require_actual_byte_boundaries_and_channel() {
        crate::install_surfaces();
        // Implementation contract: naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        let source = r#"set x "🦀""#;
        let current = Analyser::new().analyse(source, "tcl8.6");
        let guard = DiagnosticEditSource::for_analysis(source, &current).unwrap();
        let start = u32::try_from(source.find('🦀').unwrap()).unwrap();
        assert!(guard.contains_span(Span::new(start, start + 4)));
        assert!(!guard.contains_span(Span::new(start + 1, start + 4)));
        let end = u32::try_from(source.len()).unwrap();
        assert!(guard.contains_span(Span::new(end, end)));
        assert!(!guard.contains_span(Span::new(end, end + 1)));
        assert!(!current.matches_original_source_image(
            &SourceImage::native(source.as_bytes().to_vec()),
            current.body_lexer_config.unwrap()
        ));
    }
}

mod original_package_suggestions {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::code_actions::{
        ContextDiagnostic, package_require_actions, package_require_source,
    };
    use tcl_lsp_core::definition::LspRange;
    fn package_named(source: &str, analysis: &AnalysisResult, package: &str) -> Option<bool> {
        package_require_source(source, analysis, package).map(|proposal| proposal.already_required)
    }

    fn at(line: u32) -> LspRange {
        LspRange {
            start_line: line,
            start_character: 2,
            end_line: line,
            end_character: 2,
        }
    }

    #[test]
    // Implementation contract: naming.core.original-package-suggestion-subjects
    // docs/design/analysis/name-resolution-proofs/original-package-suggestion-subjects.md
    fn original_package_hint_uses_written_units_and_issuer_after_reporting_clear() {
        crate::install_surfaces();
        let source = "http::f\\uD800\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let registry = tcl_registry::CommandRegistry::build_default();
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        for invocation in &mut analysis.command_invocations {
            invocation.name = "other::display".into();
        }
        for diagnostic in &mut analysis.diagnostics {
            diagnostic.message = "counterfactual display".into();
        }
        let actions = package_require_actions(source, at(0), &registry, Some(&analysis), &[]);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "package require http\n");
        assert_eq!(
            package_require_actions(
                &format!("# displaced\n{source}"),
                at(1),
                &registry,
                Some(&analysis),
                &[]
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let context = [ContextDiagnostic {
            data: None,
            code: "W123".into(),
            message: "Unknown http::name".into(),
            range: at(0),
        }];
        for diagnostic in &mut analysis.diagnostics {
            diagnostic.subject = None;
        }
        assert_eq!(
            package_require_actions(source, at(0), &registry, Some(&analysis), &context),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    // Implementation contract: naming.core.original-package-suggestion-subjects
    // docs/design/analysis/name-resolution-proofs/original-package-suggestion-subjects.md
    fn original_package_hint_requires_own_lookup_and_canonical_package_key() {
        crate::install_surfaces();
        let source = "http::missing\n";
        let registry = tcl_registry::CommandRegistry::build_default();
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            package_require_actions(source, at(0), &registry, Some(&analysis), &[]).len(),
            1
        );
        let invocation = analysis
            .command_invocations
            .iter_mut()
            .find(|invocation| {
                invocation
                    .original_name_input
                    .as_ref()
                    .is_some_and(|input| input.bytes() == b"http::missing")
            })
            .unwrap();
        invocation.original_lookup = None;
        assert_eq!(
            package_require_actions(source, at(0), &registry, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let source = "package require h\\u0074tp\nhttp::missing\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let requirement = analysis.package_requires.first_mut().unwrap();
        assert!(
            requirement
                .original_name
                .as_ref()
                .unwrap()
                .key()
                .matches_ascii("http")
        );
        requirement.name = "unrelated-report".into();
        assert_eq!(
            package_require_actions(source, at(1), &registry, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
    #[test]
    fn original_package_action_uses_genuine_provision_and_requirement_operands() {
        crate::install_surfaces();
        // naming.core.original-package-source-action-context
        // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
        for (source, available) in [
            ("package provide http\n", false),
            ("package provide http 1\n", true),
            ("package require -exact h\\u0074tp 1\n", true),
            ("set text {package require http}\n", false),
        ] {
            let mut analysis = Analyser::new().analyse(source, "tcl8.6");
            for requirement in &mut analysis.package_requires {
                requirement.name = "wrong".to_owned();
            }
            for provision in &mut analysis.package_provides {
                provision.name = "wrong".to_owned();
            }
            assert_eq!(
                package_named(source, &analysis, "http"),
                Some(available),
                "{source}"
            );
        }
    }

    #[test]
    fn original_logical_package_action_requires_its_positive_vector_and_current_input() {
        crate::install_surfaces();
        // naming.core.original-package-source-action-context
        // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
        let profile = tcl_dialect::DialectProfile::projected_from_point(
            "logical-package-source-action",
            &[],
            "Logical package advice",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        )
        .intern();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let source = "http::missing\n";
        let mut analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        assert!(
            tcl_compiler::registry_invocation::source_structure::original_logical_source_words_at(
                source, &analysis, 0
            )
            .is_some()
        );
        for invocation in &mut analysis.command_invocations {
            invocation.name = "wrong::report".to_owned();
        }
        let actions =
            package_require_actions(source, at(0), context.commands(), Some(&analysis), &[]);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "package require http\n");
        let mut config = input.lexer_config();
        config.leading_bom = match config.leading_bom {
            tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
            tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
        };
        analysis.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            context.clone(),
            config,
        ));
        assert_eq!(
            package_require_actions(source, at(0), context.commands(), Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            tcl_compiler::registry_invocation::source_structure::original_logical_source_words_at(
                source, &native, 0
            )
            .is_none()
        );
    }

    fn selected_namespace_package_input() -> tcl_compiler::analyser::ResolvedAnalysisInput {
        use std::sync::Arc;
        let mut store = tcl_registry::CommandRegistry::build_default();
        store.insert(tcl_registry::CommandSpec {
            name: "tools::fetch",
            surface: Some(tcl_dialect::model::SpecSurface::TCL86),
            required_package: Some("tools-runtime"),
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let store = Arc::new(store);
        let context = Arc::new(
            tcl_registry::model::ingress::resolve_environment("tcl8.6")
                .default_context_registry()
                .with_command_store(Arc::clone(&store)),
        );
        let profile = tcl_dialect::DialectProfile::projected_from_point(
            "logical-selected-package-owner",
            &[],
            "Logical package source",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        )
        .intern();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            config,
        )
    }

    #[test]
    fn original_logical_package_hint_uses_selected_namespace_owner_not_package_spelling() {
        // naming.core.original-package-source-action-context
        // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
        use std::sync::Arc;
        crate::install_surfaces();
        let input = selected_namespace_package_input();
        let context = input.context_registry();
        let store = Arc::clone(context.commands());
        let profile = input.analyser_profile();
        let config = input.lexer_config();
        let source = "tools::missing\n";
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, profile.name);
        let actions = package_require_actions(source, at(0), &store, Some(&analysis), &[]);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].title, "Add 'package require tools-runtime'");
        assert_eq!(
            actions[0].edits[0].new_text,
            "package require tools-runtime\n"
        );
        assert_eq!(
            package_require_actions("tools::changed\n", at(0), &store, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let argument_source = "tools::missing operand\n";
        let argument_analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(argument_source, profile.name);
        assert_eq!(
            package_require_actions(
                argument_source,
                at(18),
                &store,
                Some(&argument_analysis),
                &[]
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut wrong_config = config;
        wrong_config.leading_bom = match config.leading_bom {
            tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
            tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
        };
        let mut changed = analysis.clone();
        changed.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            wrong_config,
        ));
        assert_eq!(
            package_require_actions(source, at(0), &store, Some(&changed), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_package_hint_keeps_literal_position_case_and_existing_require_guards() {
        // naming.core.original-package-source-action-context
        // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
        use std::sync::Arc;
        crate::install_surfaces();
        let input = selected_namespace_package_input();
        let context = input.context_registry();
        let store = Arc::clone(context.commands());
        let profile = input.analyser_profile();
        for source in [
            "Tools::missing\n",
            "puts {tools::missing}\n",
            "package require tools-runtime\ntools::missing\n",
        ] {
            let analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, profile.name);
            let offset = u32::try_from(source.rfind("tools::missing").unwrap_or(0)).unwrap();
            let position = LineIndex::new(source).position_at_utf16(offset, source);
            let range = LspRange {
                start_line: position.line,
                start_character: position.character.get(),
                end_line: position.line,
                end_character: position.character.get(),
            };
            assert!(
                package_require_actions(source, range, &store, Some(&analysis), &[]).is_empty(),
                "{source}"
            );
        }
    }

    #[test]
    fn original_package_hint_declines_conflicting_unowned_and_foreign_context_rows() {
        // naming.core.original-package-source-action-context
        // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
        use std::sync::Arc;
        crate::install_surfaces();
        let input = selected_namespace_package_input();
        let context = input.context_registry();
        let store = Arc::clone(context.commands());
        let profile = input.analyser_profile();
        let config = input.lexer_config();
        let mut conflicting = tcl_registry::CommandRegistry::build_default();
        for (name, package) in [
            ("tools::fetch", Some("tools-runtime")),
            ("tools::other", Some("foreign-provider")),
            ("unowned::fetch", Some("own-provider")),
            ("unowned::other", None),
        ] {
            conflicting.insert(tcl_registry::CommandSpec {
                name,
                surface: Some(tcl_dialect::model::SpecSurface::TCL86),
                required_package: package,
                ..tcl_registry::CommandSpec::DEFAULT
            });
        }
        let conflicting = Arc::new(conflicting);
        let conflict_context = Arc::new(context.with_command_store(Arc::clone(&conflicting)));
        for source in ["tools::missing\n", "unowned::missing\n"] {
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                Arc::clone(&conflict_context),
                config,
            );
            let analysis = Analyser::new()
                .with_resolved_input(input)
                .analyse(source, profile.name);
            assert_eq!(
                package_require_actions(source, at(0), &conflicting, Some(&analysis), &[]),
                [] as [tcl_lsp_core::code_actions::CodeAction; 0]
            );
        }
        let foreign = Arc::new(
            tcl_registry::model::ingress::resolve_environment("tcl8.4")
                .default_context_registry()
                .with_command_store(Arc::clone(&store)),
        );
        let input =
            tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, foreign, config);
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse("tools::missing\n", profile.name);
        assert_eq!(
            package_require_actions("tools::missing\n", at(0), &store, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

mod package_presence {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lsp_core::code_actions::{package_require_actions, package_require_source};
    use tcl_lsp_core::definition::LspRange;
    use tcl_registry::{Arity, CommandSpec};
    fn package_named(source: &str, analysis: &AnalysisResult, package: &str) -> Option<bool> {
        package_require_source(source, analysis, package).map(|proposal| proposal.already_required)
    }

    fn logical_analysis(source: &str, registry: tcl_registry::CommandRegistry) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::projected_from_point(
            "package-census-logical",
            &[],
            "Logical package census",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        )
        .intern();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let context = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .with_command_store(std::sync::Arc::new(registry)),
        );
        Analyser::new()
            .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile, profile, context, config,
            ))
            .analyse(source, profile.name)
    }

    #[test]
    fn package_census_uses_original_inventory_and_actual_overlay_operation() {
        crate::install_surfaces();
        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "need",
            arity: Arity::exact(1),
            analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::PackageRequire),
            arg_roles: &[(0, tcl_registry::ArgRole::Name)],
            ..CommandSpec::DEFAULT
        });
        let source = "need h\\u0074tp\n";
        let mut analysis = logical_analysis(source, registry);
        assert!(analysis.allows_lexical_declaration_advice());
        analysis.command_invocations.clear();
        analysis.package_requires.clear();
        analysis.package_provides.clear();
        assert_eq!(package_named(source, &analysis, "http"), Some(true));
    }

    #[test]
    fn package_action_census_cannot_lose_a_genuine_reference_with_report_rows() {
        crate::install_surfaces();
        let source = "http::missing\npackage provide http 1\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis
            .command_invocations
            .retain(|invocation| invocation.range.start() == 0);
        analysis.package_requires.clear();
        analysis.package_provides.clear();
        assert_eq!(package_named(source, &analysis, "http"), Some(true));
        let range = LspRange {
            start_line: 0,
            start_character: 2,
            end_line: 0,
            end_character: 2,
        };
        let registry = tcl_registry::CommandRegistry::build_default();
        assert_eq!(
            package_require_actions(source, range, &registry, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn package_census_retains_positive_named_sources_and_incomplete_regions() {
        crate::install_surfaces();
        for (source, expected) in [
            ("package require {http}\n", Some(true)),
            ("package provide \"http\" 1\n", Some(true)),
            ("proc pending {} {package require http}\n", Some(true)),
            ("set data {package require http}\n", Some(false)),
            ("package provide http\n", Some(false)),
            ("package require $name\n", None),
            ("package $operation http\n", None),
            ("package require\n", None),
            ("set broken {unterminated\n", None),
            ("proc package args {}; package require http\n", None),
            ("set head package; $head require http\n", None),
            ("package require http; $head arbitrary\n", Some(true)),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            assert_eq!(
                package_named(source, &analysis, "http"),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn package_census_preserves_genuine_absent_head_advice_and_current_input() {
        crate::install_surfaces();
        let source = "http::missing\n";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let registry = tcl_registry::CommandRegistry::build_default();
        let range = LspRange {
            start_line: 0,
            start_character: 2,
            end_line: 0,
            end_character: 2,
        };
        assert_eq!(package_named(source, &analysis, "http"), Some(false));
        assert_eq!(
            package_require_actions(source, range, &registry, Some(&analysis), &[]).len(),
            1
        );
        assert_eq!(
            package_named("# changed\nhttp::missing\n", &analysis, "http"),
            None
        );
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        assert_eq!(package_named(source, &analysis, "http"), None);
        assert_eq!(
            package_require_actions(source, range, &registry, Some(&analysis), &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

mod issued_optimiser_rewrites {
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::compiler_checks::DiagCode;
    use tcl_lsp_core::code_actions::{ActionKind, CodeAction, code_actions};
    use tcl_lsp_core::definition::LspRange;
    use tcl_lsp_core::diagnostic_policy::{Finding, Report};

    fn quick_fixes(source: &str, analysis: &AnalysisResult, report: &Report) -> Vec<CodeAction> {
        code_actions(source, range(), Some(analysis), report)
            .into_iter()
            .filter(|action| action.kind == ActionKind::QuickFix)
            .collect()
    }
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
    use tcl_compiler::optimiser::{
        Optimisation, finalise_optimisations, optimise_unit, optimise_unit_raw,
    };
    use tcl_lsp_core::diagnostic_policy::{Policy, apply};

    fn produced(source: &str, code: DiagCode) -> (AnalysisResult, Vec<Optimisation>) {
        let mut analyser = Analyser::new();
        let input = analyser.prepare_analysis_input("tcl8.6").unwrap();
        let registry = input.borrowed_context_registry().commands();
        let unit = CompilationUnit::build_standalone_with_analysis_input(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            &input,
        )
        .unwrap()
        .with_interprocedural(registry, Some(input.unit_profile()));
        let raw = optimise_unit_raw(&unit, registry, Some(input.unit_profile()));
        assert!(
            raw.iter()
                .all(|member| member.original_rewrite_batch().is_none())
        );
        let raw_group: Vec<_> = raw
            .iter()
            .filter(|member| member.code == code)
            .cloned()
            .collect();
        assert_eq!(raw_group.len(), 2);
        assert!(
            finalise_optimisations(&raw_group[..1], &unit, registry, Some(input.unit_profile()))
                .iter()
                .all(|member| member.original_rewrite_batch().is_none())
        );
        let issued = optimise_unit(&unit, registry, Some(input.unit_profile()));
        let manual = Optimisation::new(
            DiagCode::O114,
            "manual",
            tcl_lexer::Span::new(0, 0),
            "incr x",
        );
        assert!(
            finalise_optimisations(&[manual], &unit, registry, Some(input.unit_profile()))
                .iter()
                .all(|member| member.original_rewrite_batch().is_none())
        );
        let mut current_analyser = Analyser::new().with_resolved_input(input.clone());
        current_analyser.set_cu_override(std::sync::Arc::new(unit));
        let analysis = current_analyser.analyse(source, "tcl8.6");
        (analysis, issued)
    }
    fn range() -> LspRange {
        LspRange {
            start_line: 0,
            start_character: 0,
            end_line: u32::MAX,
            end_character: u32::MAX,
        }
    }

    #[test]
    fn actual_worker_group_keeps_edits_but_stale_and_incomplete_report_cannot_issue_them() {
        crate::install_surfaces();
        let source = "proc f {flag} {set x 1; if {$flag} {puts $x} else {puts no}}\n";
        let (analysis, issued) = produced(source, DiagCode::O125);
        let pair: Vec<_> = issued
            .into_iter()
            .filter(|member| member.code == DiagCode::O125)
            .collect();
        assert_eq!(pair.len(), 2);
        assert!(
            pair.iter()
                .all(|member| member.original_rewrite_batch().is_some())
        );
        let report = apply(
            pair.iter().cloned().map(Finding::from).collect(),
            &Policy::unrestricted(),
        );
        let actions = quick_fixes(source, &analysis, &report);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits.len(), 2);
        // Equal bytes/input cannot donate Standalone permission into an
        // independently supplied current source interpretation.
        let supplied = Analyser::new()
            .with_resolved_input(analysis.resolved_input.clone().unwrap())
            .analyse(source, "tcl8.6");
        assert_eq!(
            quick_fixes(source, &supplied, &report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let partial = apply(
            vec![Finding::from(pair[0].clone())],
            &Policy::unrestricted(),
        );
        assert_eq!(
            quick_fixes(source, &analysis, &partial),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let changed = source.replace("puts", "list");
        let changed_analysis = Analyser::new()
            .with_resolved_input(analysis.resolved_input.clone().unwrap())
            .analyse(&changed, "tcl8.6");
        assert_eq!(
            quick_fixes(&changed, &changed_analysis, &report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut changed_member = pair[0].clone();
        changed_member.replacement.push_str("; injected");
        let changed_report = apply(
            vec![
                Finding::from(changed_member),
                Finding::from(pair[1].clone()),
            ],
            &Policy::unrestricted(),
        );
        assert_eq!(
            quick_fixes(source, &analysis, &changed_report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn o127_worker_group_keeps_edits_but_stale_and_incomplete_report_cannot_issue_them() {
        crate::install_surfaces();
        let source = "proc p {y} {\n    set x [llength $y]\n    puts $x\n}\n";
        let (analysis, issued) = produced(source, DiagCode::O127);
        let pair: Vec<_> = issued
            .into_iter()
            .filter(|member| member.code == DiagCode::O127)
            .collect();
        assert_eq!(pair.len(), 2);
        assert!(
            pair.iter()
                .all(|member| member.original_rewrite_batch().is_some())
        );
        let report = apply(
            pair.iter().cloned().map(Finding::from).collect(),
            &Policy::unrestricted(),
        );
        let actions = quick_fixes(source, &analysis, &report);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits.len(), 2);
        // Equal bytes/input cannot donate Standalone permission into an
        // independently supplied current source interpretation.
        let supplied = Analyser::new()
            .with_resolved_input(analysis.resolved_input.clone().unwrap())
            .analyse(source, "tcl8.6");
        assert_eq!(
            quick_fixes(source, &supplied, &report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let partial = apply(
            vec![Finding::from(pair[0].clone())],
            &Policy::unrestricted(),
        );
        assert_eq!(
            quick_fixes(source, &analysis, &partial),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let changed = source.replace("puts", "list");
        let changed_analysis = Analyser::new()
            .with_resolved_input(analysis.resolved_input.clone().unwrap())
            .analyse(&changed, "tcl8.6");
        assert_eq!(
            quick_fixes(&changed, &changed_analysis, &report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut changed_member = pair[0].clone();
        changed_member.replacement.push_str("; injected");
        let changed_report = apply(
            vec![
                Finding::from(changed_member),
                Finding::from(pair[1].clone()),
            ],
            &Policy::unrestricted(),
        );
        assert_eq!(
            quick_fixes(source, &analysis, &changed_report),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}

mod spec_notice_subjects {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::code_actions::{
        ContextDiagnostic, ContextDiagnosticData, SPEC_PACK_DIAGNOSTIC_CODE, SpecPackNoticeKind,
        SpecPackNoticeSubject,
    };

    #[test]
    fn original_spec_notice_actions_use_typed_subjects_and_current_owners_instead_of_prose() {
        crate::install_surfaces();
        // Implementation contract: naming.consumer.typed-spec-pack-notice-actions
        // docs/design/analysis/name-resolution-proofs/typed-spec-pack-notice-actions.md
        let source = "speclib demo 1 {\n command demo::x {\n arty 1\n }\n}\n";
        let mut analysis = Analyser::new().analyse(source, "spectcl");
        let config = analysis.body_lexer_config.unwrap();
        let subject = SpecPackNoticeSubject::from_loader(
            source,
            config,
            3,
            "arty",
            SpecPackNoticeKind::Property,
        )
        .unwrap();
        let data = ContextDiagnosticData::from_spec_pack_notice(&subject, &analysis).unwrap();
        let wire = data.to_value();
        let mut diagnostic = ContextDiagnostic {
            data: ContextDiagnosticData::from_value(&wire, SPEC_PACK_DIAGNOSTIC_CODE),
            code: SPEC_PACK_DIAGNOSTIC_CODE.into(),
            message: "unrelated `-rle` prose".into(),
            range: tcl_lsp_core::definition::LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 7,
            },
        };
        let actions = tcl_lsp_core::code_actions::spec_pack_quick_fixes(
            source,
            &analysis,
            std::slice::from_ref(&diagnostic),
        );
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "arity");
        diagnostic.message = "display-only notice with no quoted word".into();
        assert_eq!(
            tcl_lsp_core::code_actions::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            actions
        );
        diagnostic.data = None;
        assert_eq!(
            tcl_lsp_core::code_actions::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        diagnostic.data = Some(data);
        let changed = format!("# changed owner\n{source}");
        let changed_analysis = Analyser::new().analyse(&changed, "spectcl");
        assert_eq!(
            tcl_lsp_core::code_actions::spec_pack_quick_fixes(
                &changed,
                &changed_analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
        assert_eq!(
            tcl_lsp_core::code_actions::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        assert!(
            ContextDiagnosticData::from_value(
                &serde_json::json!({"kind":"spectcl-source-notice","version":1,"token":"0"}),
                SPEC_PACK_DIAGNOSTIC_CODE
            )
            .is_none()
        );
        let duplicate = "speclib demo 1 {command demo::x {arty 1; arty 2}}";
        assert!(
            SpecPackNoticeSubject::from_loader(
                duplicate,
                config,
                1,
                "arty",
                SpecPackNoticeKind::Property
            )
            .is_none()
        );
    }
}

mod context_actions;
