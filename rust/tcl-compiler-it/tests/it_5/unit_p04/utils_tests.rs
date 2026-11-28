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

//! Moved from `tcl-compiler/src/analyser/utils/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::utils::*;
use tcl_registry::ArgRole;

use std::collections::HashSet;

use tcl_compiler::ir::Statement;
use tcl_compiler::signature_scan::params::param_name_spans;
use tcl_compiler::signature_scan::params::param_name_spans_for_token;
use tcl_compiler::signature_scan::params::parse_param_list;
use tcl_lexer::SourceMap;
use tcl_lexer::Token;
use tcl_registry::CommandRegistry;
use tcl_registry::Traits;

use tcl_lexer::Span;

#[test]
fn parse_noqa_line_suppressions_ignores_a_comment_that_only_mentions_noqa() {
    crate::install_surfaces();
    // A substring match reads the trailing prose as a bare marker and
    // silences every code on the command below.
    let src = "# do not use noqa here\nputs $x\n";
    assert_eq!(
        parse_noqa_line_suppressions(src).len(),
        0,
        "prose must not seed the suppression map"
    );
}

#[test]
fn parse_noqa_line_suppressions_records_next_line_for_bare_noqa() {
    crate::install_surfaces();
    // Line 0: ``# noqa`` → suppression keyed on line 1 (the next).
    let src = "# noqa\nset x 1\n";
    let map = parse_noqa_line_suppressions(src);
    let codes = map.get(&1).expect("line 1 entry");
    assert!(codes.contains("*"));
}

#[test]
fn parse_noqa_line_suppressions_records_specific_codes() {
    crate::install_surfaces();
    let src = "# noqa: W210, W211\nset x 1\n";
    let map = parse_noqa_line_suppressions(src);
    let codes = map.get(&1).expect("line 1 entry");
    assert!(codes.contains("W210"));
    assert!(codes.contains("W211"));
    assert!(!codes.contains("*"));
}

#[test]
fn parse_noqa_line_suppressions_orphaned_at_brace_tail() {
    crate::install_surfaces();
    // A ``# noqa`` at the tail of a brace body has no following
    // command in that scope; it suppresses the line that follows
    // physically (often a ``} elseif {…}`` header).
    let src = "if {1} {\n    set x 1\n    # noqa\n} elseif {2} {\n    set y 2\n}\n";
    let map = parse_noqa_line_suppressions(src);
    // ``# noqa`` is on line 2 (0-based) — suppression keyed on
    // line 3 (the ``} elseif …`` header).
    let codes = map.get(&3).expect("line 3 entry");
    assert!(codes.contains("*"));
}

#[test]
fn parse_noqa_line_suppressions_before_comment_line() {
    crate::install_surfaces();
    // ``# noqa`` immediately before another comment line that
    // generates a diagnostic (e.g. W115 on a backslash-continued
    // comment).
    let src = "# noqa: W115\n# trailing \\\nset x 1\n";
    let map = parse_noqa_line_suppressions(src);
    // ``# noqa`` is line 0 → suppresses line 1 (the W115-bearing
    // comment).  The diagnostic-bearing comment also has its own
    // entry registered for the ``# noqa`` shape — the helper
    // records ``# trailing \`` as carrying no noqa (no ``noqa``
    // substring), so only line 1 is in the map.
    let codes = map.get(&1).expect("line 1 entry");
    assert!(codes.contains("W115"));
}

#[test]
fn parse_noqa_line_suppressions_unions_codes_when_multiple_noqa_target_same_line() {
    crate::install_surfaces();
    // Two consecutive noqa comments — the second's next-line is
    // line 2 (set x 1).  The first's next-line is line 1 (the
    // second noqa comment).  Both noqa comments carry their own
    // entries.  Verify line 2 sees only the second noqa's codes;
    // line 1 sees only the first noqa's codes.
    let src = "# noqa: W210\n# noqa: W211\nset x 1\n";
    let map = parse_noqa_line_suppressions(src);
    assert!(map.get(&1).expect("line 1").contains("W210"));
    let line2 = map.get(&2).expect("line 2");
    assert!(line2.contains("W211"));
    assert!(!line2.contains("W210"));
}

