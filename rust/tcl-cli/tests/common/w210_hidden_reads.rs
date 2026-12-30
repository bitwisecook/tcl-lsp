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
