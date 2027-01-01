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

//! `tcl opt` keeps what a call may observe where no statement names it: a
//! local a callee reads through a computed name (#3293), and a variable a
//! trace is put on by a script (#3294). A call that an execution trace watches
//! is kept (#3456).

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::{diagnostics_at, run_tclsh};
use rewrite::{opt_under, rewrite_behaves_alike};

/// Each program succeeds, and its rewrite behaves alike, on every release from
/// the one it names.
fn assert_rewrites_behave_alike(programs: &[(&str, &str)]) {
    for (first, source) in programs {
        for (series, tclsh) in tclshs_from(first) {
            let ran = run_tclsh(&tclsh, source);
            assert!(
                ran.is_some_and(|(success, _)| success),
                "{series}: {source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

#[test]
fn a_local_named_by_a_computed_word_is_kept_3293() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set n loc; return [get $n]}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set a 4; set b 5; set o {}; foreach n {a b} {lappend o [get $n]}; return $o}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc bump {vn} {upvar 1 $vn v; incr v; return $v}\nproc c {} {set loc 4; set n loc; return [bump $n]}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set n loc; if {[get $n] == 4} {return y}; return n}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set p lo; return [get ${p}c]}\nputs [c]\n",
        ),
        (
            "8.5",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set l loc; return [get {*}$l]}\nputs [c]\n",
        ),
    ]);
}

#[test]
fn a_local_a_called_script_reads_is_kept_3293() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc rd {a b} {upvar 1 loc v; return [string compare $a $b$v]}\nproc c {k} {set loc 4; return [lsort -command $k {b a}]}\nputs [c rd]\n",
        ),
        (
            "8.4",
            "proc cmp {a b} {upvar 1 dir d; if {$d} {return [string compare $a $b]}; string compare $b $a}\nproc c {} {set dir 0; lsort -command cmp {a b c}}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc cmp {a b} {upvar 1 dir d; if {$d} {return [string compare $a $b]}; string compare $b $a}\nproc c {} {set dir 0; set k cmp; lsort -command $k {a b c}}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc cmp {v a b} {upvar 1 $v d; if {$d} {return [string compare $a $b]}; string compare $b $a}\nproc c {} {set dir 0; set r [lsort -command [list cmp dir] {a b c}]; return $r}\nputs [c]\n",
        ),
        (
            "8.5",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set n loc; set d {k 1}; dict with d {set r [get $n]}; return $r}\nputs [c]\n",
        ),
        (
            "8.5",
            "proc get {vn} {upvar 1 $vn v; return $v}\nproc c {} {set loc 4; set n loc; return [if 1 {get $n}]}\nputs [c]\n",
        ),
        (
            "8.5",
            "proc c {} {set loc 4; set n loc; return [apply {n {upvar 1 $n v; return $v}} $n]}\nputs [c]\n",
        ),
        (
            "8.5",
            "proc c {} {set loc 4; return [apply {{} {upvar 1 loc v; return $v}}]}\nputs [c]\n",
        ),
    ]);
}

#[test]
fn a_variable_traced_by_a_script_is_not_folded_3294() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {uplevel #0 [list trace add variable $n write onw]}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {} {uplevel #0 [list trace add variable g write onw]}\nset g 1\ninst\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {eval [list trace add variable ::$n write onw]}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {uplevel #0 \"trace add variable $n write onw\"}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {eval trace add variable ::$n write onw}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.5",
            "proc onw args {set ::g 5}\nproc inst {n} {set d {k 1}; dict with d {trace add variable ::$n write onw}}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {set s [list trace add variable $n write onw]; uplevel #0 $s}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.5",
            "proc onw args {set ::g 5}\nproc inst {n} {lsort -command [list apply {{n a b} {trace add variable ::$n write onw; return 0}} $n] {a b}}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
    ]);
}

#[test]
fn a_variable_traced_under_another_command_name_is_not_folded_3294() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {set k trace; $k add variable ::$n write onw}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.5",
            "proc onw args {set ::g 5}\nproc inst {n} {{*}[list trace add variable ::$n write onw]}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc tr args {uplevel 1 [linsert $args 0 trace]}\nproc inst {n} {tr add variable ::$n write onw}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {n} {uplevel #0 [list ::trace add variable $n write onw]}\nset g 1\ninst g\nset g 9\nputs $g\n",
        ),
    ]);
}

