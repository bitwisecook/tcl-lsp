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
//! W210 where a constant or a later command settles what is read, each case against `tclsh`.

use super::read_shapes::{TCLTEST, check_against_tclsh};
use super::*;

/// The programs, each with whether its `$x` is reported.
fn at_x(rows: Vec<(String, bool)>) -> Vec<(String, Vec<(u64, u64)>)> {
    rows.into_iter()
        .map(|(source, warns)| {
            let read = source.rfind("$x").expect("a program reads $x");
            let before = &source[..read];
            let line = before.matches('\n').count() + 1;
            let column = read - before.rfind('\n').map_or(0, |at| at + 1) + 1;
            let at = (u64::try_from(line).unwrap(), u64::try_from(column).unwrap());
            (source, if warns { vec![at] } else { vec![] })
        })
        .collect()
}

fn check(first: &str, rows: &[(&str, bool)]) {
    let rows = rows.iter().map(|&(text, warns)| (text.to_owned(), warns));
    check_against_tclsh(first, &at_x(rows.collect()));
}

/// As `check`, each row being what comes between tcltest and a test that reads `$x`.
fn check_before_a_test(options: &str, rows: &[(&str, bool)]) {
    let rows = rows.iter().map(|&(before, warns)| {
        let test = format!("::tcltest::test t d {options}-body {{puts $x}}");
        (format!("package require tcltest\n{before}\n{test}"), warns)
    });
    check_against_tclsh("8.4", &at_x(rows.collect()));
}

#[test]
fn w210_a_constraint_true_without_the_variable_guards_nothing_3250() {
    check_before_a_test(
        "-constraints c ",
        &[
            (
                "::tcltest::testConstraint c [expr {[info exists ::x] == 0}]",
                true,
            ),
            (
                "::tcltest::testConstraint c [expr {0 == [info exists ::x]}]",
                true,
            ),
            (
                "::tcltest::testConstraint c [expr {[info exists ::x] || 1}]",
                true,
            ),
            (
                "::tcltest::testConstraint c [catch {expr {[info exists ::x] + [error e]}}]",
                true,
            ),
            (
                "::tcltest::testConstraint c [subst {[return 1][info exists ::x]}]",
                true,
            ),
            (
                "::tcltest::testConstraint c [expr {[info exists ::x] == 1}]",
                false,
            ),
            (
                "::tcltest::testConstraint c [expr {[info exists ::x] != 0}]",
                false,
            ),
        ],
    );
}

