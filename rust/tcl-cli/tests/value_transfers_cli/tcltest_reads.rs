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

//! W210 inside the scripts of a tcltest `test`: eager words, earlier tests and what each phase leaves set.

use super::read_shapes::{TCLTEST, check_against_tclsh};
use super::*;

fn check_tcltest_reads(body: &str, expected: &[(u64, u64)]) {
    let source = format!("package require tcltest\nnamespace import ::tcltest::*\n{body}\n");
    let qualified = source.replace("test t", "::tcltest::test t");
    let qualified_expected: Vec<_> = expected
        .iter()
        .map(|&(line, column)| (line, column + 11))
        .collect();
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        assert_eq!(
            w210_positions(&source, &dialect),
            expected,
            "{dialect}: {source}"
        );
        assert_eq!(
            w210_positions(&qualified, &dialect),
            qualified_expected,
            "{dialect}: {qualified}"
        );
    }
}

#[test]
fn w210_tcltest_does_not_read_future_bindings_3105() {
    check_tcltest_reads("test t1 {d} -body {puts $x}\nset x 1", &[(3, 25)]);
    check_tcltest_reads("set x 1\ntest t1 {d} -body {puts $x}", &[]);
}

#[test]
fn w210_later_tests_follow_every_unset_between_3145() {
    // Before 8.5, `incr` reads its variable.
    let incremented = "set n 1\ntest a d -body {set r 1}\ntest b d -body {incr r}\nincr n\ntest c$n d -body {incr r}";
    let tests = |script: &str| {
        format!("package require tcltest\nnamespace import ::tcltest::*\n{script}\n")
    };
    check_w210(&[
        (
            tests(
                "set i 1\ntest a$i d -body {unset i}\ntest b d -constraints none -body {set i 2}\ntest c$i d -body {}",
            ),
            vec![(6, 7)],
        ),
        (
            tests("set i 1\ntest a$i d -body {unset ::i; set i 3}\ntest c$i d -body {}"),
            vec![],
        ),
        (tests(incremented), vec![]),
        (
            tests("set i 1\ntest a$i d -body {unset ::i}\ntest c$i d -body {}"),
            vec![(5, 7)],
        ),
    ]);
}

