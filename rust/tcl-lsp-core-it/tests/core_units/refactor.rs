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

mod brace_expr {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{RefactorEdit, Refactoring, brace_expr};

    fn offset(source: &str, line: u32, character: u32) -> u32 {
        LineIndex::new(source).offset_at_utf16(line, tcl_lexer::Utf16Col::new(character), source)
    }

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let registry = tcl_registry::CommandRegistry::build_default();
        let analysis = super::lexical_analysis(source, &registry);
        brace_expr(source, cursor, &analysis)
    }

    fn assert_refused_unchanged(source: &str, action: &Refactoring) {
        assert_eq!(action.title, "Brace expr for safety and performance");
        assert_eq!(action.edits, [] as [RefactorEdit; 0]);
        assert_eq!(action.try_apply(source).unwrap(), source);
        assert!(action.disabled.as_deref().is_some_and(|reason| {
            reason.starts_with("missing-expression-evaluation-equivalence:")
        }));
    }

    #[test]
    fn braces_a_quoted_expr() {
        crate::install_surfaces();
        let src = "expr \"$a + $b\"\n";
        let action = run(src, offset(src, 0, 0)).expect("expr at cursor");
        assert_refused_unchanged(src, &action);
    }

    #[test]
    fn braces_a_bare_expr() {
        crate::install_surfaces();
        let src = "expr $a + $b\n";
        let action = run(src, offset(src, 0, 0)).expect("expr at cursor");
        assert_refused_unchanged(src, &action);
    }

    #[test]
    fn multi_arg_expr_bounded_by_quotes_is_braced_verbatim() {
        crate::install_surfaces();
        let src = "expr \"1\" + \"2\"\n";
        let action = run(src, offset(src, 0, 0)).expect("expr at cursor");
        assert_refused_unchanged(src, &action);
    }

    #[test]
    fn logical_expr_edit_consumes_the_complete_original_scalar_operand() {
        crate::install_surfaces();
        let source = "expr $left + ${right}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let action = brace_expr(source, 0, &analysis).unwrap();
        assert_refused_unchanged(source, &action);
        let mut missing = analysis;
        missing.resolved_input = None;
        assert!(brace_expr(source, 0, &missing).is_none());
    }

    #[test]
    fn already_braced_is_none() {
        crate::install_surfaces();
        let src = "expr {$a + $b}\n";
        assert!(run(src, offset(src, 0, 0)).is_none());
    }

    #[test]
    fn off_target_is_none() {
        crate::install_surfaces();
        let src = "set x 5\n";
        assert!(run(src, offset(src, 0, 0)).is_none());
    }

    #[test]
    fn original_brace_expr_keeps_exact_operands_and_declines_missing_equivalence() {
        crate::install_surfaces();
        for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
            let source = "expr \"1 + 2\"";
            let analysis = Analyser::new().analyse(source, profile);
            let action = brace_expr(source, 0, &analysis).unwrap_or_else(|| panic!("{profile}"));
            assert!(
                action.disabled.is_none(),
                "{profile}: {:?}",
                action.disabled
            );
            assert_eq!(action.try_apply(source).unwrap(), "expr {1 + 2}");
            assert!(brace_expr("# changed\nexpr \"1 + 2\"", 0, &analysis).is_none());
        }
        for source in ["expr \"$value + 2\"", "expr 1 + 2", "expr \"abs(1)\""] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let action = brace_expr(source, 0, &analysis).expect("current expression shape");
            assert_eq!(action.edits, [] as [RefactorEdit; 0]);
        }
    }
}

mod expression_parens {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::{parenthesise_expression, remove_redundant_parens};

    fn analysis(source: &str, dialect: &str) -> tcl_compiler::analyser::AnalysisResult {
        Analyser::new().analyse(source, dialect)
    }

    #[test]
    fn parenthesise_and_remove_round_trip() {
        crate::install_surfaces();
        let source = "if {$c & 0xff == 0x81 || ($d)} {puts x}";
        let a = analysis(source, "tcl8.6");
        let grouped = parenthesise_expression(source, 6, &a).unwrap();
        assert_eq!(
            grouped.try_apply(source).unwrap(),
            "if {($c & (0xff == 0x81)) || $d} {puts x}"
        );
        let trimmed = remove_redundant_parens(source, 6, &a).unwrap();
        assert_eq!(
            trimmed.try_apply(source).unwrap(),
            "if {$c & 0xff == 0x81 || $d} {puts x}"
        );
    }

    #[test]
    fn irules_word_operators_are_regrouped() {
        crate::install_surfaces();
        let source = "when HTTP_REQUEST { if { ([HTTP::uri] starts_with \"/a\") and not ($x) } { log local0. y } }";
        let a = analysis(source, "f5-irules");
        let cursor = u32::try_from(source.find("and").unwrap()).unwrap();
        let trimmed = remove_redundant_parens(source, cursor, &a).unwrap();
        assert!(
            trimmed
                .try_apply(source)
                .unwrap()
                .contains("{ [HTTP::uri] starts_with \"/a\" and not $x }"),
            "{}",
            trimmed.try_apply(source).unwrap()
        );
    }

    #[test]
    fn outside_an_expression_offers_nothing() {
        crate::install_surfaces();
        let source = "puts ($a)";
        let a = analysis(source, "tcl8.6");
        assert!(remove_redundant_parens(source, 6, &a).is_none());
    }
}

mod source_command {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::find_original_command_at;

    #[test]
    fn original_command_cursor_uses_actual_body_geometry_after_reports_are_erased() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-refactor-command-selection
        // docs/design/analysis/name-resolution-proofs/original-refactor-command-selection.md
        for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let source = "proc p {} {\n    set timeout 30\n    puts $timeout\n}\np";
            let mut analysis = Analyser::new().analyse(source, engine);
            analysis.all_procs.clear();
            analysis.command_invocations.clear();
            analysis.global_scope.variables.clear();
            let cursor = u32::try_from(source.find("set timeout").unwrap()).unwrap();
            let command = find_original_command_at(source, cursor, &analysis).unwrap();
            assert_eq!(command.span.start(), cursor, "{engine}");
            assert_eq!(command.name(), "set", "{engine}");
            assert_eq!(command.texts, ["set", "timeout", "30"], "{engine}");
            assert!(
                find_original_command_at(&source.replace("30", "31"), cursor, &analysis).is_none(),
                "complete source currency remains required for {engine}"
            );
        }
    }

    #[test]
    fn original_command_cursor_keeps_complete_prefix_before_an_unavailable_tail() {
        crate::install_surfaces();
        let source = "puts ${source}\nputs ${unfinished";
        let analysis = Analyser::new().analyse(source, "tcl");
        let command = find_original_command_at(source, 0, &analysis)
            .expect("the earlier complete original command");
        assert_eq!(command.name(), "puts");
        assert_eq!(
            &source[command.execution_span(source).as_range()],
            "puts ${source}"
        );
        assert!(find_original_command_at(&format!("#{source}"), 0, &analysis).is_none());
    }

    #[test]
    fn original_command_cursor_keeps_lambda_and_substitution_extents_separate() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-refactor-command-selection
        // docs/design/analysis/name-resolution-proofs/original-refactor-command-selection.md
        let source = "apply {{arg} {set local [list $arg]; return $local}} VALUE";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.command_invocations.clear();
        for (needle, expected) in [
            ("set local", "set"),
            ("list $arg", "list"),
            ("return $local", "return"),
        ] {
            let cursor = u32::try_from(source.find(needle).unwrap()).unwrap();
            let command = find_original_command_at(source, cursor, &analysis).unwrap();
            assert_eq!(command.span.start(), cursor);
            assert_eq!(command.name(), expected);
        }
        let quoted = r#"proc p {} "set local \u0031""#;
        let analysis = Analyser::new().analyse(quoted, "tcl8.6");
        let cursor = u32::try_from(quoted.find("set local").unwrap()).unwrap();
        let command = find_original_command_at(quoted, cursor, &analysis).unwrap();
        assert_eq!(command.span.start(), 0);
        assert_eq!(command.name(), "proc");
    }
}

mod switch_to_dict {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::switch_to_dict;

    fn run(source: &str, cursor: u32) -> Option<tcl_lsp_core::refactor::Refactoring> {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        switch_to_dict(source, cursor, &analysis, &LineIndex::new(source))
    }

    #[test]
    fn proposed_mapping_names_use_complete_shared_literal_and_reference_construction() {
        crate::install_surfaces();
        let source = "switch -exact -- $x {a {set {output name} one} b {set {output name} two}}";
        let proposed = run(source, 0).unwrap().try_apply(source).unwrap();
        assert_eq!(
            proposed,
            "set {output name_map} [dict create a one b two]\nset {output name} [dict get ${output name_map} $x]"
        );
        let unavailable =
            r"switch -exact -- $x {a {set output\}tail one} b {set output\}tail two}}";
        assert!(run(unavailable, 0).is_none());
    }

    #[test]
    fn set_pattern() {
        crate::install_surfaces();
        let source = "switch -exact -- $method {\n    GET { set handler handle_get }\n    POST { set handler handle_post }\n    PUT { set handler handle_put }\n}";
        let r = run(source, 0).expect("result");
        assert!(r.title.to_lowercase().contains("dict"));
        let applied = r.try_apply(source).unwrap();
        // The genuine subject retains its original source spelling.
        assert_eq!(
            applied,
            "set handler_map [dict create GET handle_get POST handle_post PUT handle_put]\nset handler [dict get $handler_map $method]"
        );
        assert!(applied.contains("dict create"), "{applied:?}");
        assert!(applied.contains("dict get"), "{applied:?}");
    }

    #[test]
    fn return_pattern() {
        crate::install_surfaces();
        let source = "switch -exact -- $code {\n    200 { return \"OK\" }\n    404 { return \"Not Found\" }\n    500 { return \"Server Error\" }\n}";
        let applied = run(source, 0).expect("result").try_apply(source).unwrap();
        assert!(applied.contains("dict create"), "{applied:?}");
    }

    #[test]
    fn glob_mode_returns_none() {
        crate::install_surfaces();
        let source = "switch -glob -- $path {\n    /api/* { set handler api }\n    /web/* { set handler web }\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn too_few_arms_returns_none() {
        crate::install_surfaces();
        assert!(run("switch -exact -- $x {\n    a { set y 1 }\n}", 0).is_none());
    }

    #[test]
    fn mixed_bodies_returns_none() {
        crate::install_surfaces();
        let source = "switch -exact -- $x {\n    a { set y 1 }\n    b { puts \"hello\" }\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn rewrite_covers_entire_switch_command() {
        crate::install_surfaces();
        let source = "switch -exact -- $m {\n    a { set out 1 }\n    b { set out 2 }\n    c { set out 3 }\n}";
        let applied = run(source, 0).expect("result").try_apply(source).unwrap();
        let applied = applied.trim();
        assert!(applied.ends_with(']'), "{applied:?}");
        assert!(!applied.ends_with("]}"), "{applied:?}");
    }

    #[test]
    fn indented_switch_does_not_double_indent_first_line() {
        crate::install_surfaces();
        let source = "    switch -exact -- $method {\n        GET { set handler get_h }\n        POST { set handler post_h }\n        PUT { set handler put_h }\n    }";
        // Cursor at col 4 (offset 4) — on the `switch` keyword.
        let applied = run(source, 4).expect("result").try_apply(source).unwrap();
        let first_line = applied.split('\n').next().unwrap();
        assert!(first_line.starts_with("    set "), "{first_line:?}");
        assert!(!first_line.starts_with("        set "), "{first_line:?}");
    }

    #[test]
    fn original_dictionary_case_receipt_does_not_grant_native_rewrite_permissions() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-exact-case-source
        // docs/design/analysis/name-resolution-proofs/original-exact-case-source.md
        let source = "switch -exact -- {$x} {a {return one} b {return two}}";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
        let result = switch_to_dict(source, 0, &analysis, &LineIndex::new(source))
            .expect("selected source action with independent missing permission");
        assert_eq!(
            result.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
        assert!(
            result
                .disabled
                .unwrap()
                .starts_with("missing-fresh-store-and-insertion:")
        );
    }

    #[test]
    fn dictionary_conversion_keeps_literal_command_name_data_intact() {
        crate::install_surfaces();
        let registry = tcl_registry::CommandRegistry::build_default();
        let convert = |source: &str| {
            let analysis = super::lexical_analysis(source, &registry);
            switch_to_dict(source, 0, &analysis, &LineIndex::new(source))
        };
        let nested_braces = "switch -exact -- {$x} {a {{return one}} b {return two}}";
        assert!(convert(nested_braces).is_none_or(|proposal| proposal.edits.is_empty()));
        let analysis = super::lexical_analysis(nested_braces, &registry);
        let receipt = tcl_lsp_core::refactor::original_exact_case_source_at_analysis(
            nested_braces,
            &analysis,
            0,
        )
        .unwrap();
        assert_eq!(receipt.pairs()[0].1, "{return one}");
        let ordinary = "switch -exact -- {$x} {a {return one} b {return two}}";
        assert!(convert(ordinary).is_some());
    }
}

mod extract_variable {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, extract_variable};

    fn run_with_dialect(
        source: &str,
        start: u32,
        end: u32,
        name: &str,
        dialect: &str,
    ) -> Option<Refactoring> {
        let analysis = Analyser::new().analyse(source, dialect);
        extract_variable(
            source,
            (start, end),
            name,
            &analysis,
            &LineIndex::new(source),
        )
    }

    fn run(source: &str, start: u32, end: u32, name: &str) -> Option<Refactoring> {
        run_with_dialect(source, start, end, name, "f5-irules")
    }

    fn run_logical(source: &str, start: u32, end: u32, name: &str) -> Option<Refactoring> {
        run_with_dialect(source, start, end, name, "tcl")
    }

    fn proposal(source: &str, selected: &str, name: &str) -> Option<Refactoring> {
        let start = u32::try_from(source.find(selected)?).ok()?;
        run_logical(
            source,
            start,
            start + u32::try_from(selected.len()).ok()?,
            name,
        )
    }

    #[test]
    fn logical_complete_value_words_keep_explicit_compatibility_behaviour() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.logical-single-word-extraction
        // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
        let source = "puts {salt and pepper}";
        let action =
            run_logical(source, 5, u32::try_from(source.len()).unwrap(), "seasoning").unwrap();
        assert!(action.disabled.is_none());
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set seasoning {salt and pepper}\nputs $seasoning"
        );
        let source = "puts [string length $name]";
        let action =
            run_logical(source, 5, u32::try_from(source.len()).unwrap(), "length").unwrap();
        assert!(
            action
                .try_apply(source)
                .unwrap()
                .contains("set length [string length $name]")
        );
    }

    #[test]
    fn logical_invalid_multiword_value_never_becomes_a_four_argument_set() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.logical-single-word-extraction
        // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
        let source = "puts helper {a and b} $x";
        assert!(run(source, 5, u32::try_from(source.len()).unwrap(), "result").is_none());
        assert!(
            run("puts $a + $b", 5, 12, "result").is_none(),
            "an absent independently selected logical expression parser is not operator advice"
        );
        assert!(run("puts literal", 5, 12, "a b").is_none());
        assert!(run("puts literal", 5, 12, "arr(k)").is_none());
        assert!(run("puts a; puts b", 5, 14, "result").is_none());
        assert!(run("puts literal", 0, 0, "result").is_none());
    }

    #[test]
    fn logical_one_line_body_insertion_remains_inside_the_original_body() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.logical-single-word-extraction
        // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
        let source = "proc p {} {puts literal}";
        let start = u32::try_from(source.find("literal").unwrap()).unwrap();
        let action = run_logical(source, start, start + 7, "result").unwrap();
        assert_eq!(
            action.try_apply(source).unwrap(),
            "proc p {} {set result literal; puts $result}"
        );
    }

    #[test]
    fn original_source_recipe_keeps_supported_edits_and_declines_capture_or_reordering() {
        crate::install_surfaces();
        let source = "puts [string length $name]";
        let action = proposal(source, "[string length $name]", "length").unwrap();
        assert!(action.disabled.is_none());
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set length [string length $name]\nputs $length"
        );
        assert!(proposal("puts $value; puts literal", "literal", "value").is_none());
        assert!(proposal("proc p {value} {puts literal}", "literal", "value").is_none());
        assert!(
            proposal(
                "puts $channel [string length $name]",
                "[string length $name]",
                "length"
            )
            .is_none()
        );
        assert!(proposal("info locals; puts literal", "literal", "value").is_none());
    }

    #[test]
    fn logical_scalar_value_closers_are_preserved_and_stale_sources_decline() {
        crate::install_surfaces();
        let source = "puts ${source}\nputs done\n";
        let end = u32::try_from("puts ${source}".len()).unwrap();
        let action =
            run_logical(source, 5, end, "value").expect("complete original scalar value word");
        assert!(action.disabled.is_none());
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set value ${source}\nputs $value\nputs done\n"
        );
        assert!(run_logical("puts ${changed}\nputs done\n", 5, end, "value").is_none());
    }

    #[test]
    fn unlicensed_extraction_rejects_invalid_names_and_incomplete_words() {
        crate::install_surfaces();
        let source = "proc p {} {puts literal}; p";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let index = LineIndex::new(source);
        let start = u32::try_from(source.find("literal").unwrap()).unwrap();
        let valid =
            extract_variable(source, (start, start + 7), "result", &analysis, &index).unwrap();
        assert!(valid.disabled.is_some());
        assert_eq!(valid.edits, [] as [tcl_lsp_core::refactor::RefactorEdit; 0]);
        for name in ["a b", "arr(k)", "ns::result", "::result", "", "a; puts x"] {
            assert!(
                extract_variable(source, (start, start + 7), name, &analysis, &index).is_none()
            );
        }
        let unicode =
            extract_variable(source, (start, start + 7), "café", &analysis, &index).unwrap();
        assert!(unicode.disabled.is_some());
        assert_eq!(
            unicode.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
        assert!(
            extract_variable(source, (start, start + 6), "result", &analysis, &index).is_none()
        );
        let multiword = "puts helper {a and b} $x";
        let analysis = Analyser::new().analyse(multiword, "tcl8.6");
        assert!(
            extract_variable(
                multiword,
                (5, u32::try_from(multiword.len()).unwrap()),
                "result",
                &analysis,
                &LineIndex::new(multiword)
            )
            .is_none()
        );
    }
}

