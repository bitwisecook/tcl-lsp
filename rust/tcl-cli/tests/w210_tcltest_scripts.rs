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
//! W210 in tcltest scripts and around them: each program's unset reads as the
//! pinned tclshs find them, beside what `tcl diag` reports.

mod common;

use common::{RELEASES, run_tcl, run_tclsh_file, tclshs_from};

/// A program, the variables it fails to read, and those W210 reports.
struct Case {
    script: &'static str,
    unset: &'static [&'static str],
    reported: &'static [&'static str],
}

/// A program W210 reads as Tcl does.
const fn right(script: &'static str, unset: &'static [&'static str]) -> Case {
    Case {
        script,
        unset,
        reported: unset,
    }
}

/// A failing read W210 leaves out: a limit of the analysis, by design.
const fn missed(script: &'static str, unset: &'static [&'static str]) -> Case {
    Case {
        script,
        unset,
        reported: &[],
    }
}

/// The variables named between `before` and `after` in `text`, once each.
fn names(text: &str, before: &str, after: char) -> Vec<String> {
    let mut found: Vec<String> = text
        .split(before)
        .skip(1)
        .filter_map(|rest| rest.split(after).next())
        .map(|name| name.trim_start_matches("::").to_owned())
        .collect();
    found.sort();
    found.dedup();
    found
}

fn check(cases: &[Case]) {
    check_from("8.4", cases);
}

/// [`check`], with Tcl's own verdict from release `first` on.
fn check_from(first: &str, cases: &[Case]) {
    check_reports(&RELEASES, cases);
    check_runs(first, cases);
}

fn check_reports(releases: &[&str], cases: &[Case]) {
    for release in releases {
        let dialect = format!("tcl{release}");
        let mut args = vec!["diag", "--json", "--fail-on", "none", "--enable", "W210"];
        args.extend(["--dialect", &dialect]);
        for case in cases {
            args.extend(["--source", case.script]);
        }
        let reports: Vec<serde_json::Value> =
            serde_json::from_str(&run_tcl(&args)).expect("diag JSON");
        assert_eq!(reports.len(), cases.len(), "{dialect}");
        for (case, report) in cases.iter().zip(&reports) {
            let messages: String = report["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .filter(|diagnostic| diagnostic["code"] == "W210")
                .filter_map(|diagnostic| diagnostic["message"].as_str())
                .collect();
            let found = names(&messages, "Variable '", '\'');
            assert_eq!(found, case.reported, "{dialect}: {}", case.script);
        }
    }
}

fn check_runs(first: &str, cases: &[Case]) {
    for (series, tclsh) in tclshs_from(first) {
        for case in cases {
            let run =
                run_tclsh_file(std::path::Path::new(&tclsh), case.script).expect("run the control");
            let printed = [&run.stdout[..], &run.stderr[..]].concat();
            let failed = names(&String::from_utf8_lossy(&printed), "can't read \"", '"');
            assert_eq!(failed, case.unset, "tclsh{series}: {}", case.script);
        }
    }
}

const CASES_3106: &[Case] = &[
    right(
        r"proc test {args} {puts hi}
test t1 {d} -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
namespace import ::tcltest::*
proc test {args} {puts hi}
test t1 {d} -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
namespace import ::tcltest::*
namespace eval q {
proc test {args} {puts hi}
test t1 {d} -body {puts $x}
}",
        &[],
    ),
    right(
        r"package require tcltest
catch {test t1 {d} -body {puts $x}}",
        &[],
    ),
    right(
        r"package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {puts $x}
proc test {args} {puts hi}
test t2 {d} -body {puts $y}",
        &["x"],
    ),
    Case {
        script: r"catch {::tcltest::test t1 {d} -body {puts $x}}",
        unset: &[],
        reported: &["x"],
    },
    right(
        r"package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace import ::tcltest::*
proc other {} {}
test t1 {d} -body {puts $x}",
        &["x"],
    ),
    right(
        r"proc w {s} {uplevel 1 $s}
proc foo {s} {w $s}
foo {puts $x}",
        &["x"],
    ),
    missed(
        r"proc foo {args} {uplevel 1 [lindex [info level 0] 1]}
foo {puts $x}",
        &["x"],
    ),
    missed(
        r"proc foo {a b} {uplevel 1 $b}
foo {puts $y} {puts $x}",
        &["x"],
    ),
    right(
        r"proc foo {args} {puts hi}
foo {puts $x} $x",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace eval ns {
    proc test {args} {puts hi}
    proc run {} {
        test t1 {d} -body {puts $x}
    }
}
ns::run",
        &[],
    ),
    right(
        r"proc foo {a b} {puts $b}
foo {puts $x} 1",
        &[],
    ),
    Case {
        script: r"proc foo {a} {puts hi}
catch {foo {puts $x} 1}",
        unset: &[],
        reported: &["x"],
    },
    right(
        r"package require tcltest
namespace import ::tcltest::*
proc test {args} {uplevel 1 {eval [lindex [info level 0] 1]}}
proc g {} {test {puts $x}}",
        &[],
    ),
    missed(
        r"package require tcltest
namespace import ::tcltest::*
proc test {args} {uplevel 1 [lindex [info level 0] 1]}
test {puts $x}",
        &["x"],
    ),
];

/// A braced word is no script where the procedure it is given to never looks at it.
#[test]
fn a_braced_word_a_procedure_never_looks_at_3106() {
    check(CASES_3106);
}

/// The replay of a test's scripts reads the ones a `catch` runs in this frame.
#[test]
fn a_test_that_a_catch_runs_reads_its_scripts_in_order_3177() {
    check(&[
        right(
            r"package require tcltest
catch {::tcltest::test t d -body {puts $x}} message",
            &["x"],
        ),
        right(
            r"package require tcltest
proc p {} {catch {if 1 {::tcltest::test t d -body {puts $x}}}}
p",
            &["x"],
        ),
        right(
            r"package require tcltest
catch {::tcltest::test t d -body {set x 1; puts $x}}",
            &[],
        ),
        right(
            r"package require tcltest
catch {::tcltest::test t d -setup {set x 1} -body {puts $x} -cleanup {unset x}}",
            &[],
        ),
        right(
            r"package require tcltest
catch {::tcltest::test t d -body {proc m {x} {return $x}; m 1}}",
            &[],
        ),
        right(
            r"package require tcltest
catch {set x 1; ::tcltest::test t d -body {puts $x}}",
            &[],
        ),
    ]);
}

/// A braced word is no script of this frame where the procedure it is given to
/// makes it the body of another procedure.
#[test]
fn a_braced_word_that_becomes_a_procedure_body_3593() {
    check(&[
        right(
            r"proc define {name params body} {proc $name $params $body}
define show {text} {set line $text; puts $line}
show 1",
            &[],
        ),
        right(
            r"proc define {name params body} {
    if {$name eq {}} return
    proc ::$name $params ${body}
}
define show {text} {puts $text}",
            &[],
        ),
        missed(
            r"proc define {name params body} {proc $name $params $body; uplevel 1 $body}
define show {text} {puts $text}",
            &["text"],
        ),
        missed(
            r"proc define {name params body} {set b $body; uplevel 1 $b}
define show {text} {puts $text}",
            &["text"],
        ),
        right(
            r"proc define {name params body} {proc $name $params $body}
define show $text {puts $text}",
            &["text"],
        ),
    ]);
}

/// A braced word a procedure only stores is no script of this frame.
#[test]
fn a_braced_word_that_is_only_stored_3593() {
    check(&[
        right(
            r"proc pass {n name params body} {
    global Passes
    lappend Passes($n) $name $params $body
}
proc install n {
    global Passes
    foreach {name params body} $Passes($n) {proc $name $params $body}
}
global Passes
pass 1 show {text} {set line $text; puts $line}",
            &[],
        ),
        right(
            r"proc keep body {variable saved; set saved ${body}}
keep {puts $x}",
            &[],
        ),
        right(
            r"proc keep body {set ::saved $body}
keep {puts $x}",
            &[],
        ),
        right(
            r"proc keep {n body} {proc $n {} $body; lappend ::bodies $body}
keep show {puts $x}",
            &[],
        ),
    ]);
}

