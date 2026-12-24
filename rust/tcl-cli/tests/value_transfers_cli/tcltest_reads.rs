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
fn w210_tcltest_checks_eager_words_at_the_call_3102() {
    check_tcltest_reads("set n 5\ntest t$n {d} -body {}", &[]);
    check_tcltest_reads("foreach i {1 2} {\n    test t$i {d} -body {}\n}", &[]);
    check_tcltest_reads("test t$n {d} -body {}\nset n 5", &[(3, 7)]);
}

#[test]
fn w210_tcltest_sees_bindings_from_prior_tests_3103() {
    for first in ["-body {set x 1} -result 1", "-setup {set x 1} -body {}"] {
        check_tcltest_reads(
            &format!("test t1 {{d}} {first}\ntest t2 {{d}} -body {{puts $x}}"),
            &[],
        );
    }
    check_tcltest_reads(
        "test t1 {d} -constraints {neverRegistered} -body {set x 1}\n\
         test t2 {d} -body {puts $x}",
        &[(4, 25)],
    );
    check_tcltest_reads(
        "test t1 {d} -body {set x 1}\nunset x\ntest t2 {d} -body {puts $x}",
        &[(5, 25)],
    );
    check_tcltest_reads(
        "test t1 {d} -body {set a(k) 1}\ntest t2 {d} -body {puts $a(z)}",
        &[(4, 25)],
    );
    check_tcltest_reads(
        "test t1 {d} -setup {array set a {k 1}} -body {error stopped} -returnCodes error\n\
         test t2 {d} -body {puts $a(k)}",
        &[],
    );
}

#[test]
fn w210_tcltest_whole_array_unset_invalidates_earlier_element_3103() {
    check_tcltest_reads(
        "test t1 {d} -body {set a(k) 1} -result 1\n\
         test t2 {d} -body {unset -nocomplain a}\n\
         test t3 {d} -body {puts $a(k)}",
        &[(5, 25)],
    );
    check_tcltest_reads(
        "test t1 {d} -body {set a(k) 1} -result 1\n\
         test t2 {d} -body {set a(j) 2} -result 2\n\
         test t3 {d} -body {puts $a(k)}",
        &[],
    );
}

#[test]
fn w210_tcltest_counts_script_output_variables_3104() {
    for body in [
        "test t1 {d} -body {regexp {a} a m; puts $m}",
        "test t1 {d} -setup {regexp {a} a m} -body {puts $m}",
        "test t1 {d} -setup {scan 12 %d m} -body {puts $m}",
        "test t1 {d} -body {binary scan a c m; puts $m}",
        "test t1 {d} -body {regexp {a} a m} -cleanup {puts $m}",
    ] {
        check_tcltest_reads(body, &[]);
    }
    check_tcltest_reads("test t1 {d} -body {regexp {a} b m; puts $m}", &[(3, 41)]);
    for release in &RELEASES[1..] {
        let dialect = format!("tcl{release}");
        for (dictionary, expected) in [("a 1", vec![]), ("", vec![(2, 58)])] {
            let source = format!(
                "package require tcltest\n::tcltest::test t1 {{d}} -body {{dict for {{k v}} {{{dictionary}}} {{}}; puts $v}}\n"
            );
            assert_eq!(
                w210_positions(&source, &dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn w210_tcltest_literal_output_establishes_scalar_kind_3104() {
    check_tcltest_reads(
        "test t1 {d} -body {set m 0; regexp {a} a m; puts $m(k)}",
        &[(3, 50)],
    );
    check_tcltest_reads("test t1 {d} -body {regexp {a} a m; puts $m(k)}", &[(3, 41)]);
    check_tcltest_reads("test t1 {d} -body {regexp {a} a m(k); puts $m(k)}", &[]);
    check_tcltest_reads(
        "test t1 {d} -body {set m(k) 0; regexp {a} a m; puts $m(k)}",
        &[],
    );
    check_tcltest_reads(
        "test t1 {d} -body {set a(k) 1; regexp {(a)} a a m; puts $m(k)}",
        &[],
    );
    check_tcltest_reads("test t1 {d} -body {regexp {(a)} a m(k) m; puts $m(j)}", &[]);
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
            tests("set a(k) 1\ntest a d -body {array unset a}\ntest c$a(k) d -body {}"),
            vec![(5, 7)],
        ),
        (
            tests("set i 1\ntest a$i d -body {unset ::i}\ntest c$i d -body {}"),
            vec![(5, 7)],
        ),
        (
            tests(
                "set i 1\ntest a$i d -body {unset i}\ntest b d -body {set i 2}\ntest c$i d -body {}",
            ),
            vec![],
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
        format!("set i 1\n{t} a$i d -constraints none -body {{unset i}}\n{t} b$i d -body {{}}"),
        format!("set i 1\n{t} a$i d -body {{unset i; set i 2}}\n{t} b$i d -body {{}}"),
        format!("set a(k) 1\n{t} a d -body {{}}\n{t} b$a(k) d -body {{}}"),
    ];
    let warns = [
        (
            format!("{t} a d -body {{}}\n{t} b$i d -body {{}}\nset i 1"),
            (3, 18),
        ),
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
            format!("set i 1\n{t} a$i d -body {{if {{$i}} {{unset i}}}}\n{t} b$i d -body {{}}"),
            (4, 18),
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
        tests("incr ::x"),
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
            body("set x 1; if {$argc} {unset x}; puts $::x", vec![(3, 37)]),
            body("set ::x 1; if {$argc} {unset ::x; set ::x 2}; puts $::x", vec![]),
            body("if {$argc} {set ::x 1}; puts $::x", vec![]),
            body("set ::a(k) 1; if {$argc} {unset ::a}; puts $::a(k)", vec![(3, 44)]),
            body("set ::a(k) 1; if {$argc} {unset ::a; set ::a(k) 2}; puts $::a(k)", vec![]),
            // A loop condition reads either spelling's value.
            body("set ::go 0; while {$::go} {set z 1}; puts $z", vec![(3, 43)]),
            body("set go 0; while {$::go} {set z 1}; puts $z", vec![(3, 41)]),
            body("for {set ::i 5} {$::i < 3} {incr ::i} {set z 1}; puts $z", vec![(3, 55)]),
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