#[test]
fn w210_later_tests_keep_the_places_earlier_ones_leave_3145() {
    let tests = |body: &str| format!("package require tcltest\n{body}\n");
    let t = "::tcltest::test";
    let silent = [
        format!("set i 1\n{t} a$i d -body {{}}\n{t} b$i d -body {{}}"),
        format!(
            "set n 5\nforeach i {{1 2}} {{\n{t} a$i.$n d -body {{}}\n{t} b$i.$n d -body {{}}\n}}\n{t} c$n d -body {{}}"
        ),
        format!("set i 1\nset j 1\n{t} a$i d -body {{unset j}}\n{t} b$i d -body {{}}"),
        format!("set i 1\n{t} a$i d -body {{unset i; set i 2}}\n{t} b$i d -body {{}}"),
        format!("set a(k) 1\n{t} a d -body {{}}\n{t} b$a(k) d -body {{}}"),
    ];
    let warns = [
        (
            format!("set i 1\n{t} a$i d -body {{unset i}}\n{t} b$i d -body {{}}"),
            (4, 18),
        ),
        (
            format!("set i 1\n{t} a$i d -body {{}} -cleanup {{unset i}}\n{t} b$i d -body {{}}"),
            (4, 18),
        ),
        (
            format!("set i 1\n{t} a$i d -body {{}}\nunset i\n{t} b$i d -body {{}}"),
            (5, 18),
        ),
        (
            format!("set a(k) 1\n{t} a d -body {{unset a(k)}}\n{t} b$a(k) d -body {{}}"),
            (4, 18),
        ),
    ];
    let cases: Vec<_> = silent
        .iter()
        .map(|source| (tests(source), vec![]))
        .chain(warns.iter().map(|(source, at)| (tests(source), vec![*at])))
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_the_root_frame_has_one_variable_for_both_spellings_3249() {
    let tests = |setup: &str| {
        format!("package require tcltest\n{setup}\n::tcltest::test t d -body {{\nputs $x\n}}\n")
    };
    let earlier = |body: &str| tests(&format!("::tcltest::test s d -body {{{body}}}"));
    let silent = [
        tests("set ::x 1"),
        tests("lappend ::x 1"),
        tests("if {![info exists ::x]} return"),
        tests("::tcltest::test s d -setup {set ::x 1} -body {}"),
        tests("namespace import ::tcltest::*\ntest s d {set ::x 1} 1"),
        earlier("set ::x 1"),
        earlier("set ::x 0; incr ::x"),
        earlier("if {1} {set ::x 1}"),
        earlier("catch {set ::x 1}"),
        earlier("set ::x 1; unset x; set ::x 2"),
    ];
    let warns = [
        tests(""),
        tests("set ::y 1"),
        tests("set ::q::x 1"),
        tests("if {$argc} {set ::x 1}"),
        tests("set ::x 1; unset ::x"),
        earlier("set ::y 1"),
        earlier("set ::x 1; unset ::x"),
        earlier("set ::x 1; unset x"),
        earlier("set x 1; unset ::x"),
        tests("::tcltest::test s d -body {set ::x 1}\nunset ::x").replacen(
            "package require tcltest\n",
            "package require tcltest;",
            1,
        ),
    ];
    let body = |body: &str, at: Vec<(u64, u64)>| {
        (
            format!("package require tcltest\n::tcltest::test t d -body {{\n{body}\n}}\n"),
            at,
        )
    };
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|source| (source, vec![(4, 6)])))
        .chain([
            body("set ::x 1; puts $x", vec![]),
            body("set ::x(a) 1; puts $x(a)", vec![]),
            body("set x 1; puts $::x", vec![]),
            body("if {[info exists ::x]} {puts $x}", vec![]),
            body("if {![info exists ::x]} {puts $x}", vec![(3, 31)]),
            body("set :::x 1; puts $x", vec![]),
            body("puts $x; set ::x 1", vec![(3, 6)]),
            body("set ::x 1; unset ::x; puts $x", vec![(3, 28)]),
            body("set ::x 1; if {$argc} {unset ::x}; puts $::x", vec![(3, 41)]),
            body("set ::x 1; if {$argc} {unset ::x; set ::x 2}; puts $::x", vec![]),
            body("if {$argc} {set ::x 1}; puts $::x", vec![]),
            body("set ::a(k) 1; if {$argc} {unset ::a; set ::a(k) 2}; puts $::a(k)", vec![]),
            // A loop condition reads either spelling's value.
            body("set ::go 0; while {$::go} {set z 1}; puts $z", vec![(3, 43)]),
            body("set go 0; while {$::go} {set z 1}; puts $z", vec![(3, 41)]),
            body("for {set ::i 0} {$::i < 3} {incr ::i} {set z 1}; puts $z", vec![]),
            // A procedure's `x` is its own.
            (
                "package require tcltest\nproc p {} {\nset ::x 1\n::tcltest::test t d -body {puts $x}\n}\np\n"
                    .to_owned(),
                vec![(4, 33)],
            ),
        ])
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_tcltest_counts_one_run_of_a_script() {
    for body in [
        "if {$i} {unset i}",
        "if {$i} {puts x}; unset i",
        "puts $i; unset i",
    ] {
        check_tcltest_reads(&format!("set i 1\ntest t1 {{d}} -body {{{body}}}"), &[]);
    }
    check_tcltest_reads("set i 1\ntest t1 {d} -body {unset i; puts $i}", &[(4, 34)]);
}

#[test]
fn w210_tcltest_does_not_count_on_an_unset_a_constraint_governs() {
    let skipped = "set i 1\ntest t1$i {d} -constraints none -body {unset i}";
    check_tcltest_reads(&format!("{skipped}\nputs $i"), &[]);
    check_tcltest_reads(&format!("{skipped}\ntest t2 {{d}} -body {{puts $i}}"), &[]);
    check_tcltest_reads(
        "set i 1\ntest t1 {d} -body {unset i}\ntest t2 {d} -body {puts $i}",
        &[(5, 25)],
    );
}