#[test]
fn w210_a_later_registration_replaces_the_guard_3251() {
    let guard = "::tcltest::testConstraint c [info exists ::x]";
    let rows = [
        ("::tcltest::testConstraint [format c] 1", true),
        ("proc r {} {::tcltest::testConstraint c 1}; r", true),
        (
            "::tcltest::test s d -body {::tcltest::testConstraint c 1}",
            true,
        ),
        (r#"expr "\[::tcltest::testConstraint c \"1\"\]""#, true),
        ("proc r {} {::tcltest::testConstraint c 1}", false),
        ("if {[llength {}]} {::tcltest::testConstraint c 1}", false),
        ("::tcltest::testConstraint [format d] 1", false),
    ]
    .map(|(second, warns)| (format!("{guard}\n{second}"), warns));
    let rows: Vec<_> = rows.iter().map(|(text, warns)| (&**text, *warns)).collect();
    check_before_a_test("-constraints c ", &rows);
}

#[test]
fn w210_an_earlier_test_may_unset_the_variable_3288() {
    check_before_a_test(
        "",
        &[
            ("set x 1\n::tcltest::test s d -body {unset x}", true),
            ("set x 1\n::tcltest::test s d -body {unset ::x}", true),
            ("set ::x 1\n::tcltest::test s d -body {unset x}", true),
            (
                "set x 1\n::tcltest::test s d -setup {unset x} -body {}",
                true,
            ),
            (
                "set x 1\n::tcltest::test s d -body {} -cleanup {unset x}",
                true,
            ),
            ("set x 1\n::tcltest::test s d -body {}", false),
            (
                "set x 1\n::tcltest::test s d -body {unset x; set x 2}",
                false,
            ),
            (
                "set x 1\n::tcltest::test s d -body {unset x}\nset x 1",
                false,
            ),
        ],
    );
}

#[test]
fn w210_quoted_commands_and_queries_hide_nothing_3252_3253() {
    check_before_a_test(
        "",
        &[
            ("\"unset\" -nocomplain zz", true),
            ("puts [info exists x]\nnamespace eval q {}", true),
            ("namespace eval q {}\nputs [info exists x]", true),
        ],
    );
    check_before_a_test(
        "-constraints c ",
        &[("\"::tcltest::testConstraint\" c 1", true)],
    );
}

#[test]
fn w210_a_loop_over_an_odd_spelling_of_a_global_never_runs_3291() {
    let rows = [
        ("{set :::go 0; while {$:::go} {set x 1}; puts $x}", true),
        (
            "{set :::go 0; while {!$:::go} {set x 1; incr :::go}; puts $x}",
            false,
        ),
    ]
    .map(|(body, warns)| {
        let test = format!("::tcltest::test t d -body {body}");
        (format!("package require tcltest\n{test}"), warns)
    });
    check_against_tclsh("8.4", &at_x(rows.to_vec()));
}

#[test]
fn w210_a_glob_import_keeps_later_reads_3147() {
    let rows = [
        "testConstraint no 0",
        "makeFile {} lane-b-3147.txt; removeFile lane-b-3147.txt",
        "customMatch always {string equal a a}",
    ]
    .map(|before| {
        (
            format!("{TCLTEST}{before}\ntest t d -body {{puts $x}}"),
            true,
        )
    });
    check_against_tclsh("8.4", &at_x(rows.to_vec()));
}

#[test]
fn w210_another_element_is_still_unset_3143() {
    let bodies = [
        ("regexp {a} a m(1); puts $m(2)", true),
        ("set m(1) a; puts $m(2)", true),
        ("set m(1) a; puts $m(1)", false),
        ("array set m {1 a 2 b}; puts $m(2)", false),
        ("set m(1) a; set k 2; set m($k) b; puts $m(2)", false),
    ];
    let mut cases = Vec::new();
    for (test, prefix) in [
        ("test", TCLTEST),
        ("::tcltest::test", "package require tcltest\n"),
    ] {
        for (body, warns) in bodies {
            let line = format!("{test} t d -body {{{body}}}");
            let at = u64::try_from(line.rfind("$m").unwrap()).unwrap() + 1;
            let row = u64::try_from(prefix.lines().count()).unwrap() + 1;
            let expected = if warns { vec![(row, at)] } else { vec![] };
            cases.push((format!("{prefix}{line}"), expected));
        }
    }
    cases.push((
        "package require tcltest\nset m(1) 1; puts $m(2)".to_owned(),
        vec![(2, 18)],
    ));
    check_against_tclsh("8.4", &cases);
}

#[test]
fn w210_a_script_a_constant_skips_reads_nothing() {
    let bodies = [
        ("if {0} {puts $x}", false),
        ("if {1} {} else {puts $x}", false),
        ("while {0} {puts $x}", false),
        ("foreach q {} {puts $x}", false),
        ("if {1} {puts $x}", true),
        ("foreach q {a} {puts $x}", true),
    ]
    .map(|(body, warns)| {
        (
            format!("package require tcltest\n::tcltest::test t d -body {{{body}}}"),
            warns,
        )
    });
    check_against_tclsh("8.4", &at_x(bodies.to_vec()));
}

#[test]
fn w210_only_a_caught_error_sets_error_code() {
    for (source, expected) in [
        (
            "# catch\nunset -nocomplain errorCode\nputs $errorCode",
            vec![(3, 6)],
        ),
        (
            "catch {error a}\nunset -nocomplain errorCode\nputs $errorCode",
            vec![(3, 6)],
        ),
        (
            "unset -nocomplain errorCode\ncatch {error a}\nputs $errorCode",
            vec![],
        ),
    ] {
        check_against_tclsh("8.4", &[(source.to_owned(), expected)]);
    }
}

#[test]
fn w210_a_class_test_that_succeeds_writes_no_index_2673() {
    check(
        "8.4",
        &[
            (
                "proc p {} {string is integer -failindex x 123; puts $x}\np",
                true,
            ),
            (
                "proc p {} {string is integer -failindex x bad; puts $x}\np",
                false,
            ),
            (
                "proc p {} {set x 1; string is integer -failindex x 123; puts $x}\np",
                false,
            ),
            ("string is double -failindex x 1.5\nputs $x", true),
            (
                "proc p v {string is alpha -failindex x $v; puts $x}\np a1",
                false,
            ),
        ],
    );
}

#[test]
fn w210_an_output_of_unknown_input_may_be_written() {
    check(
        "8.4",
        &[
            (
                "set v a1\nstring is alpha -failindex x [string trim $v]\nputs $x",
                false,
            ),
            ("regexp a [string trim a] x\nputs $x", false),
            ("binary scan [string trim a] a1 x\nputs $x", false),
            ("regexp a zzz x\nputs $x", true),
        ],
    );
}

#[test]
fn w210_asking_whether_it_exists_does_not_set_it() {
    check(
        "8.4",
        &[
            ("set q [expr {![info exists x]}]\nputs $x", true),
            (
                "proc p {} {set q [expr {![info exists x]}]; puts $x}\np",
                true,
            ),
        ],
    );
}

#[test]
fn w210_a_command_reads_its_words_before_it_writes_3373() {
    check("8.4", &[("proc a {} {regsub b $x X x}\na", true)]);
    check("8.5", &[("proc a {} {lassign $x x}\na", true)]);
}

#[test]
fn w210_a_renamed_query_reads_nothing_3274() {
    check_w210(&[(
        "rename info add\nproc p {} {\n    add exists x\n}\np",
        vec![],
    )]);
}

#[test]
fn w210_a_method_defined_inside_catch_has_its_parameters_3177() {
    check(
        "8.6",
        &[(
            "catch {oo::class create Foo {method n {x} {return $x}}}\n[Foo new] n 1",
            false,
        )],
    );
}

#[test]
fn w210_scripts_and_words_that_set_in_this_frame_2661_2656_2643() {
    check(
        "8.4",
        &[
            ("proc p {} {uplevel 0 {set x 1}; puts $x}\np", false),
            ("proc p {} {uplevel 0 {set y 1}; puts $x}\np", true),
        ],
    );
    check(
        "8.5",
        &[
            ("proc p {} {set {*}{x 1}; puts $x}\np", false),
            ("proc p {} {lassign {1 2} {*}{x y}; puts $x}\np", false),
            ("proc p {} {set {*}{y 1}; puts $x}\np", true),
            (
                "proc p {} {switch -regexp -matchvar x -- a {a {puts $x}}}\np",
                false,
            ),
        ],
    );
}

#[test]
fn w210_a_tail_call_sets_its_callers_variables_3198() {
    check(
        "8.6",
        &[
            (
                "proc q {} {tailcall set x 7}\nproc r {} {q; return $x}\nr",
                false,
            ),
            (
                "proc t {v} {upvar 1 $v w; set w 7}\nproc q {} {tailcall t x}\n\
                 proc r {} {q; return $x}\nr",
                false,
            ),
        ],
    );
    // From 9.0 a `tailcall` may run a callback, so nothing is known unset.
    let unset = ["set y 7", "string length abc"].map(|call| {
        (
            format!("proc q {{}} {{tailcall {call}}}\nproc r {{}} {{q; return $x}}\nr"),
            true,
        )
    });
    check_w210_on(&["8.6"], &at_x(unset.to_vec()));
}

#[test]
fn w210_an_object_method_sets_its_loop_variable_3513() {
    check(
        "8.4",
        &[(
            "proc o {walk root name body} {upvar 1 $name v; set v 1; uplevel 1 $body}\n\
             proc p {t} {$t walk root x {puts $x}}\np o",
            false,
        )],
    );
}

#[test]
fn w210_only_paths_that_complete_reach_past_a_finally_3535() {
    check(
        "8.6",
        &[
            (
                "proc p {} {try {set x 1} finally {puts z}; puts $x}\np",
                false,
            ),
            (
                "proc p {} {try {set y 1} on ok {} {set x 1} finally {puts z}; puts $x}\np",
                false,
            ),
            (
                "proc p {} {try {try {set x 1} finally {puts y}} finally {puts z}; puts $x}\np",
                false,
            ),
            (
                "proc p {} {foreach i {1 2} {try {set x 1} finally {puts z}; puts $x}}\np",
                false,
            ),
            (
                "proc p {} {try {set y 1} finally {puts z}; puts $x}\np",
                true,
            ),
            (
                "proc p {} {try {error e; set x 1} finally {puts $x}}\np",
                true,
            ),
        ],
    );
}

#[test]
fn w210_a_body_run_in_another_frame_sets_a_global_3538() {
    check(
        "8.4",
        &[
            ("namespace eval q {set ::x 1}\nputs $x", false),
            ("uplevel #0 {set x 1}\nputs $x", false),
            ("namespace eval q {set ::y 1}\nputs $x", true),
            ("uplevel #0 {set y 1}\nputs $x", true),
        ],
    );
}

/// The body is handed to an object, whose method runs it in the caller's frame.
#[test]
fn w210_a_switch_arm_of_an_object_script_sets_its_variable_3541() {
    let tree = "proc tree {op args} {
  if {$op ne \"walk\"} {return Command}
  upvar 1 [lindex $args 1] v
  set v 1
  uplevel 1 [lindex $args 2]
}
proc p t {$t walk root n {switch -exact -- [$t get $n type] {Command {BODY}}}}
p tree";
    let sets = tree.replace("BODY", "set x [$t get $n text]; puts $x");
    check("8.5", &[(&sets, false)]);
}

#[test]
fn w210_a_loop_variable_is_set_when_the_list_may_have_items() {
    check(
        "8.4",
        &[
            ("proc p m {foreach {x b} $m break; puts $x}\np {1 2}", false),
            ("proc p m {foreach x $m {}; puts $x}\np 1", false),
            ("proc p {} {foreach {x b} {} break; puts $x}\np", true),
            (
                "proc p {m c} {if {$c} {foreach x $m {}}; puts $x}\np 1 0",
                true,
            ),
            (
                "proc p m {foreach y $m {set x 1; break}; puts $x}\np {}",
                true,
            ),
        ],
    );
}

/// Once `puts` may be another command, or a file may define any, `p` is still
/// checked where it stands.
#[test]
fn w210_a_procedure_declared_after_a_redefinition_is_still_checked() {
    let first = "proc g n {if {$n} {proc puts a {}; g 0}}\ng 1\n";
    let rows = [
        ("proc p {} {puts $x}\np", true),
        ("proc p {} {return $x}\np", true),
        ("proc p c {if {$c} {set x 1}; puts $x}\np 0", true),
        ("proc p {} {set x 1; puts $x}\np", false),
        ("proc p x {puts $x}\np 1", false),
        ("proc p {} {if {[info exists x]} {puts $x}}\np", false),
        ("proc p {} {foreach x {1 2} {puts $x}}\np", false),
        (
            "proc p c {switch -- $c {1 {set x 1} default {return}}; set y [list 1]; puts $x}\np 1",
            false,
        ),
        (
            "proc p c {switch -- $c {1 {set x 1}}; set y [list 1]; puts $x}\np 2",
            true,
        ),
        ("proc p {} {catch {error e} x; puts $x}\np", false),
        (
            "proc set1 n {upvar 1 $n v; set v 1}\nproc p {} {set1 x; puts $x}\np",
            false,
        ),
    ]
    .map(|(text, warns)| (format!("{first}{text}"), warns));
    check_against_tclsh("8.4", &at_x(rows.to_vec()));
}

#[test]
fn w210_a_script_built_as_a_list_sets_what_it_names_2684() {
    check(
        "8.4",
        &[
            ("proc p {} {uplevel 0 [list set x 1]; return $x}\np", false),
            ("proc p {} {uplevel 0 set x 1; return $x}\np", false),
            (
                "proc p {} {set s {set x 1}; uplevel 0 $s; return $x}\np",
                false,
            ),
            ("proc p {} {uplevel 0 [list set y 1]; return $x}\np", true),
            (
                "proc p c {if {$c} {eval [list set x 1]}; return $x}\np 0",
                true,
            ),
        ],
    );
}

#[test]
fn w210_an_expression_held_as_text_sets_only_what_it_names() {
    check(
        "8.4",
        &[
            ("proc p {} {expr \"\\[lindex 1 0\\]\"; return $x}\np", true),
            (
                "proc p {} {set c {[lindex 1 0] < 3}; expr $c; return $x}\np",
                true,
            ),
            ("proc p {} {expr \"\\[set x 1\\]\"; return $x}\np", false),
        ],
    );
}

#[test]
fn w210_a_switch_stores_its_match_only_as_an_arm_runs() {
    let after = |arms: &str| {
        format!("proc p s {{switch -regexp -matchvar x -- $s {arms}; return $x}}\np k")
    };
    let kept = "proc p s {set x 1; switch -regexp -matchvar x -- $s {^z {}}; return $x}\np k";
    check_against_tclsh(
        "8.5",
        &at_x(vec![
            (after("{^z {}}"), true),
            (after("{^z {} default {}}"), false),
            (after("^z {} default {}"), false),
            (after("^z {} ^y {}"), true),
            (kept.to_owned(), false),
        ]),
    );
    for (dialect, _) in tclshs_from("8.5") {
        assert_eq!(
            diagnostics_at(kept, &format!("tcl{dialect}"), &["W220"]),
            vec![],
            "{dialect}: the first value is what an unmatched switch leaves"
        );
    }
}
