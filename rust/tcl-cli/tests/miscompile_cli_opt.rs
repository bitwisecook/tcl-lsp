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

/// NaN is a number that no arithmetic or boolean test takes.
#[test]
fn an_operand_that_is_nan_keeps_its_error() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {} {set x NaN; if {$x * 1 || 1} {puts y}}\nputs [catch f]\n",
                "1\n",
                "",
            ),
            (
                "puts [catch {if {\"NaN\" || 2} {puts y}}]\n",
                "1\n",
                "\"NaN\" || 2",
            ),
        ],
    );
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
