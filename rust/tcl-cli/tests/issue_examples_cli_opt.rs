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

//! The programs of the issues on what a command inside `[…]` does to the frame
//! around it (#3343, #3344, #3345, #3346, #3347, #3371, #3670, #3672), as filed: `tcl opt` changes
//! no output on the oldest or the newest `tclsh`.

mod common;
#[path = "common/reports.rs"]
#[expect(dead_code, reason = "these programs need only part of it")]
mod reports;
#[path = "common/rewrite.rs"]
#[expect(dead_code, reason = "these programs need only part of it")]
mod rewrite;

use common::tclshs_from;
use rewrite::rewrite_behaves_alike;

fn assert_alike(programs: &[&str]) {
    assert_alike_from("8.4", programs);
}

fn assert_alike_from(oldest: &str, programs: &[&str]) {
    let mut found = tclshs_from(oldest);
    if found.len() > 2 {
        found.drain(1..found.len() - 1);
    }
    for (series, tclsh) in found {
        for program in programs {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
}

/// The variables a nested `foreach`, `try` or `dict with` binds itself are written.
#[test]
fn names_a_nested_command_binds_itself_are_written_3343() {
    assert_alike(&[
        r"proc p {} {
    set n 41
    puts [foreach n {1 2} {}]
    puts $n
}
p
",
        r"proc p {} {
    set k z
    puts [dict for {k v} {a 1} {}]
    puts $k
}
p
",
        r"proc p {} {
    set m 41
    puts [try {error boo} on error {m} {string length q}]
    puts $m
}
p
",
        r"proc p {d} {
    set n 41
    puts [dict with d {string length x}]
    puts $n
}
p {n 5}
",
        r"proc p {} {
    set n 41
    puts [lmap n {1 2} {}]
    puts $n
}
p
",
        r"proc p {} {
    set i 0
    set z [lmap a($i) {1 2} {set i}]
    puts $z[array exists a]
}
p
",
    ]);
}

/// The text of an unbraced expression may write.
#[test]
fn an_unbraced_expression_may_write_3345() {
    assert_alike(&[
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    puts [while $c {}]
    puts $n
}
p
",
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    puts [expr $c]
    puts $n
}
p
",
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    if $c {}
    puts $n
}
p
",
    ]);
}

/// `global` and `upvar` in the body of a nested command link the variable.
#[test]
fn a_link_in_a_nested_body_is_a_link_of_the_frame_3346() {
    assert_alike(&[
        r"set g 1
proc p {} {
    puts [if 1 {global g}]
    set g 7
    return
}
p
puts $g
",
        r"proc p {} {
    set m 1
    puts [if 1 {upvar 0 m k}]
    set k 8
    puts $m
}
p
",
        r"set g 0
proc p {} {puts [if 1 {global g; set g 5}]}
puts [catch {p} m]; puts $g
",
        r"set g 0
proc p {} {puts [catch {global g; set g 5}]}
puts [catch {p} m]; puts $g
",
    ]);
}

/// A nested command writes through a procedure or another frame.
#[test]
fn a_nested_command_writes_through_procedures_and_frames_3347() {
    assert_alike(&[
        r"proc setn {} {set ::n 5}
set n 41
puts [eval {setn}]
puts $n
",
        r"set n 41
puts [namespace eval :: {set n 5}]
puts $n
",
        r"set n 41
puts [uplevel #0 {set n 5}]
puts $n
",
        r"proc p {} {
    set n 41
    puts [apply {{} {upvar 1 n x; incr x}}]
    puts $n
}
p
",
        r"proc p {} {
    set n 41
    puts [uplevel #1 {incr n}]
    puts $n
}
p
",
        r"proc cmp {a b} {upvar 1 n n; incr n; string compare $a $b}
proc p {} {
    set n 0
    puts [lsort -command cmp {b a}]
    puts $n
}
p
",
        r"set n 41
set r [namespace inscope :: {set n 5}]
puts $n
",
        r"set n 41
set r [coroutine co eval {set n 5}]
puts $n
",
        r"set n 41
set r [regsub -command b abc {apply {x {incr ::n}}}]
puts $n
",
        r"proc p {} {set n 41; set r [uplevel #1 {set n 5}]; puts $n}
p
",
    ]);
}

