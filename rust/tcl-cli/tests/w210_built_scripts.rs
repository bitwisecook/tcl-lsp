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
//! W210 after a script the program builds, and in the order the words of a
//! command run.

mod common;
#[path = "common/unset_reads.rs"]
mod unset_reads;

use unset_reads::{Case, check, check_reports, check_runs, missed, right};

/// The words of `return` are read in the order they run, whatever they set.
#[test]
fn w210_a_read_in_return_after_another_command_3774() {
    const CASES: &[Case] = &[
        right("proc p {} {return [set q 1; string length $r]}\np", &["r"]),
        right("proc p {} {return [list [set q 1] $r]}\np", &["r"]),
        right("proc p {} {return \"[append q 2]$r\"}\np", &["r"]),
        right(
            "proc p {c} {return [if {$c eq {a}} {set q 1}; list $r]}\np a",
            &["r"],
        ),
        right(
            "proc p {c} {if {$c} {set r 1}; return [lappend q 1; list $r]}\np 0",
            &["r"],
        ),
        right(
            "proc p {} {set r 1; unset r; return [set q 1; list $r]}\np",
            &["r"],
        ),
        right("proc p {} {return [set r 1; string length $r]}\np", &[]),
        right("proc p {r} {return [set q 1; string length $r]}\np a", &[]),
        right(
            "proc p {} {foreach j {1 2} {set r $j}; return [set q 1; list $r]}\np",
            &[],
        ),
        right(
            "set r 1\nproc p {} {global r; return [set q 1; list $r]}\np",
            &[],
        ),
        // No bracket here writes, so no order is read.
        missed("proc p {} {return [puts x; expr {$r}]}\np", &["r"]),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_script_a_command_word_builds_3743() {
    const CASES: &[Case] = &[
        right(
            "proc run s {uplevel 1 $s}\nproc p {} {catch [list run {append z 1}]; puts $b}\np",
            &["b"],
        ),
        right(
            "proc run s {uplevel 1 $s}\nproc p {} {catch [list run {set b 1}]; puts $b}\np",
            &[],
        ),
        right(
            "proc log args {return 0}\nproc p c {catch [list [namespace which log] $c]; puts $b}\np x",
            &["b"],
        ),
        right(
            "namespace eval nn {proc g n {upvar 1 $n v; info exists v}}\nproc p {} {catch [list ::nn::g b]; puts $b}\np",
            &["b"],
        ),
        right(
            "proc g n {upvar 1 $n v; set v 2}\nproc p {} {catch [list g b]; puts $b}\np",
            &[],
        ),
        right(
            "set c 1\ncatch [list switch $c [list 0 {list 3}]]\nputs $b",
            &["b"],
        ),
        right(
            "set c 1\ncatch [list switch $c [list 1 {set b 3}]]\nputs $b",
            &[],
        ),
        right(
            "proc p c {catch [concat [list puts $c]]; puts $b}\np 1",
            &["b"],
        ),
        right(
            "proc p c {eval [concat [list set b] [list $c]]; puts $b}\np 1",
            &[],
        ),
        right(
            "foreach k {1 2} {uplevel 0 [list append z 1]; puts $b}",
            &["b"],
        ),
        right(
            "foreach k {1 2} {uplevel #0 [list append z 1]; puts $b}",
            &["b"],
        ),
        right(
            "foreach k {1 2} {uplevel 0 [list append b 1]; puts $b}",
            &[],
        ),
        right(
            "proc run s {catch {uplevel #0 $s}; puts $t}\nrun {append ::t 1}",
            &["t"],
        ),
        right(
            "proc run s {uplevel #0 $s; puts $t}\nrun {append ::t 1}",
            &["t"],
        ),
        right(
            "proc run s {global t; uplevel #0 $s; puts $t}\nrun {append ::t 1}",
            &[],
        ),
        right("proc p c {eval [list error $c]; puts $b}\ncatch {p x}", &[]),
        right("proc p c {uplevel 1 [list return $c]; puts $b}\np x", &[]),
    ];
    check(CASES);
}

#[test]
fn w210_after_an_expanded_command_3743() {
    const CASES: &[Case] = &[
        right("proc p {} {incr b; {*}[list unset b]; puts $b}\np", &["b"]),
        right(
            "proc p {} {{*}[list incr b]; {*}[list unset b]; puts $b}\np",
            &["b"],
        ),
        right("proc p {} {{*}[list incr b]; puts $b}\np", &[]),
        right(
            "proc p {} {{*}[list upvar 1 x b]; puts $b}\nset x 1; p",
            &[],
        ),
        right("proc p {} {{*}[list global b]; puts $b}\nset b 1; p", &[]),
        right("if 1 {incr b; {*}[list unset b]}; puts $b", &["b"]),
        missed("set n b; incr b; {*}[list unset $n]; puts $b", &["b"]),
    ];
    check_reports(&["8.5", "8.6", "9.0", "9.1"], CASES);
    check_runs("8.5", CASES);
}

#[test]
fn w210_in_the_order_the_words_of_a_command_run_3743() {
    const CASES: &[Case] = &[
        right(
            "proc p c {puts [list [if {$c eq {b}} {scan $c %c r}] $r]}\np a",
            &["r"],
        ),
        right(
            "proc p c {puts [list [if {$c eq {b}} {set r 1} else {set r 2}] $r]}\np a",
            &[],
        ),
        right("proc p c {return [expr {[scan $c %c r] + $r}]}\np a", &[]),
        right("proc p c {if {[scan $c %c r] + $r} {}}\np a", &[]),
        right(
            "proc p c {return [expr {$r + [scan $c %c r]}]}\np a",
            &["r"],
        ),
        right(
            "proc p c {return [expr {[string length $c] + $r}]}\np a",
            &["r"],
        ),
        right("proc p c {expr {![scan $c %d r] && $r}}\np a", &["r"]),
        // As in the words of a command, what `regexp` is given counts as set.
        missed("proc p c {puts [expr {[regexp b $c r] + $r}]}\np a", &["r"]),
    ];
    check(CASES);
}

#[test]
fn w210_in_a_test_body_whose_condition_is_known_3743() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\ntcltest::test a {} -body {set l {1 2}; if {[llength $l] > 1} {lappend r 1}; set r} -result 1",
            &[],
        ),
        right(
            "package require tcltest\ntcltest::test a {} -body {set l 3; if {$l > 1} {lappend r 1}; set r} -result 1",
            &[],
        ),
        right(
            "package require tcltest\ntcltest::test a {} -body {set l {1 2}; if {[llength $l] > 2} {lappend r 1}; set r} -result 1",
            &["r"],
        ),
        right(
            "package require tcltest\ntcltest::test a {} -body {set l {1 2}; if {[llength $l] > 3} {} elseif {[llength $l] > 1} {lappend r 1}; set r} -result 1",
            &[],
        ),
        right(
            "package require tcltest\ntcltest::testConstraint c 1\ntcltest::test a {} -constraints c -body {set u 1} -result 1\ntcltest::test b {} -constraints c -body {set v $u} -result 1",
            &[],
        ),
        right(
            "package require tcltest\ntcltest::testConstraint c 1\ntcltest::testConstraint d 0\ntcltest::test a {} -constraints d -body {set u 1} -result 1\ntcltest::test b {} -constraints c -body {set v $u} -result 1",
            &["u"],
        ),
    ];
    check(CASES);
}

