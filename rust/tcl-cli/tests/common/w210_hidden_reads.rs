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
//! Reads of an unset variable that a run-time script, another frame or a
//! renamed command once hid from W210 (#3574, #3590, #3575, #3284).

use crate::common::{run_tclsh_file, tclshs_from};
use crate::reports::diagnostics_at;
use std::path::Path;

/// Each program with where W210 reports a read. `tclsh` fails to read a
/// variable in exactly the programs that have one.
fn check(programs: &[(&str, &[(u64, u64)])]) {
    for (script, expected) in programs {
        let reads: Vec<(u64, u64)> = diagnostics_at(script, "tcl8.6", &["W210"])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(&reads, expected, "{script}");
        for (series, tclsh) in tclshs_from("8.6") {
            let run = run_tclsh_file(Path::new(&tclsh), script).expect("run the program");
            let output = [run.stdout, run.stderr].concat();
            let fails = String::from_utf8_lossy(&output).contains("can't read \"");
            assert_eq!(fails, !expected.is_empty(), "tclsh{series}: {script}");
        }
    }
}

/// The script of the pass before comes too late for a variable that this pass
/// unsets.
#[test]
fn an_unset_in_a_loop_ends_what_a_run_time_script_may_have_set() {
    let program = |before: &str, after: &str| {
        format!(
            "proc m {{t body}} {{\nfor {{set i 0}} {{$i < 2}} {{incr i}} {{\n{before}\nset r [switch $t $body]\n{after}\n}}\n}}\nputs [catch {{m a {{a {{set f 1}}}}}} e]:$e"
        )
    };
    check(&[
        (&program("unset -nocomplain f; puts $f", ""), &[(3, 27)]),
        (&program("catch {unset f}\nputs $f", ""), &[(4, 6)]),
        (&program("unset -nocomplain f", "puts $f"), &[]),
        (&program("", "puts $f"), &[]),
    ]);
}

#[test]
fn a_script_for_another_frame_is_read_there() {
    let wait = "proc bgerror m {puts $m}\n";
    let loops = "\nafter 50 {after idle {after 0 {set ::done 1}}}\nvwait ::done";
    let event = |script: &str| format!("{wait}{script}{loops}");
    check(&[
        (&event("catch {after 0 {puts $x}}"), &[(2, 22)]),
        (&event("after idle {puts $x}"), &[(2, 18)]),
        (&event("proc p {} {after 0 {puts $x}}\np"), &[(2, 26)]),
        (&event("after 0 {puts $x}\nset x 1"), &[]),
        (&event("after 0 {set x 1; puts $x}"), &[]),
        ("catch {uplevel #0 {puts $x}} e; puts $e", &[(1, 25)]),
        ("catch {namespace eval q {puts $x}} e; puts $e", &[(1, 31)]),
        (
            "catch {namespace eval q {puts $x; set x 1}} e; puts $e",
            &[(1, 31)],
        ),
        (
            "namespace eval q {variable x 1}\ncatch {namespace eval q {puts $x}}",
            &[],
        ),
        ("set x 1\ncatch {namespace eval q {puts $x}}", &[]),
        ("catch {proc m {x} {puts $x}}\nm 1", &[]),
    ]);
}

/// `append v` and `lset v …` read `v`; a procedure that links its caller's
/// variable and does nothing with it leaves it unset.
#[test]
fn a_command_that_leaves_a_variable_unset_is_no_write() {
    let in_p = |body: &str| {
        format!(
            "proc never {{v}} {{upvar 1 $v x; return 1}}\nproc again {{v}} {{upvar 1 $v x; upvar 0 x z; set z 1}}\nproc p {{}} {{\n{body}\n}}\np"
        )
    };
    check(&[
        (&in_p("append a"), &[(4, 1)]),
        (&in_p("append a b; append a"), &[]),
        (&in_p("lappend a; puts $a"), &[]),
        (&in_p("lset a 0 1"), &[(4, 1)]),
        (&in_p("set a {1 2}; lset a 0 1"), &[]),
        (&in_p("never a; puts $a"), &[(4, 15)]),
        (&in_p("set r [never a]; puts $a"), &[(4, 23)]),
        (&in_p("set a 1; never a; puts $a"), &[]),
        (&in_p("again a; puts $a"), &[]),
    ]);
}