mod switch_to_dict_additional {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, switch_to_dict};

    fn run(source: &str, cursor: u32, dialect: &str) -> Option<Refactoring> {
        let analysis = Analyser::new().analyse(source, dialect);
        switch_to_dict(source, cursor, &analysis, &LineIndex::new(source))
    }

    #[test]
    fn conversion_works_inside_irules_event_bodies() {
        crate::install_surfaces();
        let source = "when HTTP_REQUEST {\n    switch -exact -- $method {\n        GET { set handler get_h }\n        POST { set handler post_h }\n        PUT { set handler put_h }\n    }\n}";
        let cursor = u32::try_from(source.find("switch").unwrap()).unwrap();
        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.load_surface(tcl_dialect::model::SurfaceLayer::Core(
            tcl_dialect::model::Family::F5Irules,
            "",
        ));
        let analysis = super::lexical_analysis(source, &registry);
        let result = switch_to_dict(source, cursor, &analysis, &LineIndex::new(source))
            .expect("nested result");
        assert!(result.title.to_lowercase().contains("dict"));
    }

    #[test]
    fn conversion_preserves_subject_and_literal_case_shapes() {
        crate::install_surfaces();
        for subject in ["{$x}", "fixed", "\"literal$x\"", "$array(key)", "${a b}"] {
            let source =
                format!("switch -exact -- {subject} {{a {{return one}} b {{return two}}}}");
            let applied = run(&source, 0, "tcl8.6")
                .unwrap()
                .try_apply(&source)
                .unwrap();
            assert!(
                applied.contains(&format!("dict get $result_map {subject}")),
                "{subject}: {applied}"
            );
        }
        let source = "switch -exact -- {$x} {{a b} {return one} {$literal} {return two} {[get]} {return three}}";
        assert_eq!(
            run(source, 0, "tcl8.6").unwrap().try_apply(source).unwrap(),
            "set result_map [dict create {a b} one {$literal} two {[get]} three]\nreturn [dict get $result_map {$x}]"
        );
        let positional = "switch -- -nocase {a {return one} b {return two}}";
        assert!(
            run(positional, 0, "tcl8.6")
                .unwrap()
                .try_apply(positional)
                .unwrap()
                .contains("dict get $result_map -nocase")
        );
    }

    #[test]
    fn conversion_respects_alias_and_complete_source_currency() {
        crate::install_surfaces();
        let source = "interp alias {} choose {} switch -exact --\nchoose {$x} {a {return one} b {return two}}";
        let cursor = u32::try_from(source.rfind("choose").unwrap()).unwrap();
        let result = run(source, cursor, "tcl8.6").unwrap();
        assert_eq!(result.edits[0].start, cursor);
        assert!(
            result
                .try_apply(source)
                .unwrap()
                .contains("dict get $result_map {$x}")
        );
        assert!(run(&format!("# changed\n{source}"), cursor, "tcl8.6").is_none());
    }

    #[test]
    fn conversion_keeps_nested_bom_content_and_parent_edit_geometry() {
        crate::install_surfaces();
        let source = "\u{feff}switch -exact -- {$x} {a {return {\u{feff}ONE}} b {return TWO}}";
        let cursor = u32::try_from(source.find("switch").unwrap()).unwrap();
        let action = run(source, cursor, "tcl").expect("public rewrite action");
        assert_eq!(action.edits.len(), 1);
        assert_eq!(action.edits[0].start, cursor);
        assert_eq!(action.edits[0].end as usize, source.len());
        assert_eq!(
            action.try_apply(source).unwrap(),
            "\u{feff}set result_map [dict create a {\u{feff}ONE} b TWO]\nreturn [dict get $result_map {$x}]"
        );
        assert!(run(&format!("# displaced\n{source}"), cursor, "tcl").is_none());
    }
}

mod datagroup {
    use tcl_lexer::{LexerConfig, LineIndex};
    use tcl_lsp_core::refactor::{
        DataGroupDefinition, Refactoring, data_group_tcl, extract_to_datagroup,
        extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
    };
    use tcl_registry::CommandRegistry;

    fn reg() -> std::sync::Arc<CommandRegistry> {
        tcl_registry::model::resolve_environment("f5-irules")
            .default_context_registry()
            .commands()
            .clone()
    }
    fn config() -> LexerConfig {
        LexerConfig::from_grammar(tcl_registry::model::resolve_environment("f5-irules").grammar())
    }
    fn if_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_if(source, 0, name, &reg(), &LineIndex::new(source), config())
    }
    fn switch_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_switch(source, 0, name, &reg(), &LineIndex::new(source), config())
    }
    fn dg(action: &Refactoring) -> &DataGroupDefinition {
        action.data_group.as_ref().expect("data group")
    }

    #[test]
    fn if_chain_string_membership() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n} elseif {$host eq \"c.com\"} {\n    pool web_pool\n}";
        let r = if_dg(source, "allowed_hosts").expect("result");
        let g = dg(&r);
        assert_eq!(g.value_type, "string");
        assert_eq!(g.name, "allowed_hosts");
        assert_eq!(g.records.len(), 3);
        assert!(g.records.contains(&("a.com".to_owned(), String::new())));
        let tcl = data_group_tcl(g);
        assert!(tcl.contains("type string"));
        let applied = r.try_apply(source).unwrap();
        assert!(applied.contains("class match"), "{applied:?}");
        assert!(applied.contains("allowed_hosts"));
    }

    #[test]
    fn if_chain_ip_addresses() {
        crate::install_surfaces();
        let source = "if {$addr eq \"10.0.0.0/8\"} {\n    drop\n} elseif {$addr eq \"172.16.0.0/12\"} {\n    drop\n} elseif {$addr eq \"192.168.0.0/16\"} {\n    drop\n}";
        let r = if_dg(source, "rfc1918").expect("result");
        let g = dg(&r);
        assert_eq!(g.value_type, "ip");
        let tcl = data_group_tcl(g);
        assert!(tcl.contains("type ip"));
        assert!(tcl.contains("10.0.0.0/8"));
    }

    #[test]
    fn if_chain_ipv6_addresses() {
        crate::install_surfaces();
        let source = "if {$addr eq \"2001:db8::/32\"} {\n    drop\n} elseif {$addr eq \"fd00::/8\"} {\n    drop\n} elseif {$addr eq \"fe80::1\"} {\n    drop\n}";
        let r = if_dg(source, "blocked_v6").expect("result");
        let g = dg(&r);
        assert_eq!(g.value_type, "ip");
        let tcl = data_group_tcl(g);
        assert!(tcl.contains("2001:db8::/32"));
        assert!(tcl.contains("fd00::/8"));
        assert!(tcl.contains("fe80::1"));
    }

    #[test]
    fn if_chain_integers_membership() {
        crate::install_surfaces();
        let source = "if {$port eq \"80\"} {\n    log local0. \"http\"\n} elseif {$port eq \"443\"} {\n    log local0. \"http\"\n} elseif {$port eq \"8080\"} {\n    log local0. \"http\"\n}";
        let r = if_dg(source, "http_ports").expect("result");
        assert_eq!(dg(&r).value_type, "integer");
    }

    #[test]
    fn if_chain_value_mapping() {
        crate::install_surfaces();
        let source = "if {$port eq \"80\"} {\n    set proto http\n} elseif {$port eq \"443\"} {\n    set proto https\n} elseif {$port eq \"8080\"} {\n    set proto http\n}";
        let r = if_dg(source, "port_map").expect("result");
        assert_eq!(dg(&r).value_type, "string");
    }

    #[test]
    fn switch_membership() {
        crate::install_surfaces();
        let source = "switch -exact -- $ext {\n    .jpg { set type image }\n    .png { set type image }\n    .gif { set type image }\n    .svg { set type image }\n}";
        let r = switch_dg(source, "image_types").expect("result");
        let g = dg(&r);
        assert_eq!(g.value_type, "string");
        assert_eq!(g.records.len(), 4);
    }

    #[test]
    fn switch_value_mapping() {
        crate::install_surfaces();
        let source = "switch -exact -- $method {\n    GET { set handler handle_get }\n    POST { set handler handle_post }\n    PUT { set handler handle_put }\n    DELETE { set handler handle_delete }\n}";
        let r = switch_dg(source, "method_handler_map").expect("result");
        assert!(dg(&r).records.iter().any(|(_, v)| !v.is_empty()));
    }

    #[test]
    fn or_chain_detection() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\" || $host eq \"b.com\" || $host eq \"c.com\"} {\n    pool web_pool\n}";
        let r = if_dg(source, "allowed").expect("result");
        assert_eq!(dg(&r).records.len(), 3);
    }

    #[test]
    fn too_few_values_returns_none() {
        crate::install_surfaces();
        assert!(if_dg("if {$x eq \"a\"} { puts ok }", "").is_none());
    }

    #[test]
    fn unified_dispatch_tries_switch() {
        crate::install_surfaces();
        let source = "switch -exact -- $uri {\n    /api { set pool api_pool }\n    /web { set pool web_pool }\n    /cdn { set pool cdn_pool }\n}";
        let r = reg();
        let li = LineIndex::new(source);
        assert!(extract_to_datagroup(source, 0, "uri_pool", &r, &li, config()).is_some());
    }

    #[test]
    fn data_group_tcl_rendering() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n}";
        let r = if_dg(source, "hosts").expect("result");
        let tcl = data_group_tcl(dg(&r));
        assert!(tcl.contains("ltm data-group internal hosts"));
        assert!(tcl.contains("records"));
        assert!(tcl.contains("a.com"));
        assert!(tcl.contains("b.com"));
    }

    #[test]
    fn if_rewrite_covers_entire_command() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n}";
        let r = if_dg(source, "hosts").expect("result");
        let applied = r.try_apply(source).unwrap();
        // Verify the full applied output (apply + tmsh).
        assert_eq!(
            applied,
            "if { [class match $host equals hosts] } {\n    pool web_pool\n}"
        );
        assert_eq!(
            data_group_tcl(dg(&r)),
            "ltm data-group internal hosts {\n    records {\n        a.com { }\n        b.com { }\n    }\n    type string\n}"
        );
        let trimmed = applied.trim();
        assert!(trimmed.ends_with('}'));
        assert!(!trimmed.ends_with("}}"), "{trimmed:?}");
    }

    #[test]
    fn inside_when_body() {
        crate::install_surfaces();
        let source = "when HTTP_REQUEST {\n    if {$host eq \"a.com\"} {\n        pool web_pool\n    } elseif {$host eq \"b.com\"} {\n        pool web_pool\n    } elseif {$host eq \"c.com\"} {\n        pool web_pool\n    }\n}";
        let r = reg();
        let li = LineIndex::new(source);
        let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
        let res =
            extract_to_datagroup(source, cursor, "", &r, &li, config()).expect("nested result");
        let g = dg(&res);
        assert_eq!(g.value_type, "string");
        assert_eq!(g.records.len(), 3);
    }

    #[test]
    fn if_chain_then_keyword() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} then {\n    pool web_pool\n} elseif {$host eq \"b.com\"} then {\n    pool web_pool\n} elseif {$host eq \"c.com\"} then {\n    pool web_pool\n}";
        let r = if_dg(source, "allowed_hosts").expect("result");
        let g = dg(&r);
        assert_eq!(g.value_type, "string");
        assert_eq!(g.records.len(), 3);
        assert!(g.records.contains(&("b.com".to_owned(), String::new())));
        let applied = r.try_apply(source).unwrap();
        assert_eq!(
            applied,
            "if { [class match $host equals allowed_hosts] } {\n    pool web_pool\n}"
        );
    }

    #[test]
    fn if_chain_then_keyword_with_else() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} then {\n    pool a_pool\n} elseif {$host eq \"b.com\"} {\n    pool a_pool\n} else {\n    pool default_pool\n}";
        let r = if_dg(source, "hosts").expect("result");
        let g = dg(&r);
        assert_eq!(g.records.len(), 2);
        let applied = r.try_apply(source).unwrap();
        assert!(applied.contains("pool a_pool"), "{applied:?}");
        assert!(applied.contains("pool default_pool"), "{applied:?}");
        assert!(!applied.contains("then"), "{applied:?}");
    }

    #[test]
    fn or_chain_then_keyword() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\" || $host eq \"b.com\" || $host eq \"c.com\"} then {\n    pool web_pool\n}";
        let r = if_dg(source, "allowed").expect("result");
        assert_eq!(dg(&r).records.len(), 3);
        let applied = r.try_apply(source).unwrap();
        assert_eq!(
            applied,
            "if { [class match $host equals allowed] } {\n    pool web_pool\n}"
        );
    }
}

mod datagroup_public_source {
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, extract_to_datagroup, extract_to_datagroup_from_if};
    use tcl_registry::CommandRegistry;

    fn environment_registry(dialect: &str) -> std::sync::Arc<CommandRegistry> {
        tcl_registry::model::resolve_environment(dialect)
            .default_context_registry()
            .commands()
            .clone()
    }
    fn config(dialect: &str) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::from_grammar(
            tcl_registry::model::resolve_environment(dialect).grammar(),
        )
    }
    fn if_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_if(
            source,
            0,
            name,
            &environment_registry("f5-irules"),
            &LineIndex::new(source),
            config("f5-irules"),
        )
    }

    #[test]
    fn selected_scalar_source_preserves_spelling_and_rejects_unhandled_forms() {
        crate::install_surfaces();
        for subject in [
            "${a b}",
            "\"${café}\"",
            "${literal$name}",
            "${a(k)tail}",
            r"${a\b}",
        ] {
            let source = format!(
                "if {{{subject} eq \"a\"}} {{drop}} elseif {{{subject} eq \"b\"}} {{drop}}"
            );
            let proposed = if_dg(&source, "subjects")
                .unwrap()
                .try_apply(&source)
                .unwrap();
            assert!(
                proposed.contains(&format!("class match {subject} equals subjects")),
                "{proposed}"
            );
            let source = format!(
                "if {{{subject} eq \"a\"}} {{return one}} elseif {{{subject} eq \"b\"}} {{return two}}"
            );
            let proposed = if_dg(&source, "subjects")
                .unwrap()
                .try_apply(&source)
                .unwrap();
            assert_eq!(
                proposed,
                format!("return [class lookup {subject} subjects]")
            );
        }
        for subject in [
            "$a(k)",
            "${a(k)}",
            "$café",
            "\"$x[set y]\"",
            "{$x}",
            "$x.tail",
        ] {
            let source = format!(
                "if {{{subject} eq \"a\"}} {{drop}} elseif {{{subject} eq \"b\"}} {{drop}}"
            );
            assert!(if_dg(&source, "subjects").is_none(), "{subject:?}");
        }
    }

    #[test]
    fn proposals_require_the_selected_output_surface() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {pool web_pool} elseif {$host eq \"b.com\"} {pool web_pool} elseif {$host eq \"c.com\"} {pool web_pool}";
        let index = LineIndex::new(source);
        for (dialect, available) in [("tcl8.6", false), ("f5-irules", true)] {
            let registry = environment_registry(dialect);
            let result = extract_to_datagroup(source, 0, "", &registry, &index, config(dialect));
            assert_eq!(result.is_some(), available, "{dialect}");
        }
    }
}

