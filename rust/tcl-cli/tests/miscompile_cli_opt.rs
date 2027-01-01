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

//! Programs `tcl opt` once rewrote into different programs, run beside their
//! rewrite under each release's tclsh.

mod common;

use common::{run_tcl, run_tclsh_file, tcl, tclshs_from};
use std::path::Path;

/// Under every release from `since`, `source` prints `expected` and its
/// rewrite does all that `source` does. The rewrite holds `rewritten` (empty
/// where nothing need fire).
fn assert_rewrites(since: &str, cases: &[(&str, &str, &str)]) {
    assert_profile_rewrites("full", since, cases);
}

fn assert_profile_rewrites(profile: &str, since: &str, cases: &[(&str, &str, &str)]) {
    for (series, tclsh) in tclshs_from(since) {
        let tclsh = Path::new(&tclsh);
        for (source, expected, rewritten) in cases {
            let original = run_tclsh_file(tclsh, source).expect("run original");
            assert!(original.success(), "tclsh{series}:\n{source}");
            assert_eq!(
                String::from_utf8_lossy(&original.stdout),
                *expected,
                "tclsh{series}:\n{source}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                profile,
                "--dialect",
                &format!("tcl{series}"),
            ]);
            assert_eq!(
                run_tclsh_file(tclsh, &optimised).expect("run rewrite"),
                original,
                "tclsh{series}:\n{source}\n=>\n{optimised}"
            );
            assert!(
                optimised.contains(rewritten),
                "tcl{series}: expected `{rewritten}` in\n{optimised}"
            );
        }
    }
}

/// #3301: a ternary that is another ternary's condition.
#[test]
fn a_ternary_condition_keeps_its_parentheses() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {set r [expr {($a ? 0 : 1) ? $a * 1 + 2 + 3 : 7 + 0}]; return $r}\n\
             puts [p 1],[p 0]\n",
            "7,5\n",
            "",
        )],
    );
}

/// #3303: O115 unwraps one nested `expr` and nothing that only starts and
/// ends like one.
#[test]
fn a_nested_expr_is_unwrapped_only_when_it_is_the_whole_expression() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {x} {return [expr {[expr {$x - 2}] - [expr {$x - 4}]}]}\nputs [p 9]\n",
                "2\n",
                "",
            ),
            (
                "proc p {x y} {if {[expr {$x > 1}] && [expr {$y > 1}]} {return a}; return b}\n\
                 puts [p 2 2][p 2 0]\n",
                "ab\n",
                "",
            ),
            (
                "proc p {a b} {return [expr {[expr {$a} + {$b}]}]}\nputs [p 1 2]\n",
                "3\n",
                "",
            ),
            // The operand is text here, and a string in a braced expression.
            (
                "proc p {a} {if {[expr $a]} {return y}; return n}\nputs [p {1 > 2}][p 1]\n",
                "ny\n",
                "[expr $a]",
            ),
            // An unbraced condition is computed once, before the loop starts.
            (
                "proc p {} {set i 0; while [expr {$i < 3}] {incr i; if {$i > 4} break}; return $i}\n\
                 puts [p]\n",
                "5\n",
                "",
            ),
            (
                "proc p {x} {if {[expr {$x > 1}]} {return a}; return b}\nputs [p 2][p 0]\n",
                "ab\n",
                "if {$x > 1}",
            ),
        ],
    );
}

/// #3304: a folded string is written as one word.
#[test]
fn a_folded_string_is_one_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {return [expr {1 ? \"a b\" : \"\"}]}\nputs [p]\n",
                "a b\n",
                "",
            ),
            ("puts [expr {1 ? \"a;b\" : \"\"}]\n", "a;b\n", ""),
            ("puts <[string length [expr {\"\"}]]>\n", "<0>\n", ""),
        ],
    );
}

/// #3306: `foreach`'s list is a word and keeps the text it stands for.
#[test]
fn a_constant_foreach_list_is_one_literal_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc c {} {puts RAN; return z}\n\
                 proc p {b} {\n    set l {a $b [c]}\n    foreach y $l {puts $y}\n}\np 1\n",
                "a\n$b\n[c]\n",
                "foreach y {a $b [c]}",
            ),
            (
                "proc p {} {set l \"a \\\\\\{b\"; foreach y $l {puts $y}}\np\n",
                "a\n{b\n",
                "",
            ),
            (
                "proc p {} {set l {a b}; set m {c d}; foreach x $l y $m {puts $x$y}}\np\n",
                "ac\nbd\n",
                "foreach x {a b} y {c d}",
            ),
            // The list is no expression.
            (
                "proc p {a} {foreach y {$a + 0} {puts $y}}\np 1\n",
                "$a\n+\n0\n",
                "foreach y {$a + 0}",
            ),
        ],
    );
}

/// #3336: a `foreach` list that is not braced is substituted first.
#[test]
fn an_unbraced_foreach_list_is_not_a_literal() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {foreach e \"{[string length abc]}\" {return $e}}\nputs [p]\n",
                "3\n",
                "",
            ),
            (
                "proc p {} {set q 7; foreach e \"{$q}\" {return $e}}\nputs [p]\n",
                "7\n",
                "",
            ),
            (
                "proc p {} {set q 7; foreach e \"a$q\" {return $e}}\nputs [p]\n",
                "a7\n",
                "",
            ),
            (
                "proc p {} {foreach e a\\ b {return $e}}\nputs [p]\n",
                "a\n",
                "",
            ),
            (
                "proc p {} {set r 5; foreach e \"\\x20\" {set r 6}; return $r}\nputs [p]\n",
                "5\n",
                "",
            ),
            (
                "proc p {} {set q 7; foreach e {{$q}} {return $e}}\nputs [p]\n",
                "$q\n",
                "return {$q}",
            ),
        ],
    );
}

/// #3307: a brace put in a quoted word is counted by the braced body around
/// it.
#[test]
fn a_constant_brace_is_escaped_in_a_quoted_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {\n    set l \"\\{\"\n    puts \"x$l\"\n}\np\n",
                "x{\n",
                "puts \"x\\{\"",
            ),
            (
                "proc p {} {set l \"\\}\"; if {$l eq \"a\"} {puts a} else {puts \"x$l\"}}\np\n",
                "x}\n",
                "",
            ),
            (
                "proc p {} {set l \"\\}\"; puts \"x$l\"}\np\n",
                "x}\n",
                "puts \"x\\}\"",
            ),
            (
                "proc p {a} {set n \"\\}\"; set r [expr {$a eq $n}]; return $r}\n\
                 puts [p \"\\}\"][p b]\n",
                "10\n",
                "",
            ),
            (
                "proc p {} {puts \"x[string range \"a\\{b\" 0 1]\"}\np\n",
                "xa{\n",
                "",
            ),
        ],
    );
}

/// A constant in an expression is the string it holds: its `$` and `[…]` are
/// text there too.
#[test]
fn a_string_constant_in_an_expression_is_escaped() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {\n    set l {$q}\n    set m {[x]}\n    if {$a eq $l} {puts l}\n    \
             if {$a ne $m} {puts m}\n    puts -\n}\np {$q}\np {[x]}\n",
            "l\nm\n-\n-\n",
            "",
        )],
    );
}

/// The text before a variable reference ends at its `$`; the constant put
/// there must not join it.
#[test]
fn a_constant_does_not_join_the_text_before_it() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set l abc; set abc 5; puts \"$$l\"}\np\n",
                "$abc\n",
                "",
            ),
            (
                "proc p {} {set l 1; puts [string length \"\\x4$l\"]}\np\n",
                "2\n",
                "",
            ),
            (
                "proc p {} {set l {a b}; puts x\\\"$l; puts <$l>}\np\n",
                "x\"a b\n<a b>\n",
                "",
            ),
        ],
    );
}

/// #3309: a piece of an `append` chain is the whole word, spaces included.
#[test]
fn an_append_chain_keeps_the_space_around_a_variable() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set x 0; set l h; append l \"$x \"; puts <$l>}\np\n",
                "<h0 >\n",
                "",
            ),
            (
                "proc p {} {set x 0; set l h; append l \" $x\"; append l \"$x\t\"; puts <$l>}\np\n",
                "<h 00\t>\n",
                "",
            ),
            (
                "proc p {} {set x 0; set l h; append l $x; append l ${x}; puts <$l>}\np\n",
                "<h00>\n",
                "set l h00",
            ),
        ],
    );
}

/// A condition that is not one braced word is substituted, then parsed: a
/// variable stands for expression text, and the condition stays one word.
#[test]
fn an_unbraced_condition_is_not_rewritten_as_an_expression() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {x} {if $x%8==0 {return y} else {return n}}\nputs [p 5+3][p 8]\n",
                "ny\n",
                "if $x%8==0 ",
            ),
            (
                "proc p {x} {if $x==0&&1 {return y} else {return n}}\nputs [p 0][p 1]\n",
                "yn\n",
                "if $x==0&&1 ",
            ),
            (
                "proc p {a} {if [string length $a]==0 {return e}; return f}\nputs [p {}][p b]\n",
                "ef\n",
                "if [string length $a]==0 ",
            ),
            (
                "proc p {} {set m {1 + 0}; if $m {puts z}; if $m==1 {puts r}; if \"$m == 1\" {puts q}}\np\n",
                "z\nr\nq\n",
                "",
            ),
        ],
    );
}