/// Code that mentions the variable may evaluate what it holds.
#[test]
fn a_stored_word_that_something_may_evaluate_3593() {
    check(&[
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
interp eval {} $G",
            &["x"],
        ),
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
namespace eval :: $::G",
            &["x"],
        ),
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
proc f {} {global G; uplevel #0 $G}
f",
            &["x"],
        ),
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
proc get {} {global G; return $G}
interp eval {} [get]",
            &["x"],
        ),
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
proc copy {} {global G; set ::H $G}
copy
interp eval {} $H",
            &["x"],
        ),
        right(
            r"proc keep body {global G; set G $body}
keep {puts $x}
if {[interp eval {} $G] eq {}} {}",
            &["x"],
        ),
        right(
            r"proc keep body {global G H; set G $body; set H $G}
keep {puts $x}
interp eval {} $H",
            &["x"],
        ),
        missed(
            r"proc keep body {global G; set G $body}
keep {puts $x}
eval $G",
            &["x"],
        ),
        missed(
            r"proc keep {name body} {upvar 1 $name v; set v $body}
keep s {puts $x}
eval $s",
            &["x"],
        ),
    ]);
}

const CASES_3250: &[Case] = &[
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] == 0}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] || 1}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {[info exists ::x] + [error e]}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {[return 1][info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] == 1}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] && 1}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] || 0}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] != 0}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {0 == ![info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {[info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {1/[info exists ::x]}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] || [info exists ::y]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] || $argc}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] == 0 || [info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {([info exists ::x] || 1) && [info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] != 1}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r#"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x] eq "0"}]
::tcltest::test t d -constraints c -body {puts $x}"#,
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {[info exists ::x] + $argc}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {return [info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {set ::x 1; error e}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
];

/// A constant operand, a comparison or a discarded value decides what a constraint says of the variable it asks about.
#[test]
fn a_constraint_a_constant_decides_3250() {
    check(CASES_3250);
}

const CASES_3251: &[Case] = &[
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::testConstraint [format c] 1
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test s d -body {::tcltest::testConstraint c 1; list} -result {}
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r#"package require tcltest
::tcltest::testConstraint c [info exists ::x]
expr "\[::tcltest::testConstraint c \"1\"\]"
::tcltest::test t d -constraints c -body {puts $x}"#,
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::testConstraint c 1
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::testConstraint [format d] 1
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
if {$argc} {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {if {$::argc} {::tcltest::testConstraint c 1}}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test s d -constraints nope -body {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {return; ::tcltest::testConstraint c 1}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {if {$::argc} {::tcltest::testConstraint c 1}}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c 1
proc r {} {::tcltest::testConstraint c 1; ::tcltest::testConstraint c [info exists ::x]}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1; if {$::argc < 9} {::tcltest::testConstraint c [info exists ::x]}}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}
r
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1}; if {$argc} r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
proc r {} {::tcltest::testConstraint c 1}; r
::tcltest::testConstraint c [info exists ::x]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
proc r {} {::tcltest::testConstraint c 1}; proc r {} {}; r
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::testConstraint [format d] 1
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::testConstraint k 0
::tcltest::test s d -constraints k -body {::tcltest::testConstraint c 1; list} -result {}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c 1
::tcltest::test s d -body {::tcltest::testConstraint c [info exists ::x]; list} -result {}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test s d -setup {error e} -body {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test s d -body {list} -result {} -cleanup {::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [info exists ::x]
::tcltest::test s d -body {error e; ::tcltest::testConstraint c 1}
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
];

/// A later registration replaces an earlier one where it is certain to be made.
#[test]
fn a_constraint_registered_again_3251() {
    check(CASES_3251);
}

/// A command name in quotes is the name it spells.
#[test]
fn a_command_name_in_quotes_3252() {
    check(&[
        right(
            r#"package require tcltest
"unset" -nocomplain zz
::tcltest::test t d -body {puts $x}"#,
            &["x"],
        ),
        right(
            r#"package require tcltest
"::tcltest::testConstraint" c 1
::tcltest::test t d -constraints c -body {puts $x}"#,
            &["x"],
        ),
        right(
            r"package require tcltest
unset -nocomplain zz
::tcltest::test t d -body {puts $x}",
            &["x"],
        ),
        right(
            r"package require tcltest
{unset} -nocomplain zz
::tcltest::test t d -body {puts $x}",
            &["x"],
        ),
        right(
            r#"package require tcltest
"::tcltest::testConstraint" c [info exists x]
::tcltest::test t d -constraints c -body {puts $x}"#,
            &[],
        ),
        right(
            r#"package require tcltest
"set" x 1
::tcltest::test t d -body {puts $x}"#,
            &[],
        ),
    ]);
}

const CASES_3564: &[Case] = &[
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {1[info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {[info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {0[info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [subst {[return 0][info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {1%[info exists ::x]}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {1/![info exists ::x]}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [catch {expr {1+[info exists ::x]}}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {5+[info exists ::x]}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x]-1}]
::tcltest::test t d -constraints c -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::testConstraint c [expr {[info exists ::x]*2}]
::tcltest::test t d -constraints c -body {puts $x}",
        &[],
    ),
    right(
        r#"package require tcltest
::tcltest::testConstraint c [info exists ::x]
expr "\[::tcltest::testConstraint c \"0\"\]"
::tcltest::test t d -constraints c -body {puts $x}"#,
        &[],
    ),
    right(
        r#"package require tcltest
::tcltest::testConstraint c 1
expr "\[::tcltest::testConstraint c \"0\"\]"
::tcltest::test t d -constraints c -body {puts $x}"#,
        &[],
    ),
    right(
        r#"package require tcltest
::tcltest::testConstraint c [info exists ::x]
expr "0 && \[::tcltest::testConstraint c \"1\"\]"
::tcltest::test t d -constraints c -body {puts $x}"#,
        &[],
    ),
];

/// A constraint is worked out for either answer to whether the variable is set.
#[test]
fn a_constraint_that_holds_either_way_3564() {
    check(CASES_3564);
}

const CASES_3253: &[Case] = &[
    right(
        r"package require tcltest
set i z
::tcltest::test s d -body {set $i 1}
::tcltest::test t d -body {puts $z}",
        &[],
    ),
    right(
        r"package require tcltest
set s {set z 1}
::tcltest::test s d -body {eval $s}
::tcltest::test t d -body {puts $z}",
        &[],
    ),
    missed(
        r"package require tcltest
::tcltest::test s d -body {source /dev/null}
::tcltest::test t d -body {puts $z}",
        &["z"],
    ),
    missed(
        r"package require tcltest
::tcltest::test t d -body {if {$argc} {set ::x 1}; puts $::y}",
        &["y"],
    ),
    right(
        r"package require tcltest
proc w {} {set ::x 1}
namespace eval q {::w}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
proc v {} {set ::x 1}
proc w {} {v}
namespace eval q {::w}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
proc w {} {info exists ::x}
namespace eval q {::w}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace eval q {info exists ::x}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
set i z
::tcltest::test s d -body {set a($i) 1}
::tcltest::test t d -body {puts $a(z)}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {set a(k) 1}
unset ::a
::tcltest::test t d -body {puts $a(k)}",
        &["a(k)"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace eval q {}
puts [info exists x]
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace eval q {}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {set ::x 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
puts [info exists x]
uplevel #0 {set x 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"uplevel #0 {set x 1}
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval :: {set x 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"namespace eval :: {set x 1}
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {source a.tcl}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"namespace eval q {source a.tcl}
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace inscope :: {set x 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"namespace inscope :: {set x 1}
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"namespace eval q {}
puts $x",
        &["x"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {variable x 1}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"namespace eval q {variable x 1}
puts $x",
        &["x"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {proc g {} {return 1}; g}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"namespace eval q {proc g {} {return 1}; g}
puts $x",
        &["x"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
namespace eval q {set ::x 1}; unset x
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"namespace eval q {set ::x 1}; unset x
puts $x",
        &["x"],
    ),
    right(
        r"package require tcltest
puts [info exists x]
set n x; set $n 1
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"set n x; set $n 1
puts $x",
        &[],
    ),
];

/// A namespace's script and an existence query leave the variable as they found it, unless the script may set it.
#[test]
fn a_script_run_in_another_frame_3253() {
    check(CASES_3253);
}

const CASES_3538: &[Case] = &[
    right(
        r"uplevel #0 {set x 1}
puts $x",
        &[],
    ),
    right(
        r"namespace eval q {uplevel #0 {set x 1}}
puts $x",
        &[],
    ),
    right(
        r"namespace eval q {uplevel 1 {set x 1}}
puts $x",
        &[],
    ),
    right(
        r"namespace eval q {namespace eval :: {set x 1}}
puts $x",
        &[],
    ),
    right(
        r"namespace eval q {upvar #0 x z; set z 1}
puts $x",
        &[],
    ),
    right(
        r"uplevel #0 set x 1
puts $x",
        &[],
    ),
    right(
        r"uplevel #0 {set x(a) 1; set x(b) 1; unset x; set x 1}
puts $x",
        &[],
    ),
    right(
        r"proc g {} {uplevel 1 {set x 1}}; uplevel #0 {g}
puts $x",
        &[],
    ),
    right(
        r"proc g a {set ::x 1}; uplevel #0 g a
puts $x",
        &[],
    ),
    right(
        r"set r [uplevel #0 {set x 1}]
puts $x",
        &[],
    ),
    right(
        r"if {[uplevel #0 {set x 1}] > 3} {puts a}
puts $x",
        &[],
    ),
    right(
        r"uplevel #0 {}
puts $x",
        &["x"],
    ),
    right(
        r"uplevel #0 {puts hi}
puts $x",
        &["x"],
    ),
    right(
        r"uplevel #0 {set y 1}
puts $x",
        &["x"],
    ),
    right(
        r"uplevel #0 set y 1
puts $x",
        &["x"],
    ),
    right(
        r"uplevel #0 {proc g {} {return 1}; g}
puts $x",
        &["x"],
    ),
    right(
        r"uplevel #0 {namespace eval q {set x 1}}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {set x 1}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {if {1} {set x 1}}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {uplevel 1 {puts hi}}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {upvar #0 w z; set z 1}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {foreach n {x y} {variable $n}}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {foreach n {x y} {set $n 1}}
puts $x",
        &["x"],
    ),
    right(
        r"namespace eval q {}; namespace inscope q {set x 1}
puts $x",
        &["x"],
    ),
    right(
        r"set r [namespace eval q {set x 1}]
puts $x",
        &["x"],
    ),
    right(
        r"if {[namespace eval q {set x 1}] > 3} {puts a}
puts $x",
        &["x"],
    ),
];

/// Only a script that may create the global of that name answers for a later read of it.
#[test]
fn a_script_in_another_frame_sets_only_what_it_names_3538() {
    check(CASES_3538);
}

const LINKED_CASES: &[Case] = &[
    right(
        r"uplevel #0 {upvar 0 b a}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 upvar 0 b a
puts $a",
        &["a"],
    ),
    right(
        r"namespace eval :: {upvar 0 b a}
puts $a",
        &["a"],
    ),
    right(
        r"namespace eval q {upvar 0 b a}
puts $a",
        &["a"],
    ),
    right(
        r"namespace eval q {}; namespace inscope q {upvar 0 b a}
puts $a",
        &["a"],
    ),
    right(
        r"catch {upvar 0 b a}
puts $a",
        &["a"],
    ),
    right(
        r"catch {uplevel #0 {upvar 0 b a}} m
puts $a",
        &["a"],
    ),
    right(
        r"catch {namespace eval q {upvar 0 b a}}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
puts $a
set a 1",
        &["a"],
    ),
    right(
        r"catch {upvar 0 b a}
puts $a
set b 1",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel #0 {global a; set a 1}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel #0 {variable a 1}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel #0 {upvar 0 b a}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel 1 {global a; set a 1}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc w {} {global a; set a 1}
proc p {} {uplevel #0 {global a}; w; puts $a}
p",
        &["a"],
    ),
    right(
        r"uplevel #0 {upvar 0 b a; set a 1}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
set b 1
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
uplevel #0 {upvar 0 b c}
set c 1
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
uplevel #0 [list set b 1]
puts $a",
        &[],
    ),
    right(
        r"set b 1
uplevel #0 upvar 0 b a
puts $a",
        &[],
    ),
    right(
        r"proc w {} {upvar #0 b x; set x 1}
uplevel #0 {upvar 0 b a}; w
puts $a",
        &[],
    ),
    right(
        r"namespace eval q {upvar 0 ::b a}
namespace eval q {set a 1}
puts $b",
        &[],
    ),
    right(
        r"catch {upvar 0 b a}
set b 1
puts $a",
        &[],
    ),
    right(
        r"catch {upvar 0 b a}
set a 1
puts $b",
        &[],
    ),
    right(
        r"catch {upvar 0 b a}
foreach i {1 2} {if {$i == 2} {puts $a}; set b 1}",
        &[],
    ),
    right(
        r"catch {trace add variable a read {set ::a 1 ;#}}
puts $a",
        &[],
    ),
    right(
        r"proc p {} {catch {global a}; puts $a}
set a 1; p",
        &[],
    ),
    right(
        r"proc p {} {catch {uplevel 0 {global a}}; puts $a}
set a 1; p",
        &[],
    ),
    right(
        r"proc p {} {global a; catch {uplevel #0 {global a; set a 1}}; puts $a}
p",
        &[],
    ),
    right(
        r"package require tcltest
catch {upvar 0 b a}
set b 1
::tcltest::test t d -body {puts $a}",
        &[],
    ),
    right(
        r"package require tcltest
catch {upvar 0 b a}
::tcltest::test t d -body {puts $a}",
        &["a"],
    ),
];

/// Tcl 8.4 has no `apply`.
const LAMBDA_CASES: &[Case] = &[
    right(
        r"apply {{} {upvar 0 b a}}
puts $a",
        &["a"],
    ),
    right(
        r"apply {{} {upvar #0 b a; set a 1}}
puts $b",
        &[],
    ),
];

/// A link gives a variable no value. Only a write through it does, and a link a
/// script makes in another frame is none of the procedure's.
#[test]
fn a_link_alone_sets_nothing_3538() {
    check(LINKED_CASES);
    check_from("8.5", LAMBDA_CASES);
}

const PEER_CASES: &[Case] = &[
    right(
        r"uplevel #0 {global a}
puts $a",
        &["a"],
    ),
    right(
        r"proc l {} {upvar #0 b a}
namespace eval q {l}
puts $b",
        &["b"],
    ),
    right(
        r"proc l {} {uplevel #0 {upvar 0 b a}}
namespace eval q {l}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
puts $b",
        &["b"],
    ),
    right(
        r"upvar 0 b a
puts $b",
        &["b"],
    ),
    right(
        r"upvar #0 b a
puts $b",
        &["b"],
    ),
    right(
        r"upvar 0 b a
puts $b
set a 1",
        &["b"],
    ),
    right(
        r"uplevel #0 {upvar 0 b a}
set a 1
puts $b",
        &[],
    ),
    right(
        r"upvar 0 b a
set a 1
puts $b",
        &[],
    ),
    right(
        r"upvar 0 b a
proc w {} {global a; set a 2}
w
puts $b",
        &[],
    ),
    right(
        r"upvar 0 b a
gets stdin a
puts $b",
        &[],
    ),
    right(
        r"upvar 0 b a
foreach i {1 2} {if {$i==2} {puts $b}; set a 1}",
        &[],
    ),
    right(
        r"upvar 0 b a
set a(k) 1
puts $b(k)",
        &[],
    ),
    right(
        r"upvar 0 b(k) a
set a 1
puts $b(k)",
        &[],
    ),
    right(
        r"upvar 0 b a
set a 1
unset b
set a 2
puts $b",
        &[],
    ),
    right(
        r#"upvar 0 b a
eval "set a 1"
puts $b"#,
        &[],
    ),
    right(
        r"upvar 0 b a
namespace eval q {set ::a 3}
puts $b",
        &[],
    ),
    right(
        r"set n a
upvar 0 b $n
set a 1
puts $b",
        &[],
    ),
    right(
        r"global b
proc w n {upvar 1 $n v; set v 1}
w b
puts $b",
        &[],
    ),
    right(
        r"proc l {} {upvar 1 b a; set a 1}
namespace eval q {l; puts $b}",
        &[],
    ),
    right(
        r"proc l {n} {upvar #0 $n a; set a 1}
namespace eval q {l b}
puts $b",
        &[],
    ),
    right(
        r"proc l {} {uplevel 1 {upvar #0 b a}}
namespace eval q {l; set a 1}
puts $b",
        &[],
    ),
    right(
        r"proc l {} {uplevel 1 {global b}; m}
proc m {} {uplevel #0 {set b 1}}
namespace eval q {l}
puts $b",
        &[],
    ),
    right(
        r"proc p {} {catch {uplevel #0 {uplevel #1 {global a; set a 1}}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel 1 {uplevel #0 {global a; set a 1}}}; puts $a}
p",
        &["a"],
    ),
    right(
        r"proc p {} {catch {uplevel 0 {uplevel #1 {global a; set a 1}}}; puts $a}
p",
        &[],
    ),
    right(
        r"proc p {} {catch {uplevel #1 {global a; set a 1}}; puts $a}
p",
        &[],
    ),
    missed(
        r"uplevel #0 {global ::a}
puts $a",
        &["a"],
    ),
    missed(
        r"upvar 0 b(k) a
puts $b(k)",
        &["b(k)"],
    ),
    missed(
        r"proc l {n} {upvar #0 $n a}
namespace eval q {l b}
puts $b",
        &["b"],
    ),
];

#[test]
fn a_link_leaves_the_name_behind_it_unset_3642() {
    check(PEER_CASES);
}

const SKIPPED_CASES: &[Case] = &[
    right(
        r"namespace eval q {}; namespace inscope q {set ::a 1}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {[llength $argv]} {set ::a 1} else {set a 2}}
puts $a",
        &[],
    ),
    right(
        r"namespace eval q {if {[llength $::argv]} {set ::a 1} else {set ::a 2}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {switch [llength $argv] {0 {set b 1} 1 {set a 2}}}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {switch [llength $argv] {0 {set a 1} default {set a 2}}}
puts $a",
        &[],
    ),
    right(
        r"namespace eval q {foreach ::a {} {}}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {foreach a {} {}}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {if {[llength $argv]} {set a 1}}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {scan z %d a}
puts $a",
        &["a"],
    ),
    right(
        r"namespace eval :: {foreach a {} {}}
puts $a",
        &["a"],
    ),
    right(
        r"catch {uplevel #0 {foreach a {} {}}}
puts $a",
        &["a"],
    ),
    right(
        r"proc hset {} {set a 1}
uplevel #0 {hset}
puts $a",
        &["a"],
    ),
    right(
        r"proc hset {} {set a 1}
namespace eval q {hset}
puts $a",
        &["a"],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
uplevel #0 {hput x}
puts $a",
        &["a"],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
namespace eval q {hput a}
puts $a",
        &["a"],
    ),
    right(
        r"set x [llength $argv]
uplevel #0 {if {$x} {set a 1}}
puts $a",
        &["a"],
    ),
    right(
        r"set x 1
uplevel #0 {if {$x} {set a 1}}
puts $a",
        &[],
    ),
    right(
        r"set x 0
set x 1
uplevel #0 {if {$x} {set a 1}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {[llength $argv]} {set a 1} else {set a 2}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {[llength $argv]} {set a 1} else {error x}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {foreach a {1 2} {}}
puts $a",
        &[],
    ),
    right(
        r"set l {1 2}
uplevel #0 {foreach a $l {}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {[scan 5 %d a]} {puts x}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {1} {variable a 1}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {if {1} {uplevel #0 {set a 1}}}
puts $a",
        &[],
    ),
    right(
        r"if {1} {uplevel #0 {set a 1}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {time {set a 1} 2}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {after 0 {set a 1}; vwait a}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {upvar 0 a z; if {0} {set a 1}; set z 1}
puts $a",
        &[],
    ),
    right(
        r"namespace eval q {if {1} {set ::a 1}}
puts $a",
        &[],
    ),
    right(
        r"uplevel #0 {set a 1}
uplevel #0 {unset a}
puts $a",
        &["a"],
    ),
    right(
        r"uplevel #0 {set a 1}
uplevel #0 {if {0} {unset a}}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
uplevel #0 {hput a}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
set v a
uplevel #0 {hput $v}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
namespace eval q {hput ::a}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar 1 $n q; set q 1}
namespace eval q {uplevel #0 {hput a}}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar #0 $n q; set q 1}
namespace eval q {hput a}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n {m a}} {upvar 1 $n q $m r; set q 1; set r 2}
uplevel #0 {hput x}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {set n a; upvar 1 $n q; set q 1}
uplevel #0 {hput x}
puts $a",
        &[],
    ),
    right(
        r"proc hput {n} {upvar 1 ${n}a q; set q 1}
uplevel #0 {hput {}}
puts $a",
        &[],
    ),
];

const SKIPPED_LAMBDA_CASES: &[Case] = &[
    right(
        r"apply {{} {uplevel #0 {foreach a {} {}}}}
puts $a",
        &["a"],
    ),
    right(
        r"apply {{} {set a 1; uplevel #0 {info exists a}}}
puts $a",
        &["a"],
    ),
    right(
        r"apply {{} {uplevel #0 {namespace eval q {set a 1}}}}
puts $a",
        &["a"],
    ),
    right(
        r"apply {{} {uplevel #0 {set a 1}}}
puts $a",
        &[],
    ),
];

#[test]
fn a_write_elsewhere_that_may_not_happen_3642() {
    check(SKIPPED_CASES);
    check_from("8.5", SKIPPED_LAMBDA_CASES);
}

const CASES_3265: &[Case] = &[
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar 0 x z; set z 1; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar #0 x z; set z 1; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; set z 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
upvar 0 x z
set z 1
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(r"upvar 0 x z; set z 1; puts $x", &[]),
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar 0 x z; puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar 0 y z; set z 1; puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar 0 x z; puts $x; set z 1}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test t d -body {upvar 0 x z; set z 1; unset z; puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; set x 1; puts $z}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; puts $z}",
        &["z"],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; set z 1; unset x; puts $z}",
        &["z"],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z}
::tcltest::test t d -body {set z 1; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z}
::tcltest::test t d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z}
set z 1
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; set z 1}
puts $z
puts $x",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z}
set z 1
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
upvar 0 x z
::tcltest::test s d -body {set z 1}
::tcltest::test t d -body {puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
upvar 0 x z
::tcltest::test s d -body {puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
set n x
::tcltest::test s d -body {upvar 0 $n z; set z 1; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 a(1) z; set z 1; puts $a(1)}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 a z; set z(1) 1; puts $a(1)}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 a z; set z(1) 1; puts $a(2)}",
        &["a(2)"],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x y; upvar 0 y z; set z 1; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
set c [clock seconds]
::tcltest::test s d -body {if {$c} {upvar 0 x z}; set z 1; if {$c} {puts $x}}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; append z a; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; foreach z {1 2} {}; puts $x}",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; if {[info exists z]} {puts $x}}",
        &[],
    ),
    right(
        r"package require tcltest
proc p {} {
::tcltest::test s d -body {upvar #0 x z; set z 1; puts $::x}
}
p",
        &[],
    ),
    right(
        r"package require tcltest
proc p {} {
::tcltest::test s d -body {global x; set x 1; puts $::x}
}
p",
        &[],
    ),
    right(
        r"package require tcltest
proc p {} {
::tcltest::test s d -body {upvar 0 x z; set z 1; puts $x}
}
p",
        &[],
    ),
    right(
        r"package require tcltest
::tcltest::test s d -body {upvar 0 x z; upvar 0 y z; set z 1; puts $x}",
        &["x"],
    ),
    right(
        r"package require tcltest
namespace eval q {
::tcltest::test s d -body {upvar 0 x z; set z 1; puts $x}
}",
        &[],
    ),
];

/// A test script's `upvar 0` reaches the variable it links.
#[test]
fn a_variable_link_in_a_test_3265() {
    check(CASES_3265);
}

const CASES_3266: &[Case] = &[
    right(
        r"package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i d -body {
        if {$i == 2} {puts $x}
        set x 1
    }
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i d -body {
        puts $x
        set x 1
    }
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i d -body {
        if {$i == 1} {puts $x}
        set x 1
    }
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
    ::tcltest::test t$i d -body {
        if {$i == 2} {puts $x}
    }
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {2} {
    ::tcltest::test t$i d -body {
        if {$i == 2} {puts $x}
        set x 1
    }
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 1} {set y 1} else {puts $x}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 2} {set y 1} else {puts $x}; set x 1}
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 2 && $x} {puts a}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 1} {set x 1; return}; puts $x}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}}
::tcltest::test b$i d -body {set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}}
set x 1
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}}
set x 1
unset x
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}; set x 1; unset x}
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {switch $i {2 {puts $x}}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i [list 1 2] {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
set l {1 2}
foreach i $l {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
set i 0
while {$i < 2} {
incr i
::tcltest::test a$i d -body {if {$i == 2} {puts $x}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {set x 1} -cleanup {puts $x; unset x}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 2} {set x 1}} -cleanup {puts $x}
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach {i j} {1 2 3 4} {
::tcltest::test t$i d -body {if {$j == 2} {puts $x}; set x 1}
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach {i j} {1 2 3 4} {
::tcltest::test t$i d -body {if {$j == 4} {puts $x}; set x 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 2} {puts $x}; puts $x; set x 1}
}",
        &["x"],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test t$i d -body {if {$i == 2} {puts $x} else {upvar 0 x z}; set z 1}
}",
        &[],
    ),
    right(
        r"package require tcltest
set argv0cmd {set x 1}
foreach i {1 2} {
::tcltest::test a$i d -body {if {$i == 2} {puts $x}; eval $argv0cmd}
}",
        &[],
    ),
    right(
        r"package require tcltest
foreach i {1 2} {
::tcltest::test a$i d -body {if {$argc} {puts $x} else {puts $x}}
}",
        &["x"],
    ),
];