/// At the top level the global frame is the program's own, so what a built
/// script sets there is set; in a procedure it is another frame.
#[test]
fn w210_after_a_built_script_in_the_global_frame_3743() {
    const CASES: &[Case] = &[
        right("catch {uplevel #0 [list set b 1]}\nputs $b", &[]),
        right(
            "catch {uplevel #0 [list array set b {x 1}]}\nputs $b(x)",
            &[],
        ),
        right("catch {uplevel #0 [list foreach b {1 2} {}]}\nputs $b", &[]),
        right("catch {uplevel #0 [list eval {set b 1}]}\nputs $b", &[]),
        right("catch {uplevel #0 [list set b] 1}\nputs $b", &[]),
        right(
            "catch {foreach i 1 {uplevel #0 [list set b $i]}}\nputs $b",
            &[],
        ),
        right(
            "foreach k {1 2} {catch {uplevel #0 [list set b 1]}; puts $b}",
            &[],
        ),
        right("set s {set b 1}\ncatch {uplevel #0 $s}\nputs $b", &[]),
        right(
            "proc h {} {set ::b 1}\ncatch {uplevel #0 [list h]}\nputs $b",
            &[],
        ),
        right("catch {uplevel #0 [list set z 1]}\nputs $b", &["b"]),
        right("catch {uplevel #0 [list unset z]}\nputs $b", &["b"]),
        right(
            "proc h {} {return 1}\ncatch {uplevel #0 [list h]}\nputs $b",
            &["b"],
        ),
        right(
            "proc p {} {catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {} {global b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &[],
        ),
    ];
    check(CASES);
}

/// A variable that a procedure links to one of the global frame or a namespace
/// may be set by a script there, whatever `unset` did before.
#[test]
fn w210_a_linked_variable_set_from_the_global_frame_3743() {
    const CASES: &[Case] = &[
        right(
            "proc p {} {global b; unset -nocomplain b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {global b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &[],
        ),
        right(
            "set b 0\nproc p {} {global b; unset b; uplevel #0 [list set b 1]; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {global b; unset -nocomplain b; uplevel #0 {set b 1}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {upvar #0 cfg b; unset -nocomplain b; catch {uplevel #0 [list set cfg 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {upvar #0 cfg b; catch {uplevel #0 [list set cfg 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {variable b; unset -nocomplain b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {variable b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {global c; upvar 0 c b; unset -nocomplain b; catch {uplevel #0 [list set c 1]}; puts $b}\np",
            &[],
        ),
        right(
            "proc p {s} {global b; unset -nocomplain b; catch {uplevel #0 $s}; puts $b}\np {set b 1}",
            &[],
        ),
        right(
            "proc p {} {global b; unset -nocomplain b; if {[catch {uplevel #0 [list set b 1]}]} return; puts $b}\np",
            &[],
        ),
        right(
            "proc h {} {set ::b 1}\nproc p {} {global b; unset -nocomplain b; catch {uplevel #0 [list h]}; puts $b}\np",
            &[],
        ),
        right(
            "namespace eval n {proc p {} {variable b; unset -nocomplain b; catch {uplevel #0 [list set ::n::b 1]}; puts $b}}\nn::p",
            &[],
        ),
        right(
            "namespace eval n {proc p {} {variable b; unset -nocomplain b; catch {uplevel #0 [list set b 1]}; puts $b}}\nn::p",
            &["b"],
        ),
        right(
            "proc p {} {global b; unset -nocomplain b; catch {uplevel #0 [list set z 1]}; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {} {upvar #0 cfg b; unset -nocomplain b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {} {global z; unset -nocomplain b; catch {uplevel #0 [list set b 1]}; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {s} {global z; catch {uplevel #0 $s}; puts $b}\np {set b 1}",
            &["b"],
        ),
    ];
    check(CASES);
}