/// O110 and O117 keep an error, and a number's canonical spelling, that the
/// rewritten operand would lose.
#[test]
fn a_dropped_operand_still_raises_and_still_reads_the_same() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {a} {if {$a && 0} {return y}; return n}\n\
                 proc q {a} {if {$a || 1} {return y}; return n}\n\
                 puts [catch {p abc}][catch {q abc}][p 1][q 0]\n",
                "11ny\n",
                "",
            ),
            (
                "proc p {a} {if {[string length x$a] == 0} {return e}; return f}\nputs [p {}]\n",
                "f\n",
                "[string length x$a] == 0",
            ),
            (
                "proc p {a} {if {[string length $a] == 0} {return e}; return f}\nputs [p {}][p 1]\n",
                "ef\n",
                "$a eq \"\"",
            ),
        ],
    );
    assert_rewrites(
        "8.5",
        &[(
            "proc p {} {foreach x {0x10 010} {puts [expr {($x + 0) eq $x}]; \
             set r [expr {($x * 1) eq \"16\"}]; puts $r}}\np\n",
            "0\n1\n0\n0\n",
            "",
        )],
    );
}

/// #3306: a one-word list is that word, not the whole command.
#[test]
fn a_one_word_foreach_list_replaces_only_its_word() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {} {set l abc; foreach q $l {puts <$q>}}\np\nproc p2 {} {set n 2; incr n; foreach x $n {puts <$x>}}\np2\n",
            "<abc>\n<3>\n",
            "",
        )],
    );
}

/// The operand O117 compares is the word alone, not what follows it.
#[test]
fn a_measured_word_ends_where_it_ends() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {if {[string length $a;] == 0} {return e}; return f}\nputs [p {}][p b]\n",
            "ef\n",
            "",
        )],
    );
}

/// A number spelled its own way is compared as it is spelled.
#[test]
fn a_signed_or_padded_number_keeps_its_spelling() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {set x -1.50; if {$a ne $x} {puts yes} else {puts no}}\np -1.50; p -1.5\nproc q {a} {set x -0x10; puts [expr {$a eq $x}]}\nq -0x10; q -16\nproc s {a} {set x \" 5 \"; puts [expr {$a eq $x}]}\ns 5; s { 5 }\nproc t {a} {set x +5; puts [expr {$a < $x}]}\nt ,a; t 4\n",
            "no\nyes\n1\n0\n0\n1\n0\n1\n",
            "",
        )],
    );
}

/// A variable the procedure unsets may not be there to read.
#[test]
fn an_unset_operand_still_raises() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {} {set a 5; unset a; if {$a && 0} {return a}; return b}\nputs [catch p m]:$m\nproc q {} {set a 5; unset a; set r [expr {$a * 0}]; return $r}\nputs [catch q m]:$m\nproc s {c} {set a 5; if {$c} {unset a}; set r [expr {$a == $a}]; return $r}\nputs [catch {s 1} m]:$m\n",
            "1:can't read \"a\": no such variable\n1:can't read \"a\": no such variable\n1:can't read \"a\": no such variable\n",
            "",
        )],
    );
}

/// `source` reads a carriage return as a newline and ends at a Ctrl-Z.
#[test]
fn a_control_character_is_written_as_an_escape() {
    assert_rewrites(
        "8.4",
        &[(
            "proc e {x} {puts [string length $x][string match *\\r* $x]}\nproc p {} {set l \"a\\rb\"; e \"x$l\"; e $l}\np\n",
            "41\n31\n",
            "",
        )],
    );
}

/// A ternary returns its branch as it is spelled.
#[test]
fn a_ternary_branch_keeps_its_computation() {
    assert_rewrites(
        "8.5",
        &[(
            "proc p {c y} {if {$c} {set x 0x10} else {set x 010}; set r [expr {($y ? $x + 0 : 3) eq \"16\"}]; puts $r}\np 1 1; p 0 1\n",
            "1\n0\n",
            "",
        )],
    );
}

/// `in` raises on a malformed list.
#[test]
fn a_malformed_list_still_raises() {
    assert_rewrites(
        "8.5",
        &[(
            "proc p {} {set k \"a \\{ b\"; if {1 in $k} {return y}; return n}\nputs [catch p m]:$m\n",
            "1:unmatched open brace in list\n",
            "",
        )],
    );
}

/// An ordered comparison with a string reads the spelling too. Octal `010` is
/// 8 before Tcl 9.
#[test]
fn an_ordered_comparison_keeps_the_computation() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {c} {if {$c} {set x 0x10} else {set x 0x3}; puts [expr {($x + 0) < \"0z\"}]}\np 1; p 0\n",
            "0\n0\n",
            "",
        )],
    );
}

/// A variable one branch leaves unset may not be there to read either, and a
/// script's own `string` measures as it likes.
#[test]
fn a_dropped_operand_or_command_is_the_one_written() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {c} {if {$c} {set a 5}; set r [expr {$a * 0}]; return $r}\n\
                 puts [p 1][catch {p 0}]\n",
                "01\n",
                "",
            ),
            (
                "proc string {op s} {return 0}\n\
                 proc p {a} {if {[string length $a] == 0} {return e}; return f}\n\
                 puts [p x]\n",
                "e\n",
                "",
            ),
        ],
    );
}

/// #2990: a constant folded into a word leaves the text around it as it was.
#[test]
fn a_folded_substitution_stays_inside_its_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "set \"x\\[string length abc\\]\" v\nputs \"a${x[string length abc]}b\"\n",
                "avb\n",
                "${x[string length abc]}",
            ),
            ("puts a\"x[string length abc]y\n", "a\"x3y\n", ""),
            (
                "puts [string length abc][string length xyz]\nputs x[string length abc]\n",
                "33\nx3\n",
                "puts x3",
            ),
            (
                "set ::BAR 9\nputs \"$[string length abc] $[string range :::BAR 1 6]\"\n",
                "$3 $::BAR\n",
                "",
            ),
            (
                "puts \"\\x[string range abc 2 1]3 \\1[string length a]\"\n",
                "x3 \x011\n",
                "",
            ),
            (
                "set a 5; set a5 7\nputs \"$a[string length abcde] a[string length abc]\"\n",
                "55 a3\n",
                "",
            ),
            (
                "proc p {} {puts \"a[string range x\\{y 1 1]\"}\np\n",
                "a{\n",
                "puts \"a\\{\"",
            ),
            ("puts a[string length abc]\\", "a3\\\n", ""),
        ],
    );
}

/// A read before the variable is set raises, whatever it is set to later.
#[test]
fn an_early_read_does_not_see_a_later_constant() {
    assert_rewrites(
        "8.4",
        &[(
            "proc f {p} {if {$p <= 0} {return $b}; set b 5; puts x$b}\n\
             puts [catch {f 0} m]:$m; f 1\n",
            "1:can't read \"b\": no such variable\nx5\n",
            "return $b",
        )],
    );
}

/// NaN is a number that no arithmetic takes, and from 8.5 no boolean test.
#[test]
fn an_operand_that_is_nan_keeps_its_error() {
    assert_rewrites(
        "8.4",
        &[(
            "proc f {} {set x NaN; if {$x * 1 || 1} {puts y}}\nputs [catch f]\n",
            "1\n",
            "",
        )],
    );
    assert_rewrites(
        "8.5",
        &[(
            "puts [catch {if {\"NaN\" || 2} {puts y}}]\n",
            "1\n",
            "\"NaN\" || 2",
        )],
    );
}

/// #3354: a folded build chain writes its name as one word.
#[test]
fn a_folded_chain_quotes_its_name() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {} {set {my var} 1; append {my var} 2; puts ${my var}}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set {my var} 1; lappend {my var} 3; puts ${my var}}\nf\n",
                "1 3\n",
                "",
            ),
            (
                "proc f {} {set {a;b} 1; append {a;b} 2; puts ${a;b}}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set {a$b} 1; append {a$b} 2; puts ${a$b}}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set \"my var\" 1; append \"my var\" 2; puts ${my var}}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set my\\ var 1; append my\\ var 2; puts ${my var}}\nf\n",
                "12\n",
                "",
            ),
        ],
    );
}

/// #3354: `aggressive` runs the passes again on the folded chain.
#[test]
fn a_folded_chain_is_found_by_its_name_again() {
    for name in ["a\"b", "a]b", "\"a", "a\"b]c", "a b", "a;b", "a$b", "a[b"] {
        assert_profile_rewrites(
            "aggressive",
            "8.4",
            &[
                (
                    &format!(
                        "proc f {{}} {{set {{{name}}} 1; append {{{name}}} 2; puts ${{{name}}}}}\nf\n"
                    ),
                    "12\n",
                    "",
                ),
                (
                    &format!(
                        "proc f {{}} {{set {{{name}}} 1; lappend {{{name}}} 2; puts ${{{name}}}}}\nf\n"
                    ),
                    "1 2\n",
                    "",
                ),
            ],
        );
    }
}

/// #3357: a quoted `expr` that calls a function is not its own text.
#[test]
fn a_quoted_math_call_is_evaluated() {
    assert_rewrites(
        "8.6",
        &[
            (
                "namespace eval tcl::mathfunc {proc sum3 {a b c} {expr {$a+$b+$c}}}\nputs [expr \"sum3(1,2,3)\"]\n",
                "6\n",
                "",
            ),
            (
                "puts [catch {expr \"nofunc(1)\"} m]:$m\n",
                "1:invalid command name \"tcl::mathfunc::nofunc\"\n",
                "",
            ),
        ],
    );
}

/// #3367: `[expr $c]` evaluates the text of `c`.
#[test]
fn an_unbraced_expr_keeps_its_second_reading() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {c} {if {[expr $c]} {puts yes} else {puts no}}\np {1==1}\n",
                "yes\n",
                "",
            ),
            (
                "proc p {c} {puts [expr {[expr $c]}]}\np {1==1}\n",
                "1\n",
                "",
            ),
            (
                "proc p {c} {puts [expr {[expr \"$c\"]}]; puts [expr {[expr $c + 1]}]}\np {1*2}\n",
                "2\n3\n",
                "",
            ),
        ],
    );
}

