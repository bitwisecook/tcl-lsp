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

//! One test per issue from #3594 to #3623, on the issue's own program.

use super::issue_regressions::{assert_reported, assert_silent};
use super::*;

/// `source` after `verb`.
fn rewritten(verb: &str, dialect: &str, source: &str) -> String {
    let args = [verb, "--dialect", dialect, "--source", source];
    String::from_utf8(run_tcl_allow_failure(&args)).expect("utf-8 output")
}

fn assert_kept_by_format(source: &str) {
    assert_eq!(rewritten("format", "tcl9.0", source), source);
}

/// A quoted word after `{*}` keeps its quotation marks.
#[test]
fn issue_3594_an_expanded_quoted_word_stays_quoted() {
    let source = "set l \"x y\"\n\
                  list {*}\"a $l b\"\n\
                  list {*}\"{a b} c\"\n\
                  puts {*}\"\n hi\n\"\n\
                  list {*}\"\" {*}{a b} {*}$l {*}[list a]\n";
    assert_kept_by_format(source);
    for word in ["{*}\"a $l b\"", "{*}\"{a b} c\"", "{*}\"\n hi\n\""] {
        let minified = rewritten("minify", "tcl9.0", source);
        assert!(minified.contains(word), "{word}: {minified}");
    }
}

/// The operands of a wrapped condition stay as they were written.
#[test]
fn issue_3595_wrapping_a_condition_keeps_its_operands() {
    let long = (0..5)
        .map(|n| format!("$aaaaaaaaaaaaaaaaa{n} ne \"zzzzzzzzzz\""))
        .collect::<Vec<_>>()
        .join(" && ");
    for operand in [
        "$b eq \"a  b\"",
        "$b eq {a  b}",
        "[set x 5\nincr x] == 6",
        "[string range $b 1 \\\nend] ne \"\"",
    ] {
        let source = format!("if {{{long} && {operand}}} {{\n    puts same\n}}\n");
        let formatted = rewritten("format", "tcl9.0", &source);
        let kept = operand.replace("1 \\\nend", "1 end");
        assert!(
            formatted.contains(operand) || formatted.contains(&kept),
            "{operand}: {formatted}"
        );
    }
    let commented = format!("if {{{long} && 1 # note\n + 2}} {{\n    puts same\n}}\n");
    let formatted = rewritten("format", "tcl9.0", &commented);
    let after = formatted.split("# note").nth(1).expect("the comment stays");
    assert!(after.starts_with('\n'), "{formatted}");
}

/// A blank that a backslash escapes at the end of a line stays, and a string
/// keeps its blanks and its line.
#[test]
fn issue_3596_format_keeps_the_values_of_words() {
    let long = "x y z ".repeat(8);
    for source in [
        "set x a\\ \nputs <$x>\n".to_owned(),
        "# note\\ \nputs next\n".to_owned(),
        "#note\\ \nputs next\n".to_owned(),
        "puts [list \"a  \\\nb\"]\n".to_owned(),
        "puts a\"b\nputs \"one   \ntwo   \n\"\n".to_owned(),
    ] {
        assert_kept_by_format(&source);
    }
    let string = format!("\"{} [string length \"{long}\"]\"", "a".repeat(90));
    let formatted = rewritten("format", "tcl9.0", &format!("puts {string}\n"));
    assert!(formatted.contains(&string), "{formatted}");
    assert_eq!(
        rewritten("format", "tcl9.0", "# note\\\\ \nputs next  \n# last  \n"),
        "# note\\\\\nputs next\n# last\n"
    );
}

/// tclsh 9.0 prints 3: the comment ends with its line.
#[test]
fn issue_3597_minify_ends_an_expression_comment_with_its_line() {
    let minified = rewritten("minify", "tcl9.0", "puts [expr {1 # one\n + 2}]\n");
    let comment = minified.split_once('#').map(|(_, rest)| rest);
    assert!(
        comment
            .is_none_or(|rest| rest.contains('\n') && !rest.lines().next().unwrap().contains('2')),
        "{minified}"
    );
}