mod if_to_switch {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, if_to_switch};

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        if_to_switch(source, cursor, &analysis, &LineIndex::new(source))
    }

    #[test]
    fn refuses_an_eagerly_interpolated_arm() {
        crate::install_surfaces();
        let source = r#"if {$x eq "a"} "puts $y" elseif {$x eq "b"} {puts two}"#;
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn refuses_a_rebound_switch_target() {
        crate::install_surfaces();
        let source = "proc switch args {return custom}\nif {$x eq {a}} {puts one} elseif {$x eq {b}} {puts two}";
        let action = run(source, u32::try_from(source.find("if {").unwrap()).unwrap());
        assert!(
            action
                .as_ref()
                .is_none_or(|proposal| proposal.disabled.is_some() && proposal.edits.is_empty()),
            "{action:?}"
        );
    }

    #[test]
    fn simple_eq_chain() {
        crate::install_surfaces();
        let source = "if {$x eq \"a\"} {\n    puts \"alpha\"\n} elseif {$x eq \"b\"} {\n    puts \"beta\"\n} elseif {$x eq \"c\"} {\n    puts \"gamma\"\n}";
        let r = run(source, 0).expect("result");
        assert!(r.title.to_lowercase().contains("switch"));
        let applied = r.try_apply(source).unwrap();
        assert!(applied.contains("switch -exact -- $x"), "{applied:?}");
    }

    #[test]
    fn with_else_clause() {
        crate::install_surfaces();
        let source = "if {$cmd eq \"GET\"} {\n    handle_get\n} elseif {$cmd eq \"POST\"} {\n    handle_post\n} else {\n    handle_other\n}";
        let r = run(source, 0).expect("result");
        assert!(r.try_apply(source).unwrap().contains("default"));
    }

    #[test]
    fn dynamic_rhs_pattern_returns_none() {
        crate::install_surfaces();
        // `$x eq $y` — the RHS `$y` can't be a literal braced
        // switch pattern (it would never match), so decline the conversion.
        let source = "if {$x eq $y} {\n    puts \"a\"\n} elseif {$x eq $z} {\n    puts \"b\"\n}";
        assert!(run(source, 0).is_none());
        // A `[cmd]` RHS is equally unusable as a literal pattern.
        let source2 =
            "if {$x eq [f]} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
        assert!(run(source2, 0).is_none());
        // FP-guard: literal string RHS values still convert.
        let source3 =
            "if {$x eq \"a\"} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
        assert!(run(source3, 0).is_some());
    }

    #[test]
    fn different_vars_returns_none() {
        crate::install_surfaces();
        let source =
            "if {$x eq \"a\"} {\n    puts \"x\"\n} elseif {$y eq \"b\"} {\n    puts \"y\"\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn single_branch_returns_none() {
        crate::install_surfaces();
        assert!(run("if {$x eq \"a\"} { puts \"alpha\" }", 0).is_none());
    }

    #[test]
    fn ne_operator_returns_none() {
        crate::install_surfaces();
        let source = "if {$x ne \"a\"} {\n    puts \"not a\"\n} elseif {$x ne \"b\"} {\n    puts \"not b\"\n}";
        assert!(run(source, 0).is_none());
    }

    #[test]
    fn rewrite_covers_entire_if_command() {
        crate::install_surfaces();
        let source = "if {$x eq \"a\"} {\n    puts 1\n} elseif {$x eq \"b\"} {\n    puts 2\n}";
        let applied = run(source, 0).expect("result").try_apply(source).unwrap();
        assert_eq!(
            applied,
            "switch -exact -- $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}"
        );
        let trimmed = applied.trim();
        assert!(trimmed.ends_with('}'));
        assert!(!trimmed.ends_with("}}"), "{trimmed:?}");
    }

    #[test]
    fn values_with_spaces_are_braced() {
        crate::install_surfaces();
        let source =
            "if {$x eq \"a b\"} {\n    puts one\n} elseif {$x eq \"c d\"} {\n    puts two\n}";
        let applied = run(source, 0).expect("result").try_apply(source).unwrap();
        assert!(applied.contains("{a b}"), "{applied:?}");
        assert!(applied.contains("{c d}"), "{applied:?}");
    }

    #[test]
    fn inside_proc_body() {
        crate::install_surfaces();
        let source = "proc handler {method} {\n    if {$method eq \"GET\"} {\n        handle_get\n    } elseif {$method eq \"POST\"} {\n        handle_post\n    } elseif {$method eq \"PUT\"} {\n        handle_put\n    }\n}";
        // Cursor at line 1, col 4 — inside the `if`.
        let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
        let r = run(source, cursor).expect("nested result");
        assert!(r.title.to_lowercase().contains("switch"));
    }

    #[test]
    fn inside_apply_lambda_body() {
        crate::install_surfaces();
        let source = "proc handler {} {\n    apply {{m} {\n        if {$m eq \"GET\"} {\n            handle_get\n        } elseif {$m eq \"POST\"} {\n            handle_post\n        } elseif {$m eq \"PUT\"} {\n            handle_put\n        }\n    }} $x\n}\n";
        let cursor = u32::try_from(source.find("if {$m").unwrap()).unwrap();
        let r = run(source, cursor).expect("result inside the apply lambda");
        assert!(r.title.to_lowercase().contains("switch"));
        let applied = r.try_apply(source).unwrap();
        assert!(applied.contains("switch -exact -- $m"), "{applied:?}");
        // The rewrite lands inside the lambda body, leaving `apply`'s own
        // argument list and the enclosing proc intact.
        assert!(applied.contains("apply {{m} {"), "{applied:?}");
        assert!(applied.starts_with("proc handler {} {\n"), "{applied:?}");
    }

    #[test]
    fn offers_no_action_for_the_apply_lambda_parameter_list() {
        crate::install_surfaces();
        let source = "apply {{if} {\n    puts $if\n}} 1\n";
        let cursor = u32::try_from(source.find("{if}").unwrap()).unwrap() + 1;
        assert!(run(source, cursor).is_none());
    }
}

mod datagroup_literal_output {
    use tcl_lsp_core::refactor::{
        DataGroupDefinition, Refactoring, extract_to_datagroup_from_if,
        extract_to_datagroup_from_switch,
    };
    use tcl_registry::CommandRegistry;

    fn reg() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        registry.load_surface(tcl_dialect::model::SurfaceLayer::Core(
            tcl_dialect::model::Family::F5Irules,
            "",
        ));
        registry
    }
    fn config() -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::from_grammar(
            tcl_registry::model::resolve_environment("f5-irules").grammar(),
        )
    }
    fn if_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_if(
            source,
            0,
            name,
            tcl_registry::model::resolve_environment("f5-irules")
                .default_context_registry()
                .commands(),
            &tcl_lexer::LineIndex::new(source),
            config(),
        )
    }
    pub(super) fn switch_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_switch(
            source,
            0,
            name,
            &reg(),
            &tcl_lexer::LineIndex::new(source),
            config(),
        )
    }
    fn dg(action: &Refactoring) -> &DataGroupDefinition {
        action.data_group.as_ref().expect("data group")
    }

    #[test]
    fn supplied_names_remain_literal_operands() {
        crate::install_surfaces();
        let source = "if {$host eq \"a.com\"} {\n    pool web_pool\n} elseif {$host eq \"b.com\"} {\n    pool web_pool\n}";
        let result = if_dg(source, "my hosts $x").unwrap();
        assert_eq!(dg(&result).name, "my hosts $x");
        assert_eq!(
            result.try_apply(source).unwrap(),
            "if { [class match $host equals {my hosts $x}] } {\n    pool web_pool\n}"
        );
        let mapping = "switch -exact -- $method {\n    GET { set {the handler} get }\n    POST { set {the handler} post }\n    PUT { set {the handler} put }\n}";
        let result = switch_dg(mapping, "methods[1]").unwrap();
        assert_eq!(
            result.try_apply(mapping).unwrap(),
            "set {the handler} [class lookup $method {methods[1]}]"
        );
    }

    #[test]
    fn data_group_conversion_preserves_literal_command_name_braces() {
        crate::install_surfaces();
        let nested = "switch -exact -- $x {a {{return one}} b {return two} c {return three}}";
        assert!(switch_dg(nested, "mapping").is_none());
        let ordinary = "switch -exact -- $x {a {return one} b {return two} c {return three}}";
        assert!(switch_dg(ordinary, "mapping").is_some());
        let source = "switch -exact -- $x {a {{return one}} b {{return one}} c {{return one}} default {{return other}}}";
        let result = switch_dg(source, "names").expect("membership conversion");
        let applied = result.try_apply(source).unwrap();
        assert!(applied.contains("{return one}"), "{applied}");
        assert!(applied.contains("{return other}"), "{applied}");
        assert!(!applied.contains("    return one\n"), "{applied}");
    }
}

mod datagroup_schema {
    use super::datagroup_literal_output::switch_dg;

    #[test]
    fn standalone_case_schema_uses_literal_values_and_rejects_dynamic_subjects() {
        crate::install_surfaces();
        for (source, expected) in [
            (
                r"switch -exact -- $x {a {return one} b {return two} c {return three}}",
                Some("$x"),
            ),
            (
                r"switch -exact -- ${literal$name} {a {return one} b {return two} c {return three}}",
                Some("${literal$name}"),
            ),
            (
                r"switch $mode -- $x {a {return one} b {return two} c {return three}}",
                None,
            ),
            (
                r"switch -exact -- $a(k) {a {return one} b {return two} c {return three}}",
                None,
            ),
            (r"switch -exact -- $x $cases", None),
            (
                r"switch -exact -- {*}$x {a {return one} b {return two} c {return three}}",
                None,
            ),
        ] {
            let result = switch_dg(source, "mapping");
            if let Some(subject) = expected {
                let result = result.unwrap_or_else(|| panic!("{source}"));
                assert!(
                    result.try_apply(source).unwrap().contains(subject),
                    "{source}"
                );
                assert_eq!(
                    result.data_group.unwrap().records,
                    [
                        ("a".into(), "one".into()),
                        ("b".into(), "two".into()),
                        ("c".into(), "three".into())
                    ]
                );
            } else {
                assert!(result.is_none(), "{source}");
            }
        }
    }
}

mod if_to_switch_source_contracts {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, if_to_switch};

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        if_to_switch(source, cursor, &analysis, &LineIndex::new(source))
    }

    #[test]
    fn scalar_subject_spelling_is_preserved_and_unsupported_shapes_are_refused() {
        crate::install_surfaces();
        for subject in [
            "${a b}",
            "\"${café}\"",
            "${literal$name}",
            "${a(k)tail}",
            r"${a\b}",
            "$café",
        ] {
            let source = format!(
                "if {{{subject} eq \"a\"}} {{puts one}} elseif {{{subject} eq \"b\"}} {{puts two}}"
            );
            let registry = tcl_registry::CommandRegistry::build_default();
            let analysis = super::lexical_analysis(&source, &registry);
            let action = if_to_switch(&source, 0, &analysis, &LineIndex::new(&source))
                .expect("supported scalar subject");
            assert!(action.disabled.is_none());
            assert!(
                action
                    .try_apply(&source)
                    .unwrap()
                    .starts_with(&format!("switch -exact -- {subject} {{"))
            );
        }
        for subject in [
            "$a(k)",
            "${a(k)}",
            "$café",
            "{$x}",
            "\"$x[set y]\"",
            "${missing",
        ] {
            let source = format!(
                "if {{{subject} eq \"one\"}} {{puts one}} elseif {{{subject} eq \"two\"}} {{puts two}}"
            );
            assert!(run(&source, 0).is_none(), "{subject:?}");
        }
        let source = "if {${a b} eq \"a\"} {puts one} elseif {${a b} eq \"b\"} {puts two}";
        let action = run(source, 0).expect("conditional advice is reported");
        assert!(
            action
                .disabled
                .as_deref()
                .is_some_and(|reason| reason.contains("missing-control-flow-equivalence"))
        );
        assert_eq!(
            action.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
    }

    #[test]
    fn conversion_preserves_literal_command_name_braces_in_clause_values() {
        crate::install_surfaces();
        let source = "if {$x eq \"a\"} {{return one}} elseif {$x eq \"b\"} {{return two}} else {{return other}}";
        let action = run(source, 0).expect("selected original clause bodies");
        let proposal = action.try_apply(source).unwrap();
        for literal in ["{return one}", "{return two}", "{return other}"] {
            assert!(proposal.contains(literal), "{proposal}");
        }
        assert!(!proposal.contains("        return one\n"));
    }
}

mod extract_proc {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::{Refactoring, extract_proc};
    use tcl_registry::CommandRegistry;

    fn registry(dialect: &str) -> std::sync::Arc<CommandRegistry> {
        tcl_registry::model::resolve_environment(dialect)
            .default_context_registry()
            .commands()
            .clone()
    }
    fn at(source: &str, needle: &str) -> Option<Refactoring> {
        at_dialect(source, needle, "tcl9.0")
    }
    fn at_dialect(source: &str, needle: &str, dialect: &str) -> Option<Refactoring> {
        let registry = registry(dialect);
        let analysis = Analyser::new().analyse(source, dialect);
        let start = u32::try_from(source.find(needle).expect("needle in source")).unwrap();
        let end = start + u32::try_from(needle.len()).unwrap();
        extract_proc(source, (start, end), &analysis, &registry)
    }
    fn outcome(source: &str, needle: &str) -> Result<String, String> {
        let action = at(source, needle).expect("a selection to extract");
        match &action.disabled {
            Some(reason) => Err(reason.clone()),
            None => Ok(action.try_apply(source).unwrap()),
        }
    }

    #[test]
    fn extraction_original_components_keep_literal_sigil_data_and_refuse_array_captures() {
        crate::install_surfaces();
        let logical_outcome = |source: &str, needle: &str| -> Result<String, String> {
            let action = at_dialect(source, needle, "tcl").unwrap();
            action
                .disabled
                .clone()
                .map_or_else(|| Ok(action.try_apply(source).unwrap()), Err)
        };
        let source = "set value TEXT\nputs \"escaped=\\$notavar $value\"\nputs done\n";
        // tclsh 8.4.20–9.1.0 print `escaped=$notavar TEXT` then `done` for
        // this source and for its rewrite, so a release extracts it as the
        // unversioned profile does.
        for result in [
            outcome(source, "puts \"escaped=\\$notavar $value\"").unwrap(),
            logical_outcome(source, "puts \"escaped=\\$notavar $value\"").unwrap(),
        ] {
            assert!(result.contains("proc extracted_proc {value}"), "{result}");
            assert!(!result.contains("{notavar value}"), "{result}");
            assert!(result.contains("escaped=\\$notavar $value"), "{result}");
        }
        let source = "set {$literal} TEXT\nputs ${$literal}\nputs done\n";
        let result = logical_outcome(source, "puts ${$literal}").unwrap();
        assert!(result.contains("${$literal}"), "{result}");
        let source = "set array(key) TEXT\nputs $array(key)\nputs done\n";
        assert!(
            logical_outcome(source, "puts $array(key)")
                .unwrap_err()
                .contains("array element read")
        );
    }

    /// Implementation contract: naming.refactor.original-extraction-motion-boundary
    /// docs/design/analysis/name-resolution-proofs/refactor-original-extraction-motion-boundary.md
    ///
    /// A release refuses the extraction where the interpreter observes the
    /// motion. tclsh 8.4.20–9.1.0, before and after the rewrite each case
    /// would produce: `puts [info level]` prints 0 then 1; a write trace whose
    /// handler prints `[info level]` prints 1 then 2; `eval $script` with
    /// `set made 1` leaves `made` in the caller before and in the new
    /// procedure's frame after.