/// #3356: `foreachLine` reads lines from the file it names.
#[test]
fn a_line_loop_does_not_iterate_the_file_name() {
    assert_rewrites(
        "9.0",
        &[
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-lines.txt w]; puts $h hello; close $h\nproc g {} {foreachLine line tcl-lsp-lines.txt {puts $line}}\ng\nfile delete tcl-lsp-lines.txt\n",
                "hello\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-lines.txt w]; puts $h hello; close $h\nproc g {} {set line x; foreachLine line tcl-lsp-lines.txt {append line 1; puts $line}; puts $line}\ng\nfile delete tcl-lsp-lines.txt\n",
                "hello1\n\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-lines.txt w]; puts $h hello; close $h\nproc g {} {set line x; foreachLine line tcl-lsp-lines.txt {}; puts $line}\ng\nfile delete tcl-lsp-lines.txt\n",
                "\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-lines.txt w]; puts -nonewline $h \"\"; close $h\nproc g {} {set line x; foreachLine line tcl-lsp-lines.txt {}; puts $line}\ng\nfile delete tcl-lsp-lines.txt\n",
                "\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-lines.txt w]; puts $h \"a\\nb\"; close $h\nproc g {} {set n 0; foreachLine line tcl-lsp-lines.txt {incr n; if {$line eq \"a\"} continue; break}; puts $n$line}\ng\nfile delete tcl-lsp-lines.txt\n",
                "2b\n",
                "",
            ),
        ],
    );
}

/// #3361: a constant that a command substitution gives is no earlier either. An
/// unreachable read stops nothing.
#[test]
fn an_early_read_stays_unset_beside_a_folded_command() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {p} {if {$p <= 0} {return $b}; set b [string length abcde]; puts x$b}\nputs [catch {f 0} m]:$m; f 1\n",
                "1:can't read \"b\": no such variable\nx5\n",
                "",
            ),
            (
                "proc f {p} {set r [string length abc]; if {$p} {return $b}; set b 5; return $b$r}\nputs [catch {f 1} m]:$m; puts [f 0]\n",
                "1:can't read \"b\": no such variable\n53\n",
                "",
            ),
            (
                "proc f {p} {if {$p} {return $b}; set c [string length abcde]; set b [expr {$c+1}]; return $b}\nputs [catch {f 1} m]:$m; puts [f 0]\n",
                "1:can't read \"b\": no such variable\n6\n",
                "",
            ),
            (
                "proc f {p} {if 0 {return $b}; set b 5; if {$p} {return $b}; return x$b}\nputs [f 1][f 0]\n",
                "5x5\n",
                "{return 5}",
            ),
        ],
    );
}

/// #3354: a name with a backslash or a loose brace is not written again.
#[test]
fn a_name_that_cannot_be_written_again_ends_the_chain() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {} {set {a\\\nb} 1; append {a\\\nb} 2; puts [set {a b}]}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set \"a{b\" 1; append \"a{b\" 2; puts [set \"a{b\"]; puts \"}}}\"}\nf\n",
                "12\n}}}\n",
                "",
            ),
            (
                "proc f {} {set {a{x}b} 1; append {a{x}b} 2; puts [set {a{x}b}]}\nf\n",
                "12\n",
                "",
            ),
            (
                "proc f {} {set {a\\\nb} 1; lappend {a\\\nb} 2; puts [set {a b}]}\nf\n",
                "1 2\n",
                "",
            ),
        ],
    );
}

/// #3356: `foreachLine` takes one name, spaces included.
#[test]
fn a_line_loop_binds_one_name() {
    assert_rewrites(
        "9.0",
        &[
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-line-file.txt w]; puts $h a\\nb; close $h\nproc f {} {set {l m} 1; foreachLine {l m} tcl-lsp-line-file.txt {puts ${l m}}; puts <${l m}>}\nf\nfile delete tcl-lsp-line-file.txt\n",
                "a\nb\n<>\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-line-file.txt w]; puts $h a; close $h\nproc f {} {set {l m} 1; foreachLine {l m} tcl-lsp-line-file.txt {}; if {${l m} == 1} {puts one} else {puts z}}\nf\nfile delete tcl-lsp-line-file.txt\n",
                "z\n",
                "",
            ),
            (
                "cd [file dirname [info script]]\nset h [open tcl-lsp-line-file.txt w]; puts $h a; close $h\nproc f {} {foreachLine l\\ m tcl-lsp-line-file.txt {puts ${l m}}; puts <${l m}>}\nf\nfile delete tcl-lsp-line-file.txt\n",
                "a\n<>\n",
                "",
            ),
        ],
    );
}

/// #3405: a command in the index of an array element that an expression reads.
#[test]
fn an_element_index_command_in_an_expression_runs() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {} {array set d {1 a 2 b}; set k 0; if {$d([incr k]) eq \"a\"} {puts yes} \
                 else {puts no}}\nf\n",
                "yes\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 1; if {$d([incr k]) eq \"b\"} {puts yes} \
                 else {puts no}}\nf\n",
                "yes\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b 3 stop}; set k 0\n\
                 while {$d([incr k]) ne \"stop\"} {puts $k}; puts end$k}\nf\n",
                "1\n2\nend3\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set x 0; set y [expr {$d([incr x])}]; puts $x}\nf\n",
                "1\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 5; if {$d([set k 2]) eq \"b\"} {puts $k}}\nf\n",
                "2\n",
                "",
            ),
            (
                "proc f {p} {array set d {1 a 2 b}; set k 5; if {$d([set $p 2]) eq \"b\"} {puts $k}; \
                 puts $k}\nf k\n",
                "2\n2\n",
                "",
            ),
            (
                "proc f {} {array set d {1,2 a}; set i 0; set j 1\n\
                 if {$d([incr i],[incr j]) eq \"a\"} {puts $i$j}; puts $i$j}\nf\n",
                "12\n12\n",
                "",
            ),
            (
                "proc bump {n} {upvar 1 $n v; incr v}\n\
                 proc f {} {array set d {1 a 2 b}; set k 1; if {$d([bump k]) eq \"b\"} {puts yes$k}}\nf\n",
                "yes2\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 1; puts $d([incr k]); puts $k}\nf\n",
                "b\n2\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 1; set y \"<$d([incr k])>\"; puts $k}\nf\n",
                "2\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 0; \
                 puts [expr {\"$d([incr k])$d([incr k])\" eq \"ab\"}]}\nf\n",
                "1\n",
                "",
            ),
            (
                "proc f {} {array set d {1 2 2 z}; set k 0\n\
                 if {\"$d($d([incr k]))\" eq \"z\"} {puts $k}}\nf\n",
                "1\n",
                "",
            ),
            (
                "proc f {} {array set d {1 a 2 b}; set k 1\n\
                 switch $d([incr k]) {a {puts a$k} b {puts b$k}}}\nf\n",
                "b2\n",
                "",
            ),
            (
                "proc f {} {set {d([incr k])} 4; set k 3; puts [expr {${d([incr k])} + 1}],$k}\nf\n",
                "5,3\n",
                "",
            ),
        ],
    );
}

