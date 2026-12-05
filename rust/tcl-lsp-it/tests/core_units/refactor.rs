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
    mod tests {
        use tcl_syntax::word_rules::lexical_unicode_source_word_matches;

        #[test]
        fn bracing_recheck_refuses_a_different_value_or_interpolation() {
            let config = tcl_lexer::LexerConfig::default();
            assert!(lexical_unicode_source_word_matches(
                "{1 + 2}", "1 + 2", config
            ));
            assert!(!lexical_unicode_source_word_matches(
                "{1 + 3}", "1 + 2", config
            ));
            assert!(!lexical_unicode_source_word_matches("\"$x\"", "$x", config));
        }
    }

    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::{RefactorEdit, Refactoring, brace_expr};
    use tcl_lexer::LineIndex;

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
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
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
            let analysis = tcl_irules::analyser().analyse(source, profile);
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
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
            let action = brace_expr(source, 0, &analysis).expect("current expression shape");
            assert_eq!(action.edits, [] as [RefactorEdit; 0]);
        }
    }
}

mod expression_parens {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::{parenthesise_expression, remove_redundant_parens};

    fn analysis(source: &str, dialect: &str) -> tcl_diagnostics::analyser::AnalysisResult {
        tcl_irules::analyser().analyse(source, dialect)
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
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_model::source_command::find_original_command_at;

    #[test]
    fn original_command_cursor_uses_actual_body_geometry_after_reports_are_erased() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-refactor-command-selection
        // docs/design/analysis/name-resolution-proofs/original-refactor-command-selection.md
        for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let source = "proc p {} {\n    set timeout 30\n    puts $timeout\n}\np";
            let mut analysis = tcl_irules::analyser().analyse(source, engine);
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
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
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
        let mut analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
        let analysis = tcl_irules::analyser().analyse(quoted, "tcl8.6");
        let cursor = u32::try_from(quoted.find("set local").unwrap()).unwrap();
        let command = find_original_command_at(quoted, cursor, &analysis).unwrap();
        assert_eq!(command.span.start(), 0);
        assert_eq!(command.name(), "proc");
    }
}

mod switch_to_dict;

mod extract_variable;

mod switch_to_dict_additional {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::{Refactoring, switch_to_dict};
    use tcl_lexer::LineIndex;

    fn run(source: &str, cursor: u32, dialect: &str) -> Option<Refactoring> {
        let analysis = tcl_irules::analyser().analyse(source, dialect);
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
    use tcl_ide_edit::refactor::{Refactoring, extract_to_datagroup, extract_to_datagroup_from_if};
    use tcl_lexer::LineIndex;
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
            environment_registry("f5-irules").facts(),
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
            let result =
                extract_to_datagroup(source, 0, "", registry.facts(), &index, config(dialect));
            assert_eq!(result.is_some(), available, "{dialect}");
        }
    }
}

mod if_to_switch;