    #[test]
    fn a_release_refuses_an_extraction_the_interpreter_can_observe() {
        crate::install_surfaces();
        for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for (source, needle, reason) in [
                (
                    "puts [info level]\nputs done\n",
                    "puts [info level]",
                    "call frame",
                ),
                (
                    "proc h args {puts [info level]}\nset v 0\ntrace add variable v write h\nset v 1\nputs done\n",
                    "set v 1",
                    "trace",
                ),
                (
                    "set script {set made 1}\neval $script\nputs [info exists made]\n",
                    "eval $script",
                    "call frame",
                ),
            ] {
                // A selection the walk cannot offer at all is refused too.
                let Some(action) = at_dialect(source, needle, release) else {
                    continue;
                };
                let refusal = action.disabled.as_deref().unwrap_or_else(|| {
                    panic!(
                        "{release}: {needle} must be refused: {}",
                        action.try_apply(source).unwrap()
                    )
                });
                assert!(refusal.contains(reason), "{release}: {needle}: {refusal}");
            }
        }
    }

    // TP: a pure selection with live-ins and no live-outs.

    #[test]
    fn tp_extracts_a_read_only_selection_as_value_parameters() {
        crate::install_surfaces();
        let src = "set x 5\nputs $x\nputs done\n";
        let result = outcome(src, "puts $x").unwrap();
        assert!(
            result.contains("proc extracted_proc {x} {\n    puts $x\n}"),
            "{result}"
        );
        assert!(result.contains("extracted_proc $x"), "{result}");
    }

    #[test]
    fn generated_required_formals_preserve_the_actual_local_names() {
        crate::install_surfaces();
        for (source, selection) in [
            (
                "set {two words} hello\nputs ${two words}\n",
                "puts ${two words}",
            ),
            ("set args 1\nputs $args\n", "puts $args"),
        ] {
            let action = at_dialect(source, selection, "tcl");
            assert!(
                action.is_none_or(|action| action.disabled.is_some() && action.edits.is_empty())
            );
        }
    }

    /// The captured-variable set decides the generated proc's
    /// parameters and its call-site arguments, so a brace-bearing `${…}`
    /// name must be read by the **document's** release rule, not always the
    /// 8.x first-`}` one.
    ///
    /// Oracle: with `a{b}c` set to `NINE` and `a{b` set to `EIGHT`,
    /// `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 (one variable named
    /// `a{b}c`) and `EIGHTc}` on 8.6.16 (the name ends at the first `}` and
    /// `c}` is ordinary word text).
    ///
    /// The configured shared component projection supplies the same names
    /// independently of extraction's frame and insertion prerequisites.

    #[test]
    fn the_documents_dialect_decides_the_captured_braced_name() {
        crate::install_surfaces();
        let src = "if {1} {puts ${a{b}c}}\nputs done\n";
        let nine = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl9.0")
            .expect("a selection")
            .try_apply(src)
            .unwrap();
        assert!(
            nine.contains("proc extracted_proc {a{b}c} {"),
            "9.x must capture the whole name: {nine}"
        );
        let eight = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl8.6")
            .expect("a selection")
            .try_apply(src)
            .unwrap();
        // `a{b` carries an unbalanced brace, so it reaches the parameter list
        // as the quoted element tclsh itself writes (`list a{b` → `a\{b`).
        // Emitting it raw made `proc extracted_proc {a{b} {…}` — an unbalanced
        // brace that breaks the whole generated command.
        assert!(
            eight.contains(r"proc extracted_proc {a\{b} {"),
            "8.x must capture only `a{{b`, quoted: {eight}"
        );
    }

    #[test]
    fn extracted_call_passes_a_brace_bearing_name_braced() {
        crate::install_surfaces();
        // End-to-end, with the reference inside a braced body so the command
        // span is balanced and the segmenter hands over the complete word.
        let src = "if {1} {puts ${a{b}c}}\nputs done\n";
        let out = at_dialect(src, "if {1} {puts ${a{b}c}}", "tcl9.0")
            .expect("a selection")
            .try_apply(src)
            .unwrap();
        assert!(
            out.contains("extracted_proc ${a{b}c}"),
            "the generated call must brace the name: {out}"
        );
        assert!(
            !out.contains("extracted_proc $a{b}c"),
            "the bare form parses as `$a` plus literal text: {out}"
        );
    }

    #[test]
    fn tp_a_write_never_read_again_becomes_a_proc_local() {
        crate::install_surfaces();
        // `tmp` is not used after the selection, so it is a genuine local:
        // it becomes a proc local and stops leaking into the caller at all.
        let src = "set tmp 1\nputs done\n";
        let result = outcome(src, "set tmp 1").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {\n    set tmp 1\n}"),
            "{result}"
        );
        assert!(!result.contains("upvar"), "no upvar needed: {result}");
    }

    // TP: caller-frame writes survive via upvar.
    /// The same command with its variable substitution switched off reads
    /// nothing: `-novariables` leaves `$name` as four literal characters, so
    /// asking the caller for `name` would invent a parameter. Which kinds a
    /// call runs is the registry's per-call answer, not a switch spelling
    /// matched in this module.
    ///
    /// Oracle (tclsh 9.0.4): original and extraction both print the literal
    /// `hello $name`.

    #[test]
    fn tp_a_substituting_call_can_switch_its_variable_reads_off() {
        crate::install_surfaces();
        let src = "set name world\nset msg [subst -novariables {hello $name}]\nputs $msg\n";
        let result = outcome(src, "set msg [subst -novariables {hello $name}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {msgName} {"),
            "a disabled substitution reads nothing: {result}"
        );
        assert!(!result.contains("$name msg"), "{result}");
    }

    /// A `[…]` inside that argument runs even when variable substitution is
    /// off — the manpage's "nested inside a command still runs" — and its
    /// contents are ordinary script, so the read is the caller's after all.

    #[test]
    fn tp_a_substituted_bracket_reads_the_caller_even_with_variables_off() {
        crate::install_surfaces();
        let src = "set name world\nset msg [subst -novariables {hello [string toupper $name]}]\nputs $msg\n";
        let result = outcome(
            src,
            "set msg [subst -novariables {hello [string toupper $name]}]",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {name msgName} {"),
            "the bracket still runs: {result}"
        );
    }

    /// That bracket is script in the caller's own frame, so a write it makes
    /// has to leave by name like any other. The script lexer sees one braced
    /// word here, so only the substitution grammar reaches inside it.
    ///
    /// Oracle (tclsh 9.0.4): original and extraction both print `1`; a proc
    /// local instead leaves the caller's `total` at `0`.

    #[test]
    fn tp_a_substituted_bracket_writes_through_to_the_caller() {
        crate::install_surfaces();
        let src = "set total 0\nset msg [subst {x[incr total]}]\nputs $total\n";
        let result = outcome(src, "set msg [subst {x[incr total]}]").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the substituted bracket writes the caller's variable: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    /// A command that performs Tcl substitution reads through its own braced
    /// argument, so that word is not the inert literal a braced word usually
    /// is: `subst {hello $name}` substitutes `$name`.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints
    /// `hello world`; so does the extraction.  Dropping the `name` parameter
    /// makes the rewritten call die with `can't read "name"`.

    #[test]
    fn tp_a_substituting_command_reads_through_its_braced_word() {
        crate::install_surfaces();
        let src = "set name world\nset msg [subst {hello $name}]\nputs $msg\n";
        let result = outcome(src, "set msg [subst {hello $name}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {name msgName} {"),
            "the substituted name is the caller's: {result}"
        );
        assert!(result.contains("extracted_proc $name msg"), "{result}");
    }

    /// A braced word substitutes nothing, so the `$name` spelled inside one
    /// is not a variable the caller has to supply.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints the four
    /// characters `$notavar`; so does the extraction.  A `notavar` parameter
    /// makes the rewritten call die with `can't read "notavar"`.

    #[test]
    fn tp_a_braced_literal_is_not_a_variable_read() {
        crate::install_surfaces();
        let src = "set msg {$notavar}\nputs $msg\n";
        let result = outcome(src, "set msg {$notavar}").unwrap();
        assert!(
            result.contains("proc extracted_proc {msgName} {"),
            "a braced word reads nothing: {result}"
        );
        assert!(result.contains("extracted_proc msg\n"), "{result}");
    }

    /// The same rule reaches a lambda inside a callback word. `lsort`'s
    /// `-command` value is data to the script lexer, so the lambda's own
    /// parameters are neither the selection's reads nor the caller's to pass.
    ///
    /// Oracle: the original prints `1 2 3`; so does the extraction.

    #[test]
    fn tp_a_lambda_in_a_callback_word_is_not_a_parameter() {
        crate::install_surfaces();
        let src = "set items {3 1 2}\nset sorted [lsort -command {apply {{a b} {expr {$a - $b}}}} $items]\nputs $sorted\n";
        let result = outcome(
            src,
            "set sorted [lsort -command {apply {{a b} {expr {$a - $b}}}} $items]",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {items sortedName} {"),
            "only the list is the caller's: {result}"
        );
        assert!(result.contains("extracted_proc $items sorted"), "{result}");
    }

    /// A name the selection reads *before* it writes is still an input. The
    /// list word of `foreach x $x` is evaluated before the loop binds `x`, so
    /// the caller has to hand that list over.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints `a` then
    /// `b`; so does the extraction.  A proc with no `x` parameter dies with
    /// `can't read "x": no such variable`.

    #[test]
    fn tp_a_read_before_a_loop_binding_stays_a_value_parameter() {
        crate::install_surfaces();
        let src = "set x {a b}\nforeach x $x {\n    puts $x\n}\nputs done\n";
        let result = outcome(src, "foreach x $x {\n    puts $x\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {x} {"),
            "the list the loop iterates comes from the caller: {result}"
        );
        assert!(result.contains("extracted_proc $x\n"), "{result}");
    }

    /// The same rule without a loop: a command evaluates its arguments before
    /// its own write lands, so `$y` reads what the caller set.
    ///
    /// Oracle: the original leaves `y` at 2; so does the extraction.

    #[test]
    fn tp_a_read_in_the_writing_command_stays_a_value_parameter() {
        crate::install_surfaces();
        let src = "set y 1\nset y [expr {$y + 1}]\nputs done\n";
        let result = outcome(src, "set y [expr {$y + 1}]").unwrap();
        assert!(
            result.contains("proc extracted_proc {y} {"),
            "the operand is the caller's value: {result}"
        );
        assert!(result.contains("extracted_proc $y\n"), "{result}");
    }

    /// A `[…]` inside a *braced* expression argument is script the script
    /// lexer cannot see: `expr` substitutes it, in the caller's own frame. The
    /// write it makes therefore has to leave by name like any other.
    ///
    /// Oracle: the original prints `1`; so does the extraction.  Without the
    /// `upvar` the caller's `x` stays `0`.

    #[test]
    fn tp_a_write_inside_a_braced_expression_is_carried_by_upvar() {
        crate::install_surfaces();
        let src = "set x 0\nif {[set x 1]} {\n    puts hi\n}\nputs $x\n";
        let result = outcome(src, "if {[set x 1]} {\n    puts hi\n}").unwrap();
        assert!(
            result.contains("upvar 1 $xName x"),
            "the expression's substitution writes the caller's variable: {result}"
        );
        assert!(result.contains("extracted_proc x\n"), "{result}");
    }

    /// A selection made *inside* a loop body still writes the caller's
    /// variable: a control-flow body shares the frame it sits in, so the
    /// "read after the selection?" question runs past the body's closing
    /// brace to the frame that owns the variable.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): original and extraction both
    /// print `6`.  Classifying `total` as a proc local prints `0`.

    #[test]
    fn tp_a_write_inside_a_loop_body_reaches_the_caller() {
        crate::install_surfaces();
        let src = "set total 0\nforeach n {1 2 3} {\n    incr total $n\n}\nputs $total\n";
        let result = outcome(src, "incr total $n").unwrap();
        assert!(
            result.contains("proc extracted_proc {n totalName} {\n    upvar 1 $totalName total\n"),
            "the loop body's write is the caller's write: {result}"
        );
        assert!(result.contains("extracted_proc $n total\n"), "{result}");
    }

    /// The enclosing body counts in full, not only the part after the
    /// selection: a loop runs again, so a read *above* the selection reads
    /// what the previous iteration assigned.
    ///
    /// Oracle: the original prints `0`, `1`, `3`; so does the extraction.

    #[test]
    fn tp_a_loop_carried_read_above_the_selection_keeps_the_upvar() {
        crate::install_surfaces();
        let src = "set total 0\nforeach n {1 2 3} {\n    puts $total\n    incr total $n\n}\n";
        let result = outcome(src, "incr total $n").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the next iteration reads what this one wrote: {result}"
        );
        assert!(result.contains("extracted_proc $n total\n"), "{result}");
    }

    /// A `$name` inside a body that opens its own variable frame names *that*
    /// frame's variable, so it is neither a parameter of the extracted proc
    /// nor an argument at the call site — the caller has no such variable to
    /// pass.
    ///
    /// Oracle: the original defines `helper` and prints `done`; so does the
    /// extraction.  Asking the caller for `$name` dies with
    /// `can't read "name": no such variable`.

    #[test]
    fn tp_a_read_inside_a_nested_procs_body_is_not_a_parameter() {
        crate::install_surfaces();
        let src = "proc helper {name} {\n    puts \"hello $name\"\n}\nputs done\n";
        let result = outcome(src, "proc helper {name} {\n    puts \"hello $name\"\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {"),
            "the nested proc's parameter is nobody else's: {result}"
        );
        assert!(
            !result.contains("extracted_proc $name"),
            "the caller has no `name` to pass: {result}"
        );
    }

    /// A write nested in a control-flow body is still the caller's write.
    ///
    /// Classifying only the selection's *top-level* commands hides the `set
    /// total` inside the `foreach` body: `total` reads as never written and
    /// leaves as an ordinary value parameter whose assignment the caller
    /// never sees.  The loop variable is the mirror case — a `LoopVarList`
    /// binding is not a `VarWrite` — and would leave as a second value
    /// parameter, making the generated call read a `$n` the caller does not
    /// have.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): the original prints `6` and so
    /// does the extraction below, while `proc extracted_proc {n total}` /
    /// `extracted_proc $n $total` dies with `can't read "n": no such
    /// variable`.

    #[test]
    fn tp_a_write_nested_in_a_loop_body_is_carried_by_upvar() {
        crate::install_surfaces();
        let src = "set total 0\nforeach n {1 2 3} {\n    set total [expr {$total + $n}]\n}\nputs $total\n";
        let result = outcome(
            src,
            "foreach n {1 2 3} {\n    set total [expr {$total + $n}]\n}",
        )
        .unwrap();
        assert!(
            result.contains("proc extracted_proc {totalName} {\n    upvar 1 $totalName total\n"),
            "the nested write must reach the caller's frame: {result}"
        );
        assert!(
            result.contains("extracted_proc total\n"),
            "the call passes the variable's *name*: {result}"
        );
        assert!(
            !result.contains("extracted_proc $n"),
            "the loop variable is bound by the loop, not supplied by the caller: {result}"
        );
    }

    /// The same nesting through a `switch` clause body, which is not an
    /// `ArgRole::Body` argument at all: its arms are reached through the
    /// registry's own `CaseListSpec`, so the walk covers them only because it
    /// asks the shared same-frame walker rather than descending braces itself.

    #[test]
    fn tp_a_write_nested_in_a_switch_arm_is_carried_by_upvar() {
        crate::install_surfaces();
        let src = "set total 0\nswitch x {\n    x {\n        set total 5\n    }\n}\nputs $total\n";
        let result = outcome(src, "switch x {\n    x {\n        set total 5\n    }\n}").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "a switch arm's write must reach the caller's frame: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    /// A `dict for` binds its key and value names on every iteration, so they
    /// are the loop's own locals rather than parameters the caller supplies —
    /// while the `lappend` target nested in the body still leaves by name.
    ///
    /// Oracle: the extraction below prints `a b` on tclsh 8.6.18 and 9.0.4,
    /// as the original does.

    #[test]
    fn tp_a_loops_pair_bindings_are_locals_not_parameters() {
        crate::install_surfaces();
        let src =
            "set d {a 1 b 2}\nset out {}\ndict for {k v} $d {\n    lappend out $k\n}\nputs $out\n";
        let result = outcome(src, "dict for {k v} $d {\n    lappend out $k\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {d outName} {\n    upvar 1 $outName out\n"),
            "only the dictionary is a value parameter: {result}"
        );
        assert!(result.contains("extracted_proc $d out"), "{result}");
    }

    /// The nesting stops at a fresh variable frame.  A `proc` body inside the
    /// selection writes *that* proc's local, so classifying it as the
    /// selection's write would emit an `upvar` for a variable the moved code
    /// never touches.

    #[test]
    fn tp_a_nested_procs_own_writes_are_not_the_selections() {
        crate::install_surfaces();
        let src = "set inner 0\nproc helper {} {\n    set inner 1\n}\nputs $inner\n";
        let result = outcome(src, "proc helper {} {\n    set inner 1\n}").unwrap();
        assert!(
            result.contains("proc extracted_proc {} {"),
            "the nested proc's local is nobody's parameter: {result}"
        );
        assert!(
            !result.contains("upvar"),
            "no caller-frame write happened here: {result}"
        );
    }

    /// The mirror question — "is this variable read *after* the selection?" —
    /// is asked over the tail's statement tree too.  `incr total` carries no
    /// `$total` for the text scan to find, so a top-level-only tail scan
    /// would classify the write as a proc local and lose the caller's
    /// value.

    #[test]
    fn tp_a_role_named_read_nested_after_the_selection_keeps_the_upvar() {
        crate::install_surfaces();
        let src = "set total 0\nset total 5\nif {1} {\n    incr total\n}\n";
        let result = outcome(src, "set total 5").unwrap();
        assert!(
            result.contains("upvar 1 $totalName total"),
            "the later nested read makes `total` a live-out: {result}"
        );
        assert!(result.contains("extracted_proc total\n"), "{result}");
    }

    #[test]
    fn tp_a_write_read_after_the_selection_is_carried_by_upvar() {
        crate::install_surfaces();
        // With a value parameter the original
        // printed `after=1` and the refactored one printed `after=0`.
        let src = "set x 0\nset x 1\nputs $x\nputs \"after=$x\"\n";
        let result = outcome(src, "set x 1\nputs $x").unwrap();
        assert!(
            result.contains("upvar 1 $xName x"),
            "the write must reach the caller's frame: {result}"
        );
        assert!(
            result.contains("extracted_proc x\n"),
            "the call passes the variable's *name*: {result}"
        );
        assert!(result.contains("puts \"after=$x\""), "{result}");
    }

    #[test]
    fn tp_the_definition_lands_after_the_file_prologue() {
        crate::install_surfaces();
        // Not at line 0: a definition inserted above `package require` would
        // sit before the dialect/package setup it may depend on.
        let src = "package require Tcl\nset x 5\nputs $x\n";
        let result = outcome(src, "puts $x").unwrap();
        let package_line = result.find("package require Tcl").unwrap();
        let proc_line = result.find("proc extracted_proc").unwrap();
        assert!(package_line < proc_line, "{result}");
    }

    #[test]
    fn tp_the_generated_name_avoids_a_collision() {
        crate::install_surfaces();
        let src = "proc extracted_proc {} {}\nset x 5\nputs $x\n";
        let result = outcome(src, "puts $x").unwrap();
        assert!(result.contains("proc extracted_proc_2 {x}"), "{result}");
    }

    // FP/TN: refusals that keep behaviour.

    #[test]
    fn fp_refuses_a_selection_containing_return() {
        crate::install_surfaces();
        let src = "proc f {} {\n    set x 1\n    return $x\n}\n";
        let reason = outcome(src, "return $x").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_break() {
        crate::install_surfaces();
        let src = "foreach i {1 2 3} {\n    break\n}\n";
        let reason = outcome(src, "break").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_continue() {
        crate::install_surfaces();
        let src = "foreach i {1 2 3} {\n    continue\n}\n";
        let reason = outcome(src, "continue").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_global() {
        crate::install_surfaces();
        let src = "proc f {} {\n    global config\n    puts $config\n}\n";
        let reason = outcome(src, "global config").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_containing_upvar() {
        crate::install_surfaces();
        let src = "proc f {n} {\n    upvar 1 $n local\n}\n";
        let reason = outcome(src, "upvar 1 $n local").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_computed_variable_write() {
        crate::install_surfaces();
        let src = "set n counter\nset $n 1\nputs $counter\n";
        let reason = outcome(src, "set $n 1").unwrap_err();
        assert!(reason.contains("computed"), "{reason}");
    }

    #[test]
    fn fp_refuses_an_array_element_write() {
        crate::install_surfaces();
        let src = "set a(x) 1\nputs $a(x)\n";
        let reason = outcome(src, "set a(x) 1").unwrap_err();
        assert!(reason.contains("array element"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_selection_inside_a_namespace_eval() {
        crate::install_surfaces();
        let src = "namespace eval app {\n    set x 1\n    puts $x\n}\n";
        let reason = outcome(src, "puts $x").unwrap_err();
        assert!(reason.contains("namespace"), "{reason}");
    }

    #[test]
    fn tn_no_action_for_an_empty_selection() {
        crate::install_surfaces();
        let registry = registry("tcl9.0");
        let mut analyser = Analyser::new();
        let src = "set x 1\n";
        let analysis = analyser.analyse(src, "tcl9.0").clone();
        assert!(extract_proc(src, (0, 0), &analysis, &registry).is_none());
    }

    #[test]
    fn tn_no_action_for_a_selection_covering_no_whole_command() {
        crate::install_surfaces();
        // Half a word is not a command: nothing is offered rather than
        // something wrong being offered.
        let src = "set x 1\n";
        assert!(at(src, "et x").is_none());
    }

    #[test]
    fn tn_no_action_for_a_whitespace_only_selection() {
        crate::install_surfaces();
        let src = "set x 1\n\n\nputs $x\n";
        assert!(at(src, "\n\n\n").is_none());
    }

    // Dialect drift.

    /// iRules' `}{` ghost word separator (no space between an `if`'s
    /// condition and its body — the idiom every real iRule uses) must be
    /// read under the document's own grammar, never the segmenter's
    /// default.  Under the default grammar `{$x}{ … }` reads as one
    /// *composite* word (`{cond}` welded to `{body}`), so `if` sees a single
    /// argument instead of the required condition + body pair and
    /// `enclosing_scope`'s `ArgRole::Body` descent cannot find a body to
    /// descend into at all; under `f5-irules` it splits at the `}{`
    /// boundary into the ordinary two-word `if {cond} {body}` shape.

    #[test]
    fn extracts_an_irule_selection_across_the_brace_separator_idiom() {
        crate::install_surfaces();
        let snippet = "if {$x}{ set y 1 }";
        // Document the drift this test guards: the same text really does
        // segment differently under the two grammars.
        let default_cmds = tcl_source::segment::segment_commands(snippet);
        assert_eq!(
            default_cmds[0].argv.len(),
            2, // `if` + one composite `{$x}{ set y 1 }` argument
            "default grammar must weld `}}{{` into one word: {:?}",
            default_cmds[0].texts
        );
        let irules_cmds = tcl_source::segment::segment_commands_with_offset_and_config(
            snippet,
            0,
            tcl_lexer::LexerConfig::for_dialect("f5-irules"),
        );
        assert_eq!(
            irules_cmds[0].argv.len(),
            3, // `if` + condition + body, split at `}{`
            "iRules grammar must split `}}{{` into two words: {:?}",
            irules_cmds[0].texts
        );

        // A bare `extracted_proc` call is a direct proc call, which iRules
        // reject (IRULE5005: procs are invoked with `call`), and the extraction
        // motion boundary does not cover BIG-IP, so the selection is refused.
        let src = "proc handler {} {\n    if {$x}{\n        set y 1\n        set y 2\n    }\n    puts done\n}\n";
        assert!(at_dialect(src, "set y 1\n        set y 2", "f5-irules").is_none());
    }

    // Unit-level helpers.
}

mod inline_variable {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::inline_variable;

    fn run(source: &str, cursor: u32) -> Option<String> {
        let registry = tcl_registry::model::resolve_environment("tcl8.6")
            .default_context_registry()
            .commands()
            .clone();
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        inline_variable(
            source,
            cursor,
            &analysis,
            &registry,
            &LineIndex::new(source),
        )
        .map(|action| action.try_apply(source).unwrap())
    }

    #[test]
    fn inline_single_use() {
        crate::install_surfaces();
        let source = "set name \"hello\"\nputs $name";
        let applied = run(source, 0).expect("result");
        assert!(!applied.contains("set name"), "{applied:?}");
        assert!(applied.contains("\"hello\""), "{applied:?}");
    }
    #[test]
    fn inline_braced_reference() {
        crate::install_surfaces();
        let source = "set x 1\nputs ${x}";
        assert_eq!(run(source, 0).as_deref(), Some("puts 1"));
    }
    #[test]
    fn does_not_inline_braced_literal_with_subst_into_quotes() {
        crate::install_surfaces();
        // `set x {a $b}` holds the LITERAL `a $b`. Inlining it
        // into `"v: $x"` would turn `$b` into a live substitution, so the
        // refactor must decline rather than corrupt the value.
        let source = "set x {a $b}\nputs \"v: $x\"";
        assert_eq!(run(source, 0), None);
        // A `[cmd]` in a braced literal is equally unsafe.
        let source2 = "set x {a [cmd]}\nputs \"v: $x\"";
        assert_eq!(run(source2, 0), None);
        // FP-guard: a braced literal WITHOUT substitution chars still inlines.
        let source3 = "set x {a b}\nputs \"v: $x\"";
        assert_eq!(run(source3, 0).as_deref(), Some("puts \"v: a b\""));
    }
    #[test]
    fn inline_preserves_following_line_without_trailing_newline() {
        crate::install_surfaces();
        let source = "set x 1\nset y $x";
        assert_eq!(run(source, 0).as_deref(), Some("set y 1"));
    }
    #[test]
    fn inline_into_command_substitution() {
        crate::install_surfaces();
        // The only use sits inside `[…]`, so the reference resolves through
        // the substitution's own command.
        let source = "set timeout 30\nset result [list URL -timeout $timeout]";
        assert_eq!(
            run(source, 0).as_deref(),
            Some("set result [list URL -timeout 30]")
        );
        let unproved = "set timeout 30\nset result [http::geturl $url -timeout $timeout]";
        assert!(run(unproved, 0).is_none());
    }
    #[test]
    fn inline_into_nested_command_substitution() {
        crate::install_surfaces();
        let source = "set n 2\nputs [format %d [string repeat x $n]]";
        assert_eq!(
            run(source, 0).as_deref(),
            Some("puts [format %d [string repeat x 2]]")
        );
    }
    #[test]
    fn no_inline_of_a_reference_inside_a_braced_word() {
        crate::install_surfaces();
        // `expr {$n + 1}` holds `$n` in a braced literal, which `expr`
        // substitutes itself; the segmenter has no VAR token there, so
        // there is no reference span to rewrite.
        let source = "set n 2\nputs [expr {$n + 1}]";
        assert_eq!(run(source, 0), None);
    }
    #[test]
    fn inline_keeps_the_following_line_indentation() {
        crate::install_surfaces();
        // Deleting the `set` line must take its indentation with it.
        let source = "proc p {} {\n    set timeout 30\n    puts $timeout\n}\np";
        assert_eq!(
            run(source, 16).as_deref(),
            Some("proc p {} {\n    puts 30\n}\np")
        );
    }
    #[test]
    fn no_inline_multiple_uses() {
        crate::install_surfaces();
        assert!(run("set x 42\nputs $x\nputs $x", 0).is_none());
    }
    #[test]
    fn no_inline_read_form() {
        crate::install_surfaces();
        assert!(run("set x", 0).is_none());
    }
}

mod inline_proc {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::{Refactoring, inline_proc};
    use tcl_registry::CommandRegistry;

    fn registry(dialect: &str) -> std::sync::Arc<CommandRegistry> {
        tcl_registry::model::resolve_environment(dialect)
            .default_context_registry()
            .commands()
            .clone()
    }
    fn at_dialect(
        source: &str,
        needle: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Option<Refactoring> {
        let registry = registry(dialect.name);
        let analysis = Analyser::new().analyse(source, dialect.name);
        let cursor = u32::try_from(source.find(needle).expect("needle in source")).unwrap() + 1;
        inline_proc(source, cursor, &analysis, &registry)
    }
    fn at(source: &str, needle: &str) -> Option<Refactoring> {
        at_dialect(
            source,
            needle,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
    }
    fn outcome_for(
        source: &str,
        needle: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Result<String, String> {
        let action = at_dialect(source, needle, dialect).expect("a call to inline");
        match &action.disabled {
            Some(reason) => Err(reason.clone()),
            None => Ok(action.try_apply(source).unwrap()),
        }
    }
    fn outcome(source: &str, needle: &str) -> Result<String, String> {
        outcome_for(
            source,
            needle,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
    }

    #[test]
    fn inline_arguments_preserve_complete_words_and_refuse_changed_evaluation() {
        crate::install_surfaces();
        for source in [
            "proc show {value} {puts $value}\nshow a\\ b\n",
            "proc show {value} {puts $value}\nshow \"a\\x20b\"\n",
            "proc show {value} {puts $value}\nshow {a b}\n",
            "proc show {value} {puts $value}\nshow prefix$computed\n",
        ] {
            assert!(
                outcome_for(source, "show ", tcl_dialect::DialectProfile::plain_tcl()).is_err()
            );
        }
    }

    #[test]
    fn fp_refuses_a_write_nested_in_a_body() {
        crate::install_surfaces();
        let src =
            "proc reset {} {\n    if {1} {\n        set total 0\n    }\n}\nset total 99\nreset\n";
        let reason = outcome(src, "reset\n").unwrap_err();
        assert!(reason.contains("assigns or binds variables"), "{reason}");
    }

    /// A loop's own binding leaks exactly as an assignment does, and it is a
    /// `LoopVarList` word rather than a `VarWrite` one.
    ///
    /// Oracle: `n` keeps its old value after the call and holds 3 if the body
    /// is inlined.
    #[test]
    fn fp_refuses_a_loop_binding_in_the_body() {
        crate::install_surfaces();
        let src = "proc show {} {\n    foreach n {1 2 3} {\n        puts $n\n    }\n}\nshow\n";
        let reason = outcome(src, "show\n").unwrap_err();
        assert!(reason.contains("binds variables"), "{reason}");
    }

    /// A frame-sensitive command one level down is still frame-bound: a
    /// `return` inside an `if` body would return from the *caller* once
    /// inlined.
    #[test]
    fn fp_refuses_a_frame_sensitive_command_nested_in_a_body() {
        crate::install_surfaces();
        let src = "proc grab {} {\n    if {1} {\n        global config\n    }\n}\ngrab\n";
        let reason = outcome(src, "grab\n").unwrap_err();
        assert!(reason.contains("acts on the call frame"), "{reason}");
    }

    /// An expression operand one level below the body's own command is still
    /// an expression operand.
    ///
    /// Oracle: `check abc` prints 1, while `puts [expr {abc eq "abc"}]` fails
    /// with `invalid bareword "abc"` on tclsh 8.6.18 and 9.0.4.
    #[test]
    fn fp_refuses_a_bareword_bound_to_a_nested_expression_operand() {
        crate::install_surfaces();
        let src = "proc check {n} {\n    puts [expr {$n eq \"abc\"}]\n}\ncheck abc\n";
        let reason = outcome(src, "check abc").unwrap_err();
        assert!(reason.contains("expression variable"), "{reason}");
    }

    // -- TP: binding is performed and the result is correct ---------------
    #[test]
    fn tp_inlines_a_literal_argument() {
        crate::install_surfaces();
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 5\n";
        assert_eq!(
            outcome(src, "double 5").unwrap(),
            "proc double {x} {\n    expr {$x * 2}\n}\nexpr {5 * 2}\n"
        );
    }
    #[test]
    fn tp_binds_a_declared_default_when_the_call_omits_the_argument() {
        crate::install_surfaces();
        // C Tcl 9.0.3 prints `hello world` for the original.  The old textual
        // splice emitted `puts $name`, which errors on an unset variable.
        let src = "proc greet {{name world}} {\n    puts $name\n}\ngreet\n";
        assert_eq!(
            outcome(src, "greet\n").unwrap(),
            "proc greet {{name world}} {\n    puts $name\n}\nputs world\n"
        );
    }
    #[test]
    fn tp_a_written_argument_overrides_the_default() {
        crate::install_surfaces();
        let src = "proc greet {{name world}} {\n    puts $name\n}\ngreet there\n";
        assert_eq!(
            outcome(src, "greet there").unwrap(),
            "proc greet {{name world}} {\n    puts $name\n}\nputs there\n"
        );
    }
    #[test]
    fn tp_repeated_parameter_use_is_fine_for_a_literal() {
        crate::install_surfaces();
        let src = "proc sq {n} {\n    expr {$n * $n}\n}\nsq 7\n";
        assert_eq!(
            outcome(src, "sq 7").unwrap(),
            "proc sq {n} {\n    expr {$n * $n}\n}\nexpr {7 * 7}\n"
        );
    }
    #[test]
    fn tp_an_unread_args_tail_does_not_block_inlining() {
        crate::install_surfaces();
        let src = "proc shout {word args} {\n    puts $word\n}\nshout hi extra\n";
        assert_eq!(
            outcome(src, "shout hi").unwrap(),
            "proc shout {word args} {\n    puts $word\n}\nputs hi\n"
        );
    }
    #[test]
    fn tp_a_prefix_sharing_parameter_name_is_not_corrupted() {
        crate::install_surfaces();
        // tclsh 8.6.18 and 9.0.4: a free `$nn` fails in the proc, so inlining
        // refuses; bound, `$nn` keeps its own value beside `$n`.
        let src = "proc f {n} {\n    puts $n$nn\n}\nf 1\n";
        assert!(outcome(src, "f 1\n").is_err());
        let src = "proc f {n nn} {\n    list $n $nn\n}\nf 1 2\n";
        let result = outcome(src, "f 1 2\n").unwrap();
        assert!(result.ends_with("list 1 2\n"), "{result}");
    }

    // FP: refusals that keep behaviour.
    #[test]
    fn fp_refuses_a_braced_argument_whose_value_is_not_a_plain_word() {
        crate::install_surfaces();
        // Original prints `hello a b`; the
        // textual splice emitted `puts "hello {a b}"`, printing the braces.
        let src = "proc greet {name} {\n    puts \"hello $name\"\n}\ngreet {a b}\n";
        let reason = outcome(src, "greet {a b}").unwrap_err();
        assert!(reason.contains("inert literal"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_substituted_argument() {
        crate::install_surfaces();
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble $n\n";
        let reason = outcome(src, "double $n").unwrap_err();
        assert!(reason.contains("substituted at run time"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_non_numeric_value_in_an_expression_operand() {
        crate::install_surfaces();
        // `expr {abc * 2}` reads `abc` as a function name, not the string.
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble abc\n";
        let reason = outcome(src, "double abc").unwrap_err();
        assert!(reason.contains("nonnumeric"), "{reason}");
    }
    #[test]
    fn fp_refuses_too_few_arguments() {
        crate::install_surfaces();
        let src = "proc pair {a b} {\n    puts $a$b\n}\npair 1\n";
        let reason = outcome(src, "pair 1\n").unwrap_err();
        assert!(reason.contains("wrong # args"), "{reason}");
    }
    #[test]
    fn fp_refuses_too_many_arguments() {
        crate::install_surfaces();
        let src = "proc one {a} {\n    puts $a\n}\none 1 2\n";
        let reason = outcome(src, "one 1 2").unwrap_err();
        assert!(reason.contains("bind its original formals"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_body_that_reads_args() {
        crate::install_surfaces();
        let src = "proc all {args} {\n    puts $args\n}\nall 1 2\n";
        let reason = outcome(src, "all 1 2").unwrap_err();
        assert!(reason.contains("list"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_body_that_assigns_a_variable() {
        crate::install_surfaces();
        // `total` would survive in the caller and clobber a same-named one.
        let src = "proc reset {} {\n    set total 0\n}\nreset\n";
        let reason = outcome(src, "reset\n").unwrap_err();
        assert!(reason.contains("assigns or binds variables"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_body_using_upvar() {
        crate::install_surfaces();
        let src = "proc bind {name} {\n    upvar 1 $name local\n}\nbind x\n";
        let reason = outcome(src, "bind x\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_body_using_return() {
        crate::install_surfaces();
        let src = "proc answer {} {\n    return 42\n}\nanswer\n";
        let reason = outcome(src, "answer\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_body_using_global() {
        crate::install_surfaces();
        let src = "proc grab {} {\n    global config\n}\ngrab\n";
        let reason = outcome(src, "grab\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_multi_command_body() {
        crate::install_surfaces();
        let src = "proc two {} {\n    puts a\n    puts b\n}\ntwo\n";
        let reason = outcome(src, "two\n").unwrap_err();
        assert!(reason.contains("commands"), "{reason}");
    }
    #[test]
    fn fp_refuses_an_empty_body() {
        crate::install_surfaces();
        let src = "proc nothing {} {}\nnothing\n";
        let reason = outcome(src, "nothing\n").unwrap_err();
        assert!(reason.contains("0 commands"), "{reason}");
    }
    #[test]
    fn fp_refuses_a_computed_parameter_list() {
        crate::install_surfaces();
        let src = "proc makeargs {} {return {a b}}\nproc p [makeargs] {\n    puts $a\n}\np 1 2\n";
        // The formals are a run-time value, so no procedure is offered.
        assert!(at(src, "p 1 2").is_none());
    }

    // TN: nothing to offer.
    #[test]
    fn tn_no_action_on_a_builtin_call() {
        crate::install_surfaces();
        assert!(at("puts hello\n", "puts").is_none());
    }
    #[test]
    fn tn_no_action_on_an_unresolvable_head() {
        crate::install_surfaces();
        assert!(at("frobnicate 1\n", "frobnicate").is_none());
    }
    #[test]
    fn tn_no_action_outside_any_command() {
        crate::install_surfaces();
        assert!(at("\n\n", "\n").is_none());
    }

    // Unit-level predicates.
    #[test]
    fn fp_refuses_a_radix_prefix_the_target_release_lacks() {
        crate::install_surfaces();
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 0o17\n";
        assert_eq!(
            outcome_for(
                src,
                "double 0o17",
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile()
            )
            .unwrap(),
            "proc double {x} {\n    expr {$x * 2}\n}\nexpr {0o17 * 2}\n"
        );
        let reason = outcome_for(
            src,
            "double 0o17",
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        )
        .unwrap_err();
        assert!(reason.contains("nonnumeric"), "{reason}");
    }

    /// The bug end-to-end: `0xZZZ` is not a number in any release, so the
    /// refactor must refuse rather than emit `expr {0xZZZ * 2}`.
    #[test]
    fn fp_refuses_radix_invalid_digits_in_an_expr_operand() {
        crate::install_surfaces();
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 0xZZZ\n";
        let reason = outcome(src, "double 0xZZZ").unwrap_err();
        assert!(reason.contains("nonnumeric"), "{reason}");
    }
    #[test]
    fn inline_original_components_keep_literal_and_escaped_parameter_spelling() {
        crate::install_surfaces();
        for source in [
            "proc show {value} {puts {$value}}\nshow TEXT\n",
            "proc show {value} {puts \"escaped=\\$value $value\"}\nshow TEXT\n",
        ] {
            let result = outcome(source, "show TEXT").unwrap();
            assert!(result.contains("$value"), "{result}");
            assert!(!result.contains("{$TEXT}"), "{result}");
            if source.contains("escaped=") {
                assert!(result.contains("escaped=\\$value TEXT"), "{result}");
            } else {
                assert!(result.contains("puts {$value}"), "{result}");
            }
        }
        let source = "proc same {value} {expr {{${value}} eq \"$value\"}}\nsame 7\n";
        let nonnumeric = source.replace("same 7", "same TEXT");
        assert!(
            outcome(&nonnumeric, "same TEXT")
                .unwrap_err()
                .contains("nonnumeric")
        );
        let result = outcome(source, "same 7").unwrap();
        assert!(result.ends_with("expr {{${value}} eq \"7\"}\n"), "{result}");
        let source = "proc show {value} {puts $array($value)}\nshow TEXT\n";
        assert!(
            outcome(source, "show TEXT")
                .unwrap_err()
                .contains("array reference")
        );
    }
}

mod inline_proc_original_source {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::{Refactoring, inline_proc};

    fn action(source: &str, call: &str, clear_reports: bool) -> Option<Refactoring> {
        let mut analyser = Analyser::new();
        let mut analysis = analyser.analyse(source, "tcl8.6").clone();
        if clear_reports {
            analysis.all_procs.clear();
            analysis.global_scope.procs.clear();
        }
        let cursor = u32::try_from(source.rfind(call).unwrap()).unwrap();
        inline_proc(
            source,
            cursor,
            &analysis,
            analysis.resolved_registry().unwrap(),
        )
    }

    #[test]
    fn original_inline_uses_opaque_allocation_formals_and_absolute_body_with_reports_cleared() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-procedure-inline-binding
        // docs/design/analysis/name-resolution-proofs/refactor-original-procedure-inline-binding.md
        let source = r"proc p\uD800 {x} {puts $x}
 p\uD800 VALUE
";
        let result = action(source, r"p\uD800 VALUE", true).expect("actual original call");
        assert!(result.disabled.is_none(), "{:?}", result.disabled);
        assert!(result.try_apply(source).unwrap().ends_with(" puts VALUE\n"));
    }

    #[test]
    fn original_inline_keeps_inert_braced_data_and_refuses_erased_reads_or_free_cells() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-procedure-inline-binding
        // docs/design/analysis/name-resolution-proofs/refactor-original-procedure-inline-binding.md
        let literal = "proc p {x} {puts {$x}}\np VALUE\n";
        let result = action(literal, "p VALUE", false).unwrap();
        assert!(result.disabled.is_none(), "{:?}", result.disabled);
        assert!(result.try_apply(literal).unwrap().ends_with("puts {$x}\n"));
        for source in [
            "proc p {unused} {puts SAFE}\nset value VALUE\np $value\n",
            "proc p {x} {puts $outside}\np VALUE\n",
        ] {
            let call = if source.contains("p $value") {
                "p $value"
            } else {
                "p VALUE"
            };
            let result = action(source, call, false).expect("actual original call");
            assert!(result.disabled.is_some());
            assert_eq!(
                result.edits,
                [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
            );
        }
    }

    #[test]
    fn original_inline_bindings_keep_alias_prefix_expansion_defaults_and_arity() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-procedure-inline-binding
        // docs/design/analysis/name-resolution-proofs/refactor-original-procedure-inline-binding.md
        for (source, call, expected) in [
            (
                "proc p {x {y 2}} {expr {$x + $y}}\ninterp alias {} wrapped {} p 3\nwrapped\n",
                "wrapped\n",
                "expr {3 + 2}",
            ),
            (
                "proc p {x y} {expr {$x + $y}}\np {*}{3 4}\n",
                "p {*}",
                "expr {3 + 4}",
            ),
        ] {
            let result = action(source, call, true).expect("actual original call");
            assert!(result.disabled.is_none(), "{:?}", result.disabled);
            assert!(result.try_apply(source).unwrap().contains(expected));
        }
        let arity = "proc p {x} {puts $x}\np 1 2\n";
        let result = action(arity, "p 1 2", true).unwrap();
        assert!(result.disabled.is_some());
        assert_eq!(
            result.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
    }
}

mod inline_proc_original_boundaries {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::{Refactoring, inline_proc};

    fn action(source: &str, call: &str, dialect: &str) -> Option<Refactoring> {
        let analysis = Analyser::new().analyse(source, dialect);
        let cursor = u32::try_from(source.rfind(call)?).ok()?;
        inline_proc(source, cursor, &analysis, analysis.resolved_registry()?)
    }

    #[test]
    fn inlining_uses_actual_words_and_preserves_expression_construction() {
        crate::install_surfaces();
        for (source, needle, expected) in [
            (
                "proc p {x} {puts pre-${x}-post}\np VALUE",
                "p VALUE",
                "puts pre-VALUE-post",
            ),
            ("proc p {x} {expr {$x + 1}}\np 7", "p 7", "expr {7 + 1}"),
            (
                "proc p {x} {expr {{${x}} eq \"$x\"}}\np 7",
                "p 7",
                "expr {{${x}} eq \"7\"}",
            ),
        ] {
            let action = action(source, needle, "tcl").unwrap();
            assert!(action.disabled.is_none());
            assert!(action.try_apply(source).unwrap().ends_with(expected));
        }
    }

    #[test]
    fn logical_inline_selects_nested_source_calls_and_ignores_lambda_arguments() {
        crate::install_surfaces();
        let source = "interp alias {} run {} eval\nproc p {x} {expr {$x + 1}}\nrun {p 2}";
        let nested_action = action(source, "p 2", "tcl").unwrap();
        assert!(nested_action.disabled.is_none());
        assert!(
            nested_action
                .try_apply(source)
                .unwrap()
                .ends_with("run {expr {2 + 1}}")
        );
        let inert = "proc eval args {}; proc p {x} {expr {$x + 1}}; eval {p 2}";
        assert!(action(inert, "p 2", "tcl").is_none());
    }

    #[test]
    fn inline_refuses_a_body_builtin_shadowed_at_the_call_destination() {
        crate::install_surfaces();
        let source = "proc p {x} {puts $x}\nnamespace eval Other {\nproc puts {x} {return SHADOW}\np VALUE\n}\n";
        let action = action(source, "p VALUE", "tcl8.6").expect("actual procedure call");
        assert!(action.disabled.is_some());
        assert_eq!(
            action.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
    }

    #[test]
    fn logical_inline_keeps_braced_data_and_refuses_erased_or_free_reads() {
        crate::install_surfaces();
        let literal = "proc p {x} {puts {$x}}\np VALUE\n";
        let result = action(literal, "p VALUE", "tcl8.6").unwrap();
        assert!(result.disabled.is_none());
        assert!(result.try_apply(literal).unwrap().ends_with("puts {$x}\n"));
        for source in [
            "proc p {unused} {puts SAFE}\nset value VALUE\np $value\n",
            "proc p {x} {puts $outside}\np VALUE\n",
        ] {
            let needle = if source.contains("p $value") {
                "p $value"
            } else {
                "p VALUE"
            };
            let result = action(source, needle, "tcl8.6").unwrap();
            assert!(result.disabled.is_some());
            assert_eq!(
                result.edits,
                [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
            );
        }
    }

    #[test]
    fn alias_prefix_expansion_defaults_and_arity_follow_public_inline_contract() {
        crate::install_surfaces();
        for (source, needle, expected) in [
            (
                "proc p {x {y 2}} {expr {$x + $y}}\ninterp alias {} wrapped {} p 3\nwrapped\n",
                "wrapped\n",
                "expr {3 + 2}",
            ),
            (
                "proc p {x y} {expr {$x + $y}}\np {*}{3 4}\n",
                "p {*}",
                "expr {3 + 4}",
            ),
        ] {
            let result = action(source, needle, "tcl8.6").unwrap();
            assert!(result.disabled.is_none());
            assert!(result.try_apply(source).unwrap().contains(expected));
        }
        let arity = "proc p {x} {puts $x}\np 1 2\n";
        let result = action(arity, "p 1 2", "tcl8.6").unwrap();
        assert!(result.disabled.is_some());
        assert_eq!(
            result.edits,
            [] as [tcl_lsp_core::refactor::RefactorEdit; 0]
        );
    }

    #[test]
    fn inline_uses_the_current_original_call_header() {
        crate::install_surfaces();
        let source = "proc p {x} {expr {$x + 1}}\np 2";
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = u32::try_from(source.rfind("p 2").unwrap()).unwrap();
        let action = inline_proc(
            source,
            cursor,
            &analysis,
            analysis.resolved_registry().unwrap(),
        )
        .unwrap();
        assert!(action.disabled.is_none());
        assert!(action.try_apply(source).unwrap().ends_with("expr {2 + 1}"));
        assert!(
            inline_proc(
                &format!("{source} "),
                cursor,
                &analysis,
                analysis.resolved_registry().unwrap()
            )
            .is_none()
        );
    }

    #[test]
    fn inline_uses_written_actuals_and_formal_defaults() {
        crate::install_surfaces();
        let source = "proc p {x {y 3} args} {expr {$x + $y}}\np 2";
        let result = action(source, "p 2", "tcl").unwrap();
        assert!(result.disabled.is_none());
        assert!(result.try_apply(source).unwrap().ends_with("expr {2 + 3}"));
    }

    #[test]
    fn inline_refuses_dynamic_or_disagreed_formal_bindings() {
        crate::install_surfaces();
        for source in [
            "proc p {x} {puts $x}; p $value",
            "proc p {args x} {puts $x}; p 1 2",
            "proc p {x args} {puts $x}; p 2 [observable]",
        ] {
            let call = source.rfind("p ").unwrap();
            let result = inline_proc(
                source,
                u32::try_from(call).unwrap(),
                &Analyser::new().analyse(source, "tcl"),
                tcl_registry::model::resolve_environment("tcl")
                    .default_context_registry()
                    .commands(),
            );
            assert!(
                result.is_none_or(|action| action.disabled.is_some() && action.edits.is_empty()),
                "{source}"
            );
        }
    }
}

mod extraction_source_geometry {
    use tcl_lexer::{BracedVarStyle, LexerConfig};
    use tcl_lsp_core::code_actions::ActionKind;
    use tcl_lsp_core::refactor::{
        RefactorEdit, Refactoring, extract_proc, extract_proc_rename_command_for_analysis,
    };
    use tcl_registry::CommandRegistry;

    #[test]
    fn original_logical_extraction_keeps_current_read_only_edit_and_withdraws_missing_input() {
        crate::install_surfaces();
        // naming.refactor.original-frame-traversal
        // docs/design/analysis/name-resolution-proofs/refactor-original-frame-traversal.md
        let source = "set x 5
puts $x
puts done";
        let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        let registry = CommandRegistry::build_default();
        let start = u32::try_from(source.find("puts $x").unwrap()).unwrap();
        let selection = (start, start + 7);
        let action = extract_proc(source, selection, &analysis, &registry).unwrap();
        assert!(action.disabled.is_none(), "{:?}", action.disabled);
        assert!(
            action
                .try_apply(source)
                .unwrap()
                .contains("proc extracted_proc {x}")
        );
        analysis.resolved_input = None;
        assert!(extract_proc(source, selection, &analysis, &registry).is_none());
    }

    #[test]
    fn logical_extraction_scalar_proposals_keep_selected_grammar_and_refuse_unwritable_names() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let driver = tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
            .unwrap()
            .default_context_registry();
        for (style, source_word, expected) in [
            (BracedVarStyle::FirstClose, r"a\{b", Some("${a{b}")),
            (BracedVarStyle::FirstClose, r"a\{b\}c", None),
            (BracedVarStyle::Tcl9Nesting, r"a\{b\}c", Some("${a{b}c}")),
            (BracedVarStyle::Tcl9Nesting, r"a\{b", None),
        ] {
            let selected = format!("set {source_word}");
            let source = format!("{selected}\nputs done\n");
            let config = LexerConfig {
                braced_var: style,
                ..LexerConfig::for_profile(Some(profile))
            };
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                driver.clone(),
                config,
            );
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input)
                .analyse(&source, "reporting label");
            assert!(analysis.allows_lexical_declaration_advice());
            let action = extract_proc(
                &source,
                (0, u32::try_from(selected.len()).unwrap()),
                &analysis,
                driver.commands(),
            )
            .unwrap();
            if let Some(reference) = expected {
                assert!(
                    action.disabled.is_none(),
                    "{style:?} {source_word}: {:?}",
                    action.disabled
                );
                let rewritten = action.try_apply(&source).unwrap();
                assert!(
                    rewritten.contains(&format!("extracted_proc {reference}")),
                    "{rewritten}"
                );
                assert!(
                    rewritten.contains(&selected),
                    "the original selected body is retained"
                );
            } else {
                assert_eq!(action.edits, [] as [RefactorEdit; 0]);
                assert!(
                    action
                        .disabled
                        .as_deref()
                        .unwrap()
                        .contains("original source grammar")
                );
            }
        }
    }

    #[test]
    fn original_extraction_uses_retained_brace_grammar_and_withdraws_changed_owners() {
        crate::install_surfaces();
        // naming.refactor.original-frame-traversal
        // docs/design/analysis/name-resolution-proofs/refactor-original-frame-traversal.md
        let source = "if {1} {puts ${a{b}c}}\nputs done\n";
        let needle = "if {1} {puts ${a{b}c}}";
        let selection = (0, u32::try_from(needle.len()).unwrap());
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let driver = tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
            .unwrap()
            .default_context_registry();
        let registry = driver.commands();
        for (style, parameters) in [
            (BracedVarStyle::FirstClose, r"a\{b"),
            (BracedVarStyle::Tcl9Nesting, "a{b}c"),
        ] {
            let config = LexerConfig {
                braced_var: style,
                ..LexerConfig::for_profile(Some(profile))
            };
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                driver.clone(),
                config,
            );
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "reporting label");
            assert!(analysis.allows_lexical_declaration_advice());
            assert_eq!(analysis.body_lexer_config, Some(config));
            let action = extract_proc(source, selection, &analysis, registry).unwrap();
            assert!(action.disabled.is_none(), "{:?}", action.disabled);
            let rewritten = action.try_apply(source).unwrap();
            assert!(
                rewritten.contains(&format!("proc extracted_proc {{{parameters}}} {{")),
                "{style:?}: {rewritten}"
            );
            assert!(
                rewritten.contains(needle),
                "original selected body is retained"
            );

            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert!(extract_proc(source, selection, &missing, registry).is_none());
            let mut stale = analysis.clone();
            stale.body_lexer_config.as_mut().unwrap().braced_var = match style {
                BracedVarStyle::FirstClose => BracedVarStyle::Tcl9Nesting,
                BracedVarStyle::Tcl9Nesting => BracedVarStyle::FirstClose,
            };
            assert!(extract_proc(source, selection, &stale, registry).is_none());
            assert!(extract_proc(&format!("#{source}"), selection, &analysis, registry).is_none());

            let foreign = tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
                .unwrap()
                .default_context_registry();
            let older_same_store = std::sync::Arc::new(
                foreign.with_command_store(registry.snapshot().shared_registry()),
            );
            for context in [foreign, older_same_store] {
                let mut changed = analysis.clone();
                changed.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
                    profile, profile, context, config,
                ));
                assert!(extract_proc(source, selection, &changed, registry).is_none());
            }
        }
    }

    #[test]
    fn generated_rename_uses_genuine_afterimage_header_and_utf16_with_original_input() {
        crate::install_surfaces();
        let source = "# 😀\r\nputs café\r\n";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        let insertion = u32::try_from(source.find("puts").unwrap()).unwrap();
        let refactoring = Refactoring {
            title: "fixture".to_owned(),
            edits: vec![RefactorEdit {
                start: insertion,
                end: insertion,
                new_text: "proc café {} {}\r\n".to_owned(),
            }],
            kind: ActionKind::RefactorExtract,
            data_group: None,
            disabled: None,
        };
        let command =
            extract_proc_rename_command_for_analysis(&refactoring, source, &analysis).unwrap();
        assert_eq!(
            command.string_args[0],
            refactoring.try_apply(source).unwrap()
        );
        assert_eq!(command.string_args[1], "café");
        assert_eq!(command.args, vec![1, 5, 9]);
        assert!(
            extract_proc_rename_command_for_analysis(
                &refactoring,
                &format!("{source} "),
                &analysis
            )
            .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(extract_proc_rename_command_for_analysis(&refactoring, source, &missing).is_none());
    }

    #[test]
    fn generated_rename_does_not_select_rendered_comment_or_nonheader_names() {
        crate::install_surfaces();
        let source = "puts ok\n";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        let mut refactoring = Refactoring {
            title: "fixture".to_owned(),
            edits: vec![RefactorEdit {
                start: 0,
                end: 0,
                new_text: "# proc decoy {} {}\nset data generated\n".to_owned(),
            }],
            kind: ActionKind::RefactorExtract,
            data_group: None,
            disabled: None,
        };
        assert!(
            extract_proc_rename_command_for_analysis(&refactoring, source, &analysis).is_none()
        );
        refactoring.edits[0].new_text = "proc generated {} {}\n".to_owned();
        assert!(
            extract_proc_rename_command_for_analysis(&refactoring, source, &analysis).is_some()
        );
        refactoring.disabled = Some("source action unavailable".to_owned());
        assert!(
            extract_proc_rename_command_for_analysis(&refactoring, source, &analysis).is_none()
        );
        refactoring.disabled = None;
        refactoring.edits[0].start = 999;
        refactoring.edits[0].end = 999;
        assert!(
            extract_proc_rename_command_for_analysis(&refactoring, source, &analysis).is_none()
        );
    }
}

mod inline_variable_source_behavior {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{Refactoring, inline_variable};

    fn run(source: &str, cursor: u32) -> Option<String> {
        let reg = tcl_registry::model::resolve_environment("tcl8.6").default_context_registry();
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let li = LineIndex::new(source);
        inline_variable(source, cursor, &analysis, reg.commands(), &li)
            .map(|r| r.try_apply(source).unwrap())
    }

    fn authored(source: &str) -> Option<Refactoring> {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        inline_variable(
            source,
            0,
            &analysis,
            analysis.resolved_registry()?,
            &LineIndex::new(source),
        )
    }

    #[test]
    fn logical_inline_keeps_original_value_and_reference_component_extents() {
        crate::install_surfaces();
        for (source, expected) in [
            ("set held ${other}\nputs ${held}", Some("puts ${other}")),
            (
                "set held VALUE\nputs pre-${held}-post",
                Some("puts pre-VALUE-post"),
            ),
            ("set held VALUE\nputs $array($held)", None),
            ("set held {literal $inert}\nputs \"$held\"", None),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let registry = analysis.resolved_registry().unwrap();
            let index = LineIndex::new(source);
            let action = inline_variable(source, 0, &analysis, registry, &index);
            if let Some(expected) = expected {
                assert_eq!(action.unwrap().try_apply(source).unwrap(), expected);
            } else {
                assert!(action.is_none());
            }
            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert!(inline_variable(source, 0, &missing, registry, &index).is_none());
        }
    }

    #[test]
    fn logical_inline_edits_require_current_source_and_complete_metadata_owner() {
        crate::install_surfaces();
        // naming.core.original-dispatch-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
        let source = "set held VALUE\nputs $held";
        let analysis = Analyser::new().analyse(source, "tcl");
        let registry = analysis.resolved_registry().unwrap();
        let index = LineIndex::new(source);
        assert_eq!(
            inline_variable(source, 0, &analysis, registry, &index)
                .unwrap()
                .try_apply(source)
                .unwrap(),
            "puts VALUE"
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        let mut stale = analysis.clone();
        stale.body_lexer_config.as_mut().unwrap().strict_quoting =
            !analysis.body_lexer_config.unwrap().strict_quoting;
        let mut foreign = analysis.clone();
        let input = analysis.resolved_input.as_ref().unwrap();
        foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
            input.lexer_config(),
        ));
        for unavailable in [missing, stale, foreign] {
            assert!(inline_variable(source, 0, &unavailable, registry, &index).is_none());
        }
        assert!(
            inline_variable("set held OTHER\nputs $held", 0, &analysis, registry, &index).is_none()
        );
    }

    #[test]
    fn original_inline_variable_requires_exact_definition_and_unobserved_read() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-variable-inline-permission
        // docs/design/analysis/name-resolution-proofs/original-variable-inline-permission.md
        // Native proof: naming.refactor.variable-inline-literal-source-values
        // docs/design/analysis/name-resolution-proofs/inline-variable-literal-source-values.md
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
            let source = "set café 7\nputs ${café}";
            let analysis = Analyser::new().analyse(source, dialect);
            let registry = analysis.resolved_registry().unwrap();
            let index = LineIndex::new(source);
            let change = inline_variable(source, 0, &analysis, registry, &index).expect(dialect);
            assert_eq!(change.try_apply(source).unwrap(), "puts 7", "{dialect}");
            assert!(inline_variable("# stale source", 0, &analysis, registry, &index).is_none());
            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert!(inline_variable(source, 0, &missing, registry, &index).is_none());
        }
    }

    #[test]
    fn original_inline_variable_rejects_reassigned_cells_observers_and_value_effect_movement() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-variable-inline-permission
        // docs/design/analysis/name-resolution-proofs/original-variable-inline-permission.md
        // Native proof: naming.refactor.variable-inline-reassignment-read
        // docs/design/analysis/name-resolution-proofs/inline-variable-reassignment-read.md
        // Native proof: naming.refactor.variable-inline-callee-upvar-read
        // docs/design/analysis/name-resolution-proofs/inline-variable-callee-upvar-read.md
        // Native proof: naming.refactor.variable-inline-modern-read-observer
        // docs/design/analysis/name-resolution-proofs/inline-variable-modern-read-observer.md
        // Native proof: naming.refactor.variable-inline-legacy-read-observer
        // docs/design/analysis/name-resolution-proofs/inline-variable-legacy-read-observer.md
        for source in [
            "set x 1; set x 2; puts $x",
            "set x [incr counter]; puts $x",
            "set x 1; unset x; set x 2; puts $x",
            "proc observer {args} {puts observed}; trace variable x r observer; set x 1; puts $x",
            "set x 1; upvar #0 x alias; set alias 2; puts $x",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let cursor = u32::try_from(source.find("set x").unwrap()).unwrap();
            assert!(
                inline_variable(
                    source,
                    cursor,
                    &analysis,
                    analysis.resolved_registry().unwrap(),
                    &LineIndex::new(source)
                )
                .is_none(),
                "{source}"
            );
        }
    }

    #[test]
    fn no_inline_non_set() {
        crate::install_surfaces();
        assert!(run("puts \"hello\"", 0).is_none());
    }

    #[test]
    fn logical_inline_selects_the_exact_name_operand_and_same_scope_reference() {
        crate::install_surfaces();
        let source = "proc first {} {set held FIRST; puts $held}; proc second {} {set held SECOND; puts $held}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let registry = analysis.resolved_registry().unwrap();
        let cursor = u32::try_from(source.find("set held SECOND").unwrap()).unwrap();
        let action = inline_variable(source, cursor, &analysis, registry, &LineIndex::new(source))
            .expect("the declaration in the selected procedure");
        assert_eq!(
            action.try_apply(source).unwrap(),
            "proc first {} {set held FIRST; puts $held}; proc second {} {; puts SECOND}"
        );

        let repeated = "set held FIRST; set held SECOND; puts $held";
        let analysis = Analyser::new().analyse(repeated, "tcl");
        let cursor = u32::try_from(repeated.find("set held SECOND").unwrap()).unwrap();
        assert!(
            inline_variable(
                repeated,
                cursor,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(repeated)
            )
            .is_none()
        );

        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            inline_variable(
                repeated,
                0,
                &missing,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(repeated)
            )
            .is_none()
        );
        assert!(
            inline_variable(
                "# changed",
                0,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new("# changed")
            )
            .is_none()
        );
    }

    #[test]
    fn logical_inline_quote_proposals_keep_the_current_binding_and_source_gates() {
        crate::install_surfaces();
        let source = "set held \"a\\\"b\"\nputs \"v:$held\"";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_lexical_declaration_advice());
        let registry = analysis.resolved_registry().unwrap();
        let lines = LineIndex::new(source);
        assert_eq!(
            inline_variable(source, 0, &analysis, registry, &lines)
                .unwrap()
                .try_apply(source)
                .unwrap(),
            "puts \"v:a\\\"b\""
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(inline_variable(source, 0, &missing, registry, &lines).is_none());
        assert!(
            inline_variable(
                "set held CHANGED\nputs \"v:$held\"",
                0,
                &analysis,
                registry,
                &lines
            )
            .is_none()
        );
    }

    #[test]
    fn conditional_intent_retains_original_rhs_and_complete_postimage() {
        crate::install_surfaces();
        let source = "set held ${other}\nputs ${held}";
        assert_eq!(
            authored(source).unwrap().try_apply(source).unwrap(),
            "puts ${other}"
        );
        let source = "set held VALUE\nputs pre-${held}-post";
        assert_eq!(
            authored(source).unwrap().try_apply(source).unwrap(),
            "puts pre-VALUE-post"
        );
    }

    #[test]
    fn source_intent_refuses_future_reflection_and_unknown_history() {
        crate::install_surfaces();
        assert!(authored("set held VALUE\nputs $held\ninfo locals").is_none());
        assert!(authored("set held VALUE\nputs $held\nunknown_observer").is_none());
    }

    #[test]
    fn source_intent_does_not_cross_statements_or_earlier_dynamic_operands() {
        crate::install_surfaces();
        assert!(authored("set held ${other}\nset other CHANGED\nputs $held").is_none());
        assert!(authored("set held ${other}\nputs [set other CHANGED] $held").is_none());
    }

    #[test]
    fn conditional_inline_reborrows_nested_substitution_ancestry() {
        crate::install_surfaces();
        for source in [
            "set n 2\nputs [format %d [string repeat x $n]]",
            "proc p {} {set n 2; puts [format %d [string repeat x $n]]}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let cursor = u32::try_from(source.find("set n").unwrap()).unwrap();
            let action = inline_variable(
                source,
                cursor,
                &analysis,
                analysis.resolved_registry().unwrap(),
                &LineIndex::new(source),
            )
            .expect("conditional source intent retains genuine nested ancestry");
            assert!(
                action
                    .try_apply(source)
                    .unwrap()
                    .contains("[string repeat x 2]")
            );
        }
    }

    #[test]
    fn substitution_ancestry_cannot_cross_prior_commands_or_dynamic_operands() {
        crate::install_surfaces();
        for source in [
            "set n 2; puts [puts before; list $n]",
            "set n 2; puts $other [list $n]",
            "set n 2; puts [list $other] [list $n]",
            "set n 2; puts [format %d [puts before; list $n]]",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            assert!(
                inline_variable(
                    source,
                    0,
                    &analysis,
                    analysis.resolved_registry().unwrap(),
                    &LineIndex::new(source)
                )
                .is_none(),
                "{source}"
            );
        }
    }
}

mod extraction_availability {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::{LexerConfig, LineIndex};
    use tcl_lsp_core::refactor::{RefactorEdit, extract_variable};
    use tcl_registry::CommandRegistry;

    #[test]
    fn logical_extraction_keeps_supplied_availability_and_source_configuration() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let mut registry = CommandRegistry::build_default();
        registry.insert(tcl_registry::CommandSpec {
            surface: registry.get("dict").unwrap().surface,
            ..registry.get("set").unwrap().clone()
        });
        let commands = registry.snapshot().shared_registry();
        let current = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .with_command_store(std::sync::Arc::clone(&commands)),
        );
        let older = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.4").with_command_store(commands),
        );
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = LexerConfig {
            braced_var: tcl_dialect::BracedVarStyle::FirstClose,
            ..LexerConfig::for_file_grammar(profile.grammar)
        };
        let source = "puts {salt and pepper}";
        let index = LineIndex::new(source);
        let end = u32::try_from(source.len()).unwrap();
        let analyse = |context| {
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile, profile, context, config,
            );
            Analyser::new()
                .with_resolved_input(input)
                .analyse(source, profile.name)
        };
        let analysis = analyse(std::sync::Arc::clone(&current));
        let action = extract_variable(source, (5, end), "seasoning", &analysis, &index)
            .expect("available source setter");
        assert!(action.disabled.is_none());
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set seasoning {salt and pepper}\nputs $seasoning"
        );
        assert!(extract_variable(source, (5, end), "seasoning", &analyse(older), &index).is_none());
        assert!(analysis.allows_retained_logical_declaration_advice());

        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(extract_variable(source, (5, end), "seasoning", &missing, &index).is_none());
        let mut foreign = analysis.clone();
        foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
            config,
        ));
        assert!(extract_variable(source, (5, end), "seasoning", &foreign, &index).is_none());
        let mut stale = analysis;
        stale.body_lexer_config.as_mut().unwrap().braced_var =
            tcl_dialect::BracedVarStyle::Tcl9Nesting;
        assert!(extract_variable(source, (5, end), "seasoning", &stale, &index).is_none());
    }

    #[test]
    fn original_variable_extraction_never_promotes_naming_proposals_to_motion_permission() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-variable-extraction-permission
        // docs/design/analysis/name-resolution-proofs/refactor-original-variable-extraction-permission.md
        for source in [
            "proc p {} {puts literal}; p",
            "proc p {} {puts literal; puts $result}; p",
            "proc p {} {proc set {args} {}; puts literal}; p",
            "proc p {} {puts [unknown]}; p",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let start = u32::try_from(
                source
                    .find("literal")
                    .or_else(|| source.find("[unknown]"))
                    .unwrap(),
            )
            .unwrap();
            let length = if source.get(start as usize..).unwrap().starts_with("literal") {
                7
            } else {
                9
            };
            let action = extract_variable(
                source,
                (start, start + length),
                "café",
                &analysis,
                &LineIndex::new(source),
            )
            .unwrap();
            assert!(action.disabled.is_some());
            assert_eq!(action.edits, [] as [RefactorEdit; 0]);
            assert!(
                extract_variable(
                    &format!("#{source}"),
                    (start, start + length),
                    "result",
                    &analysis,
                    &LineIndex::new(source)
                )
                .is_none()
            );
        }
    }
}

mod member_formals {
    use tcl_compiler::analyser::Analyser;

    #[test]
    fn member_formals_keep_the_selected_original_paramlist_word() {
        crate::install_surfaces();
        let source = "oo::class create C {method m {value} {puts literal}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let image = tcl_lexer::SourceImage::document(source);
        let member = analysis
            .logical_source_member_at(
                &image,
                analysis.body_lexer_config.unwrap(),
                u32::try_from(source.find("m {value}").unwrap()).unwrap(),
            )
            .unwrap();
        let parameter = member.original_parameter_word().unwrap();
        assert_eq!(parameter.bytes(), b"{value}");
        assert_eq!(member.original_source_formals().unwrap()[0].name, "value");
    }
}

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

fn logical_analysis(
    source: &str,
    environment: &str,
    registry: std::sync::Arc<CommandRegistry>,
) -> tcl_compiler::analyser::AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::from_grammar(profile.grammar);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for(environment).with_command_store(registry),
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile, profile, context, config,
        ))
        .analyse(source, profile.name)
}

fn lexical_analysis(source: &str, registry: &tcl_registry::CommandRegistry) -> AnalysisResult {
    let point = tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79);
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "explicit-lexical-rewrite",
        &[],
        "Logical rewrite source advice",
        point,
    )
    .intern();
    let context = tcl_lsp_core::context_for_dialect_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(analysis.allows_lexical_declaration_advice());
    assert!(!analysis.has_original_vendor_source_names());
    analysis
}

mod rewrite_permissions {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::{RefactorEdit, brace_expr, if_to_switch, switch_to_dict};

    #[test]
    fn original_source_rewrites_require_current_handler_and_distinct_permissions() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-source-rewrite-permissions
        // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
        let source = "expr 1 + 2";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let action = brace_expr(source, 0, &analysis).expect("selected original expr");
        assert_eq!(action.edits, [] as [RefactorEdit; 0]);
        assert!(
            action
                .disabled
                .unwrap()
                .starts_with("missing-expression-evaluation-equivalence:")
        );
        assert!(brace_expr("# displaced\nexpr 1 + 2", 0, &analysis).is_none());
        for name in ["expr", "if", "switch"] {
            let source = format!("proc {name} {{args}} {{}}; {name} 1");
            let cursor = u32::try_from(source.rfind(name).unwrap()).unwrap();
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            let index = LineIndex::new(&source);
            let action = match name {
                "expr" => brace_expr(&source, cursor, &analysis),
                "if" => if_to_switch(&source, cursor, &analysis, &index),
                "switch" => switch_to_dict(&source, cursor, &analysis, &index),
                _ => unreachable!(),
            };
            assert!(action.is_none(), "{name}");
        }
    }

    #[test]
    fn source_rewrites_keep_actual_availability_and_command_horizons() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let mut registry = tcl_registry::CommandRegistry::build_default();
        registry.insert(tcl_registry::CommandSpec {
            surface: registry.get("dict").unwrap().surface,
            ..registry.get("expr").unwrap().clone()
        });
        let commands = registry.snapshot().shared_registry();
        let current = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .with_command_store(std::sync::Arc::clone(&commands)),
        );
        let older = std::sync::Arc::new(
            tcl_registry::model::ingress::static_context_for("tcl8.4").with_command_store(commands),
        );
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        let source = "interp alias {} evaluate {} expr; evaluate 1 + 2";
        let invocation_cursor = u32::try_from(source.rfind("evaluate").unwrap()).unwrap();
        let analyse = |source: &str, context| {
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile, profile, context, config,
            );
            Analyser::new()
                .with_resolved_input(input)
                .analyse(source, profile.name)
        };
        let analysis = analyse(source, std::sync::Arc::clone(&current));
        assert!(brace_expr(source, invocation_cursor, &analysis).is_some());
        assert!(brace_expr(source, invocation_cursor, &analyse(source, older)).is_none());

        let replaced = "proc expr args {}; expr 1 + 2";
        let cursor = u32::try_from(replaced.rfind("expr").unwrap()).unwrap();
        assert!(
            brace_expr(
                replaced,
                cursor,
                &analyse(replaced, std::sync::Arc::clone(&current))
            )
            .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        let mut foreign = analysis.clone();
        foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
            config,
        ));
        let mut stale = analysis;
        stale.body_lexer_config.as_mut().unwrap().braced_var =
            tcl_dialect::BracedVarStyle::FirstClose;
        for unavailable in [missing, foreign, stale] {
            assert!(brace_expr(source, invocation_cursor, &unavailable).is_none());
        }
    }

    #[test]
    fn logical_source_rewrite_keeps_captured_values_outside_written_clause_positions() {
        crate::install_surfaces();
        // naming.refactor.original-source-rewrite-permissions
        // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
        let plain = "interp alias {} evaluate {} expr\nevaluate 1 + 2";
        let analysis = Analyser::new().analyse(plain, "tcl");
        let cursor = u32::try_from(plain.rfind("evaluate").unwrap()).unwrap();
        assert!(brace_expr(plain, cursor, &analysis).is_some());
        let captured = "interp alias {} evaluate {} expr 1\nevaluate + 2";
        let analysis = Analyser::new().analyse(captured, "tcl");
        let cursor = u32::try_from(captured.rfind("evaluate").unwrap()).unwrap();
        assert!(brace_expr(captured, cursor, &analysis).is_none());
    }

    #[test]
    fn original_dictionary_conversion_does_not_insert_into_an_existing_or_observed_cell() {
        crate::install_surfaces();
        // Implementation contract: naming.refactor.original-source-rewrite-permissions
        // docs/design/analysis/name-resolution-proofs/refactor-original-source-rewrite-permissions.md
        for prefix in [
            "set result_map kept; ",
            "set result_map kept; trace add variable result_map read observer; ",
        ] {
            let source = format!(
                "{prefix}switch -exact -- $subject {{A {{return first}} B {{return second}}}}"
            );
            let cursor = u32::try_from(source.find("switch").unwrap()).unwrap();
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            if let Some(action) = switch_to_dict(
                &source,
                cursor,
                &analysis,
                &tcl_lexer::LineIndex::new(&source),
            ) {
                assert_eq!(action.edits, [] as [RefactorEdit; 0]);
                assert!(
                    action
                        .disabled
                        .unwrap()
                        .starts_with("missing-fresh-store-and-insertion:")
                );
            }
        }
    }
}

mod authored_clause_plan {
    use tcl_lexer::{LexerConfig, LineIndex};
    use tcl_lsp_core::refactor::if_to_switch;
    use tcl_registry::{ArgRole, CommandRegistry};

    /// This refactor walks whatever clause plan the registry resolves for
    /// `if` — never a hardcoded Rust-side `if`/`elseif`/`else` keyword
    /// table — so a pack overlay that redeclares `if`'s own grammar (a
    /// registry fact a `.tclspec` pack states exactly the same way) is
    /// still read correctly. Negative: a pack overlay for `if` with no
    /// clause grammar at all has nothing for `clause_plan` to walk, so the
    /// conversion declines rather than guessing.
    #[test]
    fn if_to_switch_reads_the_clause_plan() {
        use tcl_registry::{
            Arity, ClauseGrammarSpec, ClauseRow, ClauseSelection, ClauseSlot, ClauseTiming,
            CommandSpec,
        };
        const COND_CLAUSE: &[ClauseSlot] =
            &[ClauseSlot::of(ArgRole::Expr), ClauseSlot::of(ArgRole::Body)];
        // Deliberately not the shipped grammar's shape (no `then` noise
        // word, no `else` tail) — a pack's own if-shaped grammar, not a
        // copy of `if`'s real one.
        const PACK_GRAMMAR: ClauseGrammarSpec = ClauseGrammarSpec {
            head: ClauseRow::head(COND_CLAUSE, ClauseTiming::Selected),
            rows: &[ClauseRow::repeated(
                "elseif",
                COND_CLAUSE,
                ClauseTiming::Selected,
            )],
            tail: None,
            fallthrough_body: None,
            default_clause: None,
            selection: ClauseSelection::FirstMatch,
            surface: None,
        };
        crate::install_surfaces();

        let source = "if {$x eq \"a\"} {\n    puts \"alpha\"\n} elseif {$x eq \"b\"} {\n    puts \"beta\"\n}";
        let li = LineIndex::new(source);
        let config = LexerConfig::default();
        let analyse = |registry: &tcl_registry::CommandRegistry| {
            let selected = super::lexical_analysis(source, registry);
            let original = selected.resolved_input.as_ref().unwrap();
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                original.analyser_profile(),
                original.unit_profile(),
                original.context_registry(),
                config,
            );
            tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input)
                .analyse(source, original.analyser_profile().name)
        };

        let mut with_grammar = CommandRegistry::build_default();
        // Retain the independently selected baseline operation. These custom
        // clauses supply source advice, not Native entry or rewrite equivalence.
        let with_operation = with_grammar.get("if").unwrap().lowering_hook;
        with_grammar.insert(CommandSpec {
            name: "if",
            arity: Arity::at_least(2),
            arg_role_resolver_roles: &[ArgRole::Expr, ArgRole::Body],
            clause_grammar: Some(&PACK_GRAMMAR),
            lowering_hook: with_operation,
            ..CommandSpec::DEFAULT
        });
        let with_analysis = analyse(&with_grammar);
        let r = if_to_switch(source, 0, &with_analysis, &li);
        assert!(
            r.is_some(),
            "a pack-declared if-shaped grammar still converts"
        );

        let mut without_grammar = CommandRegistry::build_default();
        let without_operation = without_grammar.get("if").unwrap().lowering_hook;
        without_grammar.insert(CommandSpec {
            name: "if",
            arity: Arity::at_least(2),
            clause_grammar: None,
            lowering_hook: without_operation,
            ..CommandSpec::DEFAULT
        });
        let without_analysis = analyse(&without_grammar);
        assert!(
            if_to_switch(source, 0, &without_analysis, &li).is_none(),
            "a command without a clause grammar is never converted"
        );
    }
}