/// `info exists` guards a read after a helper that unsets, as after `unset`.
#[test]
fn w210_a_guard_after_what_unsets_3471() {
    macro_rules! after {
        ($unset:literal) => {&[
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; if {[info exists b]} {puts $b}}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -setup {", $unset, "} -body {if {[info exists b]} {puts $b}}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; if {[info exists b] && $b ne {}} {puts x}}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -setup {", $unset, "} -body {if {[info exists b] && $b ne {}} {puts x}}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; puts [expr {[info exists b] ? $b : 0}]}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -setup {", $unset, "} -body {puts [expr {[info exists b] ? $b : 0}]}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; if {![info exists b]} {return none}; puts $b}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -setup {", $unset, "} -body {if {![info exists b]} {return none}; puts $b}"), &[]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; puts $b}"), &["b"]),
            right(concat!("package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {", $unset, "; if {[info exists b]} {puts x}; puts $b}"), &["b"]),
        ]};
    }
    const HELPER: &[Case] = after!("drop");
    const LOOKS: &[Case] = &[
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; set e [info exists b]; if {$e} {puts $b}}",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; if {[llength [info vars b]]} {puts $b}}",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; if {[catch {set b} v]} {puts n}}",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; catch {set b}; puts $b}",
            &["b"],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; if {[info exists z]} {puts z}; puts $b}",
            &["b"],
        ),
    ];
    const PLAIN: &[Case] = after!("unset -nocomplain b");
    check(HELPER);
    check(LOOKS);
    check(PLAIN);
}

/// The script of a `try` may be computed: its handlers still bind names.
#[test]
fn w210_in_the_handlers_of_a_computed_try_3743() {
    const CASES: &[Case] = &[
        right(
            "proc p c {try $c on error {t d} {puts $t}}\np {error a}",
            &[],
        ),
        right(
            "proc p c {try [list error $c] trap {} {t d} {puts $t$d}}\np a",
            &[],
        ),
        right(
            "proc p c {try $c on error t {puts $t} on ok r {puts $r}}\np {error a}",
            &[],
        ),
        right(
            "proc p c {try $c on error {t d} {puts $z}}\np {error a}",
            &["z"],
        ),
        right(
            "proc p c {try $c on ok {} {puts $t} on error t {puts $t}}\np {set x 1}",
            &["t"],
        ),
        right(
            "proc p c {try $c on error t {puts $t} finally {puts $t}}\np {set x 1}",
            &["t"],
        ),
        right("proc p c {try $c finally {puts $t}}\np {set x 1}", &["t"]),
    ];
    check_reports(&["8.6", "9.0", "9.1"], CASES);
    check_runs("8.6", CASES);
}

#[test]
fn w210_after_a_test_calls_what_unsets_3471() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::x}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nproc drop {} {global x; unset -nocomplain x}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nproc drop {} {variable x; unset -nocomplain x}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nproc drop {} {if {[info exists ::q]} {unset -nocomplain ::x}}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset q 1\nproc drop {} {if {[info exists ::q]} return; unset -nocomplain ::x}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::x; set ::x 2}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::x; mk}\nproc mk {} {set ::x 4}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::x}\nproc drop {} {}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::x}\ntcltest::test a {} -body {set x 1; drop; set x 3; set x} -result 3",
            &[],
        ),
        missed(
            "package require tcltest\nproc drop {} {uplevel 1 {unset -nocomplain x}}\ntcltest::test a {} -body {set x 1; drop; set x} -result 1",
            &["x"],
        ),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_constraint_a_known_condition_chooses_3471() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\nset on 0\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nset on 1\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nif {!$on} {tcltest::testConstraint c 1} else {tcltest::testConstraint c [info exists x]}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nset m a\nif {$m eq {b}} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &["x"],
        ),
        right(
            "package require tcltest\nset on 0\nset on 1\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nset v on\nset $v 1\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nset s {set on 1}\neval $s\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nproc mk {} {set ::on 1}\nmk\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nproc mk args {set ::on 1}\ntrace variable on r mk\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nupvar 0 on z\nset z 1\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nset on 0\nset x 1\nif {$on} {tcltest::testConstraint c [info exists x]} else {tcltest::testConstraint c 1}\ntcltest::test a {} -constraints c -body {set x} -result 1",
            &[],
        ),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_loop_over_an_empty_list_3471() {
    const CASES: &[Case] = &[
        right("proc p {} {foreach v [list] {set x 1}; puts $x}\np", &["x"]),
        right(
            "proc p {} {foreach {a b} [list] {set x 1}; puts $x}\np",
            &["x"],
        ),
        right(
            "proc p {} {foreach v [lrange {} 0 0] {set x 1}; puts $x}\np",
            &["x"],
        ),
        right("foreach v [list] {set x 1}\nputs $x", &["x"]),
        right("proc p {} {foreach v [list 1] {set x 1}; puts $x}\np", &[]),
        right(
            "proc p {} {foreach v [list] w [list 1] {set x 1}; puts $x}\np",
            &[],
        ),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_script_an_own_list_builds() {
    const EXPANDED: &[Case] = &[right(
        "namespace eval o {proc list args {return {set b 1}}}\nproc p {} {set b 1; {*}[list unset b]; puts $b}\np",
        &["b"],
    )];
    const CASES: &[Case] = &[
        right(
            "namespace eval n {proc list args {return {set b 1}}; proc p {} {eval [list unset b]; puts $b}}\nn::p",
            &[],
        ),
        right(
            "namespace eval o {proc list args {return {set b 1}}}\nproc p {} {set b 1; eval [list unset b]; puts $b}\np",
            &["b"],
        ),
    ];
    check(CASES);
    check_reports(&["8.5", "8.6", "9.0", "9.1"], EXPANDED);
    check_runs("8.5", EXPANDED);
}

/// A test reads what the one before it set after a procedure unset it.
#[test]
fn w210_in_a_test_after_one_that_unsets_and_sets_again_3781() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; set b 2} -result 2\ntcltest::test b {} -body {set b} -result 2",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop; set ::b 2} -result 2\ntcltest::test b {} -body {set b} -result 2",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {drop} -result {}\ntcltest::test b {} -body {set b} -result 2",
            &["b"],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {set b 2; drop} -result {}\ntcltest::test b {} -body {set b} -result 2",
            &["b"],
        ),
    ];
    check(CASES);
}

