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

use common::{run_tcl, run_tclsh_file, tclshs_from};
use std::path::Path;

/// Under every release from `since`, `source` prints `expected` and its
/// rewrite does all that `source` does. The rewrite holds `rewritten` (empty
/// where nothing need fire).
fn assert_rewrites(since: &str, cases: &[(&str, &str, &str)]) {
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
                "full",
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
