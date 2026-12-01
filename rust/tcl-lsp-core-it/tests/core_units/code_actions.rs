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

mod editor_actions {
    use std::collections::{HashMap, HashSet};
    use tcl_compiler::analyser::{Analyser, AnalysisResult, CodeFix, Diagnostic};
    use tcl_compiler::compiler_checks::DiagCode;
    use tcl_lexer::{LineIndex, Span, Utf16Col};
    use tcl_lsp_core::code_actions::{
        ActionKind, CodeAction, ContextDiagnostic, ContextDiagnosticData, DiagnosticEditSource,
        SPEC_PACK_DIAGNOSTIC_CODE, SpecPackNoticeKind, SpecPackNoticeSubject,
        check_diagnostic_actions, code_actions, package_require_actions, retarget_newlines,
        spec_pack_quick_fixes,
    };
    use tcl_lsp_core::definition::LspRange;
    use tcl_lsp_core::diagnostic_policy::{
        Directives, Finding, Policy, PolicyBuilder, PolicyLayer, apply,
    };

    fn whole_document_range(source: &str) -> LspRange {
        let line_count = source.lines().count().max(1);
        LspRange {
            start_line: 0,
            start_character: 0,
            end_line: u32::try_from(line_count - 1).unwrap_or(0),
            end_character: u32::MAX,
        }
    }

    fn line_range(line: u32) -> LspRange {
        LspRange {
            start_line: line,
            start_character: 0,
            end_line: line,
            end_character: 0,
        }
    }

    /// The inline-proc action's replacement text, or its refusal reason.
    fn inline_outcome(src: &str, call_line: u32) -> Result<String, String> {
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, "tcl8.6").clone();
        let actions = code_actions(
            src,
            line_range(call_line),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        let action = actions
            .iter()
            .find(|a| a.title.starts_with("Inline proc "))
            .unwrap_or_else(|| panic!("expected an inline action in {actions:?}"));
        match &action.disabled {
            Some(reason) => Err(reason.clone()),
            None => Ok(action.edits[0].new_text.clone()),
        }
    }

    /// Apply a single-edit action's `TextEdit` to `src` and return the
    /// rewritten document.
    ///
    /// Every catch-fix test below asserts the *applied document* rather than
    /// the inserted string plus a zero-width range: an insertion of exactly
    /// the right text at exactly the wrong place satisfies both of those
    /// weaker assertions.
    fn apply_single_edit(src: &str, action: &CodeAction) -> String {
        assert_eq!(action.edits.len(), 1, "expected one edit: {action:?}");
        let edit = &action.edits[0];
        let line_index = LineIndex::new(src);
        let start = line_index.offset_at_utf16(
            edit.range.start_line,
            Utf16Col::new(edit.range.start_character),
            src,
        ) as usize;
        let end = line_index.offset_at_utf16(
            edit.range.end_line,
            Utf16Col::new(edit.range.end_character),
            src,
        ) as usize;
        let mut out = src.to_string();
        out.replace_range(start..end, &edit.new_text);
        out
    }