#[test]
fn a_store_and_a_global_nothing_observes_are_still_rewritten() {
    for (source, gone) in [
        (
            "proc plus {n} {incr n}\nproc c {} {set dead 4; set n 3; return [plus $n]}\nputs [c]\n",
            "set dead",
        ),
        (
            "proc cmp {a b} {string compare $a $b}\nproc c {} {set dead 4; return [lsort -command cmp {b a}]}\nputs [c]\n",
            "set dead",
        ),
        (
            "proc p {n} {uplevel #0 [list set ::other $n]}\nset g 9\nputs $g\n",
            "puts $g",
        ),
        (
            "# trace add variable $n write cb\nset g 9\nputs $g\n",
            "puts $g",
        ),
    ] {
        let report = opt_under(source, "8.6");
        assert!(!report.contains(gone), "{source}\n{report}");
    }
}

/// Keeping a store does not hide that nothing sets another local.
#[test]
fn an_unset_local_is_still_reported_beside_a_computed_name() {
    let source = "proc get {vn} {upvar 1 $vn v; return $v}\n\
                  proc cmp {a b} {upvar 1 dir d; string compare $a $b$d}\n\
                  proc c {} {set dir 0; lsort -command cmp {b a}; return $unset}\nc\n";
    let found = diagnostics_at(source, "tcl8.6", &["W210"]);
    let count = found.iter().filter(|(_, _, code)| code == "W210").count();
    assert_eq!(count, 1, "{found:?}");
}

/// A computed command keeps the store, not silence about it.
#[test]
fn a_dead_store_is_still_reported_beside_a_computed_command() {
    let source = "proc f {o} {\n\tset dead 0\n\tset dead 1\n\tputs [$o m]\n\treturn 1\n}\n";
    let found = diagnostics_at(source, "tcl8.6", &["W220"]);
    assert_eq!(
        found.iter().filter(|(_, _, code)| code == "W220").count(),
        1,
        "{found:?}"
    );
}

/// tclsh reads the escaped `$` when the script runs, so its text is known.
#[test]
fn a_quoted_script_with_an_escape_is_read_as_written() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc get {} {upvar 1 loc v; return $v}\nproc c {} {set loc 4; if 1 \"set r \\[get\\]\"; return $r}\nputs [c]\n",
        ),
        (
            "8.4",
            "proc c {} {set loc 4; catch \"set r \\$loc\"; return $r}\nputs [c]\n",
        ),
    ]);
    let report = opt_under(
        "proc c {b} {set loc 4; if 1 \"puts \\$b\"; return}\nc 1\n",
        "8.6",
    );
    assert!(!report.contains("set loc"), "{report}");
}

/// The name a trace takes is read as a word, or counts as any name.
#[test]
fn a_trace_on_a_quoted_or_later_added_name_is_seen_3294() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc onw args {set {::a b} 5}\nproc inst {} {uplevel #0 [list trace add variable {a b} write onw]}\nset {a b} 1\ninst\nset {a b} 9\nputs ${a b}\n",
        ),
        (
            "8.4",
            "proc onw args {set {::a b} 5}\nproc inst {} {uplevel #0 [list trace add variable a\\ b write onw]}\nset {a b} 1\ninst\nset {a b} 9\nputs ${a b}\n",
        ),
        (
            "8.4",
            "proc onw args {set {::a b} 5}\nproc inst {} {uplevel #0 {trace add variable \"a b\" write onw}}\nset {a b} 1\ninst\nset {a b} 9\nputs ${a b}\n",
        ),
        (
            "8.4",
            "proc onw args {set {::a;b} 5}\nproc inst {} {uplevel #0 [list trace add variable a\\;b write onw]}\nset {a;b} 1\ninst\nset {a;b} 9\nputs ${a;b}\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {} {set s {trace add variable}; uplevel #0 $s g write onw}\nset g 1\ninst\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {} {uplevel #0 [list trace \\\n add \\\n variable \\\n g write onw]}\nset g 1\ninst\nset g 9\nputs $g\n",
        ),
        (
            "8.4",
            "proc onw args {set ::g 5}\nproc inst {} {if {1 && [string equal [uplevel #0 [list trace add variable g write onw]] {}]} {return}}\nset g 1\ninst\nset g 9\nputs $g\n",
        ),
    ]);
}