#[test]
fn a_renamed_command_reads_and_writes_as_before() {
    let in_p = |rename: &str, body: &str| format!("{rename}\nproc p {{}} {{{body}}}\np");
    let sometimes = "if {[clock seconds] > 0} {rename incr add}";
    let twice = "rename unset via; rename via add";
    check(&[
        (&in_p("rename regexp zz", "zz a b m; puts $m"), &[(2, 27)]),
        (&in_p("rename regexp zz", "zz a a m; puts $m"), &[]),
        (&in_p("rename scan zz", "zz a %d m; puts $m"), &[(2, 28)]),
        (&in_p("rename scan zz", "zz 1 %d m; puts $m"), &[]),
        (&in_p(twice, "add -nocomplain n; puts $n"), &[(2, 36)]),
        (&in_p(sometimes, "puts $n[add n]"), &[(2, 17)]),
        (&in_p(sometimes, "puts [add n]$n"), &[]),
    ]);
}

/// Text that spells a command reads its variable only where something runs it.
#[test]
fn text_that_spells_a_command_reads_nothing() {
    for command in ["set zeros", "append zeros", "incr zeros; set zeros"] {
        let value = format!("\"{command}\"");
        check(&[
            (&format!("proc p {{}} {{puts {value}}}\np"), &[]),
            (&format!("proc p {{}} {{set r {value}; puts $r}}\np"), &[]),
            (
                &format!("proc p {{}} {{if {{{value} ne 1}} {{puts a}}}}\np"),
                &[],
            ),
            (
                &format!("proc p {{}} {{foreach x {value} {{puts $x}}}}\np"),
                &[],
            ),
        ]);
    }
    check(&[
        ("proc p {} {eval \"set zeros\"}\np", &[(1, 12)]),
        ("proc p {} {puts [set zeros]}\np", &[(1, 22)]),
        (
            "set zeros 1\nproc p {} {lsort -command \"set zeros\" 1}\np",
            &[],
        ),
        ("proc p {} {puts \"set zeros $x\"}\np", &[(1, 28)]),
    ]);
}

/// A command that may leave its variable unset is a write like any other
/// inside a script that may not run.
#[test]
fn a_script_that_may_not_run_hides_no_read() {
    check(&[
        ("proc p {} {puts [if 0 {regexp a a zz}]$zz}\np", &[(1, 39)]),
        ("proc p {} {puts [if 0 {scan 1 %d zz}]$zz}\np", &[(1, 38)]),
        (
            "proc p {c} {puts [if {$c} {regexp a a zz}]$zz}\np 0",
            &[(1, 43)],
        ),
        ("proc p {} {puts [if 1 {regexp a a zz}]$zz}\np", &[]),
        ("proc p {} {puts [regexp a a zz]$zz}\np", &[]),
        ("proc p {s} {regexp $s a zz; puts $zz}\np a", &[]),
    ]);
}

/// `dict with` on a dictionary whose keys are not known may set any variable
/// before what follows it (#3656).
#[test]
fn an_unknown_dictionary_may_set_what_is_read_after_it() {
    for read in [
        "set r [list $r]",
        "set r $r",
        "append r $r",
        "foreach r $r {puts $r}",
        "puts [set r [list $r]]",
        "catch {set r [list $r]}",
        "regexp $r a r",
    ] {
        check(&[(
            &format!("proc p d {{dict with d {{}}; {read}}}\np {{r 5}}"),
            &[],
        )]);
    }
    check(&[
        (
            "proc p d {dict update d a r {}; set r [list $r]}\np {a 5}",
            &[],
        ),
        (
            "proc p d {foreach e $d {dict with e {}; set r [list $r]}}\np {{r 5}}",
            &[],
        ),
        // Set only later, unset since, or not one of the names.
        (
            "proc p d {set r [list $r]; dict with d {}}\np {r 5}",
            &[(1, 23)],
        ),
        (
            "proc p d {dict with d {}; unset r; set r [list $r]}\np {r 5}",
            &[(1, 48)],
        ),
        (
            "proc p d {dict with d {}; unset r; puts [set r $r]}\np {r 5}",
            &[(1, 48)],
        ),
        (
            "proc p d {dict update d a x {}; set r [list $r]}\np {a 5}",
            &[(1, 45)],
        ),
        (
            "proc p {} {set d {a 1}; dict with d {}; set r [list $r]}\np",
            &[(1, 53)],
        ),
    ]);
}

