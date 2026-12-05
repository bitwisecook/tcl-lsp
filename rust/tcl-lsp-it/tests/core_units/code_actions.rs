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

#[test]
fn extract_proc_action_uses_the_hosts_analysis_of_the_exact_generated_source() {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_diagnostics::diagnostic_policy::Report;
    use tcl_ide_edit::ActionKind;
    use tcl_ide_edit::code_actions::{code_actions, code_actions_in_program};
    use tcl_ide_format::formatting::DocstringStyle;
    use tcl_ide_model::positions::LspRange;
    use tcl_lexer::{LineIndex, SourceEdit, Utf16Col, apply_edits};

    crate::install_surfaces();
    let source = "set value 42\nputs $value\nputs done\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl");
    let range = LspRange {
        start_line: 1,
        start_character: 0,
        end_line: 2,
        end_character: 0,
    };
    let report = Report::default();
    let mut afterimage = None;
    let actions = code_actions(source, range, Some(&analysis), &report, |after, input| {
        assert!(std::ptr::eq(
            input,
            analysis.resolved_input.as_ref().unwrap()
        ));
        afterimage = Some(after.to_owned());
        crate::edit_host::analyse_after(after, input)
    });
    let action = actions
        .iter()
        .find(|action| action.title == "Extract selection into proc")
        .expect("the selected command can be extracted");
    assert_eq!(action.kind, ActionKind::RefactorExtract);
    assert!(action.disabled.is_none());
    let command = action.command.as_ref().expect("rename continuation");
    let index = LineIndex::new(source);
    let edits: Vec<_> = action
        .edits
        .iter()
        .map(|edit| {
            let offset =
                |line, column| index.offset_at_utf16(line, Utf16Col::new(column), source) as usize;
            SourceEdit {
                span: offset(edit.range.start_line, edit.range.start_character)
                    ..offset(edit.range.end_line, edit.range.end_character),
                text: edit.new_text.clone(),
            }
        })
        .collect();
    let applied = apply_edits(source, &edits).unwrap();
    assert_eq!(afterimage.as_deref(), Some(applied.as_str()));
    assert_eq!(command.command, "tclLsp.renameSymbolAtPosition");
    assert_eq!(command.string_args, [applied, "extracted_proc".to_owned()]);
    assert_eq!(command.args, [1, 5, 19]);
    assert_eq!(
        actions,
        code_actions_in_program(
            source,
            range,
            Some(&analysis),
            &report,
            None,
            DocstringStyle::Preceding,
            crate::edit_host::analyse_after,
        )
    );

    for (source, analysis) in [(source, None), ("# Stale document\n", Some(&analysis))] {
        assert_eq!(
            code_actions(source, range, analysis, &report, |_, _| {
                panic!("a request without current analysis cannot request a rename continuation")
            }),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
    }
}

mod docstrings {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_diagnostics::diagnostic_policy::Report;
    use tcl_ide_edit::CodeAction;
    use tcl_ide_edit::code_actions::code_actions_in_program;
    use tcl_ide_model::positions::LspRange;