/// Each deletion ends the definition before it.
#[test]
fn issue_3602_a_name_deleted_twice_is_checked_against_its_live_definition() {
    let source = "proc foo {} {return 1}\nfoo\nrename foo {}\n\
                  oo::class create foo\nfoo create bar\nfoo destroy\n\
                  proc foo {x} {return $x}\nfoo 3\nrename foo {}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_silent(dialect, source, &["E00"]);
    }
    assert_reported(
        "tcl8.6",
        &source.replace("foo 3\n", "foo 3 4\n"),
        "E003",
        "'foo'",
    );
}

/// The creation at the end of the body runs before the next pass.
#[test]
fn issue_3607_a_loop_creates_the_child_for_its_next_pass() {
    let program = |body: &str| {
        format!("interp create c\ninterp delete c\nforeach i {{1 2}} {{\n    {body}\n}}\n")
    };
    let eval = "interp eval c {set y 1}";
    assert_silent(
        "tcl8.6",
        &program(&format!(
            "if {{$i == 2}} {{{eval}}}\n    catch {{interp create c}}"
        )),
        &["W140"],
    );
    let never = program(eval);
    for after in ["", "interp create c\n"] {
        assert_reported("tcl8.6", &format!("{never}{after}"), "W140", "'c'");
    }
}

/// TIP 268 gave `package vsatisfies` any number of requirements in 8.5.
#[test]
fn issue_3609_vsatisfies_takes_several_requirements_from_8_5() {
    let source = "package vsatisfies 8.4 8.4 7.3\n";
    assert_reported("tcl8.4", source, "E003", "vsatisfies");
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_silent(dialect, source, &["E00"]);
    }
}

/// An operand in the last place may be spelt like an option.
#[test]
fn issue_3610_a_last_operand_may_look_like_an_option() {
    for source in [
        "namespace which -command\n",
        "namespace which -variable\n",
        "string equal -nocase x\n",
        "string compare -length x\n",
        "string match -nocase x\n",
        "tcl::prefix match -exact -exact\n",
    ] {
        assert_silent("tcl8.6", source, &["E00"]);
    }
    assert_silent("tcl9.0", "encoding convertfrom -profile\n", &["E00"]);
    assert_reported("tcl8.6", "namespace which\n", "E002", "which");
    assert_reported("tcl8.6", "string equal -nocase\n", "E002", "equal");
}

/// An expanded word supplies any number of words to `if`.
#[test]
fn issue_3611_an_expanded_word_completes_an_if() {
    for source in [
        "if {*}{1 {puts y}}\n",
        "if 0 {puts y} {*}{else {puts n}}\n",
        "set words {1 {puts y}}\nif {*}$words\n",
    ] {
        assert_silent("tcl8.6", source, &["E004"]);
    }
}

/// Tcl takes a unique prefix of these fixed words. An ambiguous prefix, an
/// unknown word and the words that Tcl wants in full stay reported.
#[test]
fn issue_3612_a_unique_prefix_of_a_fixed_word_is_accepted() {
    let body = |line: &str| format!("proc p {{f}} {{\n    {line}\n}}\n");
    for line in [
        "fileevent $f r {}",
        "fileevent $f wr {}",
        "chan event $f w {}",
        "chan pending i $f",
        "chan pending inp $f",
        "package prefer l",
        "package prefer s",
        "zlib push c $f",
        "zlib stream comp",
        "try {set a 1} o ok {} {}",
        "try {set a 1} fin {}",
    ] {
        assert_silent("tcl8.6", &body(line), &["W127", "W137"]);
    }
    assert_silent(
        "tcl8.6",
        "oo::class create C {\n    method m {} {return [self cl]}\n}\n",
        &["W127"],
    );
    for (line, word) in [
        ("zlib stream d", "'d'"),
        ("fileevent $f x {}", "'x'"),
        ("fileevent $f {} {}", "''"),
        ("binary encode h $f", "'h'"),
        ("return -code e $f", "'e'"),
    ] {
        assert_reported("tcl8.6", &body(line), "W127", word);
    }
}

/// Tk reads these option values with `Tcl_GetIndexFromObj`.
#[test]
fn issue_3613_a_unique_prefix_of_a_tk_value_is_accepted() {
    let label = |options: &str| format!("package require Tk\nlabel .l {options}\n");
    for options in [
        "-anchor c -relief sun -justify l",
        "-anchor n -relief f -justify right",
    ] {
        assert_silent("tcl8.6", &label(options), &["W127"]);
    }
    assert_silent(
        "tcl8.6",
        "package require Tk\npack .l -anchor c\n",
        &["W127"],
    );
    for (options, word) in [
        ("-anchor nort", "'nort'"),
        ("-relief r", "'r'"),
        ("-relief s", "'s'"),
        ("-justify {}", "''"),
    ] {
        assert_reported("tcl8.6", &label(options), "W127", word);
    }
}