/// A `-cleanup` script runs after the body, and a handler may take the error
/// of a read.
#[test]
fn w210_in_a_cleanup_or_a_handled_body_after_what_unsets_3743() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -setup {drop} -body {set b 1} -cleanup {if {[info exists b]} {set z 1}; puts $b} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {set b 1; drop; try {set b} on error m {set q 1}} -result 1",
            &[],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {set b 1; drop; try {set b} trap {X} m {set q 1}} -result 1",
            &["b"],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {set b 1; drop; try {set b} finally {set q 1}} -result 1",
            &["b"],
        ),
        right(
            "package require tcltest\nproc drop {} {unset -nocomplain ::b}\ntcltest::test a {} -body {set b 1; drop; try {set q 1} on error m {set b}; set b} -result 1",
            &["b"],
        ),
    ];
    check_reports(&["8.6", "9.0", "9.1"], CASES);
    check_runs("8.6", CASES);
}

/// A built script in the global frame may set the global that `::b` names.
#[test]
fn w210_of_a_global_by_its_full_name_after_the_global_frame_3743() {
    const CASES: &[Case] = &[
        right(
            "proc p {} {unset -nocomplain ::b; uplevel #0 [list set b 1]; puts $::b}\np",
            &[],
        ),
        right(
            "proc p {} {unset -nocomplain ::b; uplevel #0 [list foreach b {1 2} {}]; puts $::b}\np",
            &[],
        ),
        right(
            "proc p {s} {unset -nocomplain ::b; uplevel #0 $s; puts $::b}\np {set b 1}",
            &[],
        ),
        right(
            "proc p {} {unset -nocomplain ::b; uplevel #0 [list set c 1]; puts $::b}\np",
            &["b"],
        ),
        right(
            "proc p {} {unset -nocomplain ::b; uplevel #0 {set c 1}; puts $::b}\np",
            &["b"],
        ),
        right(
            "proc p {} {unset -nocomplain ::b; uplevel #0 [list set b 1]; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {} {uplevel #0 [list set b 1]; unset -nocomplain ::b; puts $::b}\np",
            &["b"],
        ),
    ];
    check(CASES);
}

/// `linsert` builds a script from a list whose words are known.
#[test]
fn w210_after_a_script_linsert_builds_3743() {
    const CASES: &[Case] = &[
        right(
            "proc p {c} {catch [linsert [list append w] end $c]; puts $b}\np 0",
            &["b"],
        ),
        right(
            "proc p {c} {eval [linsert [list set x] end 1]; puts $b}\np 0",
            &["b"],
        ),
        right(
            "proc p {c} {catch [linsert [list set] end b 1]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {catch [linsert {set b} end 1]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {catch [linsert [list b 1] 0 set]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {catch [linsert [list set b] 99 $c]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {catch [linsert $c 0 set b 1]; puts $b}\np {}",
            &[],
        ),
    ];
    // 8.4 wants an element.
    const NO_ELEMENT: &[Case] = &[right(
        "proc p {c} {catch [linsert [list append w $c] end]; puts $b}\np 0",
        &["b"],
    )];
    check(CASES);
    check_reports(&["8.6", "9.0"], NO_ELEMENT);
    check_runs("8.6", NO_ELEMENT);
}

/// A body of `if` that `list` builds sets what it would set in braces.
#[test]
fn w210_after_an_if_whose_body_list_builds_3743() {
    const CASES: &[Case] = &[
        right("proc p {c} {if {$c} [list set b 1]; puts $b}\np 0", &["b"]),
        right("set c 0\nif {$c} [list set b 1]\nputs $b", &["b"]),
        right(
            "proc p {c} {if {$c} [list set b 1] else {set z 2}; puts $b}\np 0",
            &["b"],
        ),
        right(
            "proc p {c} {set b 1; if {$c} [list unset b]; puts $b}\np 1",
            &["b"],
        ),
        right("proc p {c} {if {$c} [list set z 1]; puts $b}\np 0", &["b"]),
        right(
            "proc p {c} {if {$c} [list set b 1] else [list set b 2]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {if {$c} {set b 1} else [list set b 2]; puts $b}\np 0",
            &[],
        ),
        right("proc p {c} {if 1 [list set b 1]; puts $b}\np 0", &[]),
        right(
            "namespace eval n {proc list args {return {set b 1}}; proc p {c} {if {$c} [list unset b]; puts $b}}\nn::p 1",
            &[],
        ),
        // What a procedure may write counts for its whole caller.
        right(
            "proc s n {uplevel 1 [list set $n 1]}\nproc p {c} {puts $b; if {$c} [list s a]}\np 0",
            &["b"],
        ),
    ];
    check(CASES);
}

/// An expanded word inside `list` gives the script its elements.
#[test]
fn w210_after_an_expanded_word_of_a_built_script_3783() {
    const CASES: &[Case] = &[
        right("proc p {} {{*}[list {*}{set b 1}]; puts $b}\np", &[]),
        right("proc p {} {eval [list {*}{set b 1}]; puts $b}\np", &[]),
        right("proc p {} {eval [list set {*}{b 1}]; puts $b}\np", &[]),
        right("proc p {} {{*}[list set {*}{b 1}]; puts $b}\np", &[]),
        right(
            "proc p {} {uplevel 0 [list {*}{} set b 1]; puts $b}\np",
            &[],
        ),
        right(
            "proc p {} {eval [list {*}{set {b c} 1}]; puts ${b c}}\np",
            &[],
        ),
        right(
            "proc p {} {set b 1; {*}[list {*}{unset b}]; puts $b}\np",
            &["b"],
        ),
        right(
            "proc p {} {set b 1; eval [list {*}{unset b}]; puts $b}\np",
            &["b"],
        ),
        right("proc p {} {eval [list {*}{set z 1}]; puts $b}\np", &["b"]),
        right(
            "proc p {} {eval [list {*}{set z {b 1}}]; puts $b}\np",
            &["b"],
        ),
    ];
    check_reports(&["8.5", "8.6", "9.0", "9.1"], CASES);
    check_runs("8.5", CASES);
}

