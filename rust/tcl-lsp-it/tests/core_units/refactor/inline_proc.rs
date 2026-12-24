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
use tcl_ide_edit::refactor::{Refactoring, inline_proc};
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
    inline_proc(source, cursor, &analysis, registry.facts())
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
        assert!(outcome_for(source, "show ", tcl_dialect::DialectProfile::plain_tcl()).is_err());
    }
}

#[test]
fn fp_refuses_a_write_nested_in_a_body() {
    crate::install_surfaces();
    let src = "proc reset {} {\n    if {1} {\n        set total 0\n    }\n}\nset total 99\nreset\n";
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

#[test]
fn expr_literal_accepts_what_expr_parses_as_a_number() {
    let n = tcl_dialect::NumberSyntax::Tcl90;
    for value in ["0", "42", "-7", "+7", "1.5", "1e3", "0xff", "0b1010"] {
        assert!(
            tcl_syntax::number::is_whole_number(value, n),
            "{value} is a number"
        );
    }
    for value in ["abc", "", "-", "1a2"] {
        assert!(
            !tcl_syntax::number::is_whole_number(value, n),
            "{value} is not a number"
        );
    }
}

/// The bug the shared numeral facility fixes: the old recogniser accepted
/// any *alphanumeric* run after a radix prefix, so `0xZZZ` / `0b999` /
/// `0o8` passed as numbers.  Splicing one of those into an `expr` operand
/// turns a working script into a runtime error — `expr` reads a
/// non-numeric bareword as a function name.
#[test]
fn expr_literal_rejects_radix_invalid_digits() {
    use tcl_dialect::NumberSyntax;

    for syntax in [
        NumberSyntax::Tcl84,
        NumberSyntax::Tcl85,
        NumberSyntax::Tcl90,
    ] {
        for value in ["0xZZZ", "0b999", "0o8", "0b2", "0x", "0x_", "--5", "+-5"] {
            assert!(
                !tcl_syntax::number::is_whole_number(value, syntax),
                "{value} is not a number under {syntax:?}"
            );
        }
    }
}

/// A radix prefix only exists from the release that added it: `0o`/`0b`
/// from 8.5, `0d` from 9.0, `_` digit separators from 9.0.  Before that the
/// word is a bareword, which `expr` would read as a function name.
#[test]
fn expr_literal_gates_radix_prefixes_on_the_release() {
    use tcl_dialect::NumberSyntax;

    for syntax in [NumberSyntax::Tcl85, NumberSyntax::Tcl90] {
        assert!(
            tcl_syntax::number::is_whole_number("0o17", syntax),
            "{syntax:?}"
        );
    }
    assert!(!tcl_syntax::number::is_whole_number(
        "0o17",
        NumberSyntax::Tcl84
    ));
    assert!(tcl_syntax::number::is_whole_number(
        "0d99",
        NumberSyntax::Tcl90
    ));
    assert!(tcl_syntax::number::is_whole_number(
        "1_000",
        NumberSyntax::Tcl90
    ));
    for syntax in [NumberSyntax::Tcl84, NumberSyntax::Tcl85] {
        assert!(
            !tcl_syntax::number::is_whole_number("0d99", syntax),
            "{syntax:?}"
        );
        assert!(
            !tcl_syntax::number::is_whole_number("1_000", syntax),
            "{syntax:?}"
        );
    }
}

#[test]
fn variable_references_finds_whole_names_only() {
    let found = super::syntax_variable_references(
        "puts $n$nn ${n}x",
        tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
    );
    let found = found.unwrap();
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, vec!["n", "nn", "n"]);
}