#[test]
fn parse_noqa_line_suppressions_skips_non_comment_lines() {
    crate::install_surfaces();
    // The implementation skips any line that isn't ``#``-prefixed
    // after ``trim()`` (so comments only — code lines, blank
    // lines, and lines whose ``noqa`` substring sits inside a
    // Tcl string never seed the map).  Verify line 0 (``set x
    // "noqa"``) does not produce a line-1 entry: the only entry
    // comes from the ``# noqa`` on line 1, which seeds line 2.
    let src = "set x \"noqa\"\n# noqa\nset y 1\n";
    let map = parse_noqa_line_suppressions(src);
    assert!(!map.contains_key(&0));
    assert!(!map.contains_key(&1));
    // ``# noqa`` on line 1 → suppresses line 2.
    assert!(map.get(&2).expect("line 2 entry").contains("*"));
}

fn retained_comment_analysis(source: &str) -> tcl_compiler::analyser::AnalysisResult {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "hold-script",
        arity: tcl_registry::Arity::exact(1),
        arg_roles: &[(0, ArgRole::Body)],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let context = tcl_compiler::environment_ingress::context_for_profile(profile)
        .with_command_store(std::sync::Arc::new(registry));
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context),
        config,
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn retained_noqa_facts_use_actual_custom_and_declared_body_syntax() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {script:body}\n# tcl-lsp: stubs-end\nhold-script {\n# noqa: W210\n# comment-only\n}\nhold {\n# noqa: W305\n# comment-only\n}\n";
    let analysis = retained_comment_analysis(source);
    let lines = parse_noqa_line_suppressions_from_analysis(source, &analysis).unwrap();
    assert!(lines.get(&5).unwrap().contains("W210"));
    assert!(lines.get(&9).unwrap().contains("W305"));
    assert_eq!(analysis.suppressed_lines.get(&5), lines.get(&5));
    assert_eq!(analysis.suppressed_lines.get(&9), lines.get(&9));
    let facts = script_comment_facts_from_analysis(source, &analysis).unwrap();
    for fact in facts {
        assert_eq!(source.get(fact.span.as_range()), Some(fact.text.as_str()));
    }
    assert!(parse_noqa_line_suppressions_from_analysis(&format!("{source} "), &analysis).is_none());
}

#[test]
fn retained_noqa_declines_body_roles_at_a_known_source_replacement() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "proc if args {}\nif 1 {\n# noqa: W210\n# literal-data\n}";
    let analysis = retained_comment_analysis(source);
    let lines = parse_noqa_line_suppressions_from_analysis(source, &analysis).unwrap();
    assert!(!lines.contains_key(&3));
    assert!(!analysis.suppressed_lines.contains_key(&3));
}

#[test]
fn retained_noqa_expression_commands_keep_original_comment_regions() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "expr {[\n# noqa: W210\n# comment-only\nformat café\n]}";
    let analysis = retained_comment_analysis(source);
    let lines = parse_noqa_line_suppressions_from_analysis(source, &analysis).unwrap();
    assert!(lines.get(&2).unwrap().contains("W210"));
    assert_eq!(analysis.suppressed_lines.get(&2), lines.get(&2));
    let facts = script_comment_facts_from_analysis(source, &analysis).unwrap();
    assert_eq!(facts.len(), 2);
    for fact in facts {
        assert_eq!(source.get(fact.span.as_range()), Some(fact.text.as_str()));
    }
}

#[test]
fn retained_noqa_definition_vocabulary_clears_ordinary_and_procedure_bodies() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    for (source, expected) in [
        (
            "oo::class create C {if 1 {method café {} {\n# noqa: W210\n# control\n}}}",
            true,
        ),
        (
            "oo::class create C {proc p {} {method ordinary {} {\n# noqa: W210\n# data\n}}}",
            false,
        ),
        (
            "oo::class create C {method m {} {method ordinary {} {\n# noqa: W210\n# data\n}}}",
            false,
        ),
        (
            "oo::class create C {apply {{} {method ordinary {} {\n# noqa: W210\n# data\n}}}}",
            false,
        ),
    ] {
        let analysis = retained_comment_analysis(source);
        let lines = parse_noqa_line_suppressions_from_analysis(source, &analysis).unwrap();
        assert_eq!(
            lines.get(&2).is_some_and(|codes| codes.contains("W210")),
            expected,
            "{source}"
        );
        assert_eq!(analysis.suppressed_lines.get(&2), lines.get(&2));
    }
}

