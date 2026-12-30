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
