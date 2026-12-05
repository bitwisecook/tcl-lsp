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
use tcl_ide_edit::refactor::{Refactoring, if_to_switch};
use tcl_lexer::{LexerConfig, LineIndex};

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
    let source =
        "proc switch args {return custom}\nif {$x eq {a}} {puts one} elseif {$x eq {b}} {puts two}";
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
    let source2 = "if {$x eq [f]} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
    assert!(run(source2, 0).is_none());
    // FP-guard: literal string RHS values still convert.
    let source3 = "if {$x eq \"a\"} {\n    puts \"a\"\n} elseif {$x eq \"b\"} {\n    puts \"b\"\n}";
    assert!(run(source3, 0).is_some());
}

#[test]
fn different_vars_returns_none() {
    crate::install_surfaces();
    let source = "if {$x eq \"a\"} {\n    puts \"x\"\n} elseif {$y eq \"b\"} {\n    puts \"y\"\n}";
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
    let source =
        "if {$x ne \"a\"} {\n    puts \"not a\"\n} elseif {$x ne \"b\"} {\n    puts \"not b\"\n}";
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
    let source = "if {$x eq \"a b\"} {\n    puts one\n} elseif {$x eq \"c d\"} {\n    puts two\n}";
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

#[test]
fn switch_conditions_use_original_expression_topology_and_literal_values() {
    use tcl_ide_edit::refactor::equality_source::scalar_string_equality as parse_eq_test;

    let jim = tcl_dialect::DialectProfile::projected_from_point(
        "jim",
        &[],
        "Jim",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let profiles = tcl_dialect::TclVersion::ALL
        .into_iter()
        .map(|version| tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap())
        .chain(std::iter::once(&jim));
    for profile in profiles {
        let dialect = profile.name;
        let config = LexerConfig::from_grammar(profile.grammar);
        let context = tcl_syntax::expr::parser::ExprParseContext::for_profile(profile);
        for (condition, value, negated) in [
            (r#"$x eq "a||b""#, "a||b", false),
            (r"$x eq {$value}", "$value", false),
            (r"$x eq {{a}}", "{a}", false),
            (r#""a" eq "$x""#, "a", false),
            (r"!($x ne {a})", "a", false),
            (r"$x ne {a}", "a", true),
            (r#"$x == "GET""#, "GET", false),
            (r#"$x != "GET""#, "GET", true),
        ] {
            let (subject, actual_value, actual_negation) =
                parse_eq_test(condition, config, &context)
                    .expect("scalar and fixed original string operands")
                    .into_parts();
            assert_eq!(subject.name(), "x", "{dialect}: {condition}");
            assert_eq!(actual_value, value);
            assert_eq!(actual_negation, negated);
            let pattern = tcl_syntax::list::list_element(value);
            let values = tcl_syntax::word_rules::WordValueRules::from_config(&config)
                .split_list(&pattern)
                .unwrap();
            assert_eq!(values[0].as_ref(), value);
        }
        for condition in [
            r"$x == 1",
            r"$x != 1",
            r#"$x == "01""#,
            r#"$x == " 1 ""#,
            r#"$x == "1e0""#,
            r#"{$x eq "a"}"#,
            r#"$x eq "$y""#,
            r#""$x.tail" eq "a""#,
            r#"$a(k) eq "a""#,
        ] {
            assert!(
                parse_eq_test(condition, config, &context).is_none(),
                "{dialect}: {condition}"
            );
        }
    }
}

#[test]
fn recheck_preserves_words_and_the_last_literal_default_pattern() {
    crate::install_surfaces();
    let source = r#"if {$x eq "a"} {puts {line one
 line two}} elseif {$x eq "default"} {puts last}"#;
    let proposal = run(source, 0).unwrap().try_apply(source).unwrap();
    assert!(
        proposal.contains("puts {line one\n line two}"),
        "{proposal}"
    );
    assert_eq!(proposal.matches("default {").count(), 2, "{proposal}");

    let invalid = source.trim_end_matches('}');
    assert!(run(invalid, 0).is_none());
}

/// `==` compares `01` and `1` as numbers, `switch -exact` as strings: tclsh
/// 8.4–9.1 print `one` for the chain and `other` for the exact switch, so
/// the conversion offers no edit. The chain is still recognised (#2637).
#[test]
fn numeric_equality_chain_gets_no_switch_edit_2637() {
    crate::install_surfaces();
    for source in [
        "set x 01\nif {$x == 1} {puts one} elseif {$x == 2} {puts two} else {puts other}\n",
        "set x 01\nif {$x != 1} {puts other} elseif {$x != 2} {puts two} else {puts one}\n",
    ] {
        let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
        for dialect in ["tcl", "tcl8.6"] {
            let analysis = Analyser::new().analyse(source, dialect);
            let action = if_to_switch(source, cursor, &analysis, &LineIndex::new(source));
            assert!(
                action.as_ref().is_none_or(|action| action.edits.is_empty()),
                "{dialect}: {action:?}"
            );
        }
    }
    let source = "set x a\nif {$x eq \"a\"} {puts one} elseif {$x eq \"b\"} {puts two}\n";
    let cursor = u32::try_from(source.find("if {").unwrap()).unwrap();
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(if_to_switch(source, cursor, &analysis, &LineIndex::new(source)).is_some());
}