/// A nested command whose name the file gave to a procedure reads what the
/// procedure reads, not what the builtin would (#3651).
#[test]
fn a_nested_command_that_a_procedure_replaced_names_no_variable() {
    let renamed = "namespace eval m {proc other args {return O$args}}\nrename ::m::other ::n::set";
    let defined = "namespace eval n {proc set args {return O$args}}";
    for replaced in [renamed, defined] {
        for read in [
            "puts [set zz]",
            "puts \"[set zz]\"",
            "puts [list [set zz]]",
            "set r [catch {set zz} m]; puts $m",
            "catch {set zz}",
            "if {[set zz] eq {}} {}",
        ] {
            check(&[(
                &format!("namespace eval n {{}}\n{replaced}\nproc n::p {{}} {{{read}}}\nn::p"),
                &[],
            )]);
        }
        check(&[
            (
                &format!("namespace eval n {{}}\n{replaced}\nproc p {{}} {{puts [set zz]}}\np"),
                &[(if replaced == renamed { 4 } else { 3 }, 22)],
            ),
            (
                &format!(
                    "namespace eval n {{}}\n{replaced}\nproc n::p {{}} {{puts [set $zz]}}\nn::p"
                ),
                &[(if replaced == renamed { 4 } else { 3 }, 25)],
            ),
        ]);
    }
    check(&[(
        "proc other args {return O$args}\nrename set keep\nrename other set\nproc p {} {puts [set zz]}\np",
        &[],
    )]);
}

/// The file's own `test` after the imported one is deleted, and its own
/// `unknown`, never run the body they are given (#3106).
#[test]
fn a_script_given_to_the_files_own_command_is_not_read() {
    check(&[
        (
            "package require tcltest\nnamespace import ::tcltest::*\nrename test {}\nproc test args {puts hi}\ntest t1 {} -body {puts $x}",
            &[],
        ),
        (
            "proc test args {}\nrename test {}\nproc test args {puts hi}\ntest t1 {} -body {puts $x}",
            &[],
        ),
        (
            "proc unknown args {puts u}\nnever t1 {} -body {puts $x}",
            &[],
        ),
        ("proc unknown args {puts u}\nnever t1 $x", &[(2, 10)]),
        (
            "proc test args {}\ninterp alias {} test {} eval\ntest {puts $x}",
            &[(3, 1)],
        ),
    ]);
}

/// `array set` leaves the elements that its list does not name (#3093).
#[test]
fn array_set_of_other_keys_leaves_an_element_unset() {
    let program = |body: &str| format!("proc p {{x}} {{{body}; puts $a(k)}}\np {{k 1}}");
    check(&[
        (
            &program("array set a {k 1}; unset a(k); array set a {other 2}"),
            &[(1, 72)],
        ),
        (
            &program("array set a {j 1}; array set a {other 2}"),
            &[(1, 60)],
        ),
        (
            &program("array set a {k 1}; unset a(k); array set a {other 2 k 3}"),
            &[],
        ),
        // An empty list writes no element (#3677).
        (
            &program("array set a {k 1}; unset a(k); array set a {}"),
            &[(1, 65)],
        ),
        (&program("array set a {k 1}; array set a {}"), &[]),
        (
            &program("array set a {k 1}; unset a(k); array set a {}; set a(k) 2"),
            &[],
        ),
        (&program("array set a {k 1}; array set a {other 2}"), &[]),
        (
            &program("array set a {k 1}; unset a(k); array set a $x"),
            &[],
        ),
        (
            &program("array set a {k 1}; unset a(k); set l {k 1}; array set a $l"),
            &[],
        ),
        (
            &program("array set a {k 1}; unset a(k); array set a {j 2}; set a($x) 1; set a(k) 1"),
            &[],
        ),
        (
            &program("array set a {k 1}; unset a(k); set a($x) 1; set a(k) 1"),
            &[],
        ),
        (
            &program("array set a {k 1}; unset a(k); set a($x) $a(k); set a(k) 1"),
            &[(1, 54)],
        ),
    ]);
}