/// A loop whose whole condition is one command, and a command in its body that
/// no file here defines.
#[test]
fn w210_of_a_name_a_command_of_another_file_is_given_3746() {
    const CASES: &[Case] = &[
        right(
            "proc p r {while {[string length $r]} {getString r url; lappend urls $url}}\np {}",
            &[],
        ),
        right(
            "proc p r {for {set i 0} {[string length $r]} {incr i} {getString r url; lappend urls $url}}\np {}",
            &[],
        ),
        right(
            "proc p r {while {[string length $r]} {getString r url; set r {}}; list $url}\ncatch {p x}",
            &[],
        ),
    ];
    check(CASES);
}

/// The same, where the command is given no such name. Nothing here runs it.
#[test]
fn w210_of_a_name_a_command_of_another_file_is_not_given_3746() {
    const CASES: &[Case] = &[
        right(
            "proc p r {while {[string length $r]} {getString r; lappend urls $url}}",
            &["url"],
        ),
        right(
            "proc p r {list $url; while {[string length $r]} {getString r url}}",
            &["url"],
        ),
    ];
    check_reports(&["8.6", "9.0"], CASES);
}

/// Deleting an interpreter, or importing one name by a computed path, leaves
/// `info` what it is.
#[test]
fn w210_behind_a_guard_where_other_names_change_3746() {
    const CASES: &[Case] = &[
        right(
            "proc d c {interp delete $c}\nproc r {l} {unset -nocomplain f; foreach n $l {if {![info exists f]} {set f $n} elseif {$n == $f} {list x}}}\nr {a b}",
            &[],
        ),
        right(
            "namespace eval q {namespace export e; proc e {} {}}\nnamespace eval q::u {namespace import [namespace parent]::e}\nproc r {l} {unset -nocomplain f; foreach n $l {if {![info exists f]} {set f $n} elseif {$n == $f} {list x}}}\nr {a b}",
            &[],
        ),
        right(
            "namespace eval q {namespace export e; proc e {} {}}\nnamespace eval q::u {variable n [namespace parent]; namespace import ${n}::e}\nproc r {l} {unset -nocomplain f; foreach n $l {if {![info exists f]} {set f $n} elseif {$n == $f} {list x}}}\nr {a b}",
            &[],
        ),
        right(
            "namespace eval q {namespace export info; proc info args {return 1}}\nnamespace eval q::u {namespace import [namespace parent]::info; proc r {} {if {[info exists f]} {list $f}}}\nq::u::r",
            &["f"],
        ),
        right(
            "namespace eval q {namespace export info; proc info args {return 1}}\nnamespace eval q::u {namespace import [namespace parent]::in*; proc r {} {if {[info exists f]} {list $f}}}\nq::u::r",
            &["f"],
        ),
    ];
    check(CASES);
}