/// A callee's link counts when a script the callee builds makes it.
#[test]
fn a_link_made_by_a_built_script_is_seen_3441() {
    let links = [
        "eval [list upvar 1 $nm v]",
        "eval \"upvar 1 $nm v\"",
        "eval \"upvar 1 \\$nm v\"",
        "eval upvar 1 $nm v",
        "uplevel 0 [list upvar 1 $nm v]",
        "catch \"upvar 1 $nm v\"",
        "if 1 \"upvar 1 $nm v\"",
    ];
    let calls = [
        "set x 9; if {[bump x] > 3} {puts $x}",
        "set x 9; if {[bump x] > 3} {puts hi}",
        "set x 9; switch [bump x] {10 {puts $x} default {puts other}}",
        "set x 9; set y [bump x]; puts $y",
        "set x 9; return [expr {[bump x] + 1}]",
        "set x 9; bump x",
    ];
    let programs: Vec<String> = links
        .iter()
        .map(|link| (link, &calls[0]))
        .chain(calls[1..].iter().map(|call| (&links[0], call)))
        .map(|(link, call)| {
            format!("proc bump {{nm}} {{{link}; incr v}}\nproc p {{}} {{{call}}}\nputs [p]\n")
        })
        .collect();
    let programs: Vec<(&str, &str)> = programs.iter().map(|it| ("8.4", it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

/// A store is not moved past a callee that writes a global it computes.
#[test]
fn a_store_stays_before_a_condition_that_writes_a_computed_global_3441() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc w {nm} {set ::$nm 7; return 1}\nset g 1\nif {[w g]} {puts $g}\n",
        ),
        (
            "8.4",
            "proc w {nm} {global $nm; set $nm 7; return 1}\nset g 1\nif {[w g]} {puts $g}\n",
        ),
        (
            "8.4",
            "proc w {nm} {uplevel #0 [list set $nm 7]; return 1}\nset g 1\nif {[w g]} {puts $g}\n",
        ),
        (
            "8.4",
            "proc w {nm} {eval [list set ::$nm 7]; return 1}\nset g 1\nif {[w g]} {puts $g}\n",
        ),
        (
            "8.4",
            "proc w {nm} {set ::$nm 7; return 1}\nset g 1\nswitch [w g] {1 {puts $g} default {puts other}}\n",
        ),
        (
            "8.4",
            "proc w {nm} {set ::$nm 7; return 0}\nset g 1\nif {[w g]} {puts a} else {puts $g}\n",
        ),
    ]);
}

/// A local moved into the branch that reads it would be missing where a callee
/// reads it by a computed name afterwards.
#[test]
fn a_local_a_later_callee_reads_by_a_computed_name_stays_3441() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc w {nm} {return [uplevel 1 \"set $nm\"]}\nproc p {a c n} {set x [expr {$a * 2}]\nif {$c} {puts $x}\nputs [w $n]}\np 2 1 x; p 2 0 x\n",
        ),
        (
            "8.4",
            "proc w {nm} {return [uplevel 1 \"set $nm\"]}\nproc p {a c n} {set x [expr {$a * 2}]\nif {$c} {puts $x}\nreturn [w $n]}\nputs [p 2 1 x][p 2 0 x]\n",
        ),
    ]);
}

/// A store sinks to a `return` though another branch calls a procedure that
/// writes a computed global.
#[test]
fn a_store_sinks_to_a_return_3441() {
    let source = "proc w {nm} {set ::$nm 7; return 1}\nproc p {a c} {set x 2$a\nif {$c} {return $x} else {return [w $x]}}\nputs [p 2 1][p 2 0]\n";
    let optimised = opt_under(source, "8.6");
    assert!(optimised.contains("O125"), "{optimised}");
    assert_rewrites_behave_alike(&[("8.4", source)]);
}

/// A braced body states its own commands: its `\[foo\]` calls nothing.
#[test]
fn an_escaped_bracket_in_a_braced_body_is_no_call_3441() {
    let source = "proc lg {m} {if {[catch {puts \"\\[foo\\] $m\"}]} {puts bad}\nreturn 1}\nproc p {a} {set y 5\nset x 3\nputs [lg $x]\nif {$y > 2} {puts $y$x}}\np 1\n";
    let optimised = opt_under(source, "8.6");
    assert!(optimised.contains("O112"), "{optimised}");
    assert_rewrites_behave_alike(&[("8.4", source)]);
}

const COUNT: &str = "proc cb args {incr ::k}\nset k 0\nproc sq x {return [expr {$x*$x}]}\n";