    fn actions(
        source: &str,
        analysis: &AnalysisResult,
        line: u32,
        style: tcl_ide_format::formatting::DocstringStyle,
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
            crate::edit_host::analyse_after,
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
        let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        for (line, formal) in [(0, "first"), (1, "second"), (2, "third")] {
            let found = actions(
                source,
                &analysis,
                line,
                tcl_ide_format::formatting::DocstringStyle::Preceding,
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
                tcl_ide_format::formatting::DocstringStyle::Preceding
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        analysis.body_lexer_config = None;
        assert_eq!(
            actions(
                source,
                &analysis,
                0,
                tcl_ide_format::formatting::DocstringStyle::Preceding
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
    }

    #[test]
    // Implementation contract: naming.core.original-docstring-declaration-actions
    // docs/design/analysis/name-resolution-proofs/original-docstring-declaration-actions.md
    fn original_body_docstring_requires_its_braced_word_and_rejects_computed_body() {
        crate::install_surfaces();
        let source = "proc p {value} {return $value}\n";
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let found = actions(
            source,
            &analysis,
            0,
            tcl_ide_format::formatting::DocstringStyle::Body,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].edits[0].range.start_line, 0);
        assert_eq!(found[0].edits[0].range.start_character, 16);
        assert_eq!(found[0].edits[0].range.end_line, 0);
        assert_eq!(found[0].edits[0].range.end_character, 16);
        assert!(found[0].edits[0].new_text.contains("value"));
        let computed = "set script {return value}\nproc computed {} $script\n";
        let analysis = tcl_irules::analyser().analyse(computed, "tcl8.6");
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_ide_format::formatting::DocstringStyle::Preceding
            )
            .len(),
            1
        );
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_ide_format::formatting::DocstringStyle::Body
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        assert_eq!(
            actions(
                computed,
                &analysis,
                1,
                tcl_ide_format::formatting::DocstringStyle::None
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
    }
}

mod expression_actions {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_diagnostics::diagnostic_policy::Report;
    use tcl_ide_edit::CodeAction;
    use tcl_ide_edit::code_actions::code_actions;
    use tcl_ide_model::positions::LspRange;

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
            crate::edit_host::analyse_after,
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
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
        let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let proposed = actions(source, &analysis);
        assert_eq!(proposed.len(), 1);
        assert_eq!(proposed[0].edits.len(), 1);
        assert_eq!(proposed[0].edits[0].new_text, "!1 || !0");
        assert!(proposed[0].disabled.is_none());
        let body = "if {!(1 && 0)} {puts yes}";
        let proposed = actions(body, &tcl_irules::analyser().analyse(body, "tcl8.6"));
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
            let analysis = tcl_irules::analyser().analyse(unavailable, "tcl8.6");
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
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        for source in [
            "set data {!(1 && 0)}",
            "# expr {!(1 && 0)}",
            "proc expr args {}; expr {!(1 && 0)}",
            "trace add execution expr enter callback; expr {!(1 && 0)}",
        ] {
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
            assert!(actions(source, &analysis).is_empty(), "{source}");
        }
    }
}

mod retained_refactor_context {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_diagnostics::diagnostic_policy::Report;
    use tcl_ide_edit::code_actions::code_actions;
    use tcl_ide_model::positions::LspRange;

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
        let mut plain = tcl_irules::analyser().analyse(source, "tcl8.6");
        assert!(
            !code_actions(
                source,
                range,
                Some(&plain),
                &Report::default(),
                crate::edit_host::analyse_after
            )
            .iter()
            .any(|action| action.data_group_definition.is_some())
        );
        plain.dialect = "f5-irules".to_owned();
        assert!(
            !code_actions(
                source,
                range,
                Some(&plain),
                &Report::default(),
                crate::edit_host::analyse_after
            )
            .iter()
            .any(|action| action.data_group_definition.is_some())
        );
        let mut vendor = tcl_irules::analyser().analyse(source, "f5-irules");
        let actions = code_actions(
            source,
            range,
            Some(&vendor),
            &Report::default(),
            crate::edit_host::analyse_after,
        );
        assert!(
            actions
                .iter()
                .any(|action| action.data_group_definition.is_some()),
            "{actions:?}"
        );
        vendor.dialect = "tcl8.6".to_owned();
        assert!(
            code_actions(
                source,
                range,
                Some(&vendor),
                &Report::default(),
                crate::edit_host::analyse_after
            )
            .iter()
            .any(|action| action.data_group_definition.is_some())
        );
        let displaced = format!("#{source}");
        assert_eq!(
            code_actions(
                &displaced,
                range,
                Some(&vendor),
                &Report::default(),
                crate::edit_host::analyse_after
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        vendor.body_lexer_config = None;
        assert_eq!(
            code_actions(
                source,
                range,
                Some(&vendor),
                &Report::default(),
                crate::edit_host::analyse_after
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
    }
}

mod package_authoring_source {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_edit::code_actions::package_require_source;
    use tcl_model::input::ResolvedAnalysisInput;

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
        tcl_irules::analyser()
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

mod diagnostic_currency;

mod original_package_suggestions;

mod package_presence {
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_edit::code_actions::{package_require_actions, package_require_source};
    use tcl_ide_model::positions::LspRange;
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
        tcl_irules::analyser()
            .with_resolved_input(tcl_model::input::ResolvedAnalysisInput::new(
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
        let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
            package_require_actions(source, range, registry.facts(), Some(&analysis), &[]),
            [] as [tcl_ide_edit::CodeAction; 0]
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
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
        let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let registry = tcl_registry::CommandRegistry::build_default();
        let range = LspRange {
            start_line: 0,
            start_character: 2,
            end_line: 0,
            end_character: 2,
        };
        assert_eq!(package_named(source, &analysis, "http"), Some(false));
        assert_eq!(
            package_require_actions(source, range, registry.facts(), Some(&analysis), &[]).len(),
            1
        );
        assert_eq!(
            package_named("# changed\nhttp::missing\n", &analysis, "http"),
            None
        );
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        assert_eq!(package_named(source, &analysis, "http"), None);
        assert_eq!(
            package_require_actions(source, range, registry.facts(), Some(&analysis), &[]),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
    }
}

mod issued_optimiser_rewrites;

mod spec_notice_subjects {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::code_actions::{
        ContextDiagnostic, ContextDiagnosticData, SPEC_PACK_DIAGNOSTIC_CODE,
    };
    use tcl_source::spectcl::{SpecPackNoticeKind, SpecPackNoticeSubject};

    #[test]
    fn original_spec_notice_actions_use_typed_subjects_and_current_owners_instead_of_prose() {
        crate::install_surfaces();
        // Implementation contract: naming.consumer.typed-spec-pack-notice-actions
        // docs/design/analysis/name-resolution-proofs/typed-spec-pack-notice-actions.md
        let source = "speclib demo 1 {\n command demo::x {\n arty 1\n }\n}\n";
        let mut analysis = tcl_irules::analyser().analyse(source, "spectcl");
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
            range: tcl_ide_model::positions::LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 7,
            },
        };
        let actions = tcl_ide_edit::spec_pack_quick_fixes(
            source,
            &analysis,
            std::slice::from_ref(&diagnostic),
        );
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "arity");
        diagnostic.message = "display-only notice with no quoted word".into();
        assert_eq!(
            tcl_ide_edit::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            actions
        );
        diagnostic.data = None;
        assert_eq!(
            tcl_ide_edit::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        diagnostic.data = Some(data);
        let changed = format!("# changed owner\n{source}");
        let changed_analysis = tcl_irules::analyser().analyse(&changed, "spectcl");
        assert_eq!(
            tcl_ide_edit::spec_pack_quick_fixes(
                &changed,
                &changed_analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
        );
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
        assert_eq!(
            tcl_ide_edit::spec_pack_quick_fixes(
                source,
                &analysis,
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_ide_edit::CodeAction; 0]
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