/// A test in a loop sees what its earlier passes bound.
#[test]
fn a_test_in_a_loop_3266() {
    check(CASES_3266);
}

/// A condition reads a root variable under any of its spellings.
#[test]
fn a_condition_on_a_qualified_name_3291() {
    check(&[
        right(
            r"package require tcltest
::tcltest::test t d -body {set :::go 0; while {$:::go} {set z 1}; puts $z}",
            &["z"],
        ),
        right(
            r"package require tcltest
::tcltest::test t d -body {set ::go 0; while {$::go} {set z 1}; puts $z}",
            &["z"],
        ),
        right(
            r"package require tcltest
::tcltest::test t d -body {set :::go 1; while {$:::go} {set z 1; set :::go 0}; puts $z}",
            &[],
        ),
    ]);
}

/// A procedure a test calls may bind its caller's variable.
#[test]
fn a_procedure_that_binds_its_callers_variable_3093() {
    check(&[
        right(
            r"package require tcltest
proc fill {n} {upvar 1 $n v; set v 1}
::tcltest::test t d -body {fill x; puts $x}",
            &[],
        ),
        right(
            r"package require tcltest
proc fill {n} {upvar 1 $n v; set v 1}
::tcltest::test t d -setup {fill x} -body {puts $x}",
            &[],
        ),
        right(
            r"package require tcltest
proc fill {} {uplevel 1 {set x 1}}
::tcltest::test t d -body {fill; puts $x}",
            &[],
        ),
        right(
            r"package require tcltest
proc fill {n} {upvar 1 $n v; set v 1}
::tcltest::test t d -body {puts $x; fill x}",
            &["x"],
        ),
        right(
            r"package require tcltest
proc plain {} {return 1}
::tcltest::test t d -body {plain; puts $x}",
            &["x"],
        ),
    ]);
}