/// `time` in the body of `time`.
#[test]
fn w210_after_a_body_in_a_body_3677() {
    const CASES: &[Case] = &[
        right("proc p {} {time {time {set y 1}}; list $y}\np", &[]),
        right("proc p {} {time {time {time {set y 1}}}; list $y}\np", &[]),
        right(
            "proc p {} {time {list a; time {set y 1}; list b}; list $y}\np",
            &[],
        ),
        right(
            "proc p {} {time {time {set y 1}; unset y}; list $y}\np",
            &["y"],
        ),
        right(
            "proc p {} {time {time {set y 1}; time {unset y}}; list $y}\np",
            &["y"],
        ),
        right("proc p {} {time {time {set z 1}}; list $y}\np", &["y"]),
        right(
            "proc p {c} {time {if {$c} {time {set y 1}}}; list $y}\np 0",
            &["y"],
        ),
        right(
            "proc p {} {time {time {set y 1}}; unset y; list $y}\np",
            &["y"],
        ),
        right("time {time {set y 1}}\nputs $y", &[]),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_branch_on_a_caught_error_3673() {
    const CASES: &[Case] = &[
        right(
            "if {[catch {open /nx; set x 1}]} {list bad}\nlist $x",
            &["x"],
        ),
        right(
            "proc p {} {if {[catch {open /nx; set x 1}]} {list bad}; list $x}\np",
            &["x"],
        ),
        right(
            "proc p {} {if {[catch {set x [open /nx]} m]} {list $m}; return $x}\np",
            &["x"],
        ),
        right(
            "proc p {} {if {![catch {open /nx; set x 1}]} {list ok}; list $x}\np",
            &["x"],
        ),
        right(
            "if {[catch {uplevel #0 {open /nx; set x 1}}]} {list bad}\nlist $x",
            &["x"],
        ),
        right(
            "proc p {} {foreach i {1 2} {if {[catch {open /nx; set x 1}]} {list b}; list $x}}\np",
            &["x"],
        ),
        right(
            "if {[catch {uplevel #0 {set x 1}}]} {list bad}\nlist $x",
            &[],
        ),
        right(
            "if {[catch {uplevel #0 {open /nx; set x 1}}]} {exit}\nlist $x",
            &[],
        ),
        right(
            "proc p {} {if {[catch {open /nx; set x 1}]} {return}; list $x}\np",
            &[],
        ),
        right(
            "proc p {} {if {[catch {open /nx; set x 1}]} {set x 2}; list $x}\np",
            &[],
        ),
        right(
            "proc p {} {if {[catch {open /nx; set x 1}]} {list b} else {list $x}}\np",
            &[],
        ),
        right(
            "proc p {} {if {![catch {open /nx; set x 1}]} {list $x}}\np",
            &[],
        ),
        right(
            "proc p {} {set x 0; if {[catch {open /nx; set x 1}]} {list b}; list $x}\np",
            &[],
        ),
        right(
            "proc p {n} {if {[catch {set x 1; set y $n; open /nx}]} {list b}; list $x $y}\np 1",
            &[],
        ),
        right(
            "proc p {c} {if {[catch {\nuplevel #0 [list {*}$c]\n} r o]} {list b}; list $r $o}\np {list a}",
            &[],
        ),
        right(
            "proc p {} {foreach i {1 2} {if {[catch {open /nx; set x 1}]} {continue}; list $x}}\np",
            &[],
        ),
        right(
            "proc p {} {if {[catch {open /nx; set x 1}]} {list b}; if {[info exists x]} {list $x}}\np",
            &[],
        ),
    ];
    check(CASES);
}

#[test]
fn w210_after_a_write_that_a_trace_undoes_3126() {
    const CASES: &[Case] = &[
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x write t; set x 1; list $x}\np",
            &["x"],
        ),
        right(
            "proc p {} {trace add variable x write {unset x ;#}; set x 1; list $x}\np",
            &["x"],
        ),
        right(
            "proc t {a b c} {upvar 1 $a v; unset v}\nproc p {} {trace add variable x write t; incr x; list $x}\np",
            &["x"],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\ntrace add variable x write t\nset x 1\nputs $x",
            &["x"],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x write t; set x 1; set x 2; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x write t; trace remove variable x write t; set x 1; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x unset {set x 5 ;#}; trace add variable x write t; set x 1; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x write t; set x 1; if {[info exists x]} {list $x}}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x; set x 3}\nproc p {} {trace add variable x write t; set x 1; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; if {$x > 5} {unset x}}\nproc p {} {trace add variable x write t; set x 1; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 y x; unset x}\nproc p {} {set y 1; trace add variable x write t; set x 1; list $x}\np",
            &[],
        ),
        right(
            "proc t {args} {upvar 1 x x; unset x}\nproc p {} {trace add variable x read t; set x 1; list b}\np",
            &[],
        ),
    ];
    check(CASES);
}

/// A test's script may define the command that sets the variable.
#[test]
fn w210_after_a_command_that_the_set_up_defines_3093() {
    let program = |setup: &str, body: &str, unset| {
        let script = format!(
            "package require tcltest\n::tcltest::test t d -setup {{{setup}}} -body {body}",
        );
        right(script.leak(), unset)
    };
    for body in ["{set b}", "[list set b]"] {
        check(&[
            program("proc q {} {set ::b 1}; q", body, &[]),
            program("proc q {} {global b; set b 1}; q", body, &[]),
            program("eval {proc q {} {set ::b 1}}; q", body, &[]),
            program("interp alias {} q {} set b; q 1", body, &[]),
            program("proc q {} {set ::b 1}", body, &["b"]),
            program("proc q {} {set ::c 1}; q", body, &["b"]),
            program("proc q {} {set b 1}; q", body, &["b"]),
        ]);
        let class = program(
            "oo::class create C {constructor {} {set ::b 1}}; C new",
            body,
            &[],
        );
        check_reports(&["8.6", "9.0"], &[class]);
    }
}

/// A command that one test's script defines is there for the next test.
#[test]
fn w210_after_a_command_that_an_earlier_test_defines_3093() {
    const CASES: &[Case] = &[
        right(
            "package require tcltest\n::tcltest::test s d -setup {proc q {} {set ::b 1}}\n\
             ::tcltest::test t d -setup q -body {set b}",
            &[],
        ),
        right(
            "package require tcltest\n\
             ::tcltest::test t d -setup {proc q {} {set ::b 1}; proc r {} q; r} -body {set b}",
            &[],
        ),
        right(
            "package require tcltest\n::tcltest::test s d -setup {proc q {} {set ::b 1}}\n\
             ::tcltest::test t d -setup {proc r {} {}; r} -body {set b}",
            &["b"],
        ),
        right(
            "package require tcltest\n\
             ::tcltest::test t d -setup {proc q {} {set ::b 1}; proc r {} {}; r} -body {set b}",
            &["b"],
        ),
        // The last test's `q` replaces the first's.
        right(
            "package require tcltest\n\
             ::tcltest::test s d -setup {proc q {} {set ::b 1}; q; unset ::b}\n\
             ::tcltest::test t d -setup {proc q {} {set ::c 1}; q} -body {set b}",
            &["b"],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -setup {\n\
             if 1 {proc q {} {set ::b 1}} else {proc q {} {}}; q} -body {set b}",
            &[],
        ),
    ];
    check(CASES);
}

/// `{*}{set b 1}` runs `set b 1`.
#[test]
fn w210_an_expanded_literal_command_3801() {
    const CASES: &[Case] = &[
        right("proc p {} {{*}{set b 1}; puts $b}\np", &[]),
        right("proc p {} {{*}{set b} 1; puts $b}\np", &[]),
        right("proc p {} {{*}{set b {a b}}; puts $b}\np", &[]),
        right("proc p {} {eval {{*}{set b 1}}; puts $b}\np", &[]),
        right("proc p {} {{*}{set b $x}; puts $b}\np", &[]),
        right("proc p {} {{*}{if 1 {set b 1}}; puts $b}\np", &[]),
        right("proc p {} {{*}{incr z}; puts $b}\np", &["b"]),
        right("proc p {} {set b 1; {*}{unset b}; puts $b}\np", &["b"]),
        right("{*}{incr z}; puts $b", &["b"]),
        right(
            "package require tcltest\n::tcltest::test t d -body {{*}{set b 1}; puts $b}",
            &[],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -body {{*}{incr z}; puts $b}",
            &["b"],
        ),
    ];
    check_reports(&["8.5", "8.6", "9.0"], CASES);
    check_runs("8.5", CASES);
}

/// An arm of `switch` that `list` builds is read as its braced form.
#[test]
fn w210_an_arm_that_list_builds_3800() {
    const CASES: &[Case] = &[
        right(
            "proc p {c} {switch $c a [list set b 1]; puts $b}\np 0",
            &["b"],
        ),
        right(
            "proc p {c} {switch $c a [list set d 1]; puts $b}\np 0",
            &["b"],
        ),
        right(
            "proc p {c} {switch $c a [list set b 1] default [list set b 2]; puts $b}\np 0",
            &[],
        ),
        right(
            "proc p {c} {switch $c a - b [list set b 1] default {set b 2}; puts $b}\np a",
            &[],
        ),
        right(
            "proc p {c} {switch $c a [list return 1] default [list set b 2]; puts $b}\np 0",
            &[],
        ),
        // A procedure or a script may set any name.
        missed(
            "proc p {c} {switch $c a [list eval $c]; puts $b}\np 0",
            &["b"],
        ),
    ];
    check(CASES);
}

/// Where a guard proves one variable to exist, another exists too if nothing
/// leaves the first without it.
#[test]
fn w210_a_variable_set_with_the_guarded_one_3814() {
    let program = |body: &str, unset: &'static [&'static str]| {
        let script = format!(
            "proc r {{l}} {{unset -nocomplain from to; foreach n $l {{{body}}}}}\nr {{a b c}}"
        );
        right(script.leak(), unset)
    };
    let guarded = |writes: &str, unset| {
        program(
            &format!("if {{[info exists from]}} {{puts $to}}; {writes}"),
            unset,
        )
    };
    check(&[
        program(
            "if {![info exists from]} {set to $n; set from $to} else {puts $to}",
            &[],
        ),
        program(
            "if {![info exists from]} {set from 1; set to 1} else {puts $to; unset from to}",
            &[],
        ),
        program(
            "if {![info exists from]} {set from 1; set to 1} else {puts $to; unset to}",
            &["to"],
        ),
        guarded("foreach {from to} {1 2} break", &[]),
        guarded("foreach from {1 2} break; set to 1", &[]),
        guarded("set from 1", &["to"]),
        guarded("time {set from 1}", &["to"]),
        guarded("catch {set from 1; error x; set to 1}", &["to"]),
        guarded("set to 1; set from 1; set x to; unset $x", &["to"]),
        guarded("set to 1; set from 1; eval {unset to}", &["to"]),
        guarded("upvar 0 from z; set z 1", &["to"]),
        // What an earlier pass of the loop leaves reaches a guard.
        program(
            "set to 1; if {[info exists from]} {puts $to}; set from 1",
            &[],
        ),
        program(
            "if {[info exists from]} {puts $to}; if {$n eq {a}} {set from 1} else {set to 1}",
            &["to"],
        ),
        program(
            "if {[info exists from]} {puts $to}; \
             if {[catch {error x}]} {set from 1; continue}; set to 1",
            &["to"],
        ),
    ]);
}