/// #3480: before 8.6 a `\x` takes every hex digit, in a list element and in a
/// regular expression.
#[test]
fn a_fold_reads_hex_escapes_by_release() {
    let cases = [
        (
            "proc p {} {foreach e {a\\x20b} {puts [string length $e]}}\np\n",
            "2\n",
            "3\n",
        ),
        ("proc p {} {puts [regexp {^\\x61b$} ab]}\np\n", "0\n", "1\n"),
        (
            "proc p {} {switch -regexp ab {{^\\x61b$} {puts y} default {puts n}}}\np\n",
            "n\n",
            "y\n",
        ),
        (
            "proc p {} {regsub {\\x61b} ab z r; puts $r}\np\n",
            "ab\n",
            "z\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, before, since) in cases {
            let expected = if series < "8.6" { before } else { since };
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "full",
                "--dialect",
                &format!("tcl{series}"),
            ]);
            for program in [source, &optimised] {
                let run = run_tclsh_file(Path::new(&tclsh), program).expect("run program");
                assert_eq!(
                    String::from_utf8_lossy(&run.stdout),
                    expected,
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// #3497: BIG-IP takes two hex digits after `\x`, but all of them in a
/// regular expression.
#[test]
fn an_irule_reads_two_hex_digits() {
    let rule = |body: &str| format!("when HTTP_REQUEST {{\n    {body}\n}}\n");
    let opt = |body: &str| {
        run_tcl(&[
            "opt",
            "--source",
            &rule(body),
            "--profile",
            "full",
            "--dialect",
            "f5-irules",
        ])
    };
    let folded = opt(r#"if {"\x61b" eq "ab"} { log local0. same } else { log local0. differ }"#);
    assert!(
        folded.contains("same") && !folded.contains("differ"),
        "{folded}"
    );
    let folded = opt(r#"set b "\x41B"; log local0. "x$b""#);
    assert!(folded.contains("xAB"), "{folded}");
    let folded = opt(r#"set n [string length "a\x20b"]; log local0. "n=$n""#);
    assert!(folded.contains("n=3"), "{folded}");
    let kept = opt(r#"set n [regexp {^\x61b$} ab]; log local0. "n=$n""#);
    assert!(kept.contains("regexp"), "{kept}");
}

/// `** 1` returns its base as it is spelled; every other identity computes.
#[test]
fn a_power_of_one_keeps_the_spelling_of_its_base() {
    assert_rewrites(
        "8.5",
        &[
            ("puts [expr {0x10 ** 1}]", "0x10\n", "** 1"),
            (
                "proc p {} {set x 0x10; set y [expr {$x ** 1}]; return $y}; puts [p]",
                "0x10\n",
                "",
            ),
            (
                "proc p {c} {if {$c} {set x 0x10} else {set x 0x20}; set y [expr {$x ** 1}]; puts $y}; p 1; p 0",
                "0x10\n0x20\n",
                "",
            ),
            ("puts [expr {0x10 ** 2}]", "256\n", "puts 256"),
        ],
    );
}

/// #3454: compiled, a number alone in parentheses keeps its spelling too.
#[test]
fn a_number_in_parentheses_keeps_its_spelling() {
    assert_rewrites(
        "8.5",
        &[
            (
                "proc p {} {return [expr {(1.50)}]}; proc q {} {set y [expr {((0x10))}]; return $y}; puts [p],[q]\n",
                "1.50,0x10\n",
                "",
            ),
            ("puts [expr {(1.50)}],[expr {(0x10)}]\n", "1.5,16\n", ""),
            (
                "proc p {} {return [expr {(1.50) + 0}]}; proc q {} {return [expr {(16)}]}; puts [p],[q]\n",
                "1.5,16\n",
                "return [expr {1.50}]",
            ),
        ],
    );
}

/// The permissive dialect names no octal rule, so `010` is no value to it.
#[test]
fn an_identity_keeps_expr_around_a_literal_it_respells() {
    for source in [
        "set v [expr {0 + 010}]; puts $v",
        "set v [expr {1 * 010}]; puts $v",
        "proc p {} {return [expr {010 + 0}]}; puts [p]",
    ] {
        let optimised = run_tcl(&[
            "opt",
            "--source",
            source,
            "--profile",
            "full",
            "--dialect",
            "tcl",
        ]);
        for (series, tclsh) in tclshs_from("8.5") {
            let tclsh = Path::new(&tclsh);
            assert_eq!(
                run_tclsh_file(tclsh, &optimised).expect("run rewrite"),
                run_tclsh_file(tclsh, source).expect("run original"),
                "tclsh{series}:\n{source}\n=>\n{optimised}"
            );
        }
    }
}

/// `source`'s rewrite for Jim, without the report appended to it. The Jim
/// programs below ran under jimsh 0.82.
fn optimised_for_jim(source: &str) -> String {
    let output = run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        "jim",
    ]);
    output
        .split("\n# ---")
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_owned()
}

/// Jim reimplements Tcl's `set`, `lassign`, `append` and the rest, so a write
/// one makes from inside another command ends the value held before it.
#[test]
fn a_write_by_an_inherited_builtin_reaches_the_next_read() {
    for (write, var) in [
        ("puts [set x 7]", "x"),
        ("puts [incr x]", "x"),
        ("puts [append x 5]", "x"),
        ("puts [lappend x 5]", "x"),
        ("puts $([set x 7] + 1)", "x"),
        ("lassign {8 9} x y", "x"),
        ("puts [lassign {8 9} x]", "x"),
        ("puts [regexp {b} abc x]", "x"),
        ("puts [catch {error e} x]", "x"),
    ] {
        let source = format!("set {var} 1; {write}; puts ${var}");
        let rewritten = optimised_for_jim(&source);
        assert!(!rewritten.ends_with("puts 1"), "{source}\n=>\n{rewritten}");
    }
}

#[test]
fn a_fold_replaces_the_whole_expression_substitution() {
    assert_eq!(
        optimised_for_jim("proc p {} {set a 2; set d $($a*3); return x$d}; puts [p]")
            .matches(')')
            .count(),
        0
    );
}

#[test]
fn a_literal_jim_respells_keeps_its_expression() {
    for source in [
        "set v [expr {0 + 010}]; puts $v",
        "proc p {} {return [expr {1 * 010}]}; puts [p]",
    ] {
        let rewritten = optimised_for_jim(source);
        assert!(
            rewritten.contains("[expr {010}]") || rewritten.contains("puts 10"),
            "{source}\n=>\n{rewritten}"
        );
    }
}

/// jimsh prints `<abc >`: Jim joins the empty word too.
#[test]
fn a_result_of_an_inherited_builtin_is_left_to_jim() {
    for source in [
        "puts <[concat abc {}]>",
        "set v [string match *b abc]; puts $v",
        "proc p {} {return [lindex {a b} 1]}; puts [p]",
        // jimsh prints 4 for both; Tcl prints 3 and 2.
        "proc p {} {for {set i 0} {$i < [string length [concat abc {}]]} {incr i} {}; return $i}; puts [p]",
        "proc p {} {set n 0; foreach x {a b} {set v [concat $x {}]; incr n [string length $v]}; return $n}; puts [p]",
    ] {
        assert_eq!(optimised_for_jim(source), source);
    }
}

/// jimsh prints `1` and `3`; Tcl prints `0` for both.
#[test]
fn a_shift_past_the_word_is_left_to_jim() {
    for shift in ["1 >> 64", "7 >> 65", "1 << 64"] {
        let source = format!("puts [expr {{{shift}}}]");
        assert_eq!(optimised_for_jim(&source), source);
    }
    assert_eq!(optimised_for_jim("puts [expr {256 >> 4}]"), "puts 16");
}

#[test]
fn an_expression_substitution_runs_its_commands() {
    assert_eq!(
        run_tcl(&[
            "minify",
            "--aggressive",
            "--dialect",
            "jim",
            "--source",
            "set x 1\nputs $([set x 7]+1)\nputs $x",
        ])
        .trim_end(),
        "puts $([set x 7]+1);puts $x"
    );
    let output = tcl()
        .args([
            "diag",
            "--dialect",
            "jim",
            "--source",
            "proc p {} {puts $([set long 7] + 1); return $long}\nputs $([string length])\n",
        ])
        .output()
        .expect("run tcl diag");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(report.contains("E002"), "{report}");
    assert!(!report.contains("W210"), "{report}");
}

/// #3425: the last store of a `try` body is the value a handler's variable
/// receives.
#[test]
fn a_value_a_try_handler_receives_is_kept() {
    let program =
        |body: &str| format!("proc f x {{return $x}}\nproc p n {{{body}\nreturn z}}\nputs [p 4]\n");
    let cases: Vec<(String, &str, &str)> = [
        ("try {set z 1} on ok m {}; puts $m", "1\nz\n", "set z 1"),
        (
            "try {set z 1} on ok m {set y 1}; puts $m",
            "1\nz\n",
            "set z 1",
        ),
        ("try {set z 1} on 0 {m o} {}; puts $m", "1\nz\n", "set z 1"),
        (
            "try {puts a; set z 1} on ok m {}; puts $m",
            "a\n1\nz\n",
            "set z 1",
        ),
        ("try {set x $n} on ok r {puts $r}", "4\nz\n", "set x"),
        (
            "try {set x [f $n]} on ok {r o} {puts $r} finally {puts e}",
            "4\ne\nz\n",
            "set x",
        ),
        (
            "try {set x 5} on error e {puts $e} on ok r {puts $r}",
            "5\nz\n",
            "set x 5",
        ),
        (
            "try {set x 5} on ok r - on error e {puts [info exists r]}",
            "1\nz\n",
            "set x 5",
        ),
        (
            "try {if {$n > 3} {set x 5} else {set x 6}} on ok r {puts $r}",
            "5\nz\n",
            "set x 5",
        ),
        (
            "while 1 {try {set x 5} on ok r {puts $r}; break}",
            "5\nz\n",
            "set x 5",
        ),
        (
            "try {try {set x 5} finally {puts i}} on ok r {puts $r}",
            "i\n5\nz\n",
            "set x 5",
        ),
    ]
    .map(|(body, expected, rewritten)| (program(body), expected, rewritten))
    .into();
    let cases: Vec<_> = cases.iter().map(|(s, e, r)| (s.as_str(), *e, *r)).collect();
    assert_rewrites("8.6", &cases);
}

/// A computed handler list may bind any name (#3272).
#[test]
fn a_value_an_unknown_try_handler_name_receives_is_kept() {
    let program = |tail: &str| {
        format!(
            "proc h {{v n}} {{\ntry {{set z 1}} on ok $v {{}}\nreturn $n\n}}\n\
             proc p {{}} {{\nset n 41\nputs [h n 5]\nh n 6\n{tail}\n}}\np\n"
        )
    };
    let cases = [
        ("if {$n == 41} {puts same} else {puts diff}", "1\nsame\n"),
        ("puts \"$n $n\"", "1\n41 41\n"),
        ("puts [info exists n]; set n 8; puts $n", "1\n1\n8\n"),
    ]
    .map(|(tail, expected)| (program(tail), expected))
    .into_iter()
    .chain(
        ["try {expr 1} on ok $v {}", "catch {expr 1} $v"].map(|bind| {
            let source = format!(
                "proc h v {{{bind}; return 3}}\n\
             proc q {{}} {{set ::g old; set r [h ::g]; puts $r; puts $::g}}\nq\n"
            );
            (source, "3\n1\n")
        }),
    );
    let cases: Vec<_> = cases.collect();
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), *e, "")).collect();
    assert_rewrites("8.6", &cases);
    assert_profile_rewrites("aggressive", "8.6", &cases);
}

/// A reference or a script that an expression's own substitution builds may
/// name any variable (#3272), and so may a computed name in a nested script
/// (#3381).
#[test]
fn a_store_a_name_built_at_run_time_reaches_is_kept() {
    let cases = [
        (r#"puts [expr "\$$n + 1"]"#, "6\n7\n"),
        (r#"set r [expr "\$$n + 1"]; puts $r"#, "6\n7\n"),
        (r#"if "\$$n" {puts y}"#, "y\n7\n"),
        (r#"while "\$$n" {puts y; break}"#, "y\n7\n"),
        (r#"puts [expr "\[incr $n\] + 1"]; puts $i"#, "7\n6\n7\n"),
        (
            "if {[catch {set $n} v]} {puts none} else {puts $v}",
            "5\n7\n",
        ),
        ("puts [if 1 {set $n}]", "5\n7\n"),
        ("puts [expr {[set $n]}]", "5\n7\n"),
        (r#"puts "{[incr $n]}""#, "{6}\n7\n"),
    ]
    .map(|(read, expected)| {
        let source = format!("proc p n {{\nset i 5\n{read}\nset i 7; puts $i\n}}\np i\n");
        (source, expected)
    });
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), *e, "")).collect();
    assert_rewrites("8.4", &cases);
}

/// The index of an array write is read before the write (#3439).
#[test]
fn a_store_only_an_array_index_reads_is_kept() {
    for write in [
        "set arr($i) 1",
        "set arr(${i}) 1",
        "set arr(1,$i) 1; set arr(1) 1",
        "set arr($i) [list 1]",
        "set arr($i) [expr {[llength {a b}] - 1}]",
        "set arr($i) 0; incr arr($i)",
        "foreach arr($i) {0 1} {}",
        "foreach {x y} {5 6} arr($i) {0 1} {}",
        "if {$q} {set arr($i) 1}",
    ] {
        let source = format!(
            "proc p {{{{q 1}}}} {{set i 1; {write}; set i 2; return $i$arr(1)}}\nputs [p]\nputs [p 2]\n"
        );
        let top = format!("set q 1; set i 1; {write}; set i 2; puts $i$arr(1)\n");
        assert_rewrites("8.4", &[(&source, "21\n21\n", ""), (&top, "21\n", "")]);
    }
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set arr(1) 0; set i 1; incr arr($i); set i 2; puts $i$arr(1)}\np\n",
                "21\n",
                "",
            ),
            (
                "proc p {} {set i 1; set {arr($i)} 1; set i 2; puts $i[info exists {arr($i)}]}\np\n",
                "21\n",
                "",
            ),
        ],
    );
}

/// Binding an element whose key is computed makes the array exist (#3439).
#[test]
fn an_element_with_a_computed_key_makes_the_array_exist() {
    for query in ["[array exists a]", "[info exists a(1)]", "[array size a]"] {
        for bind in [
            "foreach a($i) {5 6} {}",
            "foreach a(1) {5 6} {}",
            "foreach \"x a($i)\" {5 6} {}",
            "catch {foo} a($i)",
            "set z [catch {foo} a($i)]",
            "foreach x {5 6} {}; foreach y {1} a($i) {5} {}",
        ] {
            let source = format!("proc p {{}} {{set i 1; {bind}; if {query} {{puts y}}}}\np\n");
            assert_rewrites("8.4", &[(&source, "y\n", "")]);
        }
        for bind in ["incr a($i)", "incr a(1)", "incr a($i) $i"] {
            let source = format!("proc p {{}} {{set i 1; {bind}; if {query} {{puts y}}}}\np\n");
            assert_rewrites("8.5", &[(&source, "y\n", "")]);
        }
    }
}

/// A nested `[expr {…}]` in an `incr` amount, a loop's list or an array index
/// reads its variables (#3446).
#[test]
fn a_nested_expression_in_a_word_kept_as_text_is_read() {
    let mut cases = Vec::new();
    for read in [
        "incr t [expr {$v eq \"abc\"}]",
        "incr t [expr {[string length $v] - 2}]",
        "incr t [string length [expr {$v eq \"abc\"}]]",
        "foreach q [expr {[string length $v] - 2}] {incr t $q}",
        "foreach q [list [expr {$v eq \"abc\"}]] {incr t $q}",
        "foreach p 1 q [expr {$v eq \"abc\"}] {incr t $q}",
        "for {set i 0} {$i < 1} {incr i [expr {[string length $v]}]} {incr t}",
        "set a([expr {$v eq \"abc\"}]) 1; incr t $a(1)",
        "set a(0) 0; set a(1) 0; incr a([expr {$v eq \"abc\"}]); incr t $a(1)",
        "foreach a([expr {$v eq \"abc\"}]) 1 {}; incr t $a(1)",
    ] {
        for first in ["set v abc", "set v $n"] {
            let body = format!("{first}; set t 0; {read}; set v 5; puts $v$t");
            cases.push(format!("proc p {{n}} {{{body}}}\np abc\n"));
            cases.push(format!("set n abc; {body}\n"));
        }
    }
    let cases: Vec<_> = cases.iter().map(|s| (s.as_str(), "51\n", "")).collect();
    assert_rewrites("8.4", &cases);
}

/// The last word of a tail call can end in an escaped blank (#3505).
#[test]
fn a_tail_call_keeps_an_escaped_last_blank() {
    let body = "if {$n == 0} {return $a}\n return [f [expr {$n - 1}] $a\\ ]";
    let source = format!("proc f {{n a}} {{{body}}}\nputs <[f 2 x]>\n");
    assert_rewrites("8.4", &[(&source, "<x  >\n", "")]);
}

/// Each `body` is that of a procedure `p` that prints `expected`.
fn assert_bodies(since: &str, bodies: &[(&str, &str, &str)]) {
    let cases: Vec<(String, String)> = bodies
        .iter()
        .map(|(body, expected, set_up)| {
            let source = format!("{set_up}\nproc p {{}} {{\n{body}\n}}\np\n");
            (source, format!("{expected}\n"))
        })
        .collect();
    let cases: Vec<(&str, &str, &str)> = cases
        .iter()
        .map(|(source, expected)| (source.as_str(), expected.as_str(), ""))
        .collect();
    assert_rewrites(since, &cases);
}

/// A `break` or `continue` a substitution runs ends the pass of the loop, so
/// what the body does after it is not sure to happen (#3371).
#[test]
fn a_jump_in_a_word_leaves_the_loop() {
    let looped = |jump: &str| format!("foreach i {{1 2 3}} {{set n $i; {jump}; set n 9}}; puts $n");
    let jumps = [
        "set r [break]",
        "set r [if 1 {break}]",
        "set r x[list [break]]",
        "set a([break]) 1",
        "incr n [break]",
        "expr {[break] + 1}",
        "if {[break]} {}",
        "if {$i == 1 && [break]} {}",
        "while {[break]} {}",
        "switch [break] {a {}}",
        "foreach j [break] {}",
        "eval break",
        "eval \"break\"",
        "eval {if 1 {break}}",
        "error [break]",
        "exit [break]",
        "uplevel 0 break",
        "return [break]",
        "set r [switch a {a break}]",
    ]
    .map(looped);
    let bodies: Vec<(&str, &str, &str)> =
        jumps.iter().map(|body| (body.as_str(), "1", "")).collect();
    assert_bodies("8.4", &bodies);
    assert_bodies(
        "8.4",
        &[
            (
                "foreach i {1 2 3} {set n $i; set r [continue]; set n 9}; puts $n",
                "3",
                "",
            ),
            (
                "set n 1; while 1 {set n 2; set r [break]; set n 3}; if {$n == 3} {puts three}; puts $n",
                "2",
                "",
            ),
            (
                "for {set i 0} {$i < 3} {set n 5; set q [break]; set n 9} {set n $i; incr i}; puts $n",
                "5",
                "",
            ),
            (
                "foreach x {1 2} {set n 5; for {set i 0} {$i < 2} {break} {set n 6}; set m $n; set n 1}; puts $n$m",
                "16",
                "",
            ),
            (
                "foreach i {1 2 3} {set n $i; set r [catch {break}]; set n 9}; puts $n",
                "9",
                "",
            ),
        ],
    );
}

/// A procedure or method that does `return -code break` leaves its caller's
/// loop too.
#[test]
fn a_call_that_breaks_leaves_the_loop() {
    let body = |call: &str| format!("foreach i {{1 2 3}} {{set n $i; {call}; set n 9}}; puts $n");
    let direct = body("stop");
    let nested = body("switch -- $i {1 stop}");
    let worded = body("set r [stop]");
    let coded = body("stop 3");
    let passed = body("up {return -code break}");
    let stop = "proc stop {} {return -code break}";
    assert_bodies(
        "8.4",
        &[
            (&direct, "1", stop),
            (&nested, "1", stop),
            (&worded, "1", stop),
            (&coded, "1", "proc stop {c} {return -code $c}"),
            (
                &direct,
                "1",
                "proc stop {} {uplevel 1 {return -code break}}",
            ),
            (&passed, "1", "proc up {s} {uplevel 1 $s}"),
            (
                "set n 0; while 1 {incr n; stop $n}; puts after$n",
                "after4",
                "proc stop {n} {if {$n > 3} {return -code break}}",
            ),
            (
                "foreach i {1 2 3} {set n $i; my_next $i; set n 9}; puts $n",
                "2",
                "proc my_next {i} {if {$i == 2} {return -code break}}",
            ),
            (
                "set n none; foreach i {1 2 3} {set n $i; if {$i > 1} {skip}; set n x}; puts $n",
                "3",
                "proc skip {} {return -code continue}",
            ),
        ],
    );
    assert_bodies(
        "8.6",
        &[(
            &direct,
            "1",
            "proc end {} {return -code break}\nproc stop {} {tailcall end}",
        )],
    );
    assert_rewrites(
        "8.6",
        &[(
            "oo::class create C {\n    method stop {} {return -code break}\n    \
             method m {} {foreach i {1 2 3} {set n $i; my stop; set n 9}; return $n}\n}\n\
             puts [[C new] m]\n",
            "1\n",
            "",
        )],
    );
}

/// `eval $script` in an endless loop may be its only way out.
#[test]
fn code_after_an_endless_loop_stays_where_unread_code_may_leave_it() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {b} {set n 0; while 1 {incr n; if {$n > 3} {eval $b}}; puts after$n}\np break\n",
                "after4\n",
                "",
            ),
            (
                "proc p {b} {set n 0; while 1 {incr n; if {$n > 3} $b}; puts after$n}\np break\n",
                "after4\n",
                "",
            ),
            (
                "proc p {} {set n 0; while 1 {incr n; ext $n}; puts after$n}\n\
                 eval [list proc e[string trim xt] {n} {if {$n > 3} {return -code break}}]\np\n",
                "after4\n",
                "",
            ),
        ],
    );
}

