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

//! W140 on `interp eval` into a child that cannot exist (#2911, #3551).
//!
//! tclsh 8.6.18 raises `could not find interpreter` at each line given here,
//! and runs the programs without one to their end, except where a test says so.

use super::*;

const DROP: &str = "interp create c\nproc drop {} {interp delete c}\n";
const EVAL: &str = "interp eval c {set y 1}";

fn reported_lines(source: &str) -> Vec<u64> {
    let args = ["diag", "--json", "--dialect", "tcl8.6", "--source", source];
    let report: serde_json::Value =
        serde_json::from_slice(&run_tcl_allow_failure(&args)).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|finding| finding["code"] == "W140")
        .map(|finding| finding["line"].as_u64().expect("a line"))
        .collect()
}

fn check(programs: &[(String, &[u64])]) {
    for (source, lines) in programs {
        assert_eq!(&reported_lines(source), lines, "{source}");
    }
}

/// The evaluation inside each command that surely runs it.
fn wrapped() -> [String; 7] {
    [
        EVAL.to_owned(),
        format!("if 1 {{{EVAL}}}"),
        format!("while 1 {{{EVAL}; break}}"),
        format!("foreach i {{1 2}} {{{EVAL}}}"),
        format!("catch {{{EVAL}}}"),
        format!("try {{{EVAL}}} finally {{}}"),
        format!("namespace eval n {{{EVAL}}}"),
    ]
}

#[test]
fn issue_3551_a_called_deletion_reaches_an_eval_in_any_body() {
    for eval in wrapped() {
        check(&[
            (format!("{DROP}drop\n{eval}\n"), &[4]),
            (
                format!("proc p {{}} {{\ninterp create c\ninterp delete c\n{eval}\n}}\np\n"),
                &[4],
            ),
        ]);
    }
    check(&[(format!("{DROP}if 1 {{drop}}\n{EVAL}\n"), &[4])]);
}

#[test]
fn issue_3551_a_deletion_that_has_not_run_is_no_deletion() {
    for eval in wrapped() {
        check(&[
            (format!("{DROP}{eval}\n"), &[]),
            (format!("{DROP}{eval}\ndrop\n"), &[]),
            (format!("{DROP}drop\ninterp create c\n{eval}\n"), &[]),
        ]);
    }
    check(&[
        (format!("{DROP}if 0 {{drop}}\n{EVAL}\n"), &[]),
        (format!("{DROP}drop\nif 0 {{{EVAL}}}\n"), &[]),
    ]);
}

#[test]
fn a_procedure_removes_the_child_only_where_it_surely_deletes_it() {
    let calls = |body: &str| format!("interp create c\nproc drop {{}} {{{body}}}\ndrop\n{EVAL}\n");
    check(&[
        (calls("puts hi; interp delete c"), &[4]),
        (calls("set i [interp delete c]"), &[4]),
        (calls("catch {interp delete c}"), &[4]),
        (calls("set m [catch {interp delete c}]"), &[4]),
        (calls("set m {catch {interp delete c}}"), &[]),
        (
            calls("set m [catch {interp delete c; interp create c}]"),
            &[],
        ),
        (calls("interp delete c; interp create c"), &[]),
        (calls("if {[info exists ::go]} {interp delete c}"), &[]),
        (
            calls("if {![info exists ::go]} {return}; interp delete c"),
            &[],
        ),
        (calls("set x [return]; interp delete c"), &[]),
        (calls("catch {error e; interp delete c}"), &[]),
        (calls("proc other {} {interp delete c}"), &[]),
    ]);
}

#[test]
fn a_child_that_hidden_code_may_create_again_is_left_alone() {
    let between = |code: &str| {
        format!("{DROP}proc new args {{interp create c}}\n{code}\ndrop\nset v 1\nupdate\n{EVAL}\n")
    };
    check(&[
        (between(""), &[8]),
        (between("after 0 new"), &[]),
        (between("after 0 {interp create c}"), &[]),
        (between("trace add variable v write new"), &[]),
        (between("trace add execution drop leave new"), &[]),
        (between("interp alias {} set {} new"), &[]),
        (between("rename drop old; proc drop {} {}"), &[]),
        (between("eval [list proc drop {} {}]"), &[]),
    ]);
}

#[test]
fn a_question_about_the_child_guards_the_eval() {
    check(&[
        (
            format!("{DROP}drop\nif {{[interp exists c]}} {{{EVAL}}}\n"),
            &[],
        ),
        (
            format!(
                "{DROP}drop\nif {{[llength [info commands [string index abc 2]]]}} {{{EVAL}}}\n"
            ),
            &[],
        ),
        (
            format!(
                "{DROP}drop\nforeach i {{1 2}} {{if {{$i == 2}} {{{EVAL}}}; catch {{interp create c}}}}\n"
            ),
            &[],
        ),
    ]);
}