/// The body of `time`, `dict with` and `dict update` always runs in the
/// caller's frame, so what it sets is set after it (#3677).
#[test]
fn a_body_that_always_runs_sets_its_variables() {
    check(&[
        ("time {set y 1}; puts $y", &[]),
        ("time {set y 1} 3; puts $y", &[]),
        ("time {set a(k) 1}; puts $a(k)", &[]),
        ("set y 1; unset y; time {set y 1}; puts $y", &[]),
        ("proc p {d} {dict with d {set y 1}; puts $y}\np {k 1}", &[]),
        (
            "proc p {d} {dict update d k i {set y 1}; puts $y}\np {k 1}",
            &[],
        ),
        ("time {set y 1} 0; puts $y", &[(1, 24)]),
        ("puts $y; time {set y 1}", &[(1, 6)]),
        ("time {set y 1}; unset y; puts $y", &[(1, 31)]),
        ("time {set y 1}; time {unset y}; puts $y", &[(1, 38)]),
        ("time {set y 1}; puts $y; time {unset y}", &[]),
        ("time {set a(k) 1}; puts $a(j)", &[(1, 25)]),
        ("time {foreach x {} {set y 1}}; puts $y", &[(1, 37)]),
        (
            "time {if {[clock seconds] < 5} {set y 1}}; puts $y",
            &[(1, 49)],
        ),
        (
            "proc time args {}\nproc p {} {time {set y 1}; puts $y}\np",
            &[(2, 33)],
        ),
    ]);
}

/// An error in a caught script of the global frame leaves the writes after it
/// undone, and what handles the error decides what a later read sees (#3673).
#[test]
fn a_caught_script_of_the_global_frame_may_stop_before_its_write() {
    let failing = "uplevel #0 {open /nx; set x 1}";
    check(&[
        (&format!("catch {{{failing}}}\nputs $x"), &[(2, 6)]),
        (
            "catch {namespace eval :: {open /nx; set x 1}}\nputs $x",
            &[(2, 6)],
        ),
        (
            "catch {namespace eval q {open /nx; set ::x 1}}\nputs $x",
            &[(2, 6)],
        ),
        (
            &format!("namespace eval q {{catch {{{failing}}}}}\nputs $x"),
            &[(2, 6)],
        ),
        (
            &format!("try {{{failing}}} on error {{}} {{}}\nputs $x"),
            &[(2, 6)],
        ),
        (
            &format!("if {{[catch {{{failing}}}]}} {{catch {{unset x}}}}\nputs $x"),
            &[(2, 6)],
        ),
        ("catch {uplevel #0 {set x 1; open /nx}}\nputs $x", &[]),
        ("catch {uplevel #0 {set x 1}}\nputs $x", &[]),
        (
            "catch {uplevel #0 {foreach x {} {}}}\nuplevel #0 {catch {set x 1; error e}}\nputs $x",
            &[],
        ),
        (&format!("set x 1\ncatch {{{failing}}}\nputs $x"), &[]),
    ]);
}

#[test]
fn a_handler_that_leaves_or_sets_the_variable_silences_the_read() {
    let failing = "uplevel #0 {open /nx; set x 1}";
    let caught = format!("[catch {{{failing}}}]");
    check(&[
        (&format!("if {{{caught}}} {{exit}}\nputs $x"), &[]),
        (
            &format!("if {{{caught}}} {{puts bad; return}}\nputs $x"),
            &[],
        ),
        (&format!("if {{{caught}}} {{set x 2}}\nputs $x"), &[]),
        (&format!("if {{!{caught}}} {{puts $x}}"), &[]),
        (&format!("set r {caught}\nif {{$r}} {{exit}}\nputs $x"), &[]),
        (
            &format!("try {{{failing}}} on error {{}} {{set x 2}}\nputs $x"),
            &[],
        ),
        (&format!("try {{{failing}}} finally {{}}\nputs $x"), &[]),
        (
            "try {uplevel #0 {set y 1; set x 1}} finally {}\nputs $x",
            &[],
        ),
    ]);
}

