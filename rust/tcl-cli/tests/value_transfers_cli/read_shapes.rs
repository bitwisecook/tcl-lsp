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

//! W210 where a write is spelled indirectly, each case against `tclsh`.

use super::*;

pub(super) const TCLTEST: &str = "package require tcltest\nnamespace import ::tcltest::*\n";

/// Assert the W210 positions of each case on every release from `first`, and
/// that `tclsh` misses a variable exactly where one is reported.
pub(super) fn check_against_tclsh(first: &str, cases: &[(String, Vec<(u64, u64)>)]) {
    let releases: Vec<&str> = RELEASES.into_iter().filter(|&r| r >= first).collect();
    check_w210_on(&releases, cases);
    for (series, tclsh) in tclshs_from(first) {
        for (source, expected) in cases {
            let (completed, output) = run_tclsh(&tclsh, source).expect("tclsh runs");
            let misses = !completed || output.contains("can't read");
            assert_eq!(misses, !expected.is_empty(), "{series}: {source}\n{output}");
        }
    }
}

fn cases(rows: &[(&str, &[(u64, u64)])]) -> Vec<(String, Vec<(u64, u64)>)> {
    rows.iter()
        .map(|&(source, expected)| (source.to_owned(), expected.to_vec()))
        .collect()
}

#[test]
fn w210_reads_the_names_a_caller_script_spells() {
    check_against_tclsh(
        "8.4",
        &cases(&[
            (
                "proc h {} {uplevel 1 [list set from 1]}\nproc p {} {h; return $from}\np",
                &[],
            ),
            (
                "proc h {} {uplevel 1 [list set from 1]}\nproc p {} {h; return $to}\np",
                &[(2, 22)],
            ),
            (
                "proc h {} {uplevel 1 {set from 1}}\nproc p {} {h; return $to}\np",
                &[(2, 22)],
            ),
        ]),
    );
}

#[test]
fn w210_a_computed_element_may_be_any_element() {
    check_against_tclsh(
        "8.4",
        &cases(&[
            ("proc p {n} {set a($n) 1; return $a(j)}\np j", &[]),
            ("proc p {n} {set a(k) 1; return $a(j)}\np j", &[(1, 32)]),
        ]),
    );
}

#[test]
fn w210_the_words_of_a_loop_write_before_its_first_pass() {
    check_against_tclsh(
        "8.4",
        &cases(&[
            ("proc p {} {foreach v [set n 1] {}; return $n}\np", &[]),
            (
                "proc p {} {foreach v [list 1] {}; return $n}\np",
                &[(1, 42)],
            ),
        ]),
    );
}

#[test]
fn w210_handler_variables_are_set_in_the_handler() {
    check_against_tclsh(
        "8.6",
        &cases(&[
            (
                "proc p {} {try {error x} on error {m o} {return $m$o}}\np",
                &[],
            ),
            (
                "proc p {} {try {error x} on error {m} {return $o}}\np",
                &[(1, 47)],
            ),
        ]),
    );
}

#[test]
fn w210_dict_with_binds_the_keys_the_dictionary_holds() {
    check_against_tclsh(
        "8.6",
        &cases(&[
            ("proc p {d} {dict with d {return $a}}\np {a 1}", &[]),
            ("proc p {d} {dict with d {}; return $a}\np [list a 1]", &[]),
            ("set d [list a 1]\ndict with d {puts $a}", &[]),
            (
                "proc p {} {set d {a 1}; dict with d {return $b}}\np",
                &[(1, 45)],
            ),
            (
                "proc p {} {set d {x {a 1}}; dict with d x {return $b}}\np",
                &[(1, 51)],
            ),
            (
                "proc p {} {set d {a 1}; dict unset d a; dict with d {return $a}}\np",
                &[(1, 61)],
            ),
        ]),
    );
}

#[test]
fn w210_a_return_in_a_namespace_script_ends_the_procedure() {
    check_against_tclsh(
        "8.4",
        &cases(&[(
            "proc p {} {\nnamespace eval n {return inner}\nreturn $x\n}\np",
            &[],
        )]),
    );
}

