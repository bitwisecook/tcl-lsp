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
        ("proc wrap {c} {$c -code break}", "wrap return"),
        (
            "proc wrap {s} {return [uplevel 1 $s]}",
            "wrap [list return -code break]",
        ),
        (
            "proc wrap {n args} {uplevel 1 $args}",
            "set b break; wrap 1 return -code $b",
        ),
        ("proc cmp {a b} {return -code break}", "lsort -command cmp {b a}"),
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
        for body in ["tw n; set n 1; puts $n", "set n 0; tw n; set n 1; set m $n; puts $m"] {
            cases.push(format!(
                "proc t {{n1 n2 op}} {{upvar 1 $n1 v; set v 42}}\n{helper}\nproc p {{}} {{{body}}}\np\n"
            ));
        }
    }
    let cases: Vec<_> = cases.iter().map(|s| (s.as_str(), "42\n", "")).collect();
    assert_rewrites("8.4", &cases);
}