mod datagroup_metadata {
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::extract_to_datagroup_with_analysis;
    use tcl_registry::CommandRegistry;

    fn authored_output_registry() -> std::sync::Arc<CommandRegistry> {
        // An independently authored source surface, not an F5 execution model.
        const OUTPUTS: &[tcl_registry::SubCommand] = &[
            tcl_registry::SubCommand {
                name: "match",
                arity: tcl_registry::Arity::exact(3),
                ..tcl_registry::SubCommand::DEFAULT
            },
            tcl_registry::SubCommand {
                name: "lookup",
                arity: tcl_registry::Arity::exact(2),
                ..tcl_registry::SubCommand::DEFAULT
            },
        ];
        let mut registry = CommandRegistry::build_default();
        registry.insert(tcl_registry::CommandSpec {
            name: "class",
            surface: Some(tcl_dialect::model::SpecSurface::TCL90_PLUS),
            subcommands: OUTPUTS,
            ..tcl_registry::CommandSpec::DEFAULT
        });
        std::sync::Arc::new(registry)
    }

    #[test]
    fn supplied_datagroup_advice_keeps_actual_output_availability_and_arm_horizons() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let source =
            "if {$x eq \"one\"} {set answer FIRST} elseif {$x eq \"two\"} {set answer SECOND}";
        let registry = authored_output_registry();
        let analysis = super::logical_analysis(source, "tcl9.0", registry.clone());
        let index = LineIndex::new(source);
        let action = extract_to_datagroup_with_analysis(source, 0, "answers", &analysis, &index)
            .expect("current authored output metadata and genuine original arm operations");
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set answer [class lookup $x answers]"
        );
        assert_eq!(action.data_group.as_ref().unwrap().records.len(), 2);
        let older = super::logical_analysis(source, "tcl8.4", registry.clone());
        assert!(extract_to_datagroup_with_analysis(source, 0, "answers", &older, &index).is_none());
        for prefix in ["proc set args {}; ", "proc class args {}; "] {
            let replaced = format!("{prefix}{source}");
            let analysis = super::logical_analysis(&replaced, "tcl9.0", registry.clone());
            let cursor = u32::try_from(prefix.len()).unwrap();
            assert!(
                extract_to_datagroup_with_analysis(
                    &replaced,
                    cursor,
                    "answers",
                    &analysis,
                    &LineIndex::new(&replaced)
                )
                .is_none(),
                "{prefix}"
            );
        }
    }

    #[test]
    fn supplied_datagroup_advice_keeps_written_clauses_and_current_document_owner() {
        crate::install_surfaces();
        // naming.core.original-dispatch-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
        let tail = "choose {$x eq \"one\"} {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
        let source = format!("interp alias {{}} choose {{}} if\n{tail}");
        let registry = authored_output_registry();
        let analysis = super::logical_analysis(&source, "tcl9.0", registry.clone());
        let cursor = u32::try_from(source.rfind("choose").unwrap()).unwrap();
        let index = LineIndex::new(&source);
        assert!(
            extract_to_datagroup_with_analysis(&source, cursor, "answers", &analysis, &index)
                .is_some()
        );
        let captured = "interp alias {} choose {} if {$x eq \"one\"}\nchoose {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
        let captured_analysis = super::logical_analysis(captured, "tcl9.0", registry);
        assert!(
            extract_to_datagroup_with_analysis(
                captured,
                u32::try_from(captured.rfind("choose").unwrap()).unwrap(),
                "answers",
                &captured_analysis,
                &LineIndex::new(captured)
            )
            .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        let mut stale = analysis.clone();
        stale.body_lexer_config.as_mut().unwrap().strict_quoting =
            !analysis.body_lexer_config.unwrap().strict_quoting;
        let mut foreign = analysis.clone();
        let input = analysis.resolved_input.as_ref().unwrap();
        foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::resolve_environment("tcl9.0").default_context_registry(),
            input.lexer_config(),
        ));
        for unavailable in [missing, stale, foreign] {
            assert!(
                extract_to_datagroup_with_analysis(
                    &source,
                    cursor,
                    "answers",
                    &unavailable,
                    &index
                )
                .is_none()
            );
        }
        assert!(
            extract_to_datagroup_with_analysis("# stale", cursor, "answers", &analysis, &index)
                .is_none()
        );
    }

    #[test]
    fn supplied_datagroup_alias_does_not_restore_a_removed_output_handler() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let source = "rename if saved_if\ninterp alias {} choose {} saved_if\nchoose {$x eq \"one\"} {puts SAME} elseif {$x eq \"two\"} {puts SAME}";
        let registry = authored_output_registry();
        let analysis = super::logical_analysis(source, "tcl9.0", registry);
        let cursor = u32::try_from(source.rfind("choose").unwrap()).unwrap();
        assert!(
            extract_to_datagroup_with_analysis(
                source,
                cursor,
                "answers",
                &analysis,
                &LineIndex::new(source)
            )
            .is_none()
        );
        for dialect in ["tcl9.0", "f5-irules"] {
            let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
            assert!(!analysis.allows_retained_logical_declaration_advice());
            assert!(
                extract_to_datagroup_with_analysis(
                    source,
                    cursor,
                    "answers",
                    &analysis,
                    &LineIndex::new(source)
                )
                .is_none()
            );
        }
    }
}