/// `[break]` and a procedure that jumps leave the pass of the loop.
#[test]
fn a_nested_jump_leaves_the_pass_3371() {
    assert_alike(&[
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [break]; set n 9}
    puts $n
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; my_next $i; set n 9}
    puts $n
}
proc my_next {i} {if {$i == 2} {return -code break}}
p
",
        r"proc skip {} {return -code continue}
proc p {} {
    set last none
    foreach i {1 2 3} {set last $i; if {$i>1} {skip}; set last x}
    puts $last
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [if 1 {break}]; set n 9}
    puts $n
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [continue]; set n 9}
    puts $n
}
p
",
    ]);
}

/// The same through a callback, a coroutine and a script given in several
/// words (#3347).
#[test]
fn a_nested_callback_or_joined_script_writes_a_global_3347() {
    let programs: Vec<String> = [
        "coroutine co apply {{} {set ::n 5}}",
        "coroutine co if 1 {set n 5}",
        "lsort -command {apply {{a b} {incr ::n; string compare $a $b}}} {b a}",
        "namespace eval :: set n 5",
        "namespace inscope :: set n 5",
        "interp eval {} set n 5",
    ]
    .iter()
    .flat_map(|command| {
        [
            format!("set n 41\nif {{[catch {{{command}}}]}} {{}}\nputs $n\n"),
            format!("proc p {{}} {{set n 41; set r [{command}]; puts $n}}\nset n 3\np\nputs $n\n"),
        ]
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A script that an expanded word, a computed option or a template that is
/// not known brings into the frame.
#[test]
fn a_script_in_an_expanded_or_computed_word_writes_the_frame_3344() {
    assert_alike(&[
        r"proc p {} {
    set n 41
    set r [if {*}{1 {incr n}}]
    puts $n
}
p
",
        r"proc p {o} {
    set n 41
    set r [subst $o {[incr n]}]
    puts $n
}
p -nobackslashes
",
        r"interp alias {} sb {} subst {[incr n]}
proc p {} {
    set n 41
    puts [sb]
    puts $n
}
p
",
        r"proc p {} {
    set n 41
    catch {puts [subst {a[incr n]b[}]}
    puts $n
}
p
",
        r"set n 41
set r [switch [set o -exact] a a {incr n}]
puts $n
",
        r"set o -glob
set n 41
set r [switch $o -- abc {a* {incr n} default {}}]
puts $n
",
        r"proc p {s} {set n 41; puts [subst $s]; if {$n == 41} {puts same} else {puts diff}}
p {[incr n]}
",
        r"proc p {} {
    set n 41
    set r [foreach {*}{i 1 {incr n}}]
    puts $n
}
p
",
        r#"proc p {s} {set n 41; if {[subst $s] ne ""} {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
"#,
        r"proc p {s} {set n 41; while {[subst $s] < 0} {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; foreach i [subst $s] {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; switch [subst $s] {42 {puts x}}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; puts [subst -novariables $s]; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; switch [subst $s] {default {}}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
    ]);
}

/// `in` and `ni` stand on one level with `==` and `eq` (#3654).
#[test]
fn list_membership_keeps_its_precedence_3654() {
    let programs: Vec<String> = [
        "$a in $a >= 3",
        "$a ni $a < 3",
        "1 in 1 eq $a",
        "$a == 0 in 1",
        "\"\" == 010 == \"a\" in $a",
        "$a in 1 << 0",
    ]
    .iter()
    .flat_map(|condition| {
        [
            format!("proc p {{a}} {{if {{{condition}}} {{return y}}; return n}}"),
            format!("proc p {{a}} {{return [expr {{{condition}}}]}}"),
        ]
    })
    .map(|procedure| format!("{procedure}\nputs [catch {{p 0}} m]:$m\nputs [catch {{p 1}} m]:$m\n"))
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}

/// `~` raises for a number that is no integer (#3655).
#[test]
fn a_double_complement_keeps_its_error_3655() {
    assert_alike(&[
        "proc p {} {set a 1.5; return [expr {+$a == ~(~$a)}]}\nputs [catch p]\n",
        "proc p {} {set a 5; return [expr {+$a == ~(~$a)}]}\nputs [catch p m]:$m\n",
        "proc p {a} {return [expr {~~$a}]}\nputs [catch {p 2.0}][catch {p 2} m]:$m\n",
    ]);
}