/// The callback runs once for each call of the traced command, so a call is
/// neither folded nor deleted, whichever words install the trace.
#[test]
fn a_call_an_execution_trace_watches_is_kept_3456() {
    let programs: Vec<(&str, String)> = [
        ("8.4", "trace add execution sq enter cb\nputs [sq 3]"),
        (
            "8.4",
            "proc p {} {set y [sq 3]; return 1}\ntrace add execution sq {enter leave} cb\np",
        ),
        (
            "8.4",
            "trace add execution expr enter cb\nputs [expr {1+2}]",
        ),
        (
            "8.4",
            "trace add execution ::llength enter cb\nputs [llength {a b}]",
        ),
        (
            "8.4",
            "proc arm n {uplevel #0 [list trace add execution $n enter cb]}\narm sq\nputs [sq 3]",
        ),
        (
            "8.4",
            "set s {trace add execution sq enter cb}\neval $s\nputs [sq 3]",
        ),
        (
            "8.4",
            "trace add execution while enter cb\nwhile {0} {puts a}",
        ),
        (
            "8.4",
            "trace add execution for enter cb\nfor {} {0} {} {puts a}",
        ),
        (
            "8.4",
            "trace add execution switch enter cb\nswitch a {a {set x 1} default {}}",
        ),
    ]
    .map(|(first, body)| (first, format!("{COUNT}{body}\nputs $k\n")))
    .into();
    let programs: Vec<(&str, &str)> = programs.iter().map(|(v, it)| (*v, it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

/// A trace on `set`, or a step trace, watches the stores themselves.
#[test]
fn a_store_an_execution_trace_watches_is_kept_3456() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc cb args {puts [lindex $args 0]}\nproc p {} {set a 1; return 2}\ntrace add execution set enter cb\np\n",
        ),
        (
            "8.4",
            "proc cb args {incr ::k}\nset k 0\nproc q {} {set a 1; return 2}\nproc p {} {q}\ntrace add execution p enterstep cb\np\nputs $k\n",
        ),
    ]);
}

/// A trace on one command takes nothing from the others.
#[test]
fn a_trace_on_another_command_costs_no_fold_3456() {
    let source = format!("{COUNT}proc o {{}} {{}}\ntrace add execution o enter cb\nputs [sq 3]\n");
    let optimised = opt_under(&source, "8.6");
    assert!(optimised.contains("puts 9"), "{optimised}");
}