/// The values of an expanded word take the positions that Tcl gives them.
#[test]
fn issue_3614_an_expanded_word_moves_the_positions_after_it() {
    for source in [
        "if 0 {puts y} {*}{else {puts n}}\n",
        "set words {1 {puts y}}\nif {*}$words\n",
        "proc foo {} {}\nfileevent {*}{stdin readable} foo\n",
        "string is {*}{integer -strict} 5\n",
        "fconfigure stdout -buffering {*}{line -blocking 0}\n",
    ] {
        assert_silent("tcl8.6", source, &["W100", "W123", "W125", "W126", "W127"]);
    }
}

/// A script that `list` builds is counted like the command written directly.
#[test]
fn issue_3623_a_built_script_keeps_its_expansion() {
    assert_silent(
        "tcl8.6",
        "proc p {a b} {}\nproc q {ns vs} {\n    \
         uplevel 1 [list namespace upvar $ns {*}$vs]\n    \
         uplevel 1 [list foreach {*}$vs]\n    \
         eval [list string equal {*}$vs]\n    \
         uplevel 1 [list p {*}$vs]\n    \
         uplevel 1 [list if {*}$vs]\n}\n",
        &["E00"],
    );
}

/// A command that `[list …]` builds is counted like a written one. tclsh 8.6
/// raises `wrong # args` for each of these when the script runs.
#[test]
fn issue_3623_a_built_command_is_counted() {
    for script in [
        "eval [list string equal x]",
        "uplevel 1 [list string equal x]",
        "after 0 [list string equal x]",
        "namespace eval a [list string equal x]",
        "catch [list string equal x]",
    ] {
        assert_reported("tcl8.6", script, "E002", "'string equal'");
    }
    assert_reported("tcl8.6", "eval [list set a b c]", "E003", "'set'");
    assert_reported(
        "tcl8.6",
        "eval [list dict create a]",
        "E005",
        "'dict create'",
    );
    assert_reported("tcl8.6", "eval [list if 1]", "E004", "No script");
    assert_reported("tcl8.6", "eval [list string]", "E001", "'string'");
    assert_reported("tcl8.6", "eval [list string foo x]", "W001", "'foo'");
}

/// The same for the file's own procedures, wherever the script runs.
#[test]
fn issue_3623_a_built_procedure_call_is_counted() {
    for (call, code) in [
        ("after 0 [list p 1]", "E002"),
        ("eval [list p 1]", "E002"),
        ("proc q {} {uplevel 1 [list ::p 1]}", "E002"),
        ("uplevel #0 [list p $x \"q r\" [pid]]", "E003"),
    ] {
        assert_reported(
            "tcl8.6",
            &format!("proc p {{a b}} {{}}\n{call}\n"),
            code,
            "p'",
        );
    }
}

/// Another interpreter, another namespace, a later definition or an expanded
/// word may give the built name a different procedure or count.
#[test]
fn issue_3623_an_uncertain_built_call_is_not_counted() {
    for source in [
        "proc p {a b} {}\nafter 0 [list p 1 2]\n",
        "proc p {a b} {}\nafter 0 [list p {*}$x]\n",
        "proc p {a b} {}\nuplevel 1 [list p 1] $x\n",
        "proc p {a} {}\nproc p {} {}\neval [list p]\n",
        "proc p {a} {}\nrename p q\nproc p {} {}\neval [list p]\n",
        "proc p {a} {}\ninterp create c\ninterp eval c [list p]\n",
        "proc p {a} {}\ninterp create c\nc eval [list p]\n",
        "proc p {a} {}\nnamespace eval n {\n    proc p {} {}\n    \
         proc q {} {uplevel 1 [list p]}\n}\n",
        "proc list {args} {}\nproc p {a} {}\neval [list p]\n",
        "proc p {a} {}\nnamespace eval n {\n    proc list {args} {return {p 1}}\n    \
         eval [list p]\n}\n",
        "proc p {a} {}\nset x [list p]\n",
    ] {
        assert_silent("tcl8.6", source, &["E00"]);
    }
}