mod standalone_body_roles {
    use tcl_lexer::LexerConfig;
    use tcl_lsp_core::refactor::{find_command_at, walk_commands};
    use tcl_registry::CommandRegistry;

    #[test]
    fn standalone_walks_reborrow_original_body_and_lambda_contents_under_the_selected_grammar() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for config in [
            LexerConfig::for_dialect("tcl8.6"),
            LexerConfig::for_dialect("tcl9.0"),
            LexerConfig::for_dialect("jim"),
        ] {
            for source in [
                "if {1} {return ${value}}",
                "apply {{} {return ${value}}}",
                "if {1} {apply {{} {return ${value}}}}",
            ] {
                let cursor = u32::try_from(source.find("return").unwrap()).unwrap();
                let command = find_command_at(source, cursor, Some("return"), &registry, config)
                    .expect("actual braced body retains its nested original command");
                assert_eq!(command.argv[0].span.start(), cursor);
                let calls = walk_commands(source, &registry, config);
                assert!(
                    calls
                        .iter()
                        .any(|(words, _, _)| words.first().is_some_and(|head| head == "return"))
                );
            }
        }
    }

    #[test]
    fn braced_heads_retain_absolute_original_body_geometry() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let source = "{proc} p {} {{if} 1 {set x 1}}";
        let cursor = u32::try_from(source.find("set x").unwrap()).unwrap();
        let command = find_command_at(
            source,
            cursor,
            Some("set"),
            &registry,
            LexerConfig::default(),
        )
        .expect("nested command through actual braced heads");
        assert_eq!(command.name(), "set");
        assert_eq!(command.span.start(), cursor);
    }

    #[test]
    fn profileless_alias_and_disagreeing_numeric_roles_stay_unavailable() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for source in [
            "interp alias {} alias_if {} if; alias_if 1 {set x 1}",
            "after 0d5 {set x 1}",
        ] {
            let cursor = u32::try_from(source.find("set x").unwrap()).unwrap();
            assert!(
                find_command_at(
                    source,
                    cursor,
                    Some("set"),
                    &registry,
                    LexerConfig::default()
                )
                .is_none()
            );
        }
    }
}