/// A `continue` or `break` after the error skips the rest of the loop, not the
/// read behind it, unless the loop ends only once the script succeeds.
#[test]
fn a_handler_in_a_loop_decides_only_what_it_skips() {
    let caught = "[catch {uplevel #0 {open /nx; set x 1}}]";
    let late = "[catch {uplevel #0 {if {[incr n] < 3} {error e}; set x 1}}]";
    let each = |body: &str| format!("foreach i {{1 2}} {{\n{body}\n}}\nputs $x");
    check(&[
        (&each(&format!("if {{{caught}}} {{continue}}")), &[(4, 6)]),
        (&each(&format!("if {{{caught}}} {{break}}")), &[(4, 6)]),
        (
            &each(&format!("set r {caught}; if {{$r}} {{puts bad}}")),
            &[(4, 6)],
        ),
        (
            &format!("foreach i {{1 2}} {{\nif {{{caught}}} {{continue}}\nputs $x\n}}"),
            &[],
        ),
        (
            &format!("foreach i {{1 2}} {{\nset r {caught}\nif {{$r}} {{break}}\nputs $x\n}}"),
            &[],
        ),
        (
            &format!("while 1 {{\nif {{{late}}} {{continue}}\nbreak\n}}\nputs $x"),
            &[],
        ),
        (
            &format!(
                "set ok 0\nwhile {{!$ok}} {{\nif {{{late}}} {{continue}}\nset ok 1\n}}\nputs $x"
            ),
            &[],
        ),
        (
            &format!("while 1 {{\nif {{{caught}}} {{break}}\nputs hi\n}}\nputs $x"),
            &[(5, 6)],
        ),
    ]);
}

/// Without an error the handler never runs, so what the script itself may
/// leave unset stays unset.
#[test]
fn a_caught_script_may_succeed_without_its_write() {
    let caught = "[catch {uplevel #0 {if {[file exists /nx]} {set x 1}}}]";
    let sure = "[catch {uplevel #0 {if {[file exists /nx]} {set x 1} else {set x 2}}}]";
    check(&[
        (&format!("if {{{caught}}} {{exit}}\nputs $x"), &[(2, 6)]),
        (&format!("if {{!{caught}}} {{\nputs $x}}"), &[(2, 6)]),
        (
            &format!("set r {caught}\nif {{$r}} {{exit}}\nputs $x"),
            &[(3, 6)],
        ),
        (
            &format!("foreach i {{1 2}} {{\nif {{{caught}}} {{continue}}\nputs $x\n}}"),
            &[(3, 6)],
        ),
        (
            &format!("if {{[info exists z] && {caught}}} {{exit}}\nputs $x"),
            &[(2, 6)],
        ),
        (
            &format!("if {{($argc == 0) && {caught}}} {{exit}}\nputs $x"),
            &[(2, 6)],
        ),
        (
            &format!("if {{$argc == 0 && !{caught}}} {{puts ok}}\nputs $x"),
            &[(2, 6)],
        ),
        (
            &format!("if {{$argc == 0 && !{caught}}} {{\nputs $x}}"),
            &[(2, 6)],
        ),
        (
            &format!("if {{$argc == 0 && !{caught}}} {{puts $x}}"),
            &[(1, 83)],
        ),
        (
            &format!("if {{$argc == 0 && !{sure}}} {{}} else {{exit}}\nputs $x"),
            &[],
        ),
        (
            "if {[catch {uplevel #0 {regexp {a(b)} [pid] -> x}}]} {exit}\nputs $x",
            &[(2, 6)],
        ),
        (&format!("if {{{sure}}} {{exit}}\nputs $x"), &[]),
        (
            &format!("if {{![info exists z] || {sure}}} {{exit}}\nputs $x"),
            &[],
        ),
    ]);
}

/// A constant condition leaves one path, so a link made in its branch is known
/// after it (#3677).
#[test]
fn a_link_in_a_constant_branch_shares_the_variable() {
    check(&[
        ("proc p {} {if 1 {upvar 0 v w}\nset w 1\nlist $v}\np", &[]),
        ("proc p {} {if 1 {upvar 0 v w; set w 1}\nlist $v}\np", &[]),
        (
            "proc p {} {if 1 {upvar 0 v w}\nset w 1\nunset w\nlist $v}\np",
            &[(4, 6)],
        ),
        (
            "proc p {} {if 0 {upvar 0 v w}\nset w 1\nlist $v}\np",
            &[(3, 6)],
        ),
        (
            "proc p {} {if {[pid] < 0} {upvar 0 v w}\nset w 1\nlist $v}\np",
            &[(3, 6)],
        ),
    ]);
}