#[test]
fn w210_follows_the_phases_and_constraints_of_a_test() {
    let rows: [(&str, &[(u64, u64)]); 7] = [
        ("test t1 {d} -body {puts $s}", &[(3, 25)]),
        (
            "test t1 {d} -setup {set f 1} -body {set g 2} -cleanup {puts $f$g; unset f g} -result 2",
            &[],
        ),
        (
            "test t1 {d} -setup {set f 1} -body {set g 2} -cleanup {unset f g} -result 2\n\
             test t2 {d} -body {puts $f}",
            &[(4, 25)],
        ),
        (
            "testConstraint net [info exists ::env(TCL_LSP_ABSENT)]\n\
             if {[testConstraint net]} {set sock 1}\n\
             test t1 {d} -constraints net -body {puts $sock}",
            &[],
        ),
        (
            "testConstraint net [info exists ::env(TCL_LSP_ABSENT)]\n\
             if {[testConstraint net]} {set sock 1}\n\
             test t1 {d} -body {puts $sock}",
            &[(5, 25)],
        ),
        (
            "testConstraint net 0\n\
             test t1 {d} -constraints net -body {set s 1} -result 1\n\
             test t2 {d} -constraints net -body {puts $s}",
            &[],
        ),
        (
            "testConstraint net 0\n\
             test t1 {d} -constraints net -body {set s 1} -result 1\n\
             test t2 {d} -body {puts $s}",
            &[(5, 25)],
        ),
    ];
    let cases: Vec<_> = rows
        .iter()
        .map(|&(body, expected)| (format!("{TCLTEST}{body}\n"), expected.to_vec()))
        .collect();
    check_against_tclsh("8.4", &cases);
}

#[test]
fn w210_counts_a_helper_called_on_every_path_of_a_caught_script() {
    let helper = "proc h {n} {upvar 1 $n v; set v 1}\nproc same {n} {string length $n}\n";
    let caught = |call: &str| {
        format!("{helper}catch {{if {{[clock seconds]}} {{{call}}} else {{{call}}}}}\nputs $a\n")
    };
    check_against_tclsh(
        "8.6",
        &[(caught("h a"), vec![]), (caught("same a"), vec![(4, 6)])],
    );
}

#[test]
fn w210_reports_a_read_once() {
    let source = "proc d {s} {\n    switch -regexp -matchvar mv -- $s {\n        {(a)(b)} { return [lindex $mv 1] }\n    }\n    return no\n}\nputs [d ab]\n";
    assert!(w210_positions(source, "tcl8.6").len() < 2);
}

#[test]
fn w210_leaves_a_called_procedures_reads_to_that_procedure() {
    let call = "puts [f k[clock seconds]=1]\n";
    let cases = [
        "if {[regexp {^(\\w+)=} $s all k]} { return $k }",
        "if {[scan $s {k%d} k] == 1} { return $k }",
        "switch -regexp -matchvar mv -- $s { {^(\\w+)=} { return [lindex $mv 1] } }",
    ]
    .map(|body| {
        (
            format!("proc f {{s}} {{ {body}; return {{}} }}\n{call}"),
            vec![],
        )
    });
    check_against_tclsh("8.5", &cases);
}

#[test]
fn w210_keeps_a_local_set_before_a_global_script() {
    let helper =
        |script: &str| format!("proc h {{}} {{set v 10; uplevel #0 {script}; string length $v}}\n");
    check_against_tclsh(
        "8.4",
        &[(helper("{set u 9}"), vec![]), (helper("{puts hi}"), vec![])],
    );
    assert_eq!(
        w210_positions(
            "proc h {} {uplevel #0 {set v 9}; string length $v}\n",
            "tcl8.6"
        ),
        [(1, 48)]
    );
}

#[test]
fn w210_follows_what_a_matched_switch_arm_stores() {
    let switch = |options: &str, arms: &str, after: &str| {
        format!(
            "proc f {{s}} {{\nswitch -regexp {options} -- $s {{ {arms} }}\n{after}\n}}\nf k[clock seconds]=1\n"
        )
    };
    let both = "-matchvar mv -indexvar iv";
    check_against_tclsh(
        "8.5",
        &[
            (switch(both, "{^k} { puts $mv$iv }", ""), vec![]),
            (switch(both, "{^z} { } default { puts $mv }", ""), vec![]),
            (switch(both, "{^z} { } default { }", "puts $mv"), vec![]),
            (switch(both, "{^z} { }", "puts $mv"), vec![(3, 6)]),
            (switch("", "{^k} { puts $mv }", ""), vec![(2, 37)]),
        ],
    );
}