mod original_extraction_permissions {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::refactor::extract_proc;

    fn run(
        source: &str,
        command: &str,
        dialect: &str,
    ) -> Option<tcl_lsp_core::refactor::Refactoring> {
        let analysis = Analyser::new().analyse(source, dialect);
        let start = u32::try_from(source.find(command).unwrap()).unwrap();
        let end = start + u32::try_from(command.len()).unwrap();
        extract_proc(
            source,
            (start, end),
            &analysis,
            analysis.resolved_registry().unwrap(),
        )
    }

    #[test]
    fn original_extract_name_collision_uses_live_publications() {
        crate::install_surfaces();
        let source =
            "proc extracted_proc {} {}; interp alias {} extracted_proc_2 {} list; puts VALUE";
        let action = run(source, "puts VALUE", "tcl8.6").unwrap();
        let output = action.try_apply(source).unwrap();
        assert!(output.contains("proc extracted_proc_3"), "{output:?}");
    }

    #[test]
    fn original_extraction_rejects_replaced_setter() {
        crate::install_surfaces();
        let source = "interp alias {} write {} set held\nwrite 2\nproc set args {}\nset hidden 1";
        assert!(run(source, "set hidden 1", "tcl").is_none());
    }
}

mod deeply_nested_scopes {
    use std::fmt::Write as _;
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::refactor::inline_variable;