mod datagroup_literal_output {
    use tcl_ide_edit::refactor::{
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
            (tcl_registry::model::resolve_environment("f5-irules")
                .default_context_registry()
                .commands())
            .facts(),
            &tcl_lexer::LineIndex::new(source),
            config(),
        )
    }
    pub(super) fn switch_dg(source: &str, name: &str) -> Option<Refactoring> {
        extract_to_datagroup_from_switch(
            source,
            0,
            name,
            reg().facts(),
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
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::{Refactoring, if_to_switch};
    use tcl_lexer::LineIndex;

    fn run(source: &str, cursor: u32) -> Option<Refactoring> {
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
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
            [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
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

mod inline_variable;

mod inline_proc;

mod inline_proc_original_source {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::{Refactoring, inline_proc};

    fn action(source: &str, call: &str, clear_reports: bool) -> Option<Refactoring> {
        let mut analyser = tcl_irules::analyser();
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
                [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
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
            [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
        );
    }
}

mod inline_proc_original_boundaries;

mod extraction_source_geometry;

mod inline_variable_source_behavior;

mod extraction_availability;

mod member_formals {
    use tcl_diagnostics::analyser::Analyser;

    #[test]
    fn member_formals_keep_the_selected_original_paramlist_word() {
        crate::install_surfaces();
        let source = "oo::class create C {method m {value} {puts literal}}";
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

fn logical_analysis(
    source: &str,
    environment: &str,
    registry: std::sync::Arc<CommandRegistry>,
) -> tcl_diagnostics::analyser::AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = LexerConfig::from_grammar(profile.grammar);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for(environment).with_command_store(registry),
    );
    tcl_irules::analyser()
        .with_resolved_input(tcl_model::input::ResolvedAnalysisInput::new(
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
    let context = tcl_catalogue::context_for_dialect_profile(profile)
        .with_command_store(registry.snapshot().shared_registry());
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let analysis = tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(analysis.allows_lexical_declaration_advice());
    assert!(!analysis.has_original_vendor_source_names());
    analysis
}

mod rewrite_permissions;

mod authored_clause_plan {
    use tcl_ide_edit::refactor::if_to_switch;
    use tcl_lexer::{LexerConfig, LineIndex};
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
            let input = tcl_model::input::ResolvedAnalysisInput::new(
                original.analyser_profile(),
                original.unit_profile(),
                original.context_registry(),
                config,
            );
            tcl_irules::analyser()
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

mod datagroup_metadata;

mod standalone_body_roles {
    use tcl_ide_model::source_command::{find_command_at, walk_commands};
    use tcl_lexer::LexerConfig;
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
                let command =
                    find_command_at(source, cursor, Some("return"), registry.facts(), config)
                        .expect("actual braced body retains its nested original command");
                assert_eq!(command.argv[0].span.start(), cursor);
                let calls = walk_commands(source, registry.facts(), config);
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
            registry.facts(),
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
                    registry.facts(),
                    LexerConfig::default()
                )
                .is_none()
            );
        }
    }
}

mod original_extraction_permissions {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::extract_proc;

    fn run(
        source: &str,
        command: &str,
        dialect: &str,
    ) -> Option<tcl_ide_edit::refactor::Refactoring> {
        let analysis = tcl_irules::analyser().analyse(source, dialect);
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
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_edit::refactor::inline_variable;
    use tcl_lexer::LineIndex;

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
                let analysis = tcl_irules::analyser().analyse(&source, "tcl8.6");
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
    use tcl_ide_edit::refactor::equality_source::{
        scalar_string_disjunction, scalar_string_equality,
    };
    use tcl_ide_edit::refactor::extract_to_datagroup_from_if;
    use tcl_lexer::{LexerConfig, LineIndex};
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
            registry.commands().facts(),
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
                unavailable.facts(),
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
                registry.commands().facts(),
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

fn syntax_variable_references(
    text: &str,
    config: LexerConfig,
) -> Option<Vec<(String, tcl_lexer::Span)>> {
    use tcl_lexer::{ExecutablePart, ExecutablePartArena, SourceImage, Span, SubstFlags};

    let arena = ExecutablePartArena::decompose(
        SourceImage::document(text),
        Span::new(0, u32::try_from(text.len()).ok()?),
        SubstFlags::default(),
        config,
    )
    .ok()?;
    let mut references = Vec::new();
    for part in arena.all_parts() {
        match part.part {
            ExecutablePart::Variable { .. } => {
                let bytes = arena.bytes(part.span)?;
                let root =
                    tcl_syntax::naming::variable_reference_root_bytes(bytes, config).ok()??;
                let name = std::str::from_utf8(root).ok()?;
                references.push((name.to_owned(), part.span));
            }
            ExecutablePart::ParseError(_) | ExecutablePart::Expression { .. } => return None,
            ExecutablePart::Command { .. } | ExecutablePart::Text(_) => {}
        }
    }
    references.sort_by_key(|(_, span)| (span.start(), span.end()));
    references.dedup();
    Some(references)
}

mod tests {
    use tcl_ide_edit::ActionKind;
    use tcl_ide_edit::refactor::{RefactorEdit, Refactoring, reindent_body};
    use tcl_lexer::LexerConfig;

    #[test]
    fn apply_uses_original_ranges_and_refuses_stale_geometry() {
        let mut r = Refactoring {
            title: "t".into(),
            edits: vec![
                RefactorEdit {
                    start: 6,
                    end: 8,
                    new_text: "99".into(),
                },
                RefactorEdit {
                    start: 0,
                    end: 3,
                    new_text: "let".into(),
                },
            ],
            kind: ActionKind::RefactorRewrite,
            data_group: None,
            disabled: None,
        };
        assert_eq!(r.try_apply("set x 42").unwrap(), "let x 99");
        assert!(r.try_apply("set x 4").is_err());
        r.edits[0].start = 2;
        assert!(r.try_apply("set x 42").is_err());
    }

    #[test]
    fn reindent_uses_original_braced_word_content_and_normalises() {
        let source = "{\n        puts hi\n    }";
        let config = LexerConfig::default();
        let words = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let content = words.commands[0].words[0].content_span().unwrap();
        let out = reindent_body(&source[content.as_range()], "    ");
        assert_eq!(out, "    puts hi");
    }
}

mod standalone_original_command_extent_tests {
    use tcl_ide_model::source_command::configured_command_span_offsets;
    use tcl_lexer::LexerConfig;
    use tcl_source::segment::segment_commands_with_offset_and_config;

    #[test]
    fn standalone_command_extents_keep_complete_original_words_and_selected_config() {
        for (source, expected) in [
            ("puts ${held}; puts later", "puts ${held}"),
            ("puts pre-${held}-post; puts later", "puts pre-${held}-post"),
            ("puts \"${held}\"; puts later", "puts \"${held}\""),
            ("puts {}; puts later", "puts {}"),
            ("puts ${held}; puts {", "puts ${held}"),
        ] {
            let config = LexerConfig::default();
            let command = segment_commands_with_offset_and_config(source, 0, config).remove(0);
            let (start, end) = configured_command_span_offsets(source, &command, config).unwrap();
            assert_eq!(&source[start as usize..end as usize], expected);
        }
        let source = "puts ${a{b}c}";
        for style in [
            tcl_dialect::BracedVarStyle::FirstClose,
            tcl_dialect::BracedVarStyle::Tcl9Nesting,
        ] {
            let config = LexerConfig {
                braced_var: style,
                ..LexerConfig::default()
            };
            let command = segment_commands_with_offset_and_config(source, 0, config).remove(0);
            assert_eq!(
                configured_command_span_offsets(source, &command, config),
                Some((0, u32::try_from(source.len()).unwrap()))
            );
            assert!(configured_command_span_offsets("puts ${changed}", &command, config).is_none());
        }
    }
}