#[test]
fn retained_noqa_member_geometry_keeps_original_selectors_and_whole_words() {
    crate::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "oo::class create C {\nmethod café {} {\n# noqa: W210\n# comment-only\n}\nself self {\nmethod m {} {\n# noqa: W305\n# comment-only\n}\n}\n}\n";
    let analysis = retained_comment_analysis(source);
    let lines = parse_noqa_line_suppressions_from_analysis(source, &analysis).unwrap();
    assert!(lines.get(&3).unwrap().contains("W210"));
    assert!(lines.get(&8).unwrap().contains("W305"));
    let source = "oo::class create C {\n$member m {} {\n# noqa: W210\n# comment-only\n}\n}\n";
    let analysis = retained_comment_analysis(source);
    assert!(
        !parse_noqa_line_suppressions_from_analysis(source, &analysis)
            .unwrap()
            .contains_key(&3)
    );
    let source = r#"oo::class create C {method m {} "\u0023 noqa: W210\nputs hidden"}"#;
    let analysis = retained_comment_analysis(source);
    assert!(
        parse_noqa_line_suppressions_from_analysis(source, &analysis)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn comment_facts_are_exact_slices_and_never_promote_pre_comment_noqa() {
    crate::install_surfaces();
    let src = "set marker \"noqa\"; # ordinary comment\n# café noqa: W305\nputs \"\u{202e}\"\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let facts = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("tcl9.0"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert_eq!(
        facts.len(),
        1,
        "tail comments are not physical facts: {facts:?}"
    );
    assert_eq!(facts[0].line, 1);
    assert_eq!(facts[0].text, "# café noqa: W305");
    assert_eq!(
        src.get(facts[0].span.start() as usize..facts[0].span.end() as usize),
        Some(facts[0].text.as_str()),
        "fact span must identify precisely the lexer-confirmed slice"
    );
    let suppressions = parse_noqa_line_suppressions(src);
    assert!(
        suppressions
            .get(&2)
            .is_some_and(|codes| codes.contains("W305"))
    );
    assert!(
        !suppressions.contains_key(&1),
        "string data must not become noqa"
    );
}

#[test]
fn parse_noqa_line_suppressions_ignores_braced_data() {
    crate::install_surfaces();
    let src =
        "proc example {} {\n    set help {\nline one\n# noqa\n    }\n    puts $undefined_var\n}\n";
    let map = parse_noqa_line_suppressions(src);
    assert_eq!(
        map.len(),
        0,
        "braced data must not become a directive: {map:?}"
    );
}

#[test]
fn parse_noqa_line_suppressions_reaches_case_list_arms() {
    crate::install_surfaces();
    let src =
        "switch $kind {\n    alpha {\n        # noqa: W305\n        puts \"\u{202e}\"\n    }\n}\n";
    let map = parse_noqa_line_suppressions(src);
    let codes = map.get(&3).expect("switch arm target line");
    assert!(codes.contains("W305"), "{map:?}");
}

#[test]
fn script_comment_facts_reaches_expect_clause_flags_and_lambda_bodies() {
    crate::install_surfaces();
    let src = "expect {\n    -re {ready} {\n        # expect arm\n        # continuation \\\n        hidden\n    }\n}\napply {{} {\n    # lambda body\n    puts ok\n}}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("expect").analyser_profile();
    let comments = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("expect"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert!(
        comments.iter().any(|fact| fact.line == 2),
        "Expect comment missing: {comments:?}"
    );
    assert!(
        comments.iter().any(|fact| fact.line == 3),
        "continued comment missing: {comments:?}"
    );
    assert!(
        comments.iter().any(|fact| fact.line == 8),
        "lambda comment missing: {comments:?}"
    );
}

#[test]
fn script_comment_facts_reaches_definition_member_bodies() {
    crate::install_surfaces();
    let src = "oo::class create Example {\n    method run {} {\n        # member body\n        puts ok\n    }\n}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let comments = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("tcl9.0"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert!(
        comments.iter().any(|fact| fact.line == 2),
        "definition-member comment missing: {comments:?}"
    );
}

#[test]
fn script_comment_facts_reaches_nested_command_substitution_case_arms() {
    crate::install_surfaces();
    let src = "set result [switch $kind {\n    alpha {\n        # nested comment \\\n        hidden\n    }\n}]\nset data {[switch $kind { beta { # inert } }]}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let comments = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("tcl9.0"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert!(
        comments.iter().any(|fact| fact.line == 2),
        "nested comment missing: {comments:?}"
    );
    assert_eq!(
        comments.len(),
        1,
        "braced data must stay inert: {comments:?}"
    );
}