/// A script that names its frame in the body of a test may stop at a failing
/// command, or unset what it sets, as it may outside one.
#[test]
fn a_script_of_the_global_frame_in_a_test_body_may_leave_a_name_unset() {
    let in_test = |body: &str| {
        format!("package require tcltest\n::tcltest::test t d -body {{\n{body}\n}} -result {{}}")
    };
    let unset = [
        "catch {uplevel #0 {set a [open /no/such]}}\nputs $a",
        "catch {uplevel #0 {if 1 {open /no/such; set a 1}}}\nputs $a",
        "uplevel #0 {catch {if 1 {set a [open /no/such]}}}\nputs $a",
        "catch {uplevel #0 {source /no/such; set a 1}}\nputs $a",
        "namespace eval q {set ::a 1; unset ::a}\nputs $a",
        "catch {namespace eval q {if {[pid] < 0} {set ::a 1}}}\nputs $a",
    ];
    let set = [
        "catch {uplevel #0 {set b 1; set a 1}}\nputs $a",
        "catch {uplevel #0 {if 1 {set a 1}}}\nputs $a",
        "catch {uplevel #0 {foreach a {1 2} {}}}\nputs $a",
        "catch {uplevel #0 {lappend a 1}}\nputs $a",
        "uplevel #0 {open /no/such; set a 1}\nputs $a",
        "if {[catch {uplevel #0 {open /no/such; set a 1}}]} {return}\nputs $a",
        "if {[catch {uplevel #0 {open /no/such; set a 1}}]} {set a 2}\nputs $a",
        "namespace eval q {set ::a 1}\nputs $a",
        "namespace eval q {foreach i {1 2} {set ::a 1}}\nputs $a",
        "set a 1\nnamespace eval q {set b 1; unset b}\nputs $a",
    ];
    let unset = unset.map(in_test);
    let set = set.map(in_test);
    let cases: Vec<(&str, &[(u64, u64)])> = (unset.iter())
        .map(|source| (source.as_str(), &[(4, 6)][..]))
        .chain(set.iter().map(|source| (source.as_str(), &[][..])))
        .collect();
    check(&cases);
}

/// Tk sets the variable of an option (`-textvariable x`) that has none, in the
/// body of a test as elsewhere.
#[test]
fn a_widget_in_a_test_body_sets_the_variable_of_its_option() {
    for (body, expected) in [
        ("ttk::entry .e -textvariable x", vec![]),
        ("unset -nocomplain x; label .l -textvariable x", vec![]),
        ("checkbutton .c -variable x", vec![]),
        ("label .l -text $x -textvariable y", vec![(3, 43)]),
        ("dict with x {}", vec![(3, 38)]),
    ] {
        let script = format!(
            "package require Tk\npackage require tcltest\n::tcltest::test t d -body {{{body}}}"
        );
        let reads: Vec<(u64, u64)> = diagnostics_at(&script, "tcl8.6", &["W210"])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(reads, expected, "{body}");
    }
}

/// A stored script that calls an unknown command leaves what a helper sets
/// through `upvar` as it is (#3716). A helper that may not set the variable
/// still reports, and so does a name it was not given.
#[test]
fn a_stored_script_of_unknown_effect_leaves_a_helpers_write_set() {
    let helpers = [
        ("upvar 1 $n v; set v 1", "id", false),
        (
            "upvar 1 $n v; if {[llength $args]} {error bad}; set v 1",
            "id",
            false,
        ),
        (
            "upvar 1 $n v; set v {}; foreach a $args {lappend v $a}",
            "id",
            false,
        ),
        ("upvar 1 $n v; inner v", "id", false),
        ("upvar 1 $n v; if {[llength $args]} {set v 1}", "id", true),
        ("upvar 1 $n v; puts [info exists v]", "id", true),
        ("upvar 1 $n v; set v 1", "other", true),
    ];
    let mut cases = Vec::new();
    for stored in ["after 2000 {foo 1}", "after 2000 $argv", "puts end"] {
        for (body, read, reported) in helpers {
            let source = format!(
                "proc inner {{n}} {{upvar 1 $n v; set v 1}}\n\
                 proc fill {{n args}} {{{body}}}\n\
                 fill id; puts ${read}\n\
                 {stored}"
            );
            cases.push((source, reported));
        }
    }
    let cases: Vec<(&str, &[(u64, u64)])> = (cases.iter())
        .map(|(source, reported)| {
            let reads: &[(u64, u64)] = if *reported { &[(3, 15)] } else { &[] };
            (source.as_str(), reads)
        })
        .collect();
    check(&cases);
}