/// Inline-proc **rewrites** each reference's own byte
/// span, so the span must be the one the document's release parses. On a
/// 9.x document `${a{b}c}` is one reference spanning all 8 bytes; on 8.x
/// it ends at the first `}` and the trailing `c}` is word text that must
/// survive the substitution untouched.
///
/// Oracle: `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 and `EIGHTc}` on
/// 8.6.16.
#[test]
fn variable_reference_spans_follow_the_documents_release() {
    let text = "puts ${a{b}c}";
    let nine =
        super::syntax_variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl9.0"))
            .unwrap();
    assert_eq!(nine.len(), 1, "{nine:?}");
    assert_eq!(nine[0].0, "a{b}c");
    // `$` at 5 through the closing `}` at 12 inclusive.
    assert_eq!(nine[0].1.as_range(), 5..13);

    let eight =
        super::syntax_variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl8.6"))
            .unwrap();
    assert_eq!(eight.len(), 1, "{eight:?}");
    assert_eq!(eight[0].0, "a{b");
    // The reference stops before `c}`, which stays ordinary word text.
    assert_eq!(eight[0].1.as_range(), 5..11);
    assert_eq!(&text[eight[0].1.as_range().end..], "c}");
}

#[test]
fn inline_recheck_declines_additional_commands_or_failed_syntax() {
    crate::install_surfaces();
    let source = "proc show {} {puts value}\nshow\n";
    assert!(
        outcome(source, "show\n")
            .unwrap()
            .ends_with("\nputs value\n")
    );
    for source in [
        "proc show {} {puts value; puts unexpected}\nshow\n",
        r"proc show {} {{puts value}; puts ${unclosed}
show
",
    ] {
        assert!(
            at(source, "show\n").is_none_or(|action| action.edits.is_empty()),
            "{source}"
        );
    }
}

#[test]
fn plain_word_rejects_every_parser_significant_character() {
    crate::install_surfaces();
    let config = tcl_lexer::LexerConfig::for_dialect("tcl9.0");
    for value in ["abc", "1.5", "a-b_c.d/e"] {
        let call = format!("show {value}");
        let source = format!("proc show {{x}} {{puts $x}}\n{call}\n");
        assert!(
            outcome(&source, &call)
                .unwrap()
                .ends_with(&format!("puts {value}\n"))
        );
    }
    // Supply the exact argument as data and check any offered rewrite with
    // the shared word owner. Mid-word characters can be literal in Tcl.
    for value in ["", "a b", "a$b", "a[b", "a{b", "a\"b", "a\\b", "a;b", "a#b"] {
        let literal = tcl_syntax::list::list_element(value);
        let call = format!("show {literal}");
        let source = format!("proc show {{x}} {{puts $x}}\n{call}\n");
        let accepted_verbatim =
            tcl_syntax::word_rules::lexical_unicode_source_word_matches(value, value, config);
        let action = at(&source, &call).expect("original call");
        if accepted_verbatim {
            assert!(
                action
                    .try_apply(&source)
                    .unwrap()
                    .ends_with(&format!("puts {value}\n"))
            );
        } else {
            assert!(
                action.disabled.is_some() && action.edits.is_empty(),
                "{value:?}"
            );
        }
    }
}

/// Oracle, tclsh 8.5.19 to 9.1.0: called through `g`, each stack query prints
/// 3 as written and 2 once `f 1` is replaced by its body.
#[test]
fn a_stack_query_in_an_opened_frame_is_not_inlined_issue_3170() {
    crate::install_surfaces();
    for body in [
        "puts [apply {{} {info level}}]",
        "puts [namespace eval ::ns {info level}]",
        "puts [apply {{} {if {1} {info level}}}]",
    ] {
        let source = format!("proc f {{a}} {{\n    {body}\n}}\nproc g {{}} {{\n    f 1\n}}\ng\n");
        let reason = outcome(&source, "f 1\n").unwrap_err();
        assert!(!reason.is_empty(), "{body}");
    }
    // A lambda that asks nothing of the stack prints the same either way.
    let source =
        "proc f {a} {\n    puts [apply {{} {string length abc}}]\n}\nproc g {} {\n    f 1\n}\ng\n";
    let inlined = outcome(source, "f 1\n");
    assert!(
        !matches!(&inlined, Err(reason) if reason.contains("call stack")),
        "{inlined:?}"
    );
}
