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

mod extract_variable;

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

mod datagroup;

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

mod extract_proc;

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

mod inline_proc;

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

mod inline_proc_original_boundaries;

mod extraction_source_geometry;

mod inline_variable_source_behavior;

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