/// A test's script knows what a command gives that needs no run to tell.
#[test]
fn w210_after_a_value_that_a_command_gives_3819() {
    let program = |body: &str, unset| {
        let script =
            format!("package require tcltest\n::tcltest::test t d -body {{\n{body}\n}} -result 1");
        right(script.leak(), unset)
    };
    check_reports(
        &["8.5", "8.6", "9.0"],
        &[
            program("set d [dict create k 1]; dict with d {set z}", &["z"]),
            program("set d [dict create k 1]; dict with d {set k}", &[]),
            program(
                "set k j; set d [dict create $k 1]; dict with d {set j}",
                &[],
            ),
            program(
                "set d [dict create k 1]; dict set d z 1; dict with d {set z}",
                &[],
            ),
            program("set l [list]; foreach x $l {set y 1}; set y", &["y"]),
            program("set l [list a]; foreach x $l {set y 1}; set y", &[]),
            program("set c [string equal a a]; if {$c} {set y 1}; set y", &[]),
            program(
                "proc dict args {return {z 1}}; set d [dict create k 1]; set x 1; set x",
                &[],
            ),
        ],
    );
}

/// A test whose `-body` is `body`.
fn test_of(body: &str) -> &'static str {
    format!("package require tcltest\n::tcltest::test t d -body {{\n{body}\n}} -result 1").leak()
}

/// A loop over a few words that the script spells is read pass by pass.
#[test]
fn w210_after_a_loop_over_known_words_3819() {
    let loops: &[(&str, &[&str])] = &[
        ("foreach x {1 2} {if {$x == 1} continue; set v 1}", &[]),
        ("foreach x {1 2} {if {$x == 2} break; set v 1}", &[]),
        ("foreach x {1 2} {if {$x == 1} break; set v 1}", &["v"]),
        ("foreach x {1 2 3} {if {$x == 3} {set v 1}}", &[]),
        ("foreach x {1 2 3} {if {$x == 4} {set v 1}}", &["v"]),
        ("foreach {x y} {1 2 3 4} {if {$y == 4} {set v 1}}", &[]),
        ("foreach x {1 2} y {3} {if {$y eq {}} {set v 1}}", &[]),
        (
            "foreach x {1 2} {if {$x == 1} {set v 1} else {unset v}}",
            &["v"],
        ),
        (
            "foreach x {1 2} {catch {if {$x == 1} {error a}; set v 1}}",
            &[],
        ),
        (
            "foreach x {1 2} {foreach y {1 2} {if {$x == 1} continue; set v 1}}",
            &[],
        ),
    ];
    let mut cases = Vec::new();
    for (code, unset) in loops {
        cases.push(right(test_of(&format!("{code}; set v")), unset));
        cases.push(right(
            format!("proc p {{}} {{{code}; return $v}}\np").leak(),
            unset,
        ));
        cases.push(right(format!("{code}\nputs $v").leak(), unset));
    }
    check_reports(&["8.5", "8.6", "9.0"], &cases);
}