    /// The quick-fix actions the provider offers for the W302 in `src`.
    fn catch_result_actions(src: &str) -> Vec<CodeAction> {
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, "tcl9.0").clone();
        assert!(
            analysis
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::W302),
            "expected W302 from {:?}",
            analysis.diagnostics,
        );
        code_actions(
            src,
            whole_document_range(src),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        )
        .into_iter()
        .filter(|action| action.title.starts_with("Add catch"))
        .collect()
    }

    fn at(line: u32, character: u32) -> LspRange {
        LspRange {
            start_line: line,
            start_character: character,
            end_line: line,
            end_character: character,
        }
    }

    /// The package-require actions for `src` at `range`, driven by a real
    /// analysis (the evidence both gates read) and no editor-supplied
    /// diagnostics.
    fn package_actions(src: &str, range: LspRange) -> Vec<CodeAction> {
        let registry = tcl_registry::CommandRegistry::build_default();
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, "tcl9.0").clone();
        package_require_actions(src, range, &registry, Some(&analysis), &[])
    }

    /// The titles of the package-require actions for `src` at `range`.
    fn package_titles(src: &str, range: LspRange) -> Vec<String> {
        package_actions(src, range)
            .into_iter()
            .map(|action| action.title)
            .collect()
    }

    /// A document with no `# noqa` and no file-level directive.
    fn no_suppression() -> HashMap<i32, HashSet<String>> {
        HashMap::new()
    }

    fn check_analysis(
        source: &str,
        registry: &tcl_registry::CommandRegistry,
        profile: &'static tcl_dialect::DialectProfile,
        config: tcl_lexer::LexerConfig,
    ) -> AnalysisResult {
        let context = tcl_lsp_core::context_for_dialect_profile(profile)
            .with_command_store(registry.snapshot().shared_registry());
        Analyser::new()
            .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                std::sync::Arc::new(context),
                config,
            ))
            .analyse(source, profile.name)
    }

    fn report_of(diagnostics: &[Diagnostic]) -> tcl_lsp_core::diagnostic_policy::Report {
        apply(
            diagnostics
                .iter()
                .cloned()
                .map(tcl_lsp_core::diagnostic_policy::Finding::from)
                .collect(),
            &Policy::unrestricted(),
        )
    }

    fn style_report(
        source: &str,
        analysis: &AnalysisResult,
    ) -> tcl_lsp_core::diagnostic_policy::Report {
        tcl_lsp_core::diagnostic_report::document_report_with_analysis(
            &w115_test_doc(source),
            Vec::new(),
            &Policy::unrestricted(),
            Some(analysis),
        )
    }

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6").clone()
    }

    fn w115_test_doc(text: &str) -> tcl_lsp_core::diagnostic_report::DocumentSource<'_> {
        tcl_lsp_core::diagnostic_report::DocumentSource {
            text,
            analysis_text: text,
            decode: None,
            dialect: tcl_lsp_core::profile_for_dialect("tcl8.6"),
            pass: tcl_lsp_core::diagnostic_report::SourcePass::Tcl { line_length: 120 },
        }
    }

    /// The conversion follows a *shown* W115, not the bare comment
    /// shape — a layer that turns W115 off, or a directive that silences it,
    /// must silence the action too.
    #[test]
    fn a_conversion_follows_a_shown_w115() {
        crate::install_surfaces();
        let dialect = tcl_lsp_core::profile_for_dialect("tcl8.6");
        let offers_conversion = |actions: &[CodeAction]| {
            actions
                .iter()
                .any(|a| a.title.contains("per-line comments"))
        };

        let src = "# trailing \\\nset x 1\n";
        let analysis = analyse(src);
        let shown = tcl_lsp_core::diagnostic_report::document_report(
            &w115_test_doc(src),
            Vec::new(),
            &Policy::unrestricted(),
        );
        assert!(
            offers_conversion(&code_actions(src, line_range(0), Some(&analysis), &shown)),
            "a shown W115 must offer the conversion"
        );

        let w115_off = PolicyBuilder::new()
            .layer(
                PolicyLayer::Editor,
                &serde_json::json!({ "diagnostics": { "W115": false } }),
            )
            .build();
        let disabled = tcl_lsp_core::diagnostic_report::document_report(
            &w115_test_doc(src),
            Vec::new(),
            &w115_off,
        );
        assert!(
            !offers_conversion(&code_actions(
                src,
                line_range(0),
                Some(&analysis),
                &disabled
            )),
            "W115 disabled at a layer must not offer the conversion"
        );

        let marked = "# noqa: W115\n# trailing \\\nset x 1\n";
        let marked_analysis = analyse(marked);
        let scanned = PolicyBuilder::new()
            .directives(Directives::scan(marked, dialect))
            .build();
        let silenced = tcl_lsp_core::diagnostic_report::document_report(
            &w115_test_doc(marked),
            Vec::new(),
            &scanned,
        );
        assert!(
            !offers_conversion(&code_actions(
                marked,
                line_range(1),
                Some(&marked_analysis),
                &silenced
            )),
            "a `# noqa: W115` must not offer the conversion"
        );
    }

    /// A dropped flag is corrected against the option table of the row it was
    /// written on, which the registry owns.
    #[test]
    fn a_dropped_flag_offers_the_nearest_option() {
        crate::install_surfaces();
        let src = "speclib mylib 1 {\n    command mylib::x {\n        arg 0 -rle Body\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "-rle",
                SpecPackNoticeKind::Flag { row: "arg".into() },
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown flag `-rle` on `arg` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 23,
            },
        }];
        let actions = spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].edits[0].new_text, "-role");
    }

    /// A pack-load notice about a dropped property becomes the one edit that
    /// spells the property the way the grammar in force does.
    #[test]
    fn a_dropped_property_offers_the_nearest_real_word() {
        crate::install_surfaces();
        let src = "speclib mylib 1 {\n    command mylib::x {\n        arty 1\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "arty",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "mylib::x: unknown property `arty` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 14,
            },
        }];
        let actions = spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].title, "Change `arty` to `arity`");
        assert_eq!(actions[0].edits.len(), 1);
        assert_eq!(actions[0].edits[0].new_text, "arity");
        assert_eq!(actions[0].edits[0].range.start_line, 2);
        assert_eq!(actions[0].edits[0].range.start_character, 8);
        assert_eq!(actions[0].edits[0].range.end_character, 12);
    }

    /// An O127 pair is one quick-fix carrying both members' edits, never an
    /// action for either member alone (#2149).
    #[test]
    fn a_grouped_rewrite_is_one_action_with_every_edit() {
        crate::install_surfaces();
        let src = "proc p {y} {\n    set x [llength $y]\n    puts $x\n}\n";
        let registry = tcl_registry::CommandRegistry::build_default();
        let pair: Vec<Finding> = tcl_compiler::optimiser::optimise_with_dialect(
            src,
            &registry,
            Some(tcl_lsp_core::profile_for_dialect("tcl8.6")),
        )
        .into_iter()
        .filter(|o| o.code == DiagCode::O127)
        .map(Finding::from)
        .collect();
        assert_eq!(pair.len(), 2, "the fixture yields the O127 pair: {pair:?}");
        let policy = Policy {
            optimiser: tcl_lsp_core::diagnostic_policy::OptimiserPolicy::all_on(),
            ..Policy::default()
        };
        let report = apply(pair, &policy);
        let actions: Vec<CodeAction> =
            code_actions(src, whole_document_range(src), Some(&analyse(src)), &report)
                .into_iter()
                .filter(|a| a.kind == ActionKind::QuickFix)
                .collect();
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].edits.len(), 2, "{actions:?}");
        assert!(
            actions[0].edits.iter().any(|e| e.new_text.is_empty()),
            "the delete member rides the same action: {actions:?}"
        );
    }

    /// A word the buffer no longer carries — the notice is from the last load,
    /// the author has since retyped the line — yields no edit at all.
    #[test]
    fn a_notice_the_buffer_has_moved_past_offers_nothing() {
        crate::install_surfaces();
        let src = "speclib mylib 1 {\n    command mylib::x {\n        arity 1\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "arty",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown property `arty` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 15,
            },
        }];
        assert_eq!(
            spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    /// Two rows on one line: `;` ends a statement, so the row a word sits on
    /// is the segmenter's answer and not the line's first word — which here
    /// names the *neighbour* and would offer nothing at all.
    #[test]
    fn a_row_sharing_its_line_is_corrected_against_its_own_head() {
        crate::install_surfaces();
        let src = "speclib mylib 1 {\n    command mylib::x {\n        arity 1; arty 2\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "arty",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "mylib::x: unknown property `arty` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 23,
            },
        }];
        let actions = spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].edits[0].new_text, "arity");
        assert_eq!(actions[0].edits[0].range.start_character, 17);

        // …and the flag case, whose option table comes from the head of the
        // row the flag was written on (`arg`), not the line's (`arity`).
        let src = "speclib mylib 1 {\n    command mylib::x {\n        arity 1; arg 0 -rle Body\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "-rle",
                SpecPackNoticeKind::Flag { row: "arg".into() },
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown flag `-rle` on `arg` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 32,
            },
        }];
        let actions = spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].edits[0].new_text, "-role");
    }

    /// Only a pack file: the same-shaped diagnostic on an ordinary Tcl
    /// document has no closed vocabulary behind it.
    #[test]
    fn an_ordinary_tcl_document_gets_no_pack_quick_fix() {
        crate::install_surfaces();
        let src = "proc arty {} {}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                1,
                "arty",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown property `arty` dropped".to_owned(),
            range: LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 15,
            },
        }];
        assert_eq!(
            spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "tcl"), &diags,),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn check_actions_empty_without_fixes() {
        crate::install_surfaces();
        // Checks with no fixes (or an out-of-range diagnostic) yield nothing.
        let src = "set x 1\n";
        let analysis = Analyser::new().analyse(src, "tcl8.6");
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();
        let none_disabled = std::collections::HashSet::new();
        assert_eq!(
            check_diagnostic_actions(
                &current,
                whole_document_range(src),
                &[],
                &none_disabled,
                &no_suppression(),
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn check_actions_honour_disabled_codes() {
        // A check whose code is disabled (`tclLsp.diagnostics.IRULE5002 = false`)
        // must not offer its quick-fix — otherwise the lightbulb re-surfaces a
        // diagnostic the user turned off.
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        use tcl_lexer::LexerConfig;
        crate::install_surfaces();

        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.load_irules();
        let src = "when CLIENT_ACCEPTED { drop }\n";
        let profile = tcl_dialect::DialectProfile::irules();
        let cu = CompilationUnit::build_for_with_config(
            src,
            &registry,
            false,
            LexerConfig::for_dialect("f5-irules"),
        )
        .with_interprocedural(&registry, Some(profile));
        let checks = run_all_checks(&cu, &registry, Some(profile));
        let analysis = check_analysis(
            src,
            &registry,
            profile,
            LexerConfig::for_dialect("f5-irules"),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();

        let mut disabled = std::collections::HashSet::new();
        disabled.insert("IRULE5002".to_string());
        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &disabled,
            &no_suppression(),
        );
        assert!(
            !actions
                .iter()
                .any(|a| a.title == "Add 'event disable all' + 'return'"),
            "disabled IRULE5002 must not offer a quick-fix, got {actions:?}",
        );
    }

    /// A disabled shimmer code must not offer the suppress action either —
    /// same "don't re-surface a hidden warning" rule as `IRULE5002` above.
    #[test]
    fn check_actions_shimmer_noqa_suppress_honours_disabled_codes() {
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        crate::install_surfaces();

        let registry = tcl_registry::CommandRegistry::build_default();
        let src = "set x hello\nincr x\n";
        let cu = CompilationUnit::build_for(src, &registry, false);
        let checks = run_all_checks(&cu, &registry, None);
        let analysis = check_analysis(
            src,
            &registry,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            tcl_lexer::LexerConfig::default(),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();

        let mut disabled = std::collections::HashSet::new();
        disabled.insert("S100".to_string());
        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &disabled,
            &no_suppression(),
        );
        assert!(
            !actions.iter().any(|a| a.title.starts_with("Suppress S100")),
            "disabled S100 must not offer a suppress action, got {actions:?}",
        );
    }

    /// The suppress action's inserted line is indented to match the
    /// command's own indentation, not flush to column 0.
    #[test]
    fn check_actions_shimmer_noqa_suppress_matches_indentation() {
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        crate::install_surfaces();

        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let src = "proc f {} {\n    set x [string repeat 1 2]\n    incr x\n}\n";
        let cu = CompilationUnit::build_for(src, registry, false);
        let checks = run_all_checks(
            &cu,
            registry,
            Some(tcl_dialect::DialectProfile::find("tcl8.6").unwrap()),
        );
        let analysis = check_analysis(
            src,
            registry,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            tcl_lexer::LexerConfig::default(),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();
        assert!(checks.iter().any(|d| d.code == DiagCode::S100));

        let none_disabled = std::collections::HashSet::new();
        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &none_disabled,
            &no_suppression(),
        );
        let suppress = actions
            .iter()
            .find(|a| a.title == "Suppress S100 with a noqa comment")
            .unwrap_or_else(|| panic!("expected suppress action, got {actions:?}"));
        assert_eq!(suppress.edits[0].new_text, "    # noqa: S100\n");
    }

    /// A check the document already silences offers nothing: neither its
    /// quick-fix nor a suppress action for a line that is already suppressed.
    #[test]
    fn check_actions_skip_a_diagnostic_a_noqa_already_silences() {
        use tcl_compiler::analyser::Analyser;
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        crate::install_surfaces();

        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let src = "set x [string repeat 1 2]\n# noqa: S100\nincr x\n";
        let cu = CompilationUnit::build_for(src, registry, false);
        let checks = run_all_checks(
            &cu,
            registry,
            Some(tcl_dialect::DialectProfile::find("tcl8.6").unwrap()),
        );
        let analysis = check_analysis(
            src,
            registry,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            tcl_lexer::LexerConfig::default(),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();
        assert!(
            checks.iter().any(|d| d.code == DiagCode::S100),
            "the check itself still fires; only its actions are withheld: {checks:?}"
        );
        let suppressed = Analyser::new()
            .analyse(src, "tcl8.6")
            .suppressed_lines
            .clone();

        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &std::collections::HashSet::new(),
            &suppressed,
        );
        assert!(
            actions.is_empty(),
            "a silenced S100 must leave no action behind: {actions:?}"
        );
    }

    #[test]
    fn check_actions_surface_irule5002_flow_fix() {
        // An unguarded `drop` fires IRULE5002 through the compiler-checks
        // pass (not the analyser's `AnalysisResult.diagnostics`), carrying an
        // "insert event disable all + return" fix.  The provider must lift it.
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        use tcl_lexer::LexerConfig;
        crate::install_surfaces();

        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let src = "when CLIENT_ACCEPTED { drop }\n";
        let profile = tcl_dialect::DialectProfile::irules();
        let cu = CompilationUnit::build_for_with_config(
            src,
            registry,
            false,
            LexerConfig::for_dialect("f5-irules"),
        )
        .with_interprocedural(registry, Some(profile));
        let checks = run_all_checks(&cu, registry, Some(profile));
        let analysis = check_analysis(
            src,
            registry,
            profile,
            LexerConfig::for_dialect("f5-irules"),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();
        assert!(
            checks
                .iter()
                .any(|d| d.code == DiagCode::Irule5002 && !d.fixes.is_empty()),
            "expected an IRULE5002 check with a fix, got {checks:?}",
        );

        let none_disabled = std::collections::HashSet::new();
        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &none_disabled,
            &no_suppression(),
        );
        let fix = actions
            .iter()
            .find(|a| a.title == "Add 'event disable all' + 'return'");
        assert!(fix.is_some(), "expected IRULE5002 quick-fix in {actions:?}");
        let fix = fix.unwrap();
        assert_eq!(fix.kind, ActionKind::QuickFix);
        assert_eq!(fix.edits.len(), 1);
        assert_eq!(fix.edits[0].new_text, "\n    event disable all\n    return");
        // Insertion (zero-width range) right after the `drop` command.
        assert_eq!(fix.edits[0].range.start_line, fix.edits[0].range.end_line);
        assert_eq!(
            fix.edits[0].range.start_character,
            fix.edits[0].range.end_character,
        );
    }

    /// A shimmering `incr` on a String variable fires S100 with no
    /// `CodeFix` attached (there is no generally-safe automatic rewrite —
    /// see `build_shimmer_noqa_suppress_action`'s doc comment), so the
    /// provider must synthesise the suppress action itself rather than
    /// only lifting `diag.fixes`.
    #[test]
    fn check_actions_surface_shimmer_noqa_suppress_action() {
        use tcl_compiler::compilation_unit::CompilationUnit;
        use tcl_compiler::compiler_checks::run_all_checks;
        crate::install_surfaces();

        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let src = "set x [string repeat 1 2]\nincr x\n";
        let cu = CompilationUnit::build_for(src, registry, false);
        let checks = run_all_checks(
            &cu,
            registry,
            Some(tcl_dialect::DialectProfile::find("tcl8.6").unwrap()),
        );
        let analysis = check_analysis(
            src,
            registry,
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
            tcl_lexer::LexerConfig::default(),
        );
        let current = DiagnosticEditSource::for_analysis(src, &analysis).unwrap();
        let s100 = checks
            .iter()
            .find(|d| d.code == DiagCode::S100)
            .unwrap_or_else(|| panic!("expected an S100 check, got {checks:?}"));
        assert!(
            s100.fixes.is_empty(),
            "S100 should carry no diag-level CodeFix — this test exercises the synthetic path"
        );

        let none_disabled = std::collections::HashSet::new();
        let actions = check_diagnostic_actions(
            &current,
            whole_document_range(src),
            &checks,
            &none_disabled,
            &no_suppression(),
        );
        let suppress = actions
            .iter()
            .find(|a| a.title == "Suppress S100 with a noqa comment");
        assert!(
            suppress.is_some(),
            "expected an S100 noqa-suppress action, got {actions:?}"
        );
        let suppress = suppress.unwrap();
        assert_eq!(suppress.kind, ActionKind::QuickFix);
        assert_eq!(suppress.edits.len(), 1);
        assert_eq!(suppress.edits[0].new_text, "# noqa: S100\n");
        // Insertion (zero-width range) at the start of the `incr x` line —
        // one line above where the current baseline text puts `incr x`.
        assert_eq!(suppress.edits[0].range.start_line, 1);
        assert_eq!(suppress.edits[0].range.start_character, 0);
        assert_eq!(
            suppress.edits[0].range.start_line,
            suppress.edits[0].range.end_line
        );
        assert_eq!(
            suppress.edits[0].range.start_character,
            suppress.edits[0].range.end_character,
        );
    }

    #[test]
    fn empty_description_falls_back_to_diagnostic_message() {
        crate::install_surfaces();
        let mut r = Analyser::new().analyse("set x 1\n", "tcl8.6");
        r.diagnostics.clear();
        r.diagnostics.push(Diagnostic {
            subject: None,
            signed_data_group_comparison: None,
            code: DiagCode::W210,
            message: "Variable read before set".to_string(),
            severity: tcl_compiler::analyser::Severity::Warning,
            span: Span::new(0, 5),
            fixes: vec![CodeFix {
                span: Span::new(0, 5),
                new_text: "x".to_string(),
                description: String::new(), // No description.
                safety: tcl_compiler::analyser::FixSafety::RequiresReview,
            }],
        });
        let actions = code_actions(
            "set x 1\n",
            whole_document_range("set x 1\n"),
            Some(&r),
            &report_of(&r.diagnostics),
        );
        let qf: Vec<&CodeAction> = actions
            .iter()
            .filter(|a| a.kind == ActionKind::QuickFix)
            .collect();
        assert_eq!(qf.len(), 1);
        assert!(qf[0].title.contains("Variable read before set"));
    }

    #[test]
    fn extract_datagroup_surfaces_and_carries_definition() {
        crate::install_surfaces();
        let src = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n} elseif {$host eq \"c.com\"} {\n    pool web_pool\n}";
        let analysis = Analyser::new().analyse(src, "f5-irules");
        let cursor = LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 0,
        };
        let actions = code_actions(
            src,
            cursor,
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        let dg = actions
            .iter()
            .find(|a| a.title.to_lowercase().contains("data-group"))
            .expect("data-group action");
        let def = dg
            .data_group_definition
            .as_ref()
            .expect("data_group_definition payload");
        assert!(def.contains("ltm data-group internal"), "{def:?}");
        assert!(def.contains("type string"), "{def:?}");
    }

    #[test]
    fn extract_variable_surfaces_with_selection() {
        crate::install_surfaces();
        let src = "set x [string length $name]";
        let analysis = analyse(src);
        // Select the `[string length $name]` value (cols 6..27).
        let range = LspRange {
            start_line: 0,
            start_character: 6,
            end_line: 0,
            end_character: 27,
        };
        let actions = code_actions(
            src,
            range,
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        assert!(
            actions.iter().any(|a| {
                a.kind == ActionKind::RefactorExtract && a.title.to_lowercase().contains("variable")
            }),
            "{actions:?}",
        );
    }

    #[test]
    fn fix_attached_to_diagnostic_surfaces_as_action() {
        crate::install_surfaces();
        // A current source analysis carries the isolated fix-lifting fixture.
        // This checks transport; semantic fix permission remains its issuer's.
        let mut r = Analyser::new().analyse("set x 1\n", "tcl8.6");
        r.diagnostics.clear();
        r.diagnostics.push(Diagnostic {
            subject: None,
            signed_data_group_comparison: None,
            code: DiagCode::W210,
            message: "Variable read before set".to_string(),
            severity: tcl_compiler::analyser::Severity::Warning,
            span: Span::new(0, 5),
            fixes: vec![CodeFix {
                span: Span::new(0, 5),
                new_text: "set var 0".to_string(),
                description: "Initialise `var`".to_string(),
                safety: tcl_compiler::analyser::FixSafety::RequiresReview,
            }],
        });
        let actions = code_actions(
            "set x 1\n",
            whole_document_range("set x 1\n"),
            Some(&r),
            &report_of(&r.diagnostics),
        );
        let qf: Vec<&CodeAction> = actions
            .iter()
            .filter(|a| a.kind == ActionKind::QuickFix)
            .collect();
        assert_eq!(qf.len(), 1, "{actions:?}");
        assert_eq!(qf[0].title, "Initialise `var`");
        assert_eq!(qf[0].edits.len(), 1);
        assert_eq!(qf[0].edits[0].new_text, "set var 0");
    }

    #[test]
    fn fn_package_require_offered_on_a_fully_qualified_head() {
        crate::install_surfaces();
        // A leading `::` is how library code writes a call unambiguously.
        // Splitting on `::` without stripping it first yields an empty
        // namespace component, which matches nothing at all.
        let titles = package_titles("::http::foo $x\n", at(0, 4));
        assert!(
            titles.iter().any(|t| t == "Add 'package require http'"),
            "{titles:?}"
        );
    }

    #[test]
    fn fp_inline_refuses_a_braced_argument_that_is_not_a_plain_word() {
        crate::install_surfaces();
        // `f {a b}` passes the *value* `a b`, not the four characters
        // `{a b}`.  Splicing the written word makes the body print the
        // braces, so the transform declines and says why.
        let src = "proc f {p} { puts $p }\nf {a b}\n";
        let reason = inline_outcome(src, 1).unwrap_err();
        assert!(reason.contains("inert literal"), "{reason}");
    }

    #[test]
    fn fp_package_require_not_offered_for_a_locally_defined_command() {
        crate::install_surfaces();
        // Defined above, called below: resolution settles the call, so no
        // unknown-command diagnostic covers the head and no package is
        // suggested for it.
        let src = "proc http::geturl {} {}\nhttp::geturl\n";
        assert_eq!(
            package_titles(src, at(1, 2)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_inside_a_braced_word() {
        crate::install_surfaces();
        let src = "set example {http::geturl}\n";
        assert_eq!(
            package_titles(src, at(0, 16)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_inside_a_comment() {
        crate::install_surfaces();
        let src = "# Documentation: http::geturl\n";
        assert_eq!(
            package_titles(src, at(0, 20)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_inside_a_quoted_string() {
        crate::install_surfaces();
        let src = "set example \"http::geturl\"\n";
        assert_eq!(
            package_titles(src, at(0, 16)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_on_a_definition_name() {
        crate::install_surfaces();
        // The name word of a `proc` is a definition, not an invocation — and
        // the file is defining the very command a package would provide.
        let src = "proc http::geturl {} {}\n";
        assert_eq!(
            package_titles(src, at(0, 8)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_on_an_argument_word() {
        crate::install_surfaces();
        // `http::geturl` here is data passed to `dict set`, not a call.
        let src = "dict set docs command http::geturl\n";
        assert_eq!(
            package_titles(src, at(0, 25)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn fp_package_require_not_offered_when_the_package_is_already_required() {
        crate::install_surfaces();
        let src = "package require http\nhttp::foo\n";
        assert!(
            !package_titles(src, at(1, 2))
                .iter()
                .any(|t| t.contains("require http'")),
            "http is already required"
        );
    }

    #[test]
    fn if_to_switch_surfaces_at_cursor() {
        crate::install_surfaces();
        let src = "if {$x eq \"a\"} {\n    puts 1\n} elseif {$x eq \"b\"} {\n    puts 2\n}";
        let analysis = analyse(src);
        let cursor = LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 0,
        };
        let actions = code_actions(
            src,
            cursor,
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        assert!(
            actions
                .iter()
                .any(|a| a.title.to_lowercase().contains("switch")),
            "{actions:?}",
        );
    }

    /// The refactor code actions reach control flow inside an
    /// `apply` lambda body too.  `apply`'s literal is
    /// `ArgRole::LambdaLiteral`, so the descent has to split it rather than
    /// re-segment the whole `{argList body}` blob — which read `{m}` as a
    /// command name and left every `body_words`-backed action silently
    /// unavailable in there.
    #[test]
    fn if_to_switch_surfaces_inside_an_apply_lambda_body() {
        crate::install_surfaces();
        let src = "proc handler {} {\n    apply {{m} {\n        if {$m eq \"GET\"} {\n            puts get\n        } elseif {$m eq \"POST\"} {\n            puts post\n        }\n    }} $x\n}\n";
        let analysis = analyse(src);
        // Cursor on the `if` inside the lambda body (line 2, col 8).
        let cursor = LspRange {
            start_line: 2,
            start_character: 8,
            end_line: 2,
            end_character: 8,
        };
        let actions = code_actions(
            src,
            cursor,
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        assert!(
            actions
                .iter()
                .any(|a| a.title.to_lowercase().contains("switch")),
            "{actions:?}",
        );
    }

    #[test]
    fn multiple_fixes_on_one_diagnostic_each_become_an_action() {
        crate::install_surfaces();
        let mut r = Analyser::new().analyse("set x 1\n", "tcl8.6");
        r.diagnostics.clear();
        r.diagnostics.push(Diagnostic {
            subject: None,
            signed_data_group_comparison: None,
            code: DiagCode::W210,
            message: "msg".to_string(),
            severity: tcl_compiler::analyser::Severity::Warning,
            span: Span::new(0, 5),
            fixes: vec![
                CodeFix {
                    span: Span::new(0, 5),
                    new_text: "a".into(),
                    description: "A".into(),
                    safety: tcl_compiler::analyser::FixSafety::RequiresReview,
                },
                CodeFix {
                    span: Span::new(0, 5),
                    new_text: "b".into(),
                    description: "B".into(),
                    safety: tcl_compiler::analyser::FixSafety::RequiresReview,
                },
            ],
        });
        let actions = code_actions(
            "set x 1\n",
            whole_document_range("set x 1\n"),
            Some(&r),
            &report_of(&r.diagnostics),
        );
        let titles: Vec<&str> = actions
            .iter()
            .filter(|a| a.kind == ActionKind::QuickFix)
            .map(|a| a.title.as_str())
            .collect();
        assert_eq!(titles.len(), 2);
        assert!(titles.contains(&"A") && titles.contains(&"B"));
    }

    #[test]
    fn no_action_when_range_outside_diagnostic() {
        crate::install_surfaces();
        let mut r = Analyser::new().analyse("set x 1\n", "tcl8.6");
        r.diagnostics.clear();
        r.diagnostics.push(Diagnostic {
            subject: None,
            signed_data_group_comparison: None,
            code: DiagCode::W210,
            message: "msg".to_string(),
            severity: tcl_compiler::analyser::Severity::Warning,
            span: Span::new(0, 5),
            fixes: vec![CodeFix {
                span: Span::new(0, 5),
                new_text: "fix".to_string(),
                description: "Fix".to_string(),
                safety: tcl_compiler::analyser::FixSafety::RequiresReview,
            }],
        });
        // Request range on line 99 — far away from the
        // diagnostic's line 0.
        let far_range = LspRange {
            start_line: 99,
            start_character: 0,
            end_line: 99,
            end_character: 10,
        };
        assert_eq!(
            code_actions("set x 1\n", far_range, Some(&r), &report_of(&r.diagnostics)),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn no_actions_when_analyser_has_no_diagnostics_with_fixes() {
        crate::install_surfaces();
        // Run the actual analyser; with a clean source no
        // fixable diagnostics fire and the result is empty.
        let mut a = Analyser::new();
        let analysis = a.analyse("set x 1\nputs $x\n", "tcl8.6").clone();
        let actions = code_actions(
            "set x 1\nputs $x\n",
            whole_document_range("set x 1\nputs $x\n"),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        // No diagnostic fixes → no quick-fix actions (range-based refactors
        // like extract-proc may still be offered for the selection).
        assert!(
            !actions.iter().any(|a| a.kind == ActionKind::QuickFix),
            "{actions:?}",
        );
    }

    #[test]
    fn package_require_action_inserts_between_original_terminated_commands() {
        crate::install_surfaces();
        let cases = [
            (
                "package require existing; http::get /resource\n",
                "package require existing;package require http\n http::get /resource\n",
            ),
            (
                "package require existing\nhttp::get /resource\n",
                "package require existing\npackage require http\nhttp::get /resource\n",
            ),
            (
                "package require existing; # retained comment\nhttp::get /resource\n",
                "package require existing;package require http\n # retained comment\nhttp::get /resource\n",
            ),
            (
                "package \\\n require existing\nhttp::get /resource\n",
                "package \\\n require existing\npackage require http\nhttp::get /resource\n",
            ),
        ];
        for (source, expected) in cases {
            let cursor = u32::try_from(source.find("http::get").unwrap()).unwrap();
            let position = LineIndex::new(source).position_at_utf16(cursor, source);
            let actions = package_actions(source, at(position.line, position.character.get()));
            let action = actions
                .iter()
                .find(|action| action.title == "Add 'package require http'")
                .expect("the original unresolved namespaced head supports the package action");
            assert_eq!(apply_single_edit(source, action), expected, "{source:?}");
        }
    }

    #[test]
    fn package_require_offered_from_an_editor_supplied_diagnostic() {
        crate::install_surfaces();
        // A textual editor diagnostic carries no original issuer. The
        // genuine analysis subject, when present, independently supports
        // the suggestion; removing it must leave no native fallback.
        let src = "http::foo $x\n";
        let registry = tcl_registry::CommandRegistry::build_default();
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, "tcl9.0").clone();
        let context = vec![ContextDiagnostic {
            data: None,
            code: "W123".to_string(),
            message: "Unknown command 'http::foo'".to_string(),
            range: at(0, 0),
        }];
        let actions = package_require_actions(src, at(0, 2), &registry, Some(&analysis), &context);
        assert!(
            actions
                .iter()
                .any(|a| a.title == "Add 'package require http'"),
            "{actions:?}"
        );
    }

    #[test]
    fn retarget_newlines_rewrites_inserted_text_onto_the_documents_eol() {
        crate::install_surfaces();
        // The builders compose with `\n`; on a CRLF document every newline an
        // action inserts must be `\r\n`, or a "Generate docstring" / "Extract
        // into variable" quietly mixes terminators into the file.
        let src = "proc  p {a  b} {\r\nputs $b\r\n}\r\n";
        let analysis = analyse(src);
        let range = LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 0,
            end_character: 16,
        };
        let mut actions = code_actions(
            src,
            range,
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        assert!(
            actions
                .iter()
                .any(|a| a.edits.iter().any(|e| e.new_text.contains('\n'))),
            "fixture must produce at least one multi-line insertion: {actions:?}",
        );
        retarget_newlines(&mut actions, "\r\n");
        for action in &actions {
            for edit in &action.edits {
                assert!(
                    !edit.new_text.replace("\r\n", "").contains('\n'),
                    "{}: bare LF survived in {:?}",
                    action.title,
                    edit.new_text,
                );
                assert!(
                    !edit.new_text.replace("\r\n", "").contains('\r'),
                    "{}: bare CR survived in {:?}",
                    action.title,
                    edit.new_text,
                );
            }
        }
    }

    /// The candidate set is the grammar *in force*, not the pack's whole
    /// vocabulary: `summary` is a `hover` word, so a typo of it inside a
    /// `command` body must not resolve to it.
    #[test]
    fn the_candidate_vocabulary_is_the_grammar_in_force() {
        crate::install_surfaces();
        let src = "speclib mylib 1 {\n    command mylib::x {\n        hover {\n            sumary {x}\n        }\n    }\n}\n";
        let diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                src,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                4,
                "sumary",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(src, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown property `sumary` dropped".to_owned(),
            range: LspRange {
                start_line: 3,
                start_character: 0,
                end_line: 3,
                end_character: 22,
            },
        }];
        let actions = spec_pack_quick_fixes(src, &Analyser::new().analyse(src, "spectcl"), &diags);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].edits[0].new_text, "summary");

        // The same misspelling one level out has no `summary` to reach.
        let outer = "speclib mylib 1 {\n    command mylib::x {\n        sumary {x}\n    }\n}\n";
        let outer_diags = vec![ContextDiagnostic {
            data: SpecPackNoticeSubject::from_loader(
                outer,
                tcl_lexer::LexerConfig::for_file_grammar(
                    tcl_lsp_core::profile_for_dialect("spectcl").grammar,
                ),
                3,
                "sumary",
                SpecPackNoticeKind::Property,
            )
            .and_then(|subject| {
                ContextDiagnosticData::from_spec_pack_notice(
                    &subject,
                    &Analyser::new().analyse(outer, "spectcl"),
                )
            }),
            code: SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
            message: "unknown property `sumary` dropped".to_owned(),
            range: LspRange {
                start_line: 2,
                start_character: 0,
                end_line: 2,
                end_character: 18,
            },
        }];
        assert!(
            !spec_pack_quick_fixes(
                outer,
                &Analyser::new().analyse(outer, "spectcl"),
                &outer_diags
            )
            .iter()
            .any(|a| a.edits[0].new_text == "summary")
        );
    }

    #[test]
    fn tn_package_require_not_offered_for_a_bare_unknown_command() {
        crate::install_surfaces();
        // `frobnicate` is unresolved, but its name carries no evidence about
        // which package would define it. Guessing from a textual resemblance
        // is exactly the behaviour the namespace gate replaced.
        assert_eq!(
            package_titles("frobnicate 1\n", at(0, 2)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_for_a_dynamic_head() {
        crate::install_surfaces();
        // `$cmd` is recorded as an invocation, but its written name is not
        // the command that will run, so matching it against a package
        // catalogue is meaningless.
        assert_eq!(
            package_titles("set cmd http::geturl\n$cmd\n", at(1, 1)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_for_a_resolved_builtin() {
        crate::install_surfaces();
        // `puts` resolves in the registry, so nothing is unresolved here.
        assert_eq!(
            package_titles("puts hello\n", at(0, 1)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_for_a_short_prefix() {
        crate::install_surfaces();
        assert_eq!(
            package_titles("x::y\n", at(0, 0)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_for_an_unregistered_namespace() {
        crate::install_surfaces();
        // `myapp` names no package in the registry catalogue, so there is
        // nothing evidence-backed to suggest — a project's own namespace
        // must never be read as a missing dependency.
        assert_eq!(
            package_titles("myapp::helper x\n", at(0, 2)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_under_a_dynamic_provider() {
        crate::install_surfaces();
        // A computed `package require` may register the command at run time,
        // which is the same reason W123 stands down in such a file.
        let src = "set p http\npackage require $p\nhttp::foo\n";
        assert_eq!(
            package_titles(src, at(2, 2)),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn tn_package_require_not_offered_without_an_analysis() {
        crate::install_surfaces();
        // No analysis, no evidence — the provider declines rather than
        // falling back to scanning the text.
        let registry = tcl_registry::CommandRegistry::build_default();
        assert_eq!(
            package_require_actions("http::foo\n", at(0, 2), &registry, None, &[]),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn tp_inline_does_not_substitute_prefix_sharing_name() {
        crate::install_surfaces();
        // Issue 179: a naive `replace("$n", …)` corrupts `$nn`. tclsh 8.6.18 and
        // 9.0.4: a free `$nn` is the proc's unset local, so the call fails and
        // inlining refuses; as a second parameter each reference binds its own.
        let src = "proc g {n} { puts $nn$n }\ng 5\n";
        assert!(inline_outcome(src, 1).is_err());
        let src = "proc g {n nn} { list $nn $n }\ng 5 6\n";
        assert_eq!(inline_outcome(src, 1).unwrap(), "list 6 5");
    }

    #[test]
    fn tp_inline_substitutes_braced_var_reference() {
        crate::install_surfaces();
        // tclsh 8.6.18 and 9.0.4: a free `${pq}` fails in the proc but would read
        // the caller's variable once inlined; bound, `${p}${pq}` gives 98.
        let src = "proc h {p} { puts ${p}${pq} }\nh 9\n";
        assert!(inline_outcome(src, 1).is_err());
        let src = "proc h {p pq} { puts ${p}${pq} }\nh 9 8\n";
        assert_eq!(inline_outcome(src, 1).unwrap(), "puts 98");
    }

    #[test]
    fn tp_package_require_offered_on_an_unresolved_command_head() {
        crate::install_surfaces();
        // The one shape that is real evidence: an executable command head
        // the resolver could not satisfy, whose leading namespace exactly
        // names a package the registry knows.
        let src = "http::foo $x\n";
        let actions = package_actions(src, at(0, 2));
        assert_eq!(
            actions.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(),
            vec!["Add 'package require http'"],
            "{actions:?}"
        );
        assert_eq!(actions[0].edits[0].new_text, "package require http\n");
        assert_eq!(actions[0].edits[0].range.start_line, 0);
    }

    #[test]
    fn w115_action_ignores_braced_and_quoted_pseudo_comments() {
        crate::install_surfaces();
        for src in [
            "set payload {# pseudo \\\nputs live}\n",
            "set payload \"# pseudo \\\nputs live\"\n",
            "set marker \"noqa\"; # ordinary comment \\\nputs live\n",
        ] {
            let analysis = analyse(src);
            let actions = code_actions(
                src,
                whole_document_range(src),
                Some(&analysis),
                &report_of(&analysis.diagnostics),
            );
            assert!(
                !actions
                    .iter()
                    .any(|action| action.title == "Convert to per-line comments"),
                "pseudo-comment offered W115 action: {actions:?}"
            );
        }
    }

    #[test]
    fn w115_action_never_replaces_a_command_prefix_beside_a_body_comment() {
        crate::install_surfaces();
        // naming.core.original-comment-source-context
        // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
        let source = "if 1 {# inline \\\nputs hidden\n}\n";
        let analysis = analyse(source);
        assert!(
            !code_actions(
                source,
                whole_document_range(source),
                Some(&analysis),
                &style_report(source, &analysis)
            )
            .iter()
            .any(|action| action.title == "Convert to per-line comments")
        );
    }

    #[test]
    fn w115_action_uses_actual_schema_and_complete_original_unicode_lines() {
        crate::install_surfaces();
        // naming.core.original-comment-source-context
        // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
        let source = "hold-script {\n    # café 😀 \\\n    puts 😀\n}\n";
        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.insert(tcl_registry::CommandSpec {
            name: "hold-script",
            arity: tcl_registry::Arity::exact(1),
            arg_roles: &[(0, tcl_registry::ArgRole::Body)],
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let profile = tcl_lsp_core::profile_for_dialect("tcl8.6");
        let config = tcl_lexer::LexerConfig {
            strict_quoting: true,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        let analysis = check_analysis(source, &registry, profile, config);
        let range = LspRange {
            start_line: 1,
            start_character: 4,
            end_line: 1,
            end_character: 4,
        };
        let actions = code_actions(
            source,
            range,
            Some(&analysis),
            &style_report(source, &analysis),
        );
        let action = actions
            .iter()
            .find(|action| action.title == "Convert to per-line comments")
            .unwrap();
        assert_eq!(action.edits.len(), 1);
        assert_eq!(
            action.edits[0].range,
            LspRange {
                start_line: 1,
                start_character: 0,
                end_line: 2,
                end_character: 11
            }
        );
        assert_eq!(action.edits[0].new_text, "    # café 😀\n    # puts 😀");
        assert!(
            !code_actions(
                &format!("{source} "),
                range,
                Some(&analysis),
                &style_report(source, &analysis)
            )
            .iter()
            .any(|action| action.title == "Convert to per-line comments")
        );
    }

    #[test]
    fn w120_surfaces_add_package_require_action() {
        crate::install_surfaces();
        // The analyser emits W120 (with a CodeFix) for a
        // package-gated command used without `package require`;
        // the code-actions provider lifts that fix into an
        // `Add 'package require ...'` action.
        let src = "tcl::idna decode example.com\n";
        let mut a = Analyser::new();
        let analysis = a.analyse(src, "tcl9.0").clone();
        assert!(
            analysis
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::W120),
            "expected W120 from {:?}",
            analysis.diagnostics,
        );
        let actions = code_actions(
            src,
            whole_document_range(src),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        let add = actions
            .iter()
            .find(|a| a.title.starts_with("Add 'package require"));
        assert!(
            add.is_some(),
            "expected package-require action in {actions:?}"
        );
        let act = add.unwrap();
        assert_eq!(act.edits.len(), 1);
        assert_eq!(act.edits[0].new_text, "package require tcl::idna\n");
        // Insertion at the top of the file (line 0, col 0).
        assert_eq!(act.edits[0].range.start_line, 0);
        assert_eq!(act.edits[0].range.start_character, 0);
    }

    #[test]
    fn w213_action_inserts_after_unset_keyword() {
        crate::install_surfaces();
        // Verify the insertion point is exactly after the 5
        // chars of `unset` — splicing produces a syntactically
        // correct `unset -nocomplain xs` command.
        let src = "proc foo {} { unset xs }\n";
        let mut a = Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        let actions = code_actions(
            src,
            whole_document_range(src),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        let act = actions
            .iter()
            .find(|a| a.title == "Add '-nocomplain' to unset")
            .expect("expected unset action");
        // Apply the edit and check the result.
        let edit = &act.edits[0];
        let line0 = src.lines().nth(edit.range.start_line as usize).unwrap();
        let chars: Vec<char> = line0.chars().collect();
        let col = edit.range.start_character as usize;
        let before: String = chars[..col].iter().collect();
        let after: String = chars[col..].iter().collect();
        let spliced = format!("{before}{}{after}", edit.new_text);
        assert!(
            spliced.contains("unset -nocomplain xs"),
            "spliced line: {spliced}",
        );
    }

    #[test]
    fn w213_emits_unset_nocomplain_action() {
        crate::install_surfaces();
        // Confirm the analyser emits W213 on `unset xs` inside a
        // proc where `xs` is possibly undefined, then verify the
        // provider surfaces the `-nocomplain` quick-fix.
        let src = "proc foo {} { unset xs }\n";
        let mut a = Analyser::new();
        let analysis = a.analyse(src, "tcl8.6").clone();
        assert!(
            analysis
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::W213),
            "expected W213 from {:?}",
            analysis.diagnostics,
        );
        let actions = code_actions(
            src,
            whole_document_range(src),
            Some(&analysis),
            &report_of(&analysis.diagnostics),
        );
        let nocomplain = actions
            .iter()
            .find(|a| a.title == "Add '-nocomplain' to unset");
        assert!(nocomplain.is_some(), "expected quick-fix in {actions:?}");
        let act = nocomplain.unwrap();
        assert_eq!(act.edits.len(), 1);
        assert_eq!(act.edits[0].new_text, " -nocomplain");
        // The edit is an insertion (zero-width range).
        assert_eq!(
            act.edits[0].range.start_character,
            act.edits[0].range.end_character,
        );
    }

    #[test]
    fn w302_action_applies_after_a_multiline_body() {
        crate::install_surfaces();
        let src = "catch {\n    error oops\n}\n";
        let actions = catch_result_actions(src);
        assert_eq!(
            apply_single_edit(src, &actions[0]),
            "catch {\n    error oops\n} result\n"
        );
    }

    #[test]
    fn w302_action_applies_before_a_trailing_comment() {
        crate::install_surfaces();
        let src = "catch {error oops} ;# best effort\n";
        let actions = catch_result_actions(src);
        assert_eq!(
            apply_single_edit(src, &actions[0]),
            "catch {error oops} result ;# best effort\n"
        );
    }

    #[test]
    fn w302_action_applies_to_a_nested_catch_on_a_later_line() {
        crate::install_surfaces();
        // A catch that is neither on line 0 nor at column 0 — the anchor is
        // an absolute offset from the argument token, not a line-relative
        // guess.
        let src = "proc f {} {\n    catch {error oops}\n}\n";
        let actions = catch_result_actions(src);
        assert_eq!(
            apply_single_edit(src, &actions[0]),
            "proc f {} {\n    catch {error oops} result\n}\n"
        );
    }

    #[test]
    fn w302_action_does_not_overshoot_an_empty_body() {
        crate::install_surfaces();
        let src = "catch {}\n";
        let actions = catch_result_actions(src);
        assert_eq!(apply_single_edit(src, &actions[0]), "catch {} result\n");
    }

    #[test]
    fn w302_options_action_applies_after_the_body() {
        crate::install_surfaces();
        let src = "catch { puts hi }\n";
        let actions = catch_result_actions(src);
        assert_eq!(
            apply_single_edit(src, &actions[1]),
            "catch { puts hi } result options\n"
        );
    }

    #[test]
    fn w302_result_action_applies_after_the_body() {
        crate::install_surfaces();
        // The diagnostic anchors at the `catch` word, so a provider that
        // reconstructs the insertion point from the diagnostic's end
        // produces `catch result { puts hi }` — a catch of the script
        // `result`.
        let src = "catch { puts hi }\n";
        let actions = catch_result_actions(src);
        assert_eq!(actions.len(), 2, "{actions:?}");
        assert_eq!(
            apply_single_edit(src, &actions[0]),
            "catch { puts hi } result\n"
        );
    }
}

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

mod context_actions {
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_lexer::SourceImage;
    use tcl_lsp_core::code_actions::{
        CodeAction, ContextDiagnostic, ContextDiagnosticData,
        context_diagnostic_actions_in_analysis, profiles_action,
    };

    fn issued(source: &str, dialect: &str, code: &str) -> (AnalysisResult, ContextDiagnostic) {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
        issued_in_analysis(source, analysis, None, code)
    }

    fn issued_logical(source: &str, code: &str) -> (AnalysisResult, ContextDiagnostic) {
        let mut profile = tcl_dialect::DialectProfile::projected_from_point(
            "logical-source-diagnostic-actions",
            &[],
            "Logical source diagnostic actions",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        );
        // An explicit authored C value axis in a Logical model supplies no
        // current native C or Jim naming recipe or handler entry.
        profile.runtime_base = Some(tcl_dialect::TclVersion::V8_6);
        let profile = profile.intern();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        assert!(dialect.native_name_protocol().is_none());
        let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
            logical_source_input: Some(input.clone()),
            invocation_dialect: Some(dialect),
            ..Default::default()
        };
        let analysis = tcl_compiler::analyser::Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        assert!(analysis.allows_retained_logical_declaration_advice());
        issued_in_analysis(source, analysis, Some(&entry), code)
    }

    fn issued_in_analysis(
        source: &str,
        analysis: AnalysisResult,
        entry: Option<&tcl_compiler::command_binding::SourceAnalysisEntry>,
        code: &str,
    ) -> (AnalysisResult, ContextDiagnostic) {
        let registry = analysis.resolved_registry().unwrap();
        let profile = analysis.resolved_profile().unwrap();
        let input = analysis
            .resolved_input
            .as_ref()
            .expect("actual retained analysis input");
        let cu = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
            source,
            tcl_compiler::compilation_unit::UnitBuildOptions {
                registry,
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            entry,
            input,
        )
        .with_interprocedural(registry, Some(profile));
        let diagnostics =
            tcl_compiler::compiler_checks::run_all_checks(&cu, registry, Some(profile));
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing {code}: {diagnostics:?}"));
        let data = ContextDiagnosticData::from_compiler_diagnostic(diagnostic)
            .expect("original issuer context");
        let wire = data.to_value();
        let data = ContextDiagnosticData::from_value(&wire, code).expect("retained wire subject");
        let diagnostic = ContextDiagnostic {
            code: code.to_owned(),
            message: diagnostic.message.clone(),
            data: Some(data),
            range: tcl_lsp_core::definition::span_to_range(
                source,
                &tcl_lexer::LineIndex::new(source),
                diagnostic.span,
            ),
        };
        (analysis, diagnostic)
    }

    fn actions(
        source: &str,
        analysis: &AnalysisResult,
        diagnostic: &ContextDiagnostic,
    ) -> Vec<CodeAction> {
        context_diagnostic_actions_in_analysis(
            source,
            analysis,
            analysis.resolved_registry().unwrap(),
            std::slice::from_ref(diagnostic),
        )
    }

    #[test]
    fn conditional_collection_advice_mints_one_not_preferred_bootstrap_subject() {
        crate::install_surfaces();
        let source = "when HTTP_REQUEST {HTTP::payload}";
        let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
        let context = environment.default_context_registry();
        let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            environment.analyser_profile(),
            environment.unit_profile(),
            context.clone(),
            config,
        );
        let unit = std::sync::Arc::new(
            tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
                source,
                tcl_compiler::compilation_unit::UnitBuildOptions {
                    registry: context.commands(),
                    defer_top_level: false,
                    config,
                    dialect: Some(environment.unit_profile()),
                    external_call_sites: None,
                    declared_commands: None,
                },
                None,
                &input,
            ),
        );
        let mut analyser = tcl_compiler::analyser::Analyser::new().with_resolved_input(input);
        analyser.set_cu_override(unit.clone());
        let analysis = analyser.analyse(source, environment.analyser_profile().name);
        let diagnostics = tcl_compiler::compiler_checks::run_all_checks(
            &unit,
            context.commands(),
            Some(environment.unit_profile()),
        );
        let mut diagnostic = diagnostics
            .into_iter()
            .find(|row| row.code == tcl_core_types::DiagCode::Irule1006)
            .unwrap();
        let foreign = tcl_registry::model::resolve_known_environment("tcl8.6")
            .unwrap()
            .default_context_registry();
        for registry in [context.commands(), foreign.commands(), context.commands()] {
            tcl_compiler::compiler_checks::retain_diagnostic_source_context(
                &unit,
                registry,
                std::slice::from_mut(&mut diagnostic),
            );
            let data = ContextDiagnosticData::from_compiler_diagnostic(&diagnostic)
                .expect("conditional collection advice keeps a single-action subject");
            let projected = ContextDiagnostic {
                code: diagnostic.code.as_str().to_owned(),
                message: diagnostic.message.clone(),
                data: Some(data),
                range: tcl_lsp_core::definition::span_to_range(
                    source,
                    &tcl_lexer::LineIndex::new(source),
                    diagnostic.span,
                ),
            };
            let offered = actions(source, &analysis, &projected);
            assert_eq!(offered.len(), 1, "{offered:?}");
        }
    }

    #[test]
    fn hosted_helper_publication_keeps_unknown_name_geometry_unavailable() {
        crate::install_surfaces();
        let body = "when HTTP_REQUEST {set x [HTTP::query]; HTTP::respond 200 content $x}\n";
        for name in [
            "::html_encode",
            "::::html_encode",
            "N::other",
            ":other",
            "other\\u0061",
        ] {
            let source = format!("proc {{{name}}} {{value}} {{return $value}}\n{body}");
            let (analysis, diagnostic) = issued(&source, "f5-irules", "IRULE3001");
            assert!(
                actions(&source, &analysis, &diagnostic).is_empty(),
                "{name}"
            );
        }
        let source = format!("proc ::other {{value}} {{return $value}}\n{body}");
        let (analysis, diagnostic) = issued(&source, "f5-irules", "IRULE3001");
        assert_eq!(
            actions(&source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_bootstrap_actions_use_current_selected_handler_and_payload_metadata() {
        crate::install_surfaces();
        for (source, code) in [
            (
                "when HTTP_REQUEST_DATA {set value [HTTP::payload]}\n",
                "IRULE1005",
            ),
            (
                "when HTTP_RESPONSE {set marker 😀; HTTP::payload}\n",
                "IRULE1006",
            ),
        ] {
            let (analysis, mut diagnostic) = issued(source, "f5-irules", code);
            let expected = actions(source, &analysis, &diagnostic);
            assert!(!expected.is_empty(), "{code}");
            assert!(
                expected
                    .iter()
                    .all(|action| action.edits[0].new_text.contains("HTTP::collect"))
            );
            diagnostic.message =
                "TCP::collect in an unrelated event; counterfactual prose".to_owned();
            assert_eq!(actions(source, &analysis, &diagnostic), expected);
            assert_eq!(
                context_diagnostic_actions_in_analysis(
                    source,
                    &analysis,
                    tcl_lsp_core::registry_for_dialect("tcl8.6"),
                    std::slice::from_ref(&diagnostic)
                ),
                [] as [tcl_lsp_core::code_actions::CodeAction; 0]
            );
        }
    }

    #[test]
    fn original_context_diagnostic_currency_keeps_the_complete_availability_owner() {
        crate::install_surfaces();
        // naming.editor.original-diagnostic-edit-currency
        // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
        // A real source-only taint issuer supplies no Normal or Native effect grant.
        let source = "set x [gets stdin]\nsubst $x\n";
        let (analysis, diagnostic) = issued_logical(source, "T100");
        assert_ne!(
            actions(source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let input = analysis.resolved_input.as_ref().unwrap();
        let older_context = tcl_registry::model::resolve_environment("tcl8.4")
            .default_context_registry()
            .with_command_store(std::sync::Arc::clone(
                input.borrowed_context_registry().commands(),
            ));
        let older_input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            std::sync::Arc::new(older_context),
            input.lexer_config(),
        );
        assert!(std::sync::Arc::ptr_eq(
            input.borrowed_context_registry().commands(),
            older_input.borrowed_context_registry().commands(),
        ));
        assert_ne!(input, &older_input);
        let older = tcl_compiler::analyser::Analyser::new()
            .with_resolved_input(older_input)
            .analyse(source, input.analyser_profile().name);
        assert!(
            older.matches_original_source_image(
                &SourceImage::document(source),
                input.lexer_config()
            )
        );
        assert_eq!(
            actions(source, &older, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_diagnostic_actions_keep_typed_sink_and_source_when_prose_changes() {
        crate::install_surfaces();
        let source = "set x [gets stdin]\nset out [subst $x]\n";
        let (analysis, mut diagnostic) = issued_logical(source, "T100");
        let expected = actions(source, &analysis, &diagnostic);
        assert_eq!(expected.len(), 1, "{expected:?}");
        assert_eq!(expected[0].edits[0].new_text, " -nocommands");
        diagnostic.message = "Tainted $other flows into eval; presentation changed".to_owned();
        assert_eq!(actions(source, &analysis, &diagnostic), expected);
        diagnostic.data = None;
        assert_eq!(
            actions(source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_diagnostic_actions_refuse_stale_source_configuration_registry_and_range() {
        crate::install_surfaces();
        let source = "set x [gets stdin]\nsubst $x\n";
        let (mut analysis, diagnostic) = issued_logical(source, "T100");
        assert_ne!(
            actions(source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        assert_eq!(
            actions(&format!("{source}# changed\n"), &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut moved = diagnostic.clone();
        moved.range.start_character += 1;
        assert_eq!(
            actions(source, &analysis, &moved),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let mut forged = diagnostic.data.as_ref().unwrap().to_value();
        forged["kind"] = serde_json::json!("arbitrary source subject");
        assert!(ContextDiagnosticData::from_value(&forged, "T100").is_none());
        assert!(
            ContextDiagnosticData::from_value(
                &diagnostic.data.as_ref().unwrap().to_value(),
                "T101"
            )
            .is_none()
        );
        assert_eq!(
            context_diagnostic_actions_in_analysis(
                source,
                &analysis,
                tcl_lsp_core::registry_for_dialect("tcl9.1"),
                std::slice::from_ref(&diagnostic)
            ),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
        assert_eq!(
            actions(source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_native_taint_wrappers_do_not_infer_missing_evaluation_permission() {
        crate::install_surfaces();
        let source = "set x [gets stdin]\nputs $x\n";
        let (analysis, diagnostic) = issued(source, "tcl8.6", "T101");
        assert!(diagnostic.data.is_some());
        assert_eq!(
            actions(source, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }

    #[test]
    fn original_profile_actions_use_selected_context_and_ignore_reporting_names() {
        crate::install_surfaces();
        let source = "when HTTP_REQUEST {HTTP::respond 200 content ok}\n";
        let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "f5-irules");
        let registry = analysis
            .resolved_registry()
            .unwrap()
            .snapshot()
            .shared_registry();
        let expected =
            profiles_action(source, &analysis, &registry).expect("actual HTTP source metadata");
        for invocation in &mut analysis.command_invocations {
            invocation.name = "SSL::counterfactual".to_owned();
        }
        analysis.all_procs.clear();
        assert_eq!(
            profiles_action(source, &analysis, &registry),
            Some(expected)
        );
        assert!(profiles_action(&format!("{source}# changed"), &analysis, &registry).is_none());
        assert!(
            profiles_action(
                source,
                &analysis,
                tcl_lsp_core::registry_for_dialect("f5-tmsh")
            )
            .is_none()
        );
    }

    #[test]
    fn original_vendor_taint_helpers_use_declarations_instead_of_comments_or_proc_text() {
        crate::install_surfaces();
        let body = "when HTTP_REQUEST {set x [HTTP::query]; HTTP::respond 200 content $x}\n";
        let commented = format!("# proc html_encode is only a comment\n{body}");
        let (analysis, diagnostic) = issued(&commented, "f5-irules", "IRULE3001");
        // An inserted helper called as `[::html_encode $x]` is a direct proc
        // call (IRULE5005: iRules procs are invoked with `call`), and hosted
        // generation purposes remain unavailable, so nothing is offered.
        assert_eq!(
            actions(&commented, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
        let occupied = format!("proc {{html_encode}} {{value}} {{return $value}}\n{body}");
        let (analysis, diagnostic) = issued(&occupied, "f5-irules", "IRULE3001");
        assert_eq!(
            actions(&occupied, &analysis, &diagnostic),
            [] as [tcl_lsp_core::code_actions::CodeAction; 0]
        );
    }
}