#[test]
fn a_child_created_too_late_or_by_nobody_is_reported() {
    check(&[
        (format!("{EVAL}\n"), &[1]),
        (format!("{EVAL}\ninterp create c\n"), &[1]),
        (
            format!("proc new {{}} {{interp create c}}\nnew\n{EVAL}\n"),
            &[],
        ),
    ]);
}

#[test]
fn a_creation_that_names_no_child_is_read_as_one() {
    check(&[
        (
            "catch {interp create a b}\ninterp eval a {set y 1}\n".into(),
            &[2],
        ),
        (
            "interp create -safe\ninterp eval -safe {set y 1}\n".into(),
            &[2],
        ),
        ("interp create\ninterp eval interp0 {set y 1}\n".into(), &[]),
        (
            "set i [interp create]\ninterp eval interp0 {set y 1}\n".into(),
            &[],
        ),
    ]);
}

/// tclsh raises here. A creator in a procedure nothing calls still keeps W140
/// quiet, since code outside the document may call it first.
#[test]
fn an_uncalled_creator_keeps_the_warning_quiet() {
    check(&[(format!("proc new {{}} {{interp create c}}\n{EVAL}\n"), &[])]);
}

#[test]
fn a_child_created_again_by_the_same_command_is_there() {
    let setup = "interp create c\nproc new {} {interp create c}\n";
    let after = |command: &str| format!("{setup}{command}\n{EVAL}\n");
    check(&[
        (after("catch {interp delete c}"), &[4]),
        (after("catch {interp delete c; new}"), &[]),
        (after("set m [catch {interp delete c; new}]"), &[]),
        (after("try {interp delete c} on error {} {}"), &[4]),
        (after("try {interp delete c; new} on error {} {}"), &[]),
        (
            after("try {interp delete c; error e} on error {} {new}"),
            &[],
        ),
        (
            after("try {interp delete c; error e} on error {} {interp create c}"),
            &[],
        ),
        (
            after("try {interp delete c} finally {interp create c}"),
            &[],
        ),
        (after("try {interp delete c} finally {new}"), &[]),
        (after("try {set v 1} finally {interp delete c}"), &[4]),
    ]);
}

#[test]
fn a_brace_in_a_word_does_not_hide_a_substitution() {
    for word in [
        "\"{[drop]\"",
        "\"a{b [drop] }\"",
        "a{[drop]",
        "\"}[drop]\"",
        "\"\\{ [drop]\"",
        "[list \"{\" [drop]]",
        "$::tcl_platform(platform[drop])",
        "\"$::tcl_platform(platform[drop])\"",
    ] {
        check(&[(format!("{DROP}set x {word}\n{EVAL}\n"), &[4])]);
    }
    for word in [
        "{[drop]}",
        "[list {a [drop]} b]",
        "\\[drop\\]",
        "${::tcl_platform(platform)}[list {[drop]}]",
    ] {
        check(&[(format!("{DROP}lappend x {word}\n{EVAL}\n"), &[])]);
    }
}

/// tclsh 8.6 raises or catches `could not find interpreter "c"` in the first
/// group and runs the second.
#[test]
fn issue_3608_an_arm_or_a_substituted_catch_that_surely_runs_is_read() {
    for eval in [
        format!("switch a {{a {{{EVAL}}}}}"),
        format!("switch -exact -- b {{a {{set q 1}} b - e {{{EVAL}}}}}"),
        format!("switch z {{a {{set q 1}} default {{{EVAL}}}}}"),
        format!("try {{set q 1}} finally {{{EVAL}}}"),
        format!("set r [catch {{{EVAL}}} m]"),
        format!("if {{[catch {{{EVAL}}} m]}} {{puts $m}}"),
        format!("if {{![catch {{{EVAL}}} m]}} {{puts $m}}"),
    ] {
        check(&[(format!("{DROP}drop\n{eval}\n"), &[4])]);
    }
    for eval in [
        format!("switch b {{a {{{EVAL}}}}}"),
        format!("set v b\nswitch $v {{a {{{EVAL}}}}}"),
        format!("switch -glob ab {{a* {{set q 1}} ab {{{EVAL}}}}}"),
        format!("switch a {{a {{interp create c; {EVAL}}}}}"),
        format!("set r [catch {{interp create c; {EVAL}}} m]"),
        format!("if {{0 && [catch {{{EVAL}}} m]}} {{puts $m}}"),
        format!("if {{[info exists zz] && [catch {{{EVAL}}} m]}} {{puts $m}}"),
        format!("set r [if 0 {{{EVAL}}}]"),
    ] {
        check(&[(format!("{DROP}drop\n{eval}\n"), &[])]);
    }
}