/// A renamed or aliased `break`, `continue`, `upvar`, `variable` or `global`
/// does what the command does (#3283).
#[test]
fn a_renamed_jump_or_link_is_the_command_it_runs() {
    let break_loop = "set n 0; foreach x {1 2} {set n 5; br; set n 1}; puts $n";
    assert_bodies(
        "8.4",
        &[
            (break_loop, "5", "rename break br"),
            (break_loop, "5", "rename continue br"),
            (break_loop, "5", "interp alias {} br {} break"),
            (
                "set n 0; foreach x {1 2} {set n $x; break; set n 9}; puts $n",
                "2",
                "rename break br\nrename continue break",
            ),
            (
                "set n 0; foreach x {1 2} {set n 5; break; incr n}; puts $n",
                "6",
                "rename break {}\nproc break {} {}",
            ),
            ("eval upvar 0 z w; set z 1; set w 2; puts $z", "2", ""),
            ("uplevel 0 upvar 0 z w; set z 1; set w 2; puts $z", "2", ""),
            (
                "uv 0 z w; set z 1; set w 2; puts $z",
                "2",
                "rename upvar uv",
            ),
            (
                "uv z w; set z 1; set w 2; puts $z",
                "2",
                "interp alias {} uv {} upvar 0",
            ),
            (
                "gl g; set g 1; q; puts $g",
                "5",
                "rename global gl\nproc q {} {set ::g 5}",
            ),
        ],
    );
    assert_rewrites(
        "8.4",
        &[(
            "rename variable va\nnamespace eval N {\n    va g 3\n    \
             proc p {} {va g; set g 1; q; puts $g}\n    proc q {} {set ::N::g 5}\n}\nN::p\n",
            "5\n",
            "",
        )],
    );
}