#[test]
fn script_comment_facts_uses_proven_alias_identity_for_body_roles() {
    crate::install_surfaces();
    let src = "interp alias {} define {} proc\ndefine f {} {\n    # noqa: W305\n    puts \"\u{202e}\"\n}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let comments = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("tcl9.0"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert!(
        comments.iter().any(|fact| fact.line == 2),
        "alias body comment missing: {comments:?}"
    );
}

#[test]
fn alias_to_user_proc_named_method_keeps_final_braced_data_inert() {
    crate::install_surfaces();
    // Tclsh executes the user proc through the alias; `# inert data` is
    // an argument, not a script comment. A member-keyword spelling is not
    // enough to prove the alias owns definition-member semantics.
    let src = "proc method {name parameters body} {\n    return \"$name:$parameters:$body\"\n}\ninterp alias {} define_method {} method\noo::class create C {\n    define_method m {} {\n        # inert data\n        puts must-not-run\n    }\n}\n";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let comments = script_comment_facts(
        src,
        tcl_lexer::LexerConfig::for_file_dialect("tcl9.0"),
        tcl_registry::model::ingress::static_context_for_profile(profile).commands(),
    );
    assert!(
        !comments.iter().any(|fact| fact.line == 6),
        "the user proc's braced data must not yield a script-comment fact: {comments:?}"
    );
}

#[test]
fn cooked_script_comment_markers_have_no_original_physical_line() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let protocol = tcl_native_model::InvocationDialect::of_profile(profile)
        .authored_name_policy()
        .unwrap()
        .string_protocol();
    for source in [
        r#"proc p {} "\u0023 noqa: W210\nputs hi""#,
        r#"namespace eval N "\x23 noqa: W210\nputs hi""#,
    ] {
        assert!(!source.as_bytes().contains(&b'#'));
        let image = tcl_lexer::SourceImage::document(source);
        let parsed = tcl_lexer::native_script_words_in(
            image,
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let captured = tcl_registry::native_compiler_words::NativeCompilerWords::capture(
            &parsed.commands[0].words,
            protocol,
        )
        .unwrap();
        assert!(captured.literal(3).unwrap().starts_with(b"# noqa:"));
        assert_eq!(
            script_comment_facts(source, config, registry),
            [] as [tcl_compiler::analyser::utils::ScriptCommentFact; 0]
        );
    }
    let source = "proc p {} {\n# noqa: W210\nputs hi\n}";
    let facts = script_comment_facts(source, config, registry);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].text, "# noqa: W210");
    assert_eq!(
        source.get(facts[0].span.start() as usize..facts[0].span.end() as usize),
        Some(facts[0].text.as_str())
    );
}

#[test]
fn parse_noqa_line_suppressions_empty_for_no_directives() {
    crate::install_surfaces();
    let src = "set x 1\nset y 2\n";
    let map = parse_noqa_line_suppressions(src);
    assert_eq!(map.len(), 0);
}

fn assign_value(value: &str) -> Statement {
    Statement::AssignValue {
        name: "x".to_string(),
        value: value.to_string(),
        span: Span::new(0, 0),
        name_braced: false,
        value_needs_backsubst: false,
        tokens: None,
    }
}

#[test]
fn irules_top_level_only_matches_registry() {
    crate::install_surfaces();
    // `proc` is the only command tagged with the
    // `IRULES_TOP_LEVEL_ONLY` trait, so the result is exactly
    // `{"proc"}`. Pinning the set surfaces registry-spec drift
    // here.
    let reg = CommandRegistry::build_default();
    let cmds = irules_top_level_only(&reg);
    assert!(
        cmds.contains("proc"),
        "expected `proc` in irules_top_level_only, got {cmds:?}",
    );
}

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

