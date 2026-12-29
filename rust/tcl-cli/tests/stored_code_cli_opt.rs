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

//! `tcl opt` around code that a value or a callback holds: the event handlers
//! it stores and the commands it replaces (#3085), a link whose level is
//! computed (#3437), a pattern word that a `switch` substitutes whatever
//! it selects (#3340), and an existence test whose key may be unset.

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};

/// The oldest and the newest `tclsh` here: each program runs `opt` once a
/// version, and what these tests check is alike in between.
fn outer_tclshs() -> Vec<(&'static str, String)> {
    let mut found = tclshs_from("8.4");
    if found.len() > 2 {
        found.drain(1..found.len() - 1);
    }
    found
}

/// The event handler that unseen code stored runs in `update` and `vwait`.
#[test]
fn a_handler_that_stored_code_scheduled_may_write() {
    for (series, tclsh) in outer_tclshs() {
        for run in [
            "if 1 $cb",
            "catch $cb",
            "switch x x $cb",
            "switch x [list x $cb]",
            "set clauses [list x $cb]; switch x $clauses",
            "foreach q 1 $cb",
            "proc r {x} {if 1 $x}; r $cb",
            "proc r {} $cb; r",
        ] {
            for wait in ["update", "after 5 {set ::go 1}; vwait ::go"] {
                let source = format!(
                    "set b foo\nset cb {{after 0 {{set ::b bar}}}}\n{run}\nset b foo\n{wait}\nputs $b\n"
                );
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}

/// With no unseen code, `update` keeps every fact.
#[test]
fn an_event_loop_with_visible_handlers_keeps_facts() {
    let source = "set b foo\nafter 0 {set ::c bar}\nupdate\nputs $b\n";
    let optimised = statements_of(&opt_under(source, "8.6"));
    assert!(optimised.contains("puts foo"), "{optimised}");
}

/// Code in a value may replace a builtin or a procedure.
#[test]
fn stored_code_that_replaces_a_command_bars_its_fold() {
    let string = "rename ::string ::s2; proc ::string args {return X}";
    let procedure = "proc g {} {return 2}";
    for (series, tclsh) in outer_tclshs() {
        for (code, used) in [(string, "string length abc"), (procedure, "g")] {
            for run in [
                format!("after 0 {{{code}}}; update"),
                format!("after 0 {{eval {{{code}}}}}; update"),
                format!("set c {{{code}}}; after 0 $c; update"),
                format!("set c {{after 0 {{{code}}}}}; if 1 $c; update"),
                format!("proc h c {{after 0 $c}}; h {{{code}}}; update"),
                format!("set c {{{code}}}; if 1 $c"),
                format!("set c [list 1 {{{code}}}]; if 1 [lindex $c 1]"),
                format!("trace variable x w {{{code};#}}; set x 1"),
            ] {
                if run.starts_with("trace") && series.starts_with('9') {
                    continue;
                }
                let source =
                    format!("proc g {{}} {{return 1}}\nputs [{used}]\n{run}\nputs [{used}]\n");
                let optimised = rewrite_behaves_alike(&source, series, &tclsh);
                assert!(optimised.contains(&format!("puts [{used}]")), "{optimised}");
            }
        }
    }
}

/// Text that only declares a procedure replaces nothing.
#[test]
fn a_declaration_bars_no_fold() {
    let source =
        "proc g {} {return 1}\nset c {proc other {} {}}\nputs [g]\nputs [string length abc]\n";
    let optimised = statements_of(&opt_under(source, "8.6"));
    assert!(optimised.contains("puts 1\nputs 3"), "{optimised}");
}

/// `upvar $level n m` may link `m` to this frame's `n`.
#[test]
fn a_link_at_a_computed_level_may_name_a_local() {
    for (series, tclsh) in outer_tclshs() {
        for link in [
            "upvar $lev n m",
            "upvar $lev q r n m",
            "upvar [set lev] n m",
            "set i [upvar $lev n m]",
            "if {[catch {upvar $lev n m}]} {puts bad}",
            "foreach w 1 {upvar $lev n m}",
        ] {
            for used in [
                "set m 77; puts $n",
                "incr m; puts $n",
                "set n 5; puts $m",
                "foreach m {1 2} {puts $n}",
            ] {
                let source = format!(
                    "proc p {{lev}} {{set n 41; {link}; {used}}}\n\
                     proc o {{}} {{set n 8; p 0; puts $n; p 1; puts $n}}\nputs [catch o e]$e\n"
                );
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
    let other = "proc p {lev} {set k 3; upvar $lev n m; set m 1; puts $k}\n";
    let optimised = statements_of(&opt_under(other, "8.6"));
    assert!(optimised.contains("puts 3"), "{optimised}");
}

/// A computed level hides no read of an unset name.
#[test]
fn a_link_at_a_computed_level_keeps_the_unset_read() {
    let source = "proc p {lev} {upvar $lev n m; puts $m$unset}\n";
    let found = diagnostics_at(source, "tcl8.6", &["W210"]);
    assert!(found.iter().any(|(_, _, code)| code == "W210"), "{found:?}");
}

/// The key of an element is substituted before the test runs.
#[test]
fn an_existence_test_with_an_unset_key_raises() {
    for (series, tclsh) in outer_tclshs() {
        for before in ["", "set k 1", "set k 1; unset k", "array set k {1 2}"] {
            for test in [
                "if {[info exists a($k)]} {puts yes} else {puts no}",
                "set r [info exists a($k)]; puts $r",
                "set r [info exists a(x${k})]; puts $r",
            ] {
                let source = format!("proc p {{}} {{{before}\n{test}}}\nputs [catch p e]$e\n");
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
    let source = "proc p {} {set k 1; if {[info exists a($k)]} {puts yes} else {puts no}}\n";
    let optimised = statements_of(&opt_under(source, "8.6"));
    assert!(!optimised.contains("puts yes"), "{optimised}");
}

/// `switch` substitutes the words of the patterns past the one that matches.
#[test]
fn a_later_pattern_word_of_a_decided_switch_still_runs() {
    for (series, tclsh) in outer_tclshs() {
        for clauses in [
            "1 {puts o} [set x 2] {puts q}",
            "1 {puts o} \"$unset\" {puts q}",
            "1 {puts o} {[set x 2]} {puts q}",
            "1 {puts o} 2 {puts q}",
        ] {
            let source = format!(
                "proc p {{}} {{switch 1 {clauses}; puts [info exists x]}}\nputs [catch p e]$e\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// A forwarded `break` leaves the loop and never starts its next pass.
#[test]
fn a_forwarded_break_starts_no_pass() {
    let body = "foreach i {1 2 3} {set v $i; my f; set v 9}; return $v";
    for (target, merges) in [("break", false), ("continue", true)] {
        let source =
            format!("oo::class create C {{forward f {target}; method m {{}} {{{body}}}}}\n");
        let found = diagnostics_at(&source, "tcl8.6", &["S101", "W220"]);
        let codes: Vec<&str> = found
            .iter()
            .map(|(_, _, code)| code.as_str())
            .filter(|code| *code != "S100")
            .collect();
        assert_eq!(
            codes,
            if merges { vec!["S101"] } else { vec![] },
            "{target}"
        );
    }
}

/// An expression in a value, evaluated in the body of a command kept whole,
/// may read any store (#3407).
#[test]
fn an_unread_expression_in_a_nested_body_keeps_the_store() {
    for (series, tclsh) in outer_tclshs() {
        for body in [
            "time {if $c {puts y}} 2",
            "time {expr $c}",
            "time {while $c {break}}",
            "dict with d {expr $c}",
            "switch -regexp -matchvar m aa {a* {if $c {}}}",
        ] {
            let source = format!(
                "proc p {{c d}} {{set n 5; {body}; set n 8; return $n}}\nputs [catch {{p {{$n}} {{a 1}}}} e]$e\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
    let read = "proc p {} {set n 5; time {if {1 > 2} {puts y}}; set n 8; return $n}\nputs [p]\n";
    let optimised = statements_of(&opt_under(read, "8.6"));
    assert!(!optimised.contains("set n 5"), "{optimised}");
}