    #[test]
    fn deeply_nested_namespaces_survive_inline_variable() {
        const DEPTH: u32 = 80;
        crate::install_surfaces();
        let mut source = String::new();
        for i in 0..DEPTH {
            writeln!(source, "namespace eval ns{i} {{").unwrap();
        }
        let cursor = u32::try_from(source.len()).unwrap();
        source.push_str("set x 1\nputs $x\n");
        for _ in 0..DEPTH {
            source.push_str("}\n");
        }
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let analysis = Analyser::new().analyse(&source, "tcl8.6");
                let _ = inline_variable(
                    &source,
                    cursor,
                    &analysis,
                    analysis.resolved_registry().unwrap(),
                    &LineIndex::new(&source),
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

mod datagroup_expression_domains {
    use tcl_lexer::{LexerConfig, LineIndex};
    use tcl_lsp_core::refactor::{
        equality_source::{scalar_string_disjunction, scalar_string_equality},
        extract_to_datagroup_from_if,
    };
    use tcl_registry::CommandRegistry;

    #[test]
    fn data_group_conditions_share_configured_expression_topology_and_completed_literals() {
        crate::install_surfaces();
        for dialect in ["tcl8.6", "tcl9.1", "jim"] {
            let environment = tcl_registry::model::resolve_environment(dialect);
            let config = LexerConfig::for_profile(Some(environment.analyser_profile()));
            let mut context = tcl_syntax::expr::parser::ExprParseContext::for_profile(
                environment.analyser_profile(),
            );
            context.lexer_grammar = config.grammar_over(context.lexer_grammar);
            let (subject, values) = scalar_string_disjunction(
                r#"($x eq "a||b") || ($x eq {$literal})"#,
                config,
                &context,
            )
            .expect("actual OR nodes preserve literal operator and sigil data");
            assert_eq!(subject.name(), "x");
            assert_eq!(values, ["a||b", "$literal"]);
            let (_, values) =
                scalar_string_disjunction(r#"$x eq {"80"} || $x eq { 80 }"#, config, &context)
                    .unwrap();
            assert_eq!(values, ["\"80\"", " 80 "]);
            assert!(scalar_string_equality(r#"$x == "GET""#, config, &context).is_some());
            for condition in [
                r#"$x == "01""#,
                r"$x eq one",
                r#"$x eq "$dynamic""#,
                r#"{$x eq "one"}"#,
            ] {
                assert!(
                    scalar_string_equality(condition, config, &context).is_none(),
                    "{dialect}: {condition}"
                );
            }
            assert!(
                scalar_string_disjunction(r#"$x eq "one" || $y eq "two""#, config, &context)
                    .is_none()
            );
            let mut incompatible = config;
            incompatible.expand_syntax = !config.expand_syntax;
            assert!(scalar_string_equality(r#"$x eq "one""#, incompatible, &context).is_none());
        }
        let environment = tcl_registry::model::resolve_environment("f5-irules");
        let registry = environment.default_context_registry();
        let config = LexerConfig::from_grammar(environment.grammar());
        let source = r#"if {$x eq {"80"} || $x eq { 80 }} {puts SAME}"#;
        let action = extract_to_datagroup_from_if(
            source,
            0,
            "literal_keys",
            registry.commands(),
            &LineIndex::new(source),
            config,
        )
        .expect("standalone source proposal has independently retained expression axes");
        let group = action.data_group.as_ref().unwrap();
        assert_eq!(
            group.records,
            [
                ("\"80\"".to_owned(), String::new()),
                (" 80 ".to_owned(), String::new())
            ]
        );
        assert_eq!(group.value_type, "string");
        let unavailable = CommandRegistry::build_default();
        assert!(
            extract_to_datagroup_from_if(
                source,
                0,
                "literal_keys",
                &unavailable,
                &LineIndex::new(source),
                config,
            )
            .is_none()
        );
        let mixed =
            r#"if {$x eq "one" || $x eq "two"} {puts FIRST} elseif {$x eq "three"} {puts SECOND}"#;
        assert!(
            extract_to_datagroup_from_if(
                mixed,
                0,
                "literal_keys",
                registry.commands(),
                &LineIndex::new(mixed),
                config,
            )
            .is_none()
        );
    }
}

mod expression_postimages {

    #[test]
    fn refuses_a_well_formed_postimage_with_a_different_tree() {
        crate::install_surfaces();
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let context = tcl_syntax::expr::parser::ExprParseContext::for_profile(profile);
        let expression = tcl_syntax::expr::OriginalSourceExpression::capture(
            "1 + 2 * 3",
            &context,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert!(expression.same_parse_as("1 + 2 * 3"));
        assert!(!expression.same_parse_as("(1 + 2) * 3"));
    }
}