/// From 8.5, a grouped constant that is a result of a choice keeps its
/// spelling when the other result is computed (#3666).
#[test]
fn a_grouped_result_of_a_choice_keeps_its_spelling_3666() {
    let programs: Vec<String> = [
        "$a ? (5.) : $a == \"x\"",
        "$a ? (5.) : $a != \"x\"",
        "$a == \"y\" ? $a : (1.50)",
        "$a == \"1\" ? (0x10) : $a + 1",
        "$a == \"1\" ? (\"5.\") : -$a",
        "$a == \"1\" ? ({5.}) : $a == \"x\"",
        "$a ? ($b ? (5.) : $a == \"x\") : $a == \"y\"",
        "$a ? (5.) : $a + 0",
        "$a ? (5.) : +$a",
        "$a ? (5.) : -(-$a)",
        "$a ? (5.) : $a * 1",
        "$a ? (5.) : 1 + 1",
        "$a ? (5.) : !!$a",
        "$a ? (5.) : ($a eq $b) == 1",
        "1 ? (5.) : $a == \"x\"",
        "$a ? (5.) : $b == \"x\" ? 1 : 2",
        "$a ? 5. : $a == \"x\"",
        "$a ? {5.} : $a == \"x\"",
        "$a == \"1\" ? 5. : -$a",
        "$a == \"1\" ? $b : ($a == \"x\")",
        "!$a ? (5.) + 0 : !!$a",
        "!!$a ? $a * 1 : (\" 7 \")",
        "!!$a ? {1.50} : $a > 0 && 1 ? (1.50) : $a == \"x\"",
        "(1 ? (08) : 5.)",
        "0 ? $a : (\" 7 \")",
        "(0 ? $a : (\"abc\"))",
        "!$a ? 1 : (\"\\x35.\")",
    ]
    .iter()
    .map(|choice| {
        format!(
            "proc p {{a b}} {{return [expr {{{choice}}}]}}\n\
             proc q {{}} {{set a 1; set b 08; return [expr {{{choice}}}]}}\n\
             puts [catch {{p 1 2}} m]:$m\nputs [catch {{p 0 x}} m]:$m\nputs [catch q m]:$m\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A lambda that a trace applies writes in the frame that fires the trace.
#[test]
fn a_lambda_that_a_trace_applies_writes_in_the_firing_frame_3670() {
    let up = "{apply {args {uplevel 1 {set x 9}}}}";
    let programs: Vec<String> = [
        &format!("trace add variable t write {up}; set t 1"),
        &format!("set t 1; trace add variable t read {up}; set q $t"),
        &format!("set t 1; trace add variable t unset {up}; unset t"),
        &format!("trace add execution nop leave {up}; nop"),
        &format!("trace add command nop rename {up}; rename nop nip"),
        "trace add variable t write [list apply {args {uplevel 1 {set x 9}}}]; set t 1",
        "trace add variable t write {apply {args {upvar 1 x v; set v 9}}}; set t 1",
        "trace add variable t write {apply {{m args} {upvar 1 $m v; set v 9}} x}; set t 1",
        "trace add variable t write [list apply {{m args} {uplevel 1 [list set $m 9]}} x]; set t 1",
    ]
    .iter()
    .map(|body| {
        format!(
            "proc nop {{}} {{}}\nproc main {{}} {{\nset x 5\n{body}\nputs $x\n\
             if {{$x == 5}} {{puts five}}\n}}\nmain\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}

/// The element name and the command string that `trace` appends may name a
/// variable that the callback writes.
#[test]
fn a_word_that_trace_appends_names_a_written_variable_3672() {
    let programs: Vec<String> = [
        ("a b op", "$b", "trace add variable t write h; set t(x) 1"),
        (
            "k a b op",
            "$b",
            "trace add variable t write {h k}; set t(x) 1",
        ),
        (
            "k a b op",
            "$b",
            "trace add variable t write [list h k]; set t(x) 1",
        ),
        ("cmd op", "$cmd", "trace add execution x enter h; x"),
        ("a b op", "$a", "trace add variable x read h"),
    ]
    .iter()
    .map(|(formals, name, body)| {
        format!(
            "proc x {{}} {{}}\nproc h {{{formals}}} {{upvar 1 {name} v; set v 9}}\n\
             proc main {{}} {{\nset x 5\n{body}\nputs $x\n\
             if {{$x == 5}} {{puts five}}\n}}\nmain\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}
