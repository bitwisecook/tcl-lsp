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

//! `if` substitutes its words before it tests any condition, so an unbraced
//! `elseif` condition runs even when it is never reached (#3340).

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::{diagnostics_at, run_tclsh};
use rewrite::{opt_under, rewrite_behaves_alike};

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
fn an_unbraced_later_condition_runs_before_the_first_test() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc f {} {puts called; return 0}\nproc p {} {if {1} {puts a} elseif [f] {puts b}}\np\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if {$a} {set r $i; puts $r} elseif [set i 5] {puts b}}\np 1\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if {$a} {puts $i} elseif [incr i] {puts b}; puts $i}\np 1\np 0\n",
        ),
        (
            "8.4",
            "proc p {a} {if {$a} {puts a} elseif [error boom] {puts b}}\nputs [catch {p 1} m]$m\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 3; if $a {puts a$i} elseif [set i 0] {puts b} elseif [incr i 4] {puts c$i}}\np 1\np 0\n",
        ),
        (
            "8.4",
            "proc p {} {if {1} {puts a} elseif [expr {1/0}] {puts b}}\nputs [catch p m]$m\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if $a {puts a$i} elseif [string equal [incr i] 1] {puts b$i}}\np 1\np 0\n",
        ),
    ]);
}

#[test]
fn an_unbraced_later_condition_reads_what_was_set_before_the_first_test() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc p {} {set x 0; if {[set x 1] == 5} {puts a} elseif $x==1 {puts yes} else {puts no}}\np\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 3; if {[incr i] > 9} {puts a} elseif $i==3 {puts old} elseif {$i==4} {puts new}}\np 1\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if {[catch {incr i}]} {puts a} elseif $i==0 {puts old} else {puts new$i}}\np 1\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if {[expr {[incr i] > 9}]} {puts a} elseif $i==0 {puts old} else {puts new$i}}\np 1\n",
        ),
    ]);
}

/// Conditions that change nothing leave the clauses as they are written, and
/// a warning inside one stays at its line.
#[test]
fn a_condition_that_only_reads_keeps_the_clauses() {
    assert_rewrites_behave_alike(&[
        (
            "8.4",
            "proc p {a} {if {$a} {puts a} elseif {[error boom]} {puts b}}\nputs [catch {p 1} m]$m\n",
        ),
        (
            "8.4",
            "proc p {a b} {set i 0; if {$a} {puts a$i} elseif $b==1 {puts b$i} else {puts c$i}}\np 1 1\np 0 1\np 0 0\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 3; if {[string equal $a 1]} {set r 5; puts $r} elseif [string equal $a $i] {puts b} else {puts c}}\np 1\np 3\np 0\n",
        ),
        (
            "8.4",
            "proc p {a} {set i 0; if [incr i] {puts a$i} elseif $i==1 {puts b}}\np 1\n",
        ),
    ]);
    let lines = |condition: &str| -> Vec<u64> {
        let source = "proc p {a b} {\n\tif {$a} {\n\t\tputs x\n\t} elseif CONDITION {\n\t\tputs $unset\n\t}\n}\np 1 2\n"
        .replace("CONDITION", condition);
        diagnostics_at(&source, "tcl8.6", &["W210"])
            .iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, _, _)| *line)
            .collect()
    };
    let braced = lines("{$b == 1}");
    assert_eq!(braced.len(), 1, "{braced:?}");
    assert_eq!(lines("$b==1"), braced);
    assert_eq!(lines("[string equal $a $b]"), braced);
}

/// A parameter may hold `[set i 1]`, which the condition then runs (#3338).
#[test]
fn a_store_moves_into_a_branch_past_a_condition_that_only_reads() {
    let program = |first: &str, condition: &str| {
        "proc p {a} {\n\tFIRST\n\tset i 7\n\tif {$b == 3} {\n\t\tputs a\n\t} elseif CONDITION {\n\t\tputs $i\n\t}\n}\np {[set i 1]}\n"
            .replace("FIRST", first)
            .replace("CONDITION", condition)
    };
    let moves = |first: &str, condition: &str| {
        opt_under(&program(first, condition), "8.6").contains("set i 7; puts $i")
    };
    assert!(moves("set b [string length $a]", "$b==1"));
    assert!(!moves("set b [string length $a]", "[incr i]"));
    assert!(!moves("set b $a", "$b==1"));
    assert_rewrites_behave_alike(&[("8.4", &program("set b $a", "$b==1"))]);
}
