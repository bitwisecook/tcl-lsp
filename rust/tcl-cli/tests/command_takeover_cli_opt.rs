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

//! `tcl opt` does not evaluate a call as the builtin or procedure its name
//! had before `coroutine NAME` or `interp create NAME` took it (#3262), nor as
//! the last of the commands an alias has named (#3282). Nor does it make a loop
//! of a procedure that another takes the name of while it runs (#3385).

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
fn a_coroutine_takes_over_a_command_name_3262() {
    assert_rewrites_behave_alike(&[
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\ncoroutine llength gen2\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\ncoroutine ::llength gen2\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\nset n llength\ncoroutine $n gen2\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\nproc mk {} {coroutine llength gen2}\nmk\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\nuplevel #0 {coroutine llength gen2}\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\nset x [coroutine llength gen2]\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc gen2 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\nif {[info exists tcl_version]} {coroutine llength gen2}\nputs [llength abc]\n",
        ),
        (
            "8.6",
            "proc pr {x} {return 1}\nproc gen3 {args} {set a [yield]; while 1 {set a [yield \"coro:$a\"]}}\ncoroutine pr gen3\nputs [pr abc]\n",
        ),
    ]);
}

#[test]
fn a_child_interpreter_takes_over_a_command_name_3262() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "set n llength\ninterp create $n\nputs [catch {llength abc}]\nputs [catch {set y [llength {a b}]}]\n",
        ),
        (
            "8.4",
            "interp create llength\nset r [catch {set y [llength {a b}]} m]\nputs $r\n",
        ),
        (
            "8.4",
            "proc f {x} {return $x}\ninterp create f\nset r [catch {set y [f 1]} m]\nputs $r\n",
        ),
    ]);
}

#[test]
fn a_name_no_builtin_has_leaves_the_builtins_alone() {
    for source in [
        "proc body {} {yield}\ncoroutine co body\nputs [llength {a b}]\n",
        "interp create kid\nputs [llength {a b}]\n",
        "interp create {kid llength}\nputs [llength {a b}]\n",
    ] {
        let report = opt_under(source, "8.6");
        assert!(!report.contains("[llength"), "{source}\n{report}");
    }
}

#[test]
fn an_alias_of_several_commands_is_none_of_them_3282() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "if {[clock seconds] > 0} {interp alias {} add {} incr} else {interp alias {} add {} append}\nproc p {} {set n 1; add n; puts $n}\np\n",
        ),
        (
            "8.4",
            "interp alias {} add {} incr\nproc p {} {set n 1; add n; puts $n}\np\ninterp alias {} add {} append\np\n",
        ),
        (
            "8.4",
            "interp alias {} add {} incr\nproc p {} {set n 1; add n; puts $n}\nproc q {} {interp alias {} add {} append}\np\nq\np\n",
        ),
        (
            "8.4",
            "interp alias {} add {} incr\nproc p {} {set n 1; add n; puts $n}\np\nproc add {v} {upvar 1 $v x; set x z}\np\n",
        ),
        (
            "8.4",
            "namespace eval w {interp alias {} ::w::add {} incr; proc p {} {set n 1; add n; puts $n}}\nw::p\ninterp alias {} ::w::add {} append\nw::p\n",
        ),
    ]);
}

#[test]
fn an_alias_of_one_command_is_still_evaluated() {
    for source in [
        "interp alias {} add {} incr\nproc p {} {set n 1; add n; puts $n}\np\n",
        "interp alias {} add {} incr\ninterp alias {} add {} incr\nproc p {} {set n 1; add n; puts $n}\np\n",
    ] {
        let report = opt_under(source, "8.6");
        assert!(!report.contains("puts $n"), "{source}\n{report}");
    }
}

/// Tcl's own command does not come back when the interpreter an alias points
/// into goes, and a delete trace on the alias may replace any other.
#[test]
fn a_name_an_alias_took_stays_unknown_after_its_interpreter_goes_3746() {
    const KID: &str = "interp create kid\ninterp eval kid {proc my args {return my}}\n";
    const READ: &str = "proc p {} {return [string length abc]}\n";
    for delete in ["interp delete kid", "set k kid\ninterp delete $k"] {
        let gone = format!(
            "{KID}interp alias {{}} string kid my\n{READ}puts [p]\n{delete}\nputs [catch p m]$m\n"
        );
        let traced = format!(
            "{KID}interp alias {{}} bar kid my\n{READ}puts [p]\nproc gone args {{proc ::string args {{return new}}}}\ntrace add command bar delete gone\n{delete}\nputs [p]\n"
        );
        assert_rewrites_behave_alike(&[("8.4", gone.as_str()), ("8.4", traced.as_str())]);
    }
}

#[test]
fn an_import_by_a_computed_path_may_take_a_builtin_3746() {
    for pattern in [
        "[namespace parent]::other",
        "-force [namespace parent]::string",
        "[namespace parent]::string",
        "[namespace parent]::*",
    ] {
        let source = format!(
            "namespace eval q {{namespace export string other; proc string args {{return q}}; proc other {{}} {{}}}}\nnamespace eval q::u {{namespace import {pattern}; proc p {{}} {{return [string length abc]}}}}\nputs [q::u::p]\n"
        );
        assert_rewrites_behave_alike(&[("8.4", source.as_str())]);
    }
}