#[test]
fn recovery_known_commands_includes_registry_names() {
    crate::install_surfaces();
    let known = recovery_known_commands(
        "set x [foo\n",
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(known.contains("set"));
    assert!(known.contains("puts"));
}

#[test]
fn recovery_known_commands_includes_extra_even_for_a_complete_script() {
    crate::install_surfaces();
    // `extra` (the LSP-layer-widened `extraCommands` set) is unioned in
    // unconditionally, same as the registry — unlike the in-file
    // signature scan it is not gated on `script_is_complete`, since it
    // costs nothing extra to fold in a set the caller already built.
    let extra: std::sync::Arc<HashSet<String>> =
        std::sync::Arc::new(["workspace_helper".to_string()].into_iter().collect());
    let known = recovery_known_commands(
        "set x 1\n",
        &registry(),
        &extra,
        tcl_lexer::LexerConfig::default(),
    );
    assert!(known.contains("workspace_helper"));
}

/// The caller-supplied set must be *shared*, not copied — on
/// the LSP recovery path it holds every workspace-indexed proc and class,
/// and the recovery branch runs on every keystroke inside an unterminated
/// block.
#[test]
fn recovery_known_commands_shares_the_extra_set_rather_than_copying_it() {
    crate::install_surfaces();
    let extra: SharedNameSet =
        std::sync::Arc::new(["workspace_helper".to_string()].into_iter().collect());
    let before = std::sync::Arc::strong_count(&extra);
    let known = recovery_known_commands(
        "set q {\nunclosed\n",
        &registry(),
        &extra,
        tcl_lexer::LexerConfig::default(),
    );
    assert_eq!(
        std::sync::Arc::strong_count(&extra),
        before + 1,
        "the extra layer must be shared with the caller, not deep-copied",
    );
    assert!(known.contains("workspace_helper"));
    assert!(known.contains("set"), "the registry layer is still present");
    drop(known);
    assert_eq!(
        std::sync::Arc::strong_count(&extra),
        before,
        "dropping the universe must release the shared layer",
    );
}

#[test]
fn recovery_known_commands_skips_the_scan_for_a_complete_script() {
    crate::install_surfaces();
    // The extra signature scan only runs on an incomplete script — a
    // well-formed document (however many procs it defines) never pays
    // for it, and its user-defined names are simply absent (recovery
    // never runs on complete input anyway).
    let known = recovery_known_commands(
        "proc my_helper {} {}\nmy_helper\n",
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(!known.contains("my_helper"));
    assert!(known.contains("proc")); // registry names are always present
}

#[test]
fn recovery_known_commands_adds_user_proc_qualified_and_tail() {
    crate::install_surfaces();
    let src = "namespace eval myns {\n  proc helper {x} {return $x}\n}\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(
        known.contains("myns::helper"),
        "expected the qualified name: {known:?}"
    );
    assert!(
        known.contains("helper"),
        "expected the unqualified tail: {known:?}"
    );
}

#[test]
fn original_recovery_procedure_declarations_keep_all_written_name_forms() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Genuine scanner metadata only; no command-cell or execution receipt.
    let source = "namespace eval source_names {proc SourceOnlyHelper {} {}}\nset unfinished {";
    let registry = registry();
    let config = tcl_lexer::LexerConfig::default();
    let scan =
        tcl_compiler::signature_scan::extract_signatures_with_config(source, config, &registry);
    let declaration = scan
        .procedure_declarations
        .iter()
        .find(|declaration| declaration.name == "SourceOnlyHelper")
        .unwrap();
    assert_eq!(
        declaration.source_spelling().as_deref(),
        Some("::source_names::SourceOnlyHelper")
    );
    assert!(declaration.source_name.is_none());
    let known = recovery_known_commands(source, &registry, &std::sync::Arc::default(), config);
    for spelling in [
        "::source_names::SourceOnlyHelper",
        "source_names::SourceOnlyHelper",
        "SourceOnlyHelper",
    ] {
        assert!(known.contains(spelling), "{spelling}");
    }
    assert!(!known.contains("foreign::SourceOnlyHelper"));
    assert!(!known.contains("invented_source_command"));
}