/// A substitution whose script writes the name of a variable here in another
/// frame may change that variable, but need not create it (#3347).
const CASES_3347: &[Case] = &[
    right(
        r"set r [catch {namespace eval q {set a 1}}]
puts $a",
        &["a"],
    ),
    right(
        r"if {[catch {namespace eval q {set a 1}}]} {puts bad}
puts $a",
        &["a"],
    ),
    right(
        r"puts [namespace eval q {set a 1}]
puts $a",
        &["a"],
    ),
    right(
        r"proc h {} {uplevel 1 {set a 1}}
proc p {} {set r [catch {namespace eval q {set a 1}; namespace eval q {h}}]
puts $a}
p",
        &["a"],
    ),
    right(
        r"set r [catch {namespace eval :: {set a 1}}]
puts $a",
        &[],
    ),
    right(
        r"if {[catch {uplevel #0 {set a 1}}]} {puts bad}
puts $a",
        &[],
    ),
    right(
        r"set a 5
set r [catch {namespace eval q {set a 1}}]
puts $a",
        &[],
    ),
    right(
        r"puts [catch {namespace eval q {set a 1}}][set a 2]
puts $a",
        &[],
    ),
    right(
        "if {[catch {namespace eval q {error e; set ::a 1}}]} {puts c}\nputs $a",
        &["a"],
    ),
    right(
        "set r [namespace eval q {if 0 {set ::a 1}}]\nputs $a",
        &["a"],
    ),
    right(
        "set r [namespace eval q {set ::a 1}]\ncatch {unset a}\nputs $a",
        &["a"],
    ),
    right("set r [namespace eval q {set ::a 1}]\nputs $a", &[]),
    right(
        "set r [namespace eval q {if 0 {set ::a 1}}]\nset ::a 2\nputs $a",
        &[],
    ),
];