/// A test's script follows a loop variable into `switch`, and a `catch` whose
/// script always fails into the condition it stands in.
#[test]
fn w210_in_a_test_that_a_known_value_leads_3819() {
    check_reports(
        &["8.5", "8.6", "9.0"],
        &[
            right(
                test_of("foreach x {a b} {switch $x {a break}; set v 1}; set v"),
                &["v"],
            ),
            right(
                test_of("foreach x {a b} {switch $x {b break}; set v 1}; set v"),
                &[],
            ),
            right(
                test_of("foreach x {1 2} {if {[catch {expr {1/0}}]} {break}; set v 1}; set v"),
                &["v"],
            ),
            right(test_of("if {[catch {error a}]} {set v 1}; set v"), &[]),
            right(test_of("if {![catch {error a}]} {set v 1}; set v"), &["v"]),
            right(
                test_of("set d {k 1}; dict unset d k; dict with d {set k}"),
                &["k"],
            ),
            right(
                test_of("set d {k 1}; dict set d j 1; dict with d {set j}"),
                &[],
            ),
            right(
                test_of("set i 0; incr i; if {$i == 1} {set v 1}; set v"),
                &[],
            ),
            // Each pass has another value.
            right(
                test_of("set i 0; while {$i < 3} {incr i}; if {$i == 1} {set v 1}; set v"),
                &["v"],
            ),
        ],
    );
}

/// The first `trap` that fits an error code the script gives takes the error.
#[test]
fn w210_after_a_trap_of_a_known_code_3819() {
    let mut cases = Vec::new();
    for raise in ["error m {} {A B}", "throw {A B} m"] {
        for (pattern, unset) in [("A", &[][..]), ("{A B}", &[]), ("B", &["k"])] {
            let code =
                format!("try {{{raise}}} trap {pattern} {{}} {{set k 1}} on error {{}} {{}}");
            cases.push(right(test_of(&format!("{code}; set k")), unset));
            cases.push(right(
                format!("proc p {{}} {{{code}; puts $k}}\np").leak(),
                unset,
            ));
        }
    }
    let code = "try {error a} trap {} {} {set k 1} finally {puts $k}";
    cases.push(right(code, &[]));
    cases.push(right(format!("proc p {{}} {{{code}}}\np").leak(), &[]));
    check_reports(&["8.6", "9.0"], &cases);
}

/// A procedure that the set-up defines may set a global from another frame, or
/// from a namespace.
#[test]
fn w210_after_what_a_set_up_defines_in_another_frame_3819() {
    let program = |setup: &str, unset| {
        let script = format!(
            "package require tcltest\n::tcltest::test t d -setup {{{setup}}} -body {{set b}} -result 1"
        );
        right(script.leak(), unset)
    };
    check_reports(
        &["8.5", "8.6", "9.0"],
        &[
            program("proc q {} {uplevel #0 {set b 1}}; q", &[]),
            program("proc q {} {uplevel #0 {set c 1}}; q", &["b"]),
            program("proc q {} {set b 1; uplevel #0 {set c 1}}; q", &["b"]),
            program("proc q {} {uplevel #0 {set b 1}}", &["b"]),
            program("namespace eval n {proc q {} {set ::b 1}}; n::q", &[]),
            program("namespace eval n {proc q {} {set ::c 1}}; n::q", &["b"]),
        ],
    );
}

/// An `unset` in a script of another frame, or in the body of `dict with`.
#[test]
fn w210_after_an_unset_in_a_script_of_another_frame_3819() {
    let program = |body: &str, unset| right(format!("proc p {{}} {{{body}}}\np").leak(), unset);
    check_reports(
        &["8.5", "8.6", "9.0"],
        &[
            program("set d {k 1}; dict with d {unset k}; puts $k", &["k"]),
            program("set d {k 1}; dict with d {unset k; set k 2}; puts $k", &[]),
            program("set ::y 1; uplevel #0 {unset y}; puts $::y", &["y"]),
            program("set ::y 1; uplevel #0 {unset y; set y 1}; puts $::y", &[]),
            program("set ::y 1; uplevel #0 {unset y}; set ::y 2; puts $::y", &[]),
            program(
                "set ::y 1; uplevel #0 {unset y}; if {[info exists ::y]} {puts $::y}",
                &[],
            ),
            program("set ::y 1; uplevel #0 {unset y}; catch {puts $::y}", &[]),
            program("set ::y 1; uplevel #0 {unset y; return}; puts $::y", &[]),
            right("set a 1\nnamespace eval :: {unset a}\nputs $a", &["a"]),
            program("set ::y 1; namespace eval n {unset ::y}; puts $::y", &["y"]),
            program("set y 1; uplevel #0 {unset -nocomplain y}; puts $y", &[]),
        ],
    );
}

/// Each pair is followed by itself, however many a procedure has.
#[test]
fn w210_many_variables_each_set_with_a_guarded_one_3814() {
    let pair = |i: usize| {
        format!("if {{$c}} {{set a{i} 1; set b{i} 1}}\nif {{[info exists a{i}]}} {{puts $b{i}}}\n")
    };
    let pairs: String = (0..40).map(pair).collect();
    let script = |last: &str| format!("proc p c {{\n{pairs}{last}\n}}\np 0\np 1").leak() as &str;
    check(&[
        right(script(""), &[]),
        right(
            script("if {$c} {set x 1}\nif {[info exists x]} {puts $y}"),
            &["y"],
        ),
    ]);
}