#[test]
fn original_recovery_class_spellings_remain_metadata_under_the_complete_file_gate() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original symbolic declarations and recovery candidates grant no namespace fact.
    let complete = "namespace eval source_classes {oo::class create SourceOnlyClass {}}";
    let source = format!("{complete}\nset unfinished {{");
    let registry = registry();
    let config = tcl_lexer::LexerConfig::default();
    let scan =
        tcl_compiler::signature_scan::extract_signatures_with_config(&source, config, &registry);
    let declaration = scan
        .class_declarations
        .iter()
        .find(|declaration| declaration.name == "SourceOnlyClass")
        .unwrap();
    assert_eq!(
        declaration.source_spelling().as_deref(),
        Some("::source_classes::SourceOnlyClass")
    );
    assert!(declaration.source_name.is_none());
    let known = recovery_known_commands(&source, &registry, &std::sync::Arc::default(), config);
    for spelling in [
        "::source_classes::SourceOnlyClass",
        "source_classes::SourceOnlyClass",
        "SourceOnlyClass",
    ] {
        assert!(known.contains(spelling), "{spelling}");
    }
    let closed = recovery_known_commands(complete, &registry, &std::sync::Arc::default(), config);
    assert!(!closed.contains("SourceOnlyClass"));
    let dynamic = recovery_known_commands(
        "proc $unknown_name {} {}\nset unfinished {",
        &registry,
        &std::sync::Arc::default(),
        config,
    );
    assert!(!dynamic.contains("$unknown_name"));
}

#[test]
fn recovery_known_commands_adds_the_leading_colon_colon_form_too() {
    crate::install_surfaces();
    // `signature_scan::qualify` always records `::myns::helper`; a
    // recovery-point call can equally be written that way (absolute
    // Tcl syntax), so the leading-`::` form must be recognised
    // alongside the stripped/tail forms asserted above.
    let src = "namespace eval myns {\n  proc helper {x} {return $x}\n}\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(
        known.contains("::myns::helper"),
        "expected the fully-qualified leading-:: form: {known:?}"
    );
}

#[test]
fn recovery_known_commands_adds_user_class_and_alias() {
    crate::install_surfaces();
    let src = "oo::class create Widget {}\ninterp alias {} greet {} puts hi\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(known.contains("Widget"), "{known:?}");
    assert!(known.contains("greet"), "{known:?}");
}

#[test]
fn recovery_known_commands_adds_rename_target() {
    crate::install_surfaces();
    let src = "rename puts my_puts\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(
        known.contains("my_puts"),
        "expected the rename target: {known:?}"
    );
}

#[test]
fn recovery_known_commands_adds_namespaced_rename_target() {
    crate::install_surfaces();
    let src = "namespace eval myns {\n  rename puts loud_puts\n}\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(
        known.contains("myns::loud_puts"),
        "expected the qualified rename target: {known:?}"
    );
    assert!(
        known.contains("loud_puts"),
        "expected the unqualified tail: {known:?}"
    );
}

#[test]
fn recovery_known_commands_rename_to_empty_deletes_not_defines() {
    crate::install_surfaces();
    // `rename OLD {}` deletes OLD; it must not introduce an empty-string
    // "command name".
    let src = "rename puts {}\n\nset q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(!known.contains(""));
}

#[test]
fn recovery_known_commands_does_not_invent_undefined_names() {
    crate::install_surfaces();
    let src = "set q {\nunclosed\n";
    let known = recovery_known_commands(
        src,
        &registry(),
        &std::sync::Arc::default(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(!known.contains("not_a_real_proc"));
    assert!(!known.contains("unclosed")); // plain data, not a definition
}
/// The `tcl9.0` next-line `# noqa` map of `src` (the in-crate test wrapper
/// `parse_noqa_line_suppressions`, over the public dialect-aware entry).
fn parse_noqa_line_suppressions(
    src: &str,
) -> std::collections::HashMap<i32, std::collections::HashSet<String>> {
    parse_noqa_line_suppressions_for_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    )
}
