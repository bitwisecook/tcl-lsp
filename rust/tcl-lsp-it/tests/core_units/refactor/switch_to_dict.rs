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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::refactor::switch_to_dict;
use tcl_lexer::LineIndex;

fn run(source: &str, cursor: u32) -> Option<tcl_ide_edit::refactor::Refactoring> {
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
        "set {output name_key} $x\nset {output name_map} [dict create a one b two]\nif {[dict exists ${output name_map} ${output name_key}]} {\n    set {output name} [dict get ${output name_map} ${output name_key}]\n}"
    );
    let unavailable = r"switch -exact -- $x {a {set output\}tail one} b {set output\}tail two}}";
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
        "set handler_key $method\nset handler_map [dict create GET handle_get POST handle_post PUT handle_put]\nif {[dict exists $handler_map $handler_key]} {\n    set handler [dict get $handler_map $handler_key]\n}"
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
    let source =
        "switch -exact -- $m {\n    a { set out 1 }\n    b { set out 2 }\n    c { set out 3 }\n}";
    let applied = run(source, 0).expect("result").try_apply(source).unwrap();
    let applied = applied.trim();
    assert!(applied.ends_with("]\n}"), "{applied:?}");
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
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let result = switch_to_dict(source, 0, &analysis, &LineIndex::new(source))
        .expect("selected source action with independent missing permission");
    assert_eq!(
        result.edits,
        [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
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
    let receipt = tcl_ide_edit::refactor::source_subject::original_exact_case_source_at_analysis(
        nested_braces,
        &analysis,
        0,
    )
    .unwrap();
    assert_eq!(receipt.pairs()[0].1, "{return one}");
    let ordinary = "switch -exact -- {$x} {a {return one} b {return two}}";
    assert!(convert(ordinary).is_some());
}

#[test]
fn checks_the_dictionary_initialisation_and_result_command() {
    crate::install_surfaces();
    let source = "switch -exact -- $x {a {return 1} b {return 2}}";
    let output = run(source, 0).unwrap().try_apply(source).unwrap();
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    let words =
        tcl_ide_edit::refactor::source_rewrite::script_word_spellings(&output, config).unwrap();
    assert_eq!(
        words,
        [
            vec!["set", "result_key", "$x"],
            vec!["set", "result_map", "[dict create a 1 b 2]"],
            vec![
                "if",
                "{[dict exists $result_map $result_key]}",
                "{\n    return [dict get $result_map $result_key]\n}",
            ],
        ]
    );
    for unsupported in [
        "switch -exact -- $x {a {list 1} b {list 2}}",
        "switch -exact -- $x {a {puts 1} b {puts 2}}",
    ] {
        assert!(run(unsupported, 0).is_none());
    }
}

/// `dict create` evaluates the value of every arm, so an arm `switch` would
/// have skipped may raise. Literal values move as written (#2638).
#[test]
fn only_literal_branch_values_convert_2638() {
    crate::install_surfaces();
    for (value, literal) in [
        ("{}", true),
        ("{two words}", true),
        ("\"two words\"", true),
        ("${value}", false),
        ("prefix${value}suffix", false),
        ("[error unselected]", false),
    ] {
        for (head, tail) in [
            ("return", "return OTHER"),
            ("set output", "set output OTHER"),
        ] {
            let source = format!("switch -exact -- $x {{a {{{head} {value}}} b {{{tail}}}}}");
            let output = run(&source, 0).map(|action| action.try_apply(&source).unwrap());
            assert_eq!(output.is_some(), literal, "{source}");
            assert!(output.is_none_or(|output| {
                output.contains(&format!("[dict create a {value} b OTHER]"))
            }));
        }
    }

    let invalid = r"switch -exact -- $x {a {return ${unterminated} b {return OTHER}}";
    assert!(run(invalid, 0).is_none());
}

/// tclsh 8.5 to 9.1 agree on each: `switch` runs the first of two equal arms,
/// `default` is a keyword only as the last pattern, and a proc named `dict`
/// or a variable already named `y_map` would change the program (#2636).
#[test]
fn a_program_the_lookup_would_change_is_declined_2636() {
    crate::install_surfaces();
    let arms = "switch -exact -- $x {a {set y 1} b {set y 2}}";
    assert!(run(arms, 0).is_some());
    for source in [
        "switch -exact -- $x {a {set y 1} a {set y 2}}".to_owned(),
        format!("{arms}\nputs $y_map"),
        format!("{arms}\nputs $y_key"),
        format!("{arms}\nproc dict {{args}} {{}}"),
    ] {
        assert!(run(&source, 0).is_none(), "{source}");
    }
    let early = "switch -exact -- $x {default {set y 1} b {set y 2}}";
    let applied = run(early, 0).unwrap().try_apply(early).unwrap();
    assert!(applied.contains("[dict create default 1 b 2]"), "{applied}");
}
