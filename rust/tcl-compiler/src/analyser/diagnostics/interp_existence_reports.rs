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

//! W140 on `interp eval` into a child that cannot exist (#2911, #3551), with
//! the programs of the same fix on the `work` branch (PR 3583).
//!
//! Tcl 8.4 to 9.1 (8.6 and later for `try`) raise `could not find interpreter` at each line given here,
//! and runs the programs without one to their end, except where a test says so.

use super::release_diagnostic_reports::w140_lines;
use crate::analyser::Analyser;
use tcl_core_types::DiagCode;

const DROP: &str = "interp create c\nproc drop {} {interp delete c}\n";
const EVAL: &str = "interp eval c {set y 1}";

fn check(programs: &[(String, &[usize])]) {
    for (source, lines) in programs {
        assert_eq!(w140_lines(source), *lines, "{source}");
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

#[test]
fn the_message_says_whether_the_file_creates_the_child() {
    let state = |source: &str| {
        let result = Analyser::new().analyse(source, "tcl8.6");
        let report = result.diagnostics.iter().find(|d| d.code == DiagCode::W140);
        report.expect(source).message.clone()
    };
    for (source, expected) in [
        (format!("{EVAL}\n"), "is never created in this file"),
        (
            format!("{EVAL}\ninterp create c\n"),
            "is not created before this call",
        ),
        (
            format!("{DROP}drop\nif 1 {{{EVAL}}}\n"),
            "is deleted before this call",
        ),
    ] {
        assert!(state(&source).contains(expected), "{source}");
    }
}

#[test]
fn a_name_that_tcl_chooses_covers_only_its_own_pattern() {
    check(&[
        ("interp eval interp0 {set y 1}\n".into(), &[1]),
        (
            "interp create\ninterp delete interp0\ninterp eval interp0 {set y 1}\n".into(),
            &[3],
        ),
        ("interp create\ninterp eval other {set y 1}\n".into(), &[2]),
        (
            "proc new {} {interp create}\nnew\ninterp eval interp0 {set y 1}\n".into(),
            &[],
        ),
    ]);
}

#[test]
fn a_script_that_may_not_start_or_may_create_the_child_is_left_alone() {
    for eval in [
        format!("if 0 {{{EVAL}}}"),
        format!("if {{$argc}} {{{EVAL}}}"),
        format!("foreach i {{}} {{{EVAL}}}"),
        format!("foreach i $argv {{{EVAL}}}"),
        format!("foreach i {{1 2}} {{catch {{{EVAL}}}; catch {{interp create c}}}}"),
        format!("if 1 {{interp create c; {EVAL}}}"),
        format!("namespace eval n {{interp create c; {EVAL}}}"),
        format!("catch {{interp create c; {EVAL}}}"),
    ] {
        check(&[(format!("{DROP}drop\n{eval}\n"), &[])]);
    }
}

#[test]
fn issue_3608_a_deletion_reaches_an_eval_in_a_script_that_surely_runs() {
    for eval in [
        format!("switch a {{a {{{EVAL}}}}}"),
        format!("switch -- b {{a {{}} b - d {{{EVAL}}}}}"),
        format!("switch b {{a {{}} default {{{EVAL}}}}}"),
        format!("switch -glob abc {{a* {{{EVAL}}}}}"),
        format!("switch a a {{{EVAL}}}"),
        format!("try {{set q 1}} finally {{{EVAL}}}"),
        format!("try {{error x}} on error {{}} {{set q 1}} finally {{{EVAL}}}"),
        format!("set r [catch {{{EVAL}}} m]"),
        format!("set r [catch {{ {EVAL}; set z 1 }} m o]"),
        format!("if {{[catch {{{EVAL}}} m]}} {{puts $m}}"),
        format!("if {{![catch {{{EVAL}}}] && 1}} {{}}"),
        format!("if 1 {{set r [catch {{{EVAL}}}]}}"),
    ] {
        check(&[
            (format!("{DROP}drop\n{eval}\n"), &[4]),
            (
                format!("proc p {{}} {{\ninterp create c\ninterp delete c\n{eval}\n}}\np\n"),
                &[4],
            ),
            (format!("{DROP}{eval}\ndrop\n"), &[]),
            (format!("{DROP}if {{$argc}} {{drop}}\n{eval}\n"), &[]),
            (format!("{DROP}drop\ninterp create c\n{eval}\n"), &[]),
        ]);
    }
}

#[test]
fn issue_3608_a_script_that_may_not_run_or_finds_a_new_child_is_left_alone() {
    let new = "proc new {} {interp create c; return 1}\n";
    for eval in [
        format!("switch b {{a {{{EVAL}}}}}"),
        format!("switch $argc {{1 {{{EVAL}}}}}"),
        format!("switch [new] {{1 {{{EVAL}}}}}"),
        format!("switch a {{a {{interp create c; {EVAL}}}}}"),
        format!("try {{interp create c}} finally {{{EVAL}}}"),
        format!("try {{new}} finally {{{EVAL}}}"),
        format!("try {{error x}} on error {{}} {{new}} finally {{{EVAL}}}"),
        format!("try {{set q 1}} finally {{new; {EVAL}}}"),
        format!("set r [catch {{new; {EVAL}}} m]"),
        "if {![catch {interp eval c {}}]} {interp eval c {set y 1}}".to_owned(),
        format!("set r [catch {{if 0 {{{EVAL}}}}} m]"),
        format!("set r [catch {{{EVAL}}} [new]]"),
        format!("set r([new]) [catch {{{EVAL}}}]"),
        format!("set r [new][catch {{{EVAL}}}]"),
        format!("if {{$argc && [catch {{{EVAL}}}]}} {{}}"),
        format!("if {{[new] && [catch {{{EVAL}}}]}} {{}}"),
        format!("if {{!$argc}} {{}} elseif {{[catch {{{EVAL}}}]}} {{}}"),
    ] {
        check(&[(format!("{DROP}{new}drop\n{eval}\n"), &[])]);
    }
}

/// Issue #3607: a loop body runs again after the commands written below the
/// eval, unless its first pass has already run the eval and failed.
#[test]
fn a_loop_that_creates_the_child_for_its_next_pass_is_left_alone_3607() {
    let deleted = "proc new {} {interp create c}\ninterp create c\ninterp delete c\n";
    let late = format!("if {{$i == 2}} {{{EVAL}}}");
    let after = |body: &str| format!("{deleted}foreach i {{1 2}} {{{body}}}\n");
    check(&[
        (after(&format!("{late}; catch {{interp create c}}")), &[]),
        (after(&format!("{late}; catch {{new}}")), &[]),
        (
            after(&format!(
                "switch $i {{2 {{{EVAL}}}}}; catch {{interp create c}}"
            )),
            &[],
        ),
        (
            after(&format!(
                "if {{$i == 2}} {{{EVAL}; continue}}; interp create c"
            )),
            &[],
        ),
        (
            after(&format!(
                "namespace eval n {{{late}}}; catch {{interp create c}}"
            )),
            &[],
        ),
        (
            format!("{deleted}for {{set i 0}} {{$i < 2}} {{{EVAL}; incr i}} {{catch {{new}}}}\n"),
            &[],
        ),
        (
            format!("{deleted}set i 0\nwhile {{[incr i] < 3}} {{{late}; catch {{new}}}}\n"),
            &[],
        ),
        (after(&late), &[4]),
        (after(&format!("{EVAL}; interp create c")), &[4]),
        (
            after(&format!("catch {{{EVAL}}}; catch {{interp create c}}")),
            &[4],
        ),
        (after(&format!("if 1 {{{EVAL}}}; interp create c")), &[4]),
        (
            after(&format!(
                "if {{$i == 1}} {{continue}}; {EVAL}; interp create c"
            )),
            &[4],
        ),
        (
            format!("{deleted}foreach i {{1 2}} {{{late}}}\ninterp create c\n"),
            &[4],
        ),
    ]);
}

/// v2.2.7 gave these. A body that deletes the child leaves none for the rest
/// of that body, and its deletion says nothing about what follows the body.
#[test]
fn a_deletion_in_a_loop_or_branch_holds_to_the_end_of_that_body() {
    let created = "interp create c\n";
    let looped = |body: &str| format!("{created}foreach i {{1 2}} {{\n{body}\n}}\n");
    check(&[
        (looped(&format!("interp delete c\n{EVAL}")), &[4]),
        (looped(&format!("catch {{interp delete c}}\n{EVAL}")), &[4]),
        (
            looped(&format!(
                "catch {{interp create c}}\ncatch {{interp delete c}}\nif {{$i == 2}} {{{EVAL}}}"
            )),
            &[5],
        ),
        (
            format!("{created}if {{$argc}} {{\ninterp delete c\n{EVAL}\n}}\n"),
            &[4],
        ),
        (
            looped(&format!("interp delete c\ninterp create c\n{EVAL}")),
            &[],
        ),
        (
            looped(&format!(
                "interp delete c\nif {{$i}} {{interp create c}}\n{EVAL}"
            )),
            &[],
        ),
        (
            looped(&format!("catch {{foo; interp delete c}}\n{EVAL}")),
            &[],
        ),
        (
            looped(&format!("if {{$i == 3}} {{interp delete c}}\n{EVAL}")),
            &[],
        ),
        (
            format!("{created}if {{$argc}} {{interp delete c}}\n{EVAL}\n"),
            &[],
        ),
        (
            format!("{created}if {{$argc}} {{interp delete c}} else {{{EVAL}}}\n"),
            &[],
        ),
        (
            format!("if {{$argc}} {{interp create c; interp delete c; interp create c}}\n{EVAL}\n"),
            &[],
        ),
        (
            format!(
                "if {{$argc}} {{interp create c}}\nif {{$argc > 1}} {{interp delete c}}\n{EVAL}\n"
            ),
            &[],
        ),
        (
            looped(&format!(
                "catch {{interp delete c}}\nif {{$i == 2}} {{{EVAL}}}\ncatch {{interp create c}}"
            )),
            &[4],
        ),
        (
            looped(&format!(
                "catch {{interp delete c}}\nforeach j {{1 2}} {{if {{$j == 2}} {{{EVAL}}}; catch {{interp create c}}}}"
            )),
            &[],
        ),
    ]);
}