/// Not turned into a loop: the second call of each reaches another command.
#[test]
fn a_procedure_that_is_replaced_while_it_runs_keeps_its_self_call_3385() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc ::f {n} {\n proc [namespace current]::f {n} {return new$n}\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc g {} {proc [namespace current]::f {n} {return new$n}}\nproc f {n} {\n g\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n if {$n == 0} {return done}\n set d f\n proc $d {n} {return new$n}\n return [f [expr {$n-1}]]\n}\nputs [f 3]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n rename f old\n proc h {n} {return h$n}\n rename h f\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n set me f\n rename $me \"\"\n interp alias {} $me {} append x\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n if {$n > 2} {return done$n}\n if {$n == 2} {proc [namespace current]::f n {return new$n}}\n return [f [expr {$n+1}]]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n proc [namespace current]::f {n} {return new$n}\n f $n\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n set x [proc f {n} {return new$n}]\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n if {[catch {proc [namespace current]::f {n} {return new$n}}]} {return bad}\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.4",
            "proc f {n} {\n interp alias {} f {} string length\n return [f $n]\n}\nputs [f abc]\n",
        ),
        (
            "8.6",
            "proc f {n} {\n coroutine f eval {yield 1; expr {40+2}}\n return [f $n]\n}\nputs [f 1]\n",
        ),
        (
            "8.5",
            "proc f {n m} {\n proc [namespace current]::f {n m} {return new$n$m}\n return [f $m $n]\n}\nputs [f 1 2]\n",
        ),
    ]);
}

#[test]
fn a_procedure_no_one_replaces_still_becomes_a_loop() {
    for source in [
        "proc f {n} {\n if {$n > 5} {return $n}\n return [f [expr {$n+1}]]\n}\nputs [f 1]\n",
        "package require Tcl\nproc f {n} {\n if {$n > 5} {return $n}\n return [f [expr {$n+1}]]\n}\nputs [f 1]\n",
        "proc other {} {proc third {} {return 3}; third}\nproc f {n} {\n if {$n > 5} {return $n}\n return [f [expr {$n+1}]]\n}\nputs [f 1][other]\n",
    ] {
        let report = opt_under(source, "8.6");
        assert!(report.contains("while {1}"), "{source}\n{report}");
    }
}

#[test]
fn a_computed_definition_in_a_substitution_may_replace_a_builtin() {
    assert_rewrites_behave_alike(&[(
        "8.4",
        "set n llength\nif {[catch {proc $n {n} {return new}}]} {puts bad}\nset y [llength {a b}]\nputs $y\n",
    )]);
}

/// `proc $n …` may take over a builtin, and the procedure it defines may read
/// or write its caller's locals, so a store ahead of a call of that builtin
/// stays (#3568).
#[test]
fn a_store_a_computed_definition_may_read_stays_3568() {
    let takeovers = [
        (
            "lappend",
            "{v args} {upvar 1 y z; ::append ::L <$z>; set z 7}",
        ),
        ("set", "{a args} {::append ::L ($a); uplevel 1 {::incr y}}"),
    ];
    let callers = "proc p {} {set y 1; lappend q a; set y 2; ::lappend ::L $y}\n\
                   proc q {} {set y 1; lappend q a; ::lappend ::L [expr {$y + 1}]}\n\
                   proc r {} {set y 1; lappend q a; return}\n\
                   proc s {} {::set y 1; set k 2; ::lappend ::L $y}\n";
    for (name, definition) in takeovers {
        for definer in [
            format!("foreach n {{{name}}} {{proc $n {definition}}}"),
            format!("proc def n {{proc $n {definition}}}\ndef {name}"),
        ] {
            let source = format!("::set ::L {{}}\n{callers}{definer}\np\nq\nr\ns\nputs $::L\n");
            assert_rewrites_behave_alike(&[("8.5", &source)]);
        }
    }
}

#[test]
fn a_condition_after_a_call_of_several_commands_is_not_constant_3282() {
    let body = "interp alias {} add {} incr\nproc p {} {\n\tset n 1\n\tadd n\n\tif {$n == 2} {puts a} else {puts b}\n}\np\n";
    let constant = |source: &str| {
        diagnostics_at(source, "tcl8.6", &["I230"])
            .iter()
            .any(|(_, _, code)| code == "I230")
    };
    assert!(constant(body));
    assert!(!constant(&format!(
        "interp alias {{}} add {{}} append\n{body}"
    )));
}

/// A script that a command inside `[…]` runs defines the procedure.
#[test]
fn a_definition_in_a_nested_body_takes_over_a_builtin_3450() {
    let programs: Vec<(&str, String)> = [
        "eval {proc llength {n} {return new}}",
        "if 1 {proc llength {n} {return new}}",
        "catch {proc llength {n} {return new}}",
        "foreach i 1 {proc llength {n} {return new}}",
        "if 1 {eval {proc llength {n} {return new}}}",
    ]
    .map(|script| {
        (
            "8.4",
            format!("set x [{script}]\nset y [llength {{a b}}]\nputs $y\n"),
        )
    })
    .into();
    let programs: Vec<_> = programs.iter().map(|(v, s)| (*v, s.as_str())).collect();
    assert_rewrites_behave_alike(&programs);
}