/// A link made in a script a substitution runs is a link of the frame (#3346).
#[test]
fn a_link_in_a_word_links_the_frame() {
    let global = |word: &str| {
        format!("set g 1\nproc p {{}} {{set r {word}; set g 7; return}}\np\nputs $g\n")
    };
    let globals = [
        "[if 1 {global g}]",
        "[eval {global g}]",
        "[eval global g]",
        "[global g]",
        "[catch {global g}]",
        "[switch a {a {global g}}]",
        "[if {[global g] eq {}} {}]",
    ];
    for word in globals {
        assert_rewrites("8.4", &[(&global(word), "7\n", "")]);
    }
    assert_bodies(
        "8.4",
        &[
            (
                "set m 1; set r [if 1 {upvar 0 m k}]; set k 8; puts $m",
                "8",
                "",
            ),
            ("set m 1; set r [upvar 0 m k]; set k 8; puts $m", "8", ""),
            (
                "set z 1; q; puts $z",
                "2",
                "proc q {} {set r [if 1 {upvar 1 z w}]; set w 2}",
            ),
        ],
    );
    assert_rewrites(
        "8.4",
        &[(
            "namespace eval N {\n    variable g 3\n    \
             proc p {} {set r [if 1 {variable g}]; set g 1; q; puts $g}\n    \
             proc q {} {set ::N::g 5}\n}\nN::p\n",
            "5\n",
            "",
        )],
    );
}

/// A script run in another frame ends the pass too, and so does one a
/// procedure is given to run (#3371).
#[test]
fn a_jump_in_a_script_run_elsewhere_leaves_the_loop() {
    let looped = |jump: &str| format!("foreach i {{1 2 3}} {{set n $i; {jump}; set n 9}}; puts $n");
    let cases = [
        ("uplevel 1 {break}", ""),
        ("uplevel #0 break", ""),
        ("set s break; uplevel 1 $s", ""),
        ("namespace eval :: break", ""),
        ("namespace eval N {if 1 {break}}", ""),
        (
            "namespace eval N {stop}",
            "namespace eval N {proc stop {} {return -code break}}",
        ),
        (
            "namespace inscope N stop",
            "namespace eval N {proc stop {} {return -code break}}",
        ),
        (
            "namespace eval N {namespace eval M stop}",
            "namespace eval N::M {proc stop {} {return -code break}}",
        ),
        (
            "leave",
            "namespace eval N {proc stop {} {return -code break}}\n\
             proc leave {} {namespace eval N {return -code break}}",
        ),
        ("wrap {return -code break}", "proc wrap {s} {eval $s}"),
        ("wrap return -code break", "proc wrap {args} {eval $args}"),
        (
            "stop",
            "proc stop {} {namespace eval :: {return -code break}}",
        ),
        (
            "stop",
            "rename eval ev\nproc stop {} {ev {return -code break}}",
        ),
    ]
    .map(|(jump, set_up)| (looped(jump), set_up));
    let bodies: Vec<(&str, &str, &str)> = cases
        .iter()
        .map(|(body, set_up)| (body.as_str(), "1", *set_up))
        .collect();
    assert_bodies("8.4", &bodies);
    let cases = [
        ("apply {{} {return -code break}}", ""),
        ("set f {{} {return -code break}}; apply $f", ""),
        (
            "oops",
            "interp alias {} oops {} apply {{} {return -code break}}",
        ),
        (
            "outer",
            "proc inner {} {return -level 2 -code break}\nproc outer {} {inner; error no}",
        ),
    ]
    .map(|(jump, set_up)| (looped(jump), set_up));
    let bodies: Vec<(&str, &str, &str)> = cases
        .iter()
        .map(|(body, set_up)| (body.as_str(), "1", *set_up))
        .collect();
    assert_bodies("8.5", &bodies);
    let set_up = "namespace eval N {proc stop {} {return -code break}}\n\
                  namespace eval N {proc go {} {return -code continue}}\n\
                  namespace eval N {proc run {s} {uplevel 1 $s}}\n\
                  proc lam {} {tailcall apply {{} {return -code break}}}\n\
                  proc lam2 {} {tailcall apply {{} {tailcall stop} N}}";
    let cases = [
        ("apply {{} {tailcall stop} N}", "1"),
        ("apply {{} {tailcall N::go}}", "3"),
        ("apply {{} {if 1 {tailcall go}} N}", "3"),
        ("set z [apply {{} {tailcall stop} N}]", "1"),
        ("apply {{} {tailcall break}}", "1"),
        ("apply {{} {tailcall eval {break}}}", "1"),
        ("apply {{} {tailcall apply {{} {return -code break}}}}", "1"),
        ("apply {{} {tailcall run {return -code break}} N}", "1"),
        ("lam", "1"),
        ("lam2", "1"),
    ]
    .map(|(jump, printed)| (looped(jump), printed));
    let bodies: Vec<(&str, &str, &str)> = cases
        .iter()
        .map(|(body, printed)| (body.as_str(), *printed, set_up))
        .collect();
    assert_bodies("8.6", &bodies);
    assert_bodies(
        "8.4",
        &[(
            "set n 0; while 1 {incr n; if {$n > 3} {uplevel 1 break}}; puts after$n",
            "after4",
            "",
        )],
    );
}

/// `error` or `exit` in a namespace with a procedure of that name is a call
/// that returns (#3283).
#[test]
fn a_shadowed_error_or_exit_returns() {
    for name in ["error", "exit"] {
        let source = format!(
            "namespace eval A {{proc {name} {{args}} {{puts e}}}}\n\
             proc A::q {{}} {{set g 0; {name} 5; set g 1; puts $g}}\nA::q\n"
        );
        assert_rewrites("8.4", &[(&source, "e\n1\n", "")]);
    }
    assert_bodies(
        "8.4",
        &[(
            "exit 5; puts still",
            "e\nstill",
            "rename exit ex\nproc exit {args} {if {$args == 5} {puts e}}",
        )],
    );
}

/// A script under a renamed or aliased `if`, `catch` or `eval` links what it
/// says (#3283, #3346).
#[test]
fn a_link_in_a_renamed_command_links_the_frame() {
    for (set_up, call) in [
        ("", "eval \"global g\""),
        ("", "eval \"global\" g"),
        ("", "catch \"set q 1; global g\""),
        ("", "uplevel 0 \"global g\""),
        ("rename if fi", "fi 1 {global g}"),
        ("rename catch ct", "ct {global g}"),
        ("interp alias {} imp {} eval", "imp {global g}"),
        ("interp alias {} lk {} if 1", "lk {global g}"),
    ] {
        let source =
            format!("{set_up}\nset g 1\nproc q {{}} {{{call}; set g 7; return}}\nq\nputs $g\n");
        assert_rewrites("8.4", &[(&source, "7\n", "")]);
    }
}

/// An edit in a script given to `uplevel 1 $body` is made in that script, and
/// one caller's facts do not change the script a helper runs for all (#3411).
#[test]
fn a_script_run_in_the_callers_frame_is_edited_in_place() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc w {s} {uplevel 1 $s}\n\
                 proc q {} {set n 0; w {set n 4; set n 7}; puts $n}\nq\n",
                "7\n",
                "proc w {s} {uplevel 1 $s}",
            ),
            (
                "proc w {s} {uplevel 1 $s}\n\
                 proc q {} {set n 0; w {set n 4 ; \\\n   set n 7}; puts $n}\nq\n",
                "7\n",
                "proc w {s} {uplevel 1 $s}",
            ),
            (
                "proc w {} {uplevel 1 {puts $n}}\nproc q {} {set n 4; w}\n\
                 proc r {} {set n 9; list [w]}\nq; r\n",
                "4\n9\n",
                "uplevel 1 {puts $n}",
            ),
            (
                "proc w {} {uplevel 1 {set n 4}}\nproc q {} {w; return}\n\
                 proc r {} {list [w]; puts $n}\nq; r\n",
                "4\n",
                "uplevel 1 {set n 4}",
            ),
        ],
    );
}