#[test]
fn a_name_that_code_in_another_frame_touches_3347() {
    check(CASES_3347);
}

/// The scripts of a test get the checks and rewrites of a procedure's body.
#[test]
fn a_test_body_is_checked_for_taint_3548() {
    let script = "package require tcltest
namespace import ::tcltest::*
proc p {} {
    set x [gets stdin]
    eval $x
}
test t d -setup {set x [gets stdin]} -body {
    eval $x
} -cleanup {unset x}
";
    let args = [
        "diag",
        "--json",
        "--fail-on",
        "none",
        "--dialect",
        "tcl9.0",
        "--source",
        script,
    ];
    let reports: serde_json::Value = serde_json::from_str(&run_tcl(&args)).expect("diag JSON");
    let lines: Vec<u64> = reports[0]["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|diagnostic| diagnostic["code"] == "T100")
        .filter_map(|diagnostic| diagnostic["line"].as_u64())
        .collect();
    assert_eq!(lines, [5, 8]);
}

#[test]
fn a_test_body_is_optimised_3548() {
    let script = "package require tcltest
proc p {} {set x [expr {1 + 2}]; return $x}
::tcltest::test t d -body {
    set x [expr {1 + 2}]
    return $x
} -result 3
";
    let text = run_tcl(&["opt", "--dialect", "tcl9.0", "--source", script]);
    assert_eq!(text.matches("return 3").count(), 2, "{text}");
}

/// The body of a test, and the variable it fails to read.
type Body = (&'static str, &'static [&'static str]);

/// The bodies of tests that call these procedures, under release `first` and
/// later.
fn check_bodies(first: &str, bodies: &[Body]) {
    const PROCEDURES: &str = "proc full {} {set ::y 1}
proc linked {} {global y; set y 1}
proc calls {} {linked}
proc computed n {set ::$n 1}
proc reads {} {global y; catch {list $y}}
proc own {} {set y 1}";
    let cases: Vec<Case> = bodies
        .iter()
        .map(|(body, unset)| {
            let script = format!(
                "package require tcltest\n{PROCEDURES}\n::tcltest::test t d -body {{\n{body}\n}}"
            );
            right(script.leak(), unset)
        })
        .collect();
    let from = RELEASES.iter().position(|release| *release == first);
    check_reports(&RELEASES[from.expect("a release")..], &cases);
    check_runs(first, &cases);
}

/// A pass before the one that a `break` ends is taken to have run.
#[test]
fn a_loop_in_a_test_left_by_break_3093() {
    check_bodies(
        "8.4",
        &[
            (
                r"set n 0; while 1 {if {[incr n] > 2} break; set v 1}; puts $v",
                &[],
            ),
            (
                r"foreach i {1 2 3} {if {$i == 3} break; set v $i}; puts $v",
                &[],
            ),
            (
                r"for {set i 0} {$i < 9} {incr i} {if {$i == 3} break; set v 1}; puts $v",
                &[],
            ),
            (r"while 1 {break; set v 1}; puts $v", &["v"]),
            (
                r"foreach i 1 {if {$i == 1} break; set v 1}; puts $v",
                &["v"],
            ),
            (
                r"set n 0; while 1 {if {[incr n] > 2} break}; puts $v",
                &["v"],
            ),
            (
                r"set n 0; while 1 {if {[incr n] > 2} break; set v 1; unset v}; puts $v",
                &["v"],
            ),
        ],
    );
}

/// A `trap` takes an error whose code is known.
#[test]
fn a_handler_of_a_known_error_code_in_a_test_3093() {
    check_bodies(
        "8.6",
        &[
            (
                r"try {expr {1/0}} trap {ARITH DIVZERO} {} {set k 1}; puts $k",
                &[],
            ),
            (
                r"set z 0; try {expr {1/$z}} trap ARITH {} {set k 1}; puts $k",
                &[],
            ),
            (r"try {error x} trap {} {} {set k 1} finally {puts $k}", &[]),
            (
                r"try {error x {} {A B}} trap A {} {set k 1} finally {puts $k}",
                &[],
            ),
            (
                r"try {error x {} {A B}} trap B {} {set k 1} finally {puts $k}",
                &["k"],
            ),
            (
                r#"try {error x {} "\{"} trap {} {} {set k 1} finally {puts $k}"#,
                &["k"],
            ),
            (
                r"set z 1; try {expr {1/$z}} trap ARITH {} {set k 1}; puts $k",
                &["k"],
            ),
        ],
    );
}

/// A script or a procedure in another frame sets the test's variable by a name
/// that means the same there.
#[test]
fn another_frame_sets_a_variable_of_a_test_3093() {
    check_bodies(
        "8.5",
        &[
            (
                r"catch {unset y}; namespace eval n {set ::y 1}; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; namespace eval :: {set y 1}; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; namespace eval n {upvar #0 y z; set z 1}; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; namespace eval n [list set ::y 1]; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; namespace eval n set ::y 1; puts $y",
                &[],
            ),
            (r"unset -nocomplain y; uplevel #0 {set y 1}; puts $y", &[]),
            (
                r"unset -nocomplain y; apply {{} {global y; set y 1}}; puts $y",
                &[],
            ),
            (r"unset -nocomplain y; full; puts $y", &[]),
            (r"unset -nocomplain y; linked; puts $y", &[]),
            (
                r"unset -nocomplain y; namespace eval n {calls}; puts $y",
                &[],
            ),
            (r"unset -nocomplain y; computed y; puts $y", &[]),
            (
                r"unset -nocomplain y; namespace eval n {set y 1}; puts $y",
                &["y"],
            ),
            (
                r"unset -nocomplain y; namespace eval n {proc q {} {set ::y 1}}; puts $y",
                &["y"],
            ),
            (
                r"unset -nocomplain y; apply {{} {set y 1}}; puts $y",
                &["y"],
            ),
            (r"unset -nocomplain y; reads; puts $y", &["y"]),
            (r"unset -nocomplain y; own; puts $y", &["y"]),
            (r"set y 1; namespace eval :: {unset y}; puts $y", &["y"]),
        ],
    );
}

/// The words of a test are substituted before its scripts run.
#[test]
fn a_test_with_a_bracket_in_a_word_3093() {
    check(&[
        right(
            "package require tcltest\n::tcltest::test t d -body {puts $t} -result [list 1]",
            &["t"],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -constraints [list] -body {puts $t}",
            &["t"],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -body {puts $t} -result [set t 1]",
            &[],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -setup {unset t} -body {puts $t} -result [set t 1]",
            &["t"],
        ),
        right(
            "package require tcltest\nset t 1\n::tcltest::test t d -body {puts $t} -result [unset t; list 1]",
            &["t"],
        ),
        right(
            "package require tcltest\n::tcltest::test t d -setup {set t 1} -body {puts $t} -result [list 1]",
            &[],
        ),
    ]);
}

/// Tcl's own test files import tcltest only when it isn't there yet. A `test`
/// that runs is the imported one, so the import's condition changes nothing.
#[test]
fn the_import_can_be_conditional_3093() {
    check(&[
        right(
            r#"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
test a {append command} {
    set x abcd
    append x
} abcd
test b d {
    proc foo {} {
        set y ""
        list [append y first] $y
    }
    foo
} {first first}"#,
            &[],
        ),
        right(
            r"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
test a d {
    set x 1
    list $x $y
} {}",
            &["y"],
        ),
        right(
            r"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
testConstraint known [info exists x]
test a d known {list $x} {}",
            &[],
        ),
    ]);
}

/// The event loop sets what a callback of the test writes.
#[test]
fn the_event_loop_sets_a_variable_of_a_test_3093() {
    check_bodies(
        "8.4",
        &[
            (
                r"unset -nocomplain y; after 0 {set y 1}; vwait y; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; after 0 {set y 1}; update; puts $y",
                &[],
            ),
            (
                r"unset -nocomplain y; after 0 [list set y 1]; update; puts $y",
                &[],
            ),
            (r"unset -nocomplain y; after 0 linked; update; puts $y", &[]),
            (
                r"unset -nocomplain y; after 0 {set z 1}; update; puts $y",
                &["y"],
            ),
            (r"unset -nocomplain y; after 0 {}; update; puts $y", &["y"]),
            (
                r"unset -nocomplain y; puts $y; after 0 {set y 1}; vwait y",
                &["y"],
            ),
        ],
    );
}

/// A command the document doesn't define is taken to succeed, so that the
/// cleanup reads what the scripts before it set.
#[test]
fn a_cleanup_after_an_unknown_command_3093() {
    const OPEN: &str = "package require tcltest\neval {proc open_it n {return $n}}\n";
    let cases: Vec<Case> = [
        ("-setup {set f [open_it x]} -cleanup {puts $f}", &[][..]),
        ("-body {open_it x; set f 1} -cleanup {puts $f}", &[]),
        ("-body {open_it x} -cleanup {puts $f}", &["f"]),
        (
            "-body {open_it x; set f 1; unset f} -cleanup {puts $f}",
            &["f"],
        ),
    ]
    .into_iter()
    .map(|(scripts, unset)| {
        let script = format!("{OPEN}::tcltest::test t d {scripts}");
        right(script.leak(), unset)
    })
    .collect();
    check(&cases);
}

/// A command the document doesn't define may set the variables it is told of.
#[test]
fn an_unknown_command_is_given_a_name_in_a_test_3093() {
    const FILL: &str = "package require tcltest
eval {proc fill {n args} {upvar 1 $n v; set v 1}}
proc plain {n} {return $n}";
    let cases: Vec<Case> = [
        ("fill y; puts $y", &[][..]),
        ("unset -nocomplain y; set r [fill y 5]; puts $y", &[]),
        ("set c fill; $c y; puts $y", &[]),
        ("fill x; puts $y", &["y"]),
        ("puts $y; fill y", &["y"]),
        ("plain y; puts $y", &["y"]),
    ]
    .into_iter()
    .map(|(body, unset)| {
        let script = format!("{FILL}\n::tcltest::test t d -body {{{body}}}");
        right(script.leak(), unset)
    })
    .collect();
    check(&cases);
}

/// A procedure that replaces a standard command does what its own body says.
#[test]
fn a_replaced_command_is_given_a_name_in_a_test_3093() {
    let cases: Vec<Case> = [
        ("args", "return 1", "fblocked y; list $y", &["y"][..]),
        ("n", "upvar 1 $n v; set v 1", "fblocked y; list $y", &[]),
        ("n", "upvar 1 $n v; set v 1", "fblocked x; list $y", &["y"]),
    ]
    .into_iter()
    .map(|(params, does, body, unset)| {
        let script = format!(
            "package require tcltest\n\
             rename ::fblocked ::old\nproc ::fblocked {{{params}}} {{{does}}}\n\
             ::tcltest::test t d -body {{{body}}}"
        );
        right(script.leak(), unset)
    })
    .collect();
    check(&cases);
}

/// All the options of a test in one word are the options of the test. What such
/// a test unsets for a later one is not followed.
#[test]
fn the_options_in_one_word_3601() {
    check(&[
        right(
            r"package require tcltest
::tcltest::test t d {-body {puts $x}}",
            &["x"],
        ),
        right(
            r"package require tcltest
::tcltest::test t d {
    -setup {set x 1}
    -body {puts $x; puts $y}
    -cleanup {unset x}
}",
            &["y"],
        ),
        missed(
            r"package require tcltest
namespace import ::tcltest::*
set x 1
test a d {-body {puts $x} -cleanup {unset x}}
test b d {-body {puts $x}}",
            &["x"],
        ),
        right(
            r"package require tcltest
catch {::tcltest::test t d {-body {puts $x}}}",
            &["x"],
        ),
        // As with options written as words: the read fails wherever it runs.
        Case {
            script: r"package require tcltest
::tcltest::test t d {-constraints never -body {puts $x}}",
            unset: &[],
            reported: &["x"],
        },
    ]);
}

/// The form without options is known from its odd number of words, whatever
/// the constraints are.
#[test]
fn a_computed_constraint_does_not_hide_the_body() {
    check(&[
        right(
            r"package require tcltest
set c [list unix]
::tcltest::test t d $c {puts $x} 1",
            &["x"],
        ),
        right(
            r"package require tcltest
set c [list unix]
::tcltest::test t d $c {set x 1; puts $x} 1",
            &[],
        ),
    ]);
}

/// Tcl's own test files import tcltest only when it isn't there yet. A `test`
/// that runs is the imported one, so the import's condition changes nothing.
#[test]
fn the_import_can_be_conditional_3093() {
    check(&[
        right(
            r#"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
test a {append command} {
    set x abcd
    append x
} abcd
test b d {
    proc foo {} {
        set y ""
        list [append y first] $y
    }
    foo
} {first first}"#,
            &[],
        ),
        right(
            r"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
test a d {
    set x 1
    list $x $y
} {}",
            &["y"],
        ),
        right(
            r"if {[lsearch [namespace children] ::tcltest] == -1} {
    package require tcltest
    namespace import -force ::tcltest::*
}
testConstraint known [info exists x]
test a d known {list $x} {}",
            &[],
        ),
    ]);
}