/// The condition's procedure removes or links a global it computes.
#[test]
fn a_store_stays_before_a_call_that_reaches_a_computed_global_3496() {
    let programs: Vec<(&str, String)> = [
        "unset ::$nm; return 0",
        "set z ::$nm; unset $z; return 0",
        "unset -nocomplain ::$nm; return 0",
        "upvar #0 ::$nm k; puts $k; return 1",
        "upvar #0 $nm k; puts $k; return 1",
    ]
    .map(|body| {
        (
            "8.4",
            format!(
                "proc w {{nm}} {{{body}}}\nset g 3\nif {{[w g]}} {{puts $g}} else {{puts [info exists g]; set g 5; puts $g}}\n"
            ),
        )
    })
    .into();
    let programs: Vec<(&str, &str)> = programs.iter().map(|(v, it)| (*v, it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

/// The condition's procedure links the local in a script it builds.
#[test]
fn a_store_stays_before_a_call_that_builds_its_link_3496() {
    let programs: Vec<(&str, String)> = [
        r#"subst "\[upvar 1 $nm v\]""#,
        r#"expr "\[upvar 1 $nm v\] eq {}""#,
        "switch a [list a [list upvar 1 $nm v]]",
        r#"switch a "a {upvar 1 $nm v}""#,
        r#"if "\[catch {upvar 1 $nm v}\]==0" {}"#,
    ]
    .map(|link| {
        (
            "8.4",
            format!(
                "proc bump {{nm}} {{{link}; incr v}}\nproc p {{}} {{set x 9; if {{[bump x]}} {{puts $x}}}}\np\n"
            ),
        )
    })
    .into();
    let programs: Vec<(&str, &str)> = programs.iter().map(|(v, it)| (*v, it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

#[test]
fn a_script_kept_in_a_variable_reaches_the_caller_3495() {
    const CALLER: &str = "proc p {} {set x 9; set y [bump x]; puts $y}\nproc q {} {set x 9; if {[bump x]} {puts $x}}\np\nq\n";
    let programs: Vec<String> = [
        "set s [list upvar 1 $nm v]; eval $s",
        "set s \"upvar 1 $nm v\"; catch $s",
        "set s [list upvar 1 $nm v]; uplevel 0 $s",
        "set t [list upvar 1 $nm v]; set s $t; eval $s",
        "set c upvar; eval $c 1 $nm v",
        "set c upvar; $c 1 $nm v",
        "if {$nm eq {z}} {set s {set z 1}} else {set s [list upvar 1 $nm v]}; eval $s",
    ]
    .iter()
    .map(|link| format!("proc bump {{nm}} {{{link}; incr v}}\n{CALLER}"))
    .collect();
    let mut programs: Vec<(&str, &str)> = programs.iter().map(|it| ("8.4", it.as_str())).collect();
    let expanded =
        format!("proc bump {{nm}} {{set s [list upvar 1 $nm v]; {{*}}$s; incr v}}\n{CALLER}");
    programs.push(("8.5", &expanded));
    assert_rewrites_behave_alike(&programs);
}

#[test]
fn a_script_handed_to_a_procedure_reaches_the_caller_3495() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc run {s} {eval $s}\nproc q {} {set x 9; run {upvar 1 x v; puts $v}}\nq\n",
        ),
        (
            "8.4",
            "proc run {s} {catch $s}\nproc q {} {set x 9; run {upvar 1 x v; set v 7}; puts $x}\nq\n",
        ),
        (
            "8.4",
            "proc run args {eval $args}\nproc q {} {set x 9; run foreach a b {upvar 1 x v; puts $v}}\nq\n",
        ),
        (
            "8.4",
            "namespace eval n {proc run {s} {uplevel 0 $s}}\nproc q {} {set x 9; n::run {upvar 1 x v; puts $v}}\nq\n",
        ),
    ]);
}

/// `g` is handed the name of `loc`, and links it from a script that a helper
/// runs in `g`'s frame.
#[test]
fn a_script_a_helper_runs_in_the_frame_of_its_caller_reaches_past_it_3566() {
    const CALLER: &str = "proc p {} {set loc 5; puts [g loc]}\n\
                          proc q {} {set loc 5; g loc; puts [expr {$loc + 1}]}\np\nq\n";
    let programs: Vec<String> = [
        ("proc run s {uplevel 1 $s}", "run {upvar 1 $nm v}"),
        ("proc run s {uplevel $s}", "run \"upvar 1 $nm v\""),
        (
            "proc run s {catch {uplevel 1 $s} r; return $r}",
            "run [list upvar 1 $nm v]",
        ),
        ("proc run args {uplevel 1 $args}", "run upvar 1 $nm v"),
        (
            "proc run s {set q $s; uplevel 1 $q}",
            "set s [list upvar 1 $nm v]; run $s",
        ),
        (
            "proc run args {foreach s $args {uplevel 1 $s}}",
            "run {set k 1} [list upvar 1 $nm v]",
        ),
        (
            "proc run0 s {uplevel 1 $s}\nproc run s {uplevel 1 [list run0 $s]}",
            "run [list upvar 1 $nm v]",
        ),
        (
            "proc run0 s {uplevel 2 $s}\nproc run s {run0 $s}",
            "run [list upvar 1 $nm v]",
        ),
        (
            "namespace eval N {proc run {t s} {uplevel 1 $s}}",
            "N::run a {upvar 1 $nm v}",
        ),
    ]
    .iter()
    .map(|(helper, link)| {
        format!("{helper}\nproc g nm {{{link}; append v 7; return $v}}\n{CALLER}")
    })
    .collect();
    let mut programs: Vec<(&str, &str)> = programs.iter().map(|it| ("8.4", it.as_str())).collect();
    let expanded = format!(
        "proc run {{a s}} {{uplevel 1 $s}}\n\
         proc g nm {{run {{*}}[list a [list upvar 1 $nm v]]; append v 7; return $v}}\n{CALLER}"
    );
    programs.push(("8.5", &expanded));
    assert_rewrites_behave_alike(&programs);
}

/// A lambda's own caller is the procedure that applies it.
#[test]
fn a_lambda_that_looks_past_the_procedure_applying_it_reaches_the_caller_3566() {
    const CALLER: &str = "proc p {} {set loc 5; puts [g loc]}\n\
                          proc q {} {set loc 5; g loc; puts [expr {$loc + 1}]}\np\nq\n";
    let programs: Vec<String> = [
        "apply {n {upvar 2 $n v; append v 7}} $nm",
        "apply {n {uplevel 2 [list append $n 7]}} $nm",
        "set f {n {upvar 2 $n v; append v 7}}; apply $f $nm",
        "apply {n {apply {n {upvar 3 $n v; append v 7}} $n}} $nm",
        "apply {s {uplevel 1 $s}} [list upvar 1 $nm v]; append v 7",
        "uplevel 0 {apply {n {upvar 2 $n v; append v 7}} $nm}",
    ]
    .iter()
    .map(|body| format!("proc g nm {{{body}}}\n{CALLER}"))
    .collect();
    let programs: Vec<(&str, &str)> = programs.iter().map(|it| ("8.5", it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

/// A script or lambda that stays in its own frame leaves the caller's locals
/// to the rewrites.
#[test]
fn a_helper_that_reaches_no_caller_keeps_no_store_3566() {
    for g in [
        "proc run s {uplevel 1 $s}\nproc g nm {run {set k 1}; return $nm}",
        "proc g nm {apply {n {set k $n}} $nm}",
    ] {
        let source = format!("{g}\nproc p {{}} {{set loc 5; g loc; return 1}}\np\n");
        let report = opt_under(&source, "8.6");
        assert!(!report.contains("set loc 5"), "{source}\n{report}");
    }
}

/// The same where the lambda is not written in the call, or only one of the
/// values it may have is.
#[test]
fn a_lambda_that_is_not_written_in_the_call_reaches_the_caller_3720() {
    const CALLER: &str = "proc p {} {set loc 5; puts [g loc]}\n\
                          proc q {} {set loc 5; g loc; puts [expr {$loc + 1}]}\np\nq\n";
    const LAMBDA: &str = "{n {upvar 2 $n v; append v 7}}";
    let mut programs: Vec<String> = [
        "proc g nm {apply $::lam $nm}",
        "proc g nm {global lam; apply $lam $nm}",
        "proc g nm {if {$nm eq {}} {set lam {x {}}}; global lam; apply $lam $nm}",
        "proc g nm {set f {x {}}; if {[set f $::lam] ne {}} {apply $f $nm}}",
        "proc g nm {set f {x {}}; lassign [list $::lam] f; apply $f $nm}",
        "proc g nm {set f {x {}}; foreach f [list $::lam] {}; apply $f $nm}",
        "proc g nm {apply [lindex [list $::lam] 0] $nm}",
        "proc g nm {apply {*}[list $::lam $nm]}",
        "proc g nm {catch {apply $::lam $nm} r; return $r}",
        "proc g nm {apply [list n [lindex $::lam 1]] $nm}",
        "proc g nm {apply [list n {upvar 2 $n v; append v 7}] $nm}",
        "proc g nm {set f [list n {upvar 2 $n v; append v 7}]; apply $f $nm}",
    ]
    .iter()
    .map(|g| format!("set lam {LAMBDA}\n{g}\n{CALLER}"))
    .collect();
    for h in [
        "apply $f $nm",
        "if {$nm eq {}} {set f {x {}}}; apply $f $nm",
    ] {
        programs.push(format!(
            "proc h {{f nm}} {{{h}}}\n\
             proc g nm {{h {{n {{upvar 3 $n v; append v 7}}}} $nm}}\n{CALLER}"
        ));
    }
    let programs: Vec<(&str, &str)> = programs.iter().map(|it| ("8.5", it.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}

/// A lambda every value of which is written reaches no more than it spells.
#[test]
fn a_lambda_that_is_written_elsewhere_and_reaches_no_caller_keeps_no_store_3720() {
    for g in [
        "proc g nm {set f {n {set k $n}}; apply $f $nm}",
        "proc g nm {set f {n {set k $n}}; if {$nm eq {}} {set f {n {}}}; apply $f $nm}",
        "proc g nm {apply [list n {set k $n}] $nm}",
        "proc g nm {set f [list n {set k $n}]; apply $f $nm}",
    ] {
        let source = format!("{g}\nproc p {{}} {{set loc 5; g loc; return 1}}\np\n");
        let report = opt_under(&source, "8.6");
        assert!(!report.contains("set loc 5"), "{source}\n{report}");
    }
}

/// The clause list of these is the value of the word, not its text (#3508).
#[test]
fn a_switch_with_a_computed_clause_list_is_kept_3508() {
    assert_rewrites_behave_alike(&[
        ("8.4", "set c {a {puts hi}}\nswitch a [concat $c]\n"),
        ("8.4", "switch a [list a {puts hi}]\n"),
        ("8.4", "switch b [list a {puts hi} b {puts b}]\nputs x\n"),
        ("8.4", "set x 5\nswitch a \"a {puts \\$x}\"\n"),
        ("8.4", "switch a \"a {puts hi}\"\n"),
        ("8.4", "puts [switch b [list a {expr 1} b {expr 2}]]\n"),
    ]);
}