/// The header most of Tcl's own test files start with. After it, `test` may
/// be a command the module cannot name, so no read below has an SSA form.
const CONDITIONAL_TCLTEST: &str = "if {[lsearch [namespace children] ::tcltest] == -1} {\n\
     package require tcltest 2\nnamespace import -force ::tcltest::*\n}\n";

#[test]
fn w210_reads_after_a_conditional_tcltest_import() {
    let cases: Vec<_> = [
        // A word that spells the name is no read of it.
        (
            "test a {d} -body {list one two}\ntest b {d} -body {list {one $two}}",
            vec![],
        ),
        (
            "test a {d} -body {catch {foreach i j k l} msg}\ntest b {d} -body {proc f {} {set l 1; return $l}}",
            vec![],
        ),
        (
            "test a {d} -body {catch {set x y z}}\ntest b {d} -body {set x 1; puts $x}",
            vec![],
        ),
        // Nor is one the script never reaches.
        ("test a {d} -body {while {$argc} {break; puts $i}}", vec![]),
        ("test a {d} -body {while {$argc} {puts $i; break}}", vec![(5, 39)]),
        // The errors `catch` records.
        ("test a {d} -body {list [catch join msg] $msg $errorCode}", vec![]),
        // Set outside the scripts, by a procedure, or by a package.
        ("catch {set lib 1}\ntest a {d} -body {puts $lib}", vec![]),
        ("catch {set ::lib 1}\ntest a {d} -body {puts $::lib}", vec![]),
        ("test a {d} -body {proc f {} {append ::x 1}; list [f] $x}", vec![]),
        (
            "test a {d} -body {proc f {} {append x 1}; list [f] $x}",
            vec![(5, 52)],
        ),
        (
            "package require opt\ntest a {d} -body {puts $::tcl::OptDescN}",
            vec![],
        ),
        // Set in a caller two frames up.
        (
            "proc a {} {b; puts $x}\nproc b {} {c}\nproc c {} {uplevel 2 set x 1}\na",
            vec![],
        ),
        (
            "proc a {} {b; puts $x}\nproc b {} {c}\nproc c {} {uplevel 2 set y 1}\na",
            vec![(5, 20)],
        ),
        // Set by words an expanded list supplies.
        (
            "proc p {} {catch {*}{{info frame 0} res}; return $res}",
            vec![],
        ),
    ]
    .into_iter()
    .map(|(text, at)| (format!("{CONDITIONAL_TCLTEST}{text}\n"), at))
    .collect();
    check_w210(&cases);
    // Tcl 8.4 sets `errorCode` when it starts.
    let source = format!("{CONDITIONAL_TCLTEST}test a {{d}} -body {{puts $errorCode}}\n");
    assert_eq!(w210_positions(&source, "tcl8.4"), []);
    assert_eq!(w210_positions(&source, "tcl8.5"), [(5, 24)]);
}

#[test]
fn w210_a_constraint_a_constant_variable_rules_out_guards_nothing_3471() {
    let choose = |on: &str| {
        format!(
            "{TCLTEST}set on {on}\nif {{$on}} {{testConstraint c [info exists x]}} else \
             {{testConstraint c 1}}\ntest a {{}} -constraints c -body {{puts $x}}\n"
        )
    };
    check_against_tclsh(
        "8.4",
        &[
            (choose("0"), vec![(5, 38)]),
            (choose("1"), vec![]),
            (choose("[clock seconds]"), vec![]),
            (choose("0\nset on 1"), vec![]),
        ],
    );
}

#[test]
fn w210_an_imported_constraint_in_a_branch_guards_the_body_3468() {
    let guarded = |registers: &str| {
        format!("{TCLTEST}{registers}\ntest a {{}} -constraints hasX -body {{puts $x}}\n")
    };
    check_against_tclsh(
        "8.4",
        &[
            (
                guarded("if {1} {testConstraint hasX [info exists x]}"),
                vec![],
            ),
            (
                guarded("foreach c {hasX} {testConstraint $c [info exists x]}"),
                vec![],
            ),
        ],
    );
}

#[test]
fn w210_a_body_sets_a_variable_for_the_code_after_it_3469() {
    check_against_tclsh(
        "8.4",
        &[(
            format!("{TCLTEST}test a {{}} -body {{set x 1}} -result 1\nputs $x\n"),
            vec![],
        )],
    );
}