/// A link made after the read, and a global unset behind its link (#3677).
#[test]
fn a_link_does_not_hide_a_read_of_an_unset_name() {
    let program = |body: &str| format!("proc q args {{set ::g 2}}\nproc p {{}} {{\n{body}\n}}\np");
    let traced = "trace add variable ::g unset q\nproc q args {set ::g 2}\n\
                  proc p {} {set ::g 1; upvar #0 g w; unset ::g; puts $w}\np";
    check(&[
        (&program("puts $w; set v 1; upvar 0 v w"), &[(3, 6)]),
        (&program("set v 1; upvar 0 v w; puts $w"), &[]),
        (
            &program("puts [info exists w]; set v 1; upvar 0 v w; puts $w"),
            &[],
        ),
        (
            &program("set ::g 1; upvar #0 g w; unset ::g; puts $w"),
            &[(3, 42)],
        ),
        (&program("set ::g 1; upvar #0 g w; puts $w"), &[]),
        (
            &program("set ::g 1; upvar #0 g w; unset ::g; set ::g 2; puts $w"),
            &[],
        ),
        (
            &program("set ::g 1; upvar #0 g w; unset ::g; q; puts $w"),
            &[],
        ),
        (traced, &[]),
    ]);
}

/// `dict with` reads its variable, which nothing has set (#3677). A key of
/// another dictionary may have.
#[test]
fn dict_with_reads_its_dictionary() {
    check(&[
        ("proc p {} {dict with missing {puts ok}}\np", &[(1, 12)]),
        ("proc p {d} {dict with d {puts ok}}\np {k 1}", &[]),
        ("proc p {} {global d; dict with d {}}\nset d {k 1}\np", &[]),
        (
            "proc p {x} {dict with x {}; dict with d {puts ok}}\np {d {k 1}}",
            &[],
        ),
        (
            "proc p {} {if {[info exists d]} {dict with d {puts ok}}}\np",
            &[],
        ),
    ]);
}

/// A write through a link changes the dictionary that `dict with` opens.
#[test]
fn dict_with_opens_a_linked_dictionary_3819() {
    let program = |body: &str| format!("proc p {{}} {{\n{body}\n}}\np");
    check(&[
        (
            &program("set d {k 1}; upvar 0 d e; dict set e z 1; dict with d {puts $z}"),
            &[],
        ),
        (&program("set d {k 1}; dict with d {puts $z}"), &[(2, 14)]),
        // `dict update` sets only the variable it names.
        (
            &program("set d {}; upvar 0 d e\ndict update d k q {set q 1}\nputs $b"),
            &[(4, 6)],
        ),
        (
            &program("set d {}; upvar 0 d e; dict set e k 1\ndict update d k q {puts $q}"),
            &[],
        ),
    ]);
}

/// A read before `global` or `variable` finds no variable, and one after the
/// namespace variable is unset finds none either.
#[test]
fn a_link_to_a_namespace_variable_hides_no_unset_3819() {
    let program = |body: &str| format!("proc q {{}} {{set ::g 2}}\nproc p {{}} {{\n{body}\n}}\np");
    let inside =
        |body: &str| format!("namespace eval n {{\nvariable w 5\nproc p {{}} {{{body}}}\n}}\nn::p");
    check(&[
        (&program("puts $g; global g"), &[(3, 6)]),
        (&program("puts $g; variable g"), &[(3, 6)]),
        (
            &program("set ::g 1; global g; unset ::g; puts $g"),
            &[(3, 38)],
        ),
        (&program("set ::g 1; global g; unset ::g; q; puts $g"), &[]),
        (
            &program("set ::g 1; global g; unset ::g; set g 2; puts $g"),
            &[],
        ),
        (&program("set ::g 1; global g; puts $g"), &[]),
        (&program("variable g 1; puts $g"), &[]),
        (&inside("variable w; unset ::n::w; puts $w"), &[(3, 43)]),
        (&inside("variable w; set ::w 1; unset ::w; puts $w"), &[]),
    ]);
}

/// What the linked variable holds is not known, so neither is a read of it in
/// the words of a test.
#[test]
fn a_linked_variable_in_the_words_of_a_test_3819() {
    for link in ["variable e", "global e", "upvar #0 e e"] {
        check(&[(
            &format!(
                "package require tcltest\nnamespace import ::tcltest::*\n\
                 proc p {{}} {{\n{link}\ntest a b -body {{}} -result $e\n}}"
            ),
            &[],
        )]);
    }
}