/// A command in a spliced script that ends the script ends no more (#3283).
#[test]
fn a_script_a_procedure_ends_is_not_spliced() {
    assert_bodies(
        "8.4",
        &[
            (
                "w; puts $n",
                "4",
                "rename return rt\nproc w {} {uplevel 1 {set n 4; rt; set n 7}}",
            ),
            (
                "w; puts $n",
                "4",
                "proc done {} {return -code return}\nproc w {} {uplevel 1 {set n 4; done; set n 7}}",
            ),
        ],
    );
}

/// A store before a jump that computed code, a callback, a trace or a
/// forwarded method makes is kept (#3415).
#[test]
fn a_store_before_a_jump_that_takes_running_code_to_see_is_kept() {
    let mut cases = Vec::new();
    for (setup, jump) in [
        ("proc stop {c} {eval \"return -code $c\"}", "stop break"),
        ("proc stop {} {set r return; $r -code break}", "stop"),
        ("proc stop args {eval return $args}", "stop -code break"),
        ("proc stop {c} {uplevel 1 return -code $c}", "stop break"),
        ("proc wrap {c} {$c -code break}", "wrap return"),
        (
            "proc wrap {s} {return [uplevel 1 $s]}",
            "wrap [list return -code break]",
        ),
        (
            "proc wrap {n args} {uplevel 1 $args}",
            "set b break; wrap 1 return -code $b",
        ),
        (
            "proc cmp {a b} {return -code break}",
            "lsort -command cmp {b a}",
        ),
        (
            "proc h {} {}; proc t args {return -code break}; trace add execution h enter t",
            "h",
        ),
        ("", "set b break; $b"),
        ("proc stop {} {return -code break}", "set s stop; $s"),
    ] {
        let body = format!("set n 0; foreach i {{1 2 3}} {{set n $i; {jump}; set n 9}}; puts $n");
        cases.push(format!("{setup}\nproc q {{}} {{{body}}}\nq\n"));
    }
    let cases: Vec<_> = cases.iter().map(|s| (s.as_str(), "1\n", "")).collect();
    assert_rewrites("8.4", &cases);
    let forwarded = "oo::class create C {forward f break\n\
                     method m {} {foreach i {1 2 3} {set v $i; my f; set v 9}; return $v}}\n\
                     puts [[C new] m]\n";
    assert_rewrites("8.6", &[(forwarded, "1\n", "")]);
}

/// The code after a call of a procedure named `return` is kept (#3415).
#[test]
fn the_code_after_a_procedure_named_return_is_kept() {
    assert_rewrites(
        "8.4",
        &[
            (
                "namespace eval A {proc return {args} {}}\n\
                 proc A::q {} {set g 0; return 5; set g 1; puts $g}\nA::q\n",
                "1\n",
                "",
            ),
            (
                "proc q {} {set g 0; return 5; set g 1; puts $g}\n\
                 rename return rr\nproc return args {}\nq\n",
                "1\n",
                "",
            ),
        ],
    );
}

/// A write trace that a helper puts on its caller's variable is seen (#3416).
#[test]
fn a_read_after_a_helper_traced_the_variable_is_kept() {
    let mut cases = Vec::new();
    for helper in [
        "proc tw {n} {upvar 1 $n v; trace add variable v write t}",
        "proc tw {n} {upvar $n v; trace add variable v {read write} t}",
        "proc tw {n} {uplevel 1 [list trace add variable $n write t]}",
        "proc tx {n} {upvar 1 $n w; trace add variable w write t}; proc tw {n} {upvar 1 $n v; tx v}",
    ] {
        for body in [
            "tw n; set n 1; puts $n",
            "set n 0; tw n; set n 1; set m $n; puts $m",
        ] {
            cases.push(format!(
                "proc t {{n1 n2 op}} {{upvar 1 $n1 v; set v 42}}\n{helper}\nproc p {{}} {{{body}}}\np\n"
            ));
        }
    }
    let cases: Vec<_> = cases.iter().map(|s| (s.as_str(), "42\n", "")).collect();
    assert_rewrites("8.4", &cases);
}

/// A substitution in the script of a handler or a `finally` runs after the
/// body, so a store that the body reads stays (#3523). One in a word of a
/// command that raises has run. And an element with a
/// computed key as a handler variable or an `upvar` target reads the key and
/// makes the array (#3524).
#[test]
fn a_try_clause_and_an_element_target_keep_what_they_read() {
    assert_rewrites(
        "8.6",
        &[
            (
                "proc p {} {set z 0; try {append z q} finally {puts [set z 9]}}\nputs <[p]>\n",
                "9\n<0q>\n",
                "",
            ),
            (
                "proc p {} {set z 0; try {set y $z} on ok {} {puts [set z 9]}; return $y}\nputs [p]\n",
                "9\n0\n",
                "",
            ),
            (
                "proc p {} {set z 0; try {lappend z q} finally {set m [lassign {7 8} z]}}\nputs [p]\n",
                "0 q\n",
                "",
            ),
            (
                "proc p {} {set z 4; catch {error [set z 9]}; puts $z}\np\n",
                "9\n",
                "",
            ),
            (
                "proc p {} {set z 4; foreach q {1 2} {if {[catch {error [set z $q]}]} continue}; puts $z}\np\n",
                "2\n",
                "",
            ),
            (
                "proc p {} {set z 4; try {if 1 {error [set z 9]}} on error {} {puts $z}}\np\n",
                "9\n",
                "",
            ),
            (
                "proc p {} {set i 1; try {error x} on error a($i) {}; set i 2; return $i}\nputs [p]\n",
                "2\n",
                "",
            ),
            (
                "proc p {i} {upvar 0 a($i) z; set z 1; if {[array exists a]} {puts yes} else {puts no}}\np 1\n",
                "yes\n",
                "",
            ),
        ],
    );
}

/// A nested loop, handler or dictionary command writes the variables it binds
/// itself, and may leave them alone (#3343).
#[test]
fn a_variable_a_nested_command_binds_is_written() {
    let program = |body: &str| format!("proc p {{}} {{{body}}}\np\n");
    let run = |since: &str, cases: &[(&str, &str)]| {
        let sources: Vec<String> = cases.iter().map(|(body, _)| program(body)).collect();
        let cases: Vec<(&str, &str, &str)> = sources
            .iter()
            .zip(cases)
            .map(|(source, (_, expected))| (source.as_str(), *expected, ""))
            .collect();
        assert_rewrites(since, &cases);
    };
    run(
        "8.4",
        &[
            ("set n 41; puts [foreach n {1 2} {}]; puts $n", "\n2\n"),
            ("set n 41; set r [foreach n {} {}]; puts $n", "41\n"),
            (
                "set n 41; set r x[foreach {m n} {1 2} {}]; puts $n$m",
                "21\n",
            ),
            (
                "set v n; set n 41; set r [foreach $v {1 2} {}]; puts $n",
                "2\n",
            ),
            (
                "set n 41; set r [foreach n {1 2} {break}]; incr n 2; puts $n",
                "3\n",
            ),
            (
                "set i 1; set r [foreach a($i) {1 2} {}]; if {[array exists a]} {puts y}",
                "y\n",
            ),
            (
                "set r [foreach a(1) {1 2} {}]; if {[info exists a(1)]} {puts y}",
                "y\n",
            ),
            (
                "set n 41; if {[string length [foreach n {1 2} {}]]} {puts x}; puts $n",
                "2\n",
            ),
        ],
    );
    run(
        "8.5",
        &[
            ("set k z; puts [dict for {k v} {a 1} {}]; puts $k", "\na\n"),
            (
                "set n 41; set d {n 5}; puts [dict with d {string length x}]; puts $n",
                "1\n5\n",
            ),
            (
                "set n 41; set d {x 5}; set r [dict update d x n {}]; puts $n",
                "5\n",
            ),
            (
                "set d {}; set r [dict update d x n {}]; if {[info exists n]} {puts y} else {puts n}",
                "n\n",
            ),
        ],
    );
    run(
        "8.6",
        &[
            ("set v 0; set r [lmap v {1 2} {list $v}]; puts $v", "2\n"),
            ("set v 0; set r [lmap v {} {list $v}]; puts $v", "0\n"),
            (
                "set r [lmap v {1 2} {list $v}]; if {[info exists v]} {puts y}",
                "y\n",
            ),
            (
                "set v 0; set r [dict map {k v} {a 1} {set v}]; puts $k$v",
                "a1\n",
            ),
            (
                "set m 41; puts [try {error boo} on error {m} {string length q}]; puts $m",
                "1\nboo\n",
            ),
            (
                "set m 41; set r [try {list} on error {m} {}]; puts $m",
                "41\n",
            ),
            (
                "set o 41; set r [try {throw {A B} x} trap A {m o} {}]; puts $m[dict get $o -code]",
                "x1\n",
            ),
        ],
    );
}