#[test]
fn w210_a_loop_over_a_name_list_sets_the_names_it_lists_2960() {
    let init = "proc init {names value} {foreach n $names {upvar 1 $n v; set v $value}}\n";
    let defaulted = "proc init {{names {a b}}} {foreach n $names {upvar 1 $n v; set v 1}}\n";
    let sources = [
        (
            format!("{init}proc p {{}} {{init {{x y}} 1; return $y}}\np"),
            vec![],
        ),
        (
            format!("{init}proc p {{}} {{init {{x y}} 1; return $z}}\np"),
            vec![(2, 33)],
        ),
        (
            format!("{init}proc p {{l}} {{init $l 1; return $x}}\np x"),
            vec![],
        ),
        (
            format!("{init}init {{x y}} 1\nputs $y\nputs $z"),
            vec![(4, 6)],
        ),
        (
            format!("{defaulted}proc p {{}} {{init; return $b}}\np"),
            vec![],
        ),
        (
            format!("{defaulted}proc p {{}} {{init; return $c}}\np"),
            vec![(2, 25)],
        ),
    ];
    check_against_tclsh("8.4", &sources);
}

#[test]
fn w210_a_helper_in_a_caught_script_may_have_set_the_name_3084() {
    let script = |helper: &str, body: &str| {
        format!("proc h {{n}} {{{helper}}}\nproc p {{}} {{{body}; return $a}}\np")
    };
    let sets = "upvar 1 $n v; set v [pid]";
    check_against_tclsh(
        "8.4",
        &[
            (script(sets, "catch {h a}"), vec![]),
            (
                script(
                    "upvar 1 $n v; if {$n == {b}} {error x}; set v 1",
                    "catch {h a}",
                ),
                vec![],
            ),
            (
                script("upvar 1 $n v; set v 1; error x", "catch {h a}"),
                vec![],
            ),
            (
                script("upvar 1 $n v; error x; set v 1", "catch {h a}"),
                vec![(2, 32)],
            ),
            (
                script("upvar 1 $n v; return -code error x", "catch {h a}"),
                vec![(2, 32)],
            ),
            (script(sets, "catch {error x; h a}"), vec![(2, 41)]),
            (script(sets, "catch {h a}; unset a"), vec![(2, 41)]),
            (script(sets, "catch {h b}"), vec![(2, 32)]),
        ],
    );
}

#[test]
fn w210_a_helper_that_fails_first_sets_nothing_3470() {
    let script = |helper: &str, call: &str| {
        format!(
            "proc bad {{}} {{ error no }}\nproc h {{n {{m 0}}}} {{ {helper} }}\n\
             proc p {{}} {{\n    catch {{{call}}}\n    puts $a\n}}\np"
        )
    };
    let sets = "upvar 1 $n v; set v 1";
    check_against_tclsh(
        "8.4",
        &[
            (script(&format!("bad; {sets}"), "h a"), vec![(5, 10)]),
            (script(sets, "h a [error x]"), vec![(5, 10)]),
            (script(sets, "h a"), vec![]),
            (script(&format!("{sets}; bad"), "h a"), vec![]),
            (script(&format!("catch {{bad}}; {sets}"), "h a"), vec![]),
        ],
    );
}

#[test]
fn w210_reads_near_a_script_that_may_not_run_3404() {
    check_w210(&[
        ("proc p {x} { puts $b; puts [if 1 $x] }", vec![(1, 19)]),
        (
            "proc p {x} { puts $b; puts [switch a [list a {set b 1}]] }",
            vec![(1, 19)],
        ),
        (
            "proc p {} { puts [if 0 {regexp a a zz}]$zz }",
            vec![(1, 40)],
        ),
    ]);
}

#[test]
fn w210_a_template_that_runs_no_commands_sets_nothing_3466() {
    let template = |options: &str| {
        format!("proc p {{}} {{\n    subst {options} {{[set i 7]}}\n    puts $i\n}}\np\n")
    };
    check_against_tclsh(
        "8.4",
        &[
            (template("-nocommands"), vec![(3, 10)]),
            (template(""), vec![]),
        ],
    );
}

#[test]
fn w210_a_caught_existence_query_reads_nothing_3467() {
    check_against_tclsh(
        "8.4",
        &[("catch {info exists x} h\nputs $h\n".to_owned(), vec![])],
    );
}

#[test]
fn w210_a_script_run_after_a_checked_catch_reads_what_it_set() {
    let run = |tested: &str| {
        format!(
            "proc p {{}} {{\n    if {{[catch {{set a [list set b 1]}}]}} {tested}\n    eval $a\n}}\np\n"
        )
    };
    check_against_tclsh("8.4", &[(run("return"), vec![]), (run("{return}"), vec![])]);
}