/// A braced word that names a variable is the name as it stands: `{$i}` in a
/// `catch`, a handler or a `dict` command is not `i` (#3565).
#[test]
fn a_braced_dollar_name_is_not_the_variable_after_the_dollar() {
    let body = |command: &str| format!("proc p {{}} {{set i 1; {command}; puts $i}}\np\n");
    let since_84 = [
        "catch {error x} {$i}",
        "catch {error x} {${i}}",
        "catch {error x} {$i(1)}",
    ]
    .map(body);
    let since_86 = [
        "catch {error x} m {${i}}",
        "try {error x} on error {m $i} {}",
        "try {error x} on error {m ${i}} {}",
        "try {error x} trap {} {${i}} {}",
        "dict set {$i} a 5",
    ]
    .map(body);
    let printing_1 = |sources: &[String], since| {
        let cases: Vec<_> = sources.iter().map(|s| (s.as_str(), "1\n", "")).collect();
        assert_rewrites(since, &cases);
    };
    printing_1(&since_84, "8.4");
    printing_1(&since_86, "8.6");
}

/// Any `my`, `next` or filter call may change an instance variable (#3605).
#[test]
fn a_test_of_an_instance_variable_is_not_decided_by_the_last_store() {
    let count = "set n 0; while {$n < 3} {my inc}; puts $n";
    let inc = "method inc {} {incr n}";
    let run = "[C new] r";
    let scripts: Vec<String> = [
        format!("oo::class create C {{variable n; method r {{}} {{{count}}}; {inc}}}\n{run}"),
        format!("oo::class create C {{method r {{}} {{{count}}}; {inc}}}\noo::define C variable n\n{run}"),
        format!(
            "oo::class create C {{method r {{}} {{my variable n; {count}}}\n\
             method inc {{}} {{my variable n; incr n}}}}\n{run}"
        ),
        format!(
            "oo::class create A {{variable n; {inc}}}\n\
             oo::class create C {{superclass A; variable n; method r {{}} {{{count}}}}}\n{run}"
        ),
        format!(
            "oo::class create M {{variable n; {inc}}}\n\
             oo::class create C {{variable n; method r {{}} {{{count}}}}}\n\
             oo::define C mixin M\n{run}"
        ),
        format!("oo::class create C {{variable n; constructor {{}} {{{count}}}; {inc}}}\nC new"),
        format!("oo::class create C {{variable n; destructor {{{count}}}; {inc}}}\n[C new] destroy"),
        format!(
            "oo::class create C {{variable n; forward bump my inc; {inc}\n\
             method r {{}} {{set n 0; while {{$n < 3}} {{my bump}}; puts $n}}}}\n{run}"
        ),
        format!(
            "oo::class create C {{variable n; filter f; method x {{}} {{}}\n\
             method f args {{incr n; next {{*}}$args}}\n\
             method r {{}} {{set n 0; while {{$n < 3}} {{my x}}; puts $n}}}}\n{run}"
        ),
        format!(
            "oo::class create C {{method inc {{}} {{my variable n; incr n}}}}\nset o [C new]\n\
             oo::objdefine $o {{variable n; method r {{}} {{{count}}}}}\n$o r"
        ),
    ]
    .into_iter()
    .chain(["next", "nextto A"].map(|call| {
        format!(
            "oo::class create A {{variable n; method r {{}} {{incr n}}}}\n\
             oo::class create C {{superclass A; variable n\n\
             method r {{}} {{set n 0; while {{$n < 3}} {{{call}}}; puts $n}}}}\n{run}"
        )
    }))
    .collect();
    let mut cases: Vec<(&str, &str, &str)> =
        scripts.iter().map(|s| (s.as_str(), "3\n", "")).collect();
    cases.push((
        "oo::class create C {variable d; method step {} {set d b}\n\
         method r {} {set d a; my step; switch $d {a {puts a} b {puts b}}; puts [expr {$d eq {b}}]}}\n\
         [C new] r",
        "b\n1\n",
        "",
    ));
    assert_rewrites("8.6", &cases);
}

/// The same variable raises no "never runs" report, and a local one still does
/// (#3605).
#[test]
fn only_a_local_variable_makes_a_method_branch_unreachable() {
    let reports = |declaration: &str| {
        let source = format!(
            "oo::class create C {{\n{declaration}\nmethod step {{}} {{set d 1}}\n\
             method r {{}} {{\nset d 0\nmy step\nif {{$d}} {{puts done}}\n\
             while {{$d}} {{my step}}\n}}\n}}\n"
        );
        let output = tcl()
            .args(["diag", "--source", &source, "--dialect", "tcl9.0"])
            .output()
            .expect("run tcl diag");
        let listing = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(!listing.is_empty(), "no output");
        ["I230", "W240"].map(|code| listing.contains(code))
    };
    assert_eq!(reports("variable d"), [false, false]);
    assert_eq!(reports("variable other"), [true, true]);
}

/// A parenthesised number is a compiled `expr`'s result as it was written
/// from 8.5 (#3626), and the base of `** 1` is that operand (#3323).
#[test]
fn a_grouped_number_keeps_its_spelling() {
    assert_rewrites(
        "8.5",
        &[
            ("proc p {} {expr {(1.50)}}\nputs [p]\n", "1.50\n", ""),
            (
                "proc p {} {set x [expr {(0x10)}]; return $x-$x}\nputs [p]\n",
                "0x10-0x10\n",
                "",
            ),
            (
                "proc p a {return [expr {$a ? (0x10) : (7)}]}\nputs [p 1][p 0]\n",
                "0x107\n",
                "",
            ),
            (
                "proc p {} {set x [expr {(1.50)}]; string length $x}\nputs [p]\n",
                "4\n",
                "",
            ),
            (
                "proc p {} {set x [expr {1 ? 0x10 ** 1 : 1 + 1}]; string length $x}\nputs [p]\n",
                "4\n",
                "",
            ),
            ("set x [expr {(1.50)}]\nputs $x\n", "1.5\n", ""),
        ],
    );
    // A rewrite of another part of the choice keeps the parentheses (#3666):
    // without them `a` is an invalid bareword and `5.` is `5.0`.
    assert_rewrites(
        "8.5",
        &[
            (
                "proc p {x} {set b 5; set c [expr {$x > $b ? 1 : (\"a\")}]; return $c$x}\nputs [p 1]\n",
                "a1\n",
                "",
            ),
            (
                "proc p {x} {return [expr {$x ? (5.) : $x == \"y\"}]}\nputs [p 1]\n",
                "5.\n",
                "",
            ),
            // `08`, `1_0` and `0d9` are numbers from 9.0 only.
            (
                "proc p {x} {set b 5; set c [expr {$x > $b ? 1 : (\"08\")}]; return $c$x}\nputs [p 1]\n",
                "081\n",
                "",
            ),
            (
                "proc p {x} {set b 5; set c [expr {$x > $b ? ({1_0}) : ((\"0d9\"))}]; return $c$x}\nputs [p 1][p 6]\n",
                "0d911_06\n",
                "",
            ),
            // An inner choice of constants has no result converted.
            (
                "proc p {x} {set b 5; set c [expr {$x eq $b ? ($b ? 5. : 1) : (1.50)}]; return $c}\nputs [p 5]\nputs [p 1]\n",
                "5.0\n1.5\n",
                "",
            ),
        ],
    );
}

/// A body that Tcl compiles stays in its statement where its `expr` would
/// print another spelling as a line of the program (#3639).
#[test]
fn a_compiled_spelling_stays_in_its_statement() {
    assert_rewrites(
        "8.5",
        &[
            ("if 1 {puts [expr {(1.50)}]}\n", "1.50\n", ""),
            (
                "if 0 {} else {set x [expr {(0x10)}]; puts $x}\n",
                "0x10\n",
                "",
            ),
            (
                "switch a {a {puts [string length [expr {(1.50)}]]}}\n",
                "4\n",
                "",
            ),
            ("if 1 {if 1 {puts a[expr {(1.50)}]}}\n", "a1.50\n", ""),
            ("if 1 {puts [expr {1.50}]}\n", "1.5\n", ""),
        ],
    );
}

/// A program's own `list` may return any script, so what `eval [list …]` and
/// `{*}[list …]` run is not in their words.
#[test]
fn a_script_an_own_list_builds_is_not_read_from_its_words() {
    const OWN: &str = "proc list args {return {set b 5}}";
    let in_n = |binds: &str, body: &str| {
        format!(
            "namespace eval n {{{binds}; proc p {{}} {{set b 2; {body}; return $b}}}}\nputs [n::p]\n"
        )
    };
    let sources = [
        in_n(OWN, "{*}[list set z 1]"),
        in_n(OWN, "eval [list set z 1]"),
        in_n(OWN, "catch {{*}[list set z 1]}"),
        in_n(OWN, "if {[info exists b]} {{*}[list set z 1]}"),
        in_n(OWN, "foreach x {1 2} {{*}[list set z 1]}"),
        in_n(
            "proc mk args {return {set b 5}}; rename mk list",
            "{*}[list set z 1]",
        ),
        in_n(
            "proc mk args {return {set b 5}}; interp alias {} ::n::list {} ::n::mk",
            "eval [list set z 1]",
        ),
        in_n(
            &format!(
                "namespace eval ::m {{{OWN}; namespace export list}}; namespace import ::m::list"
            ),
            "{*}[list set z 1]",
        ),
        format!("{OWN}\nproc p {{}} {{set b 2; {{*}}[list set z 1]; return $b}}\nputs [p]\n"),
    ];
    let cases: Vec<_> = sources.iter().map(|s| (s.as_str(), "5\n", "")).collect();
    assert_rewrites("8.5", &cases);

    let builtin = [
        in_n(
            "namespace eval ::o {proc list args {}}",
            "{*}[list set z 1]",
        ),
        in_n(
            "namespace eval ::o {proc list args {}}",
            "eval [list set z 1]",
        ),
    ];
    let cases: Vec<_> = builtin
        .iter()
        .map(|s| (s.as_str(), "2\n", "return 2"))
        .collect();
    assert_rewrites("8.5", &cases);
}
