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

//! A variable whose name a word computes, bound by a loop, a handler, an unset
//! or an alias (#3272), and in a script inside a substitution (#3381):
//! `foreach $v` may write any variable, so `tcl opt` keeps the program's
//! behaviour under each release's tclsh.

mod common;

#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike};

/// `body` between a store of `n` and each way of reading it afterwards, in a
/// procedure given the name and in the global frame.
fn programs(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for after in [
        "puts \"$n $n\"",
        "puts [info exists n]; set n 8; puts $n",
        "set v 5; set names 6; puts $v$names",
        "",
    ] {
        out.push(format!(
            "proc p {{v names}} {{\nset n 41\n{body}\n{after}\n}}\n\
             puts [catch {{p n {{n q}}}} e]\nputs $e\n"
        ));
        out.push(format!(
            "set v n\nset names {{n q}}\nset n 41\n{body}\n{after}\n"
        ));
    }
    out
}

fn unset_reads(source: &str) -> usize {
    diagnostics_at(source, "tcl8.6", &["W210"])
        .iter()
        .filter(|(_, _, code)| code == "W210")
        .count()
}

fn assert_each_behaves_alike(since: &str, bodies: &[&str]) {
    for (series, tclsh) in tclshs_from(since) {
        for body in bodies {
            for source in programs(body) {
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}

#[test]
fn a_loop_may_write_any_variable() {
    assert_each_behaves_alike(
        "8.4",
        &[
            "foreach $v {1 2} {}",
            "foreach $names {1 2} {}",
            "foreach \"q $v\" {1 2} {}",
            "foreach [set v] {1 2} {}",
            "foreach q 1 $v 5 {}",
            "foreach $v {5} {break}",
            "foreach $v {} {}",
            "foreach k {1 2} {puts $n; foreach $v \"7 $k\" {}}",
            "puts [foreach $v {1 2} {}]",
            "if {[catch {foreach $v {1 2} {}}]} {puts e}",
        ],
    );
    assert_each_behaves_alike(
        "8.6",
        &[
            "lmap $v {1 2} {}",
            "dict for $names {a b} {}",
            "dict map \"$v q\" {a b} {}",
            "dict filter {a b} script $names {expr 1}",
            "dict filter {a b} s \"$v q\" {expr 1}",
            "puts [dict filter {a b} script $names {expr 1}]",
        ],
    );
}

/// `dict filter` runs its script in this frame and binds the pair there.
#[test]
fn dict_filter_binds_its_pair() {
    assert_each_behaves_alike(
        "8.6",
        &[
            "dict filter {a b} script {n q} {expr 1}",
            "dict filter {a b} script {k q} {incr n; expr 1}",
            "dict filter {a b n c} key $v",
        ],
    );
}

#[test]
fn a_handler_may_write_any_variable() {
    assert_each_behaves_alike(
        "8.6",
        &[
            "try {error a} on error $v {}",
            "try {error a} on error $names {}",
            "try {error a} on error [list $v o] {puts $n}",
            "try {error a} on error [list e n] {}",
            "try {error a b {X Y}} trap X \"$v o\" {puts [dict get $o -errorcode]}",
            "try {error a} on error $v {} finally {puts $n}",
            "try {error a} on ok $v - on error {} {}",
            "puts [try {error a} on error $v {}]",
        ],
    );
}

#[test]
fn an_unset_or_alias_may_reach_any_variable() {
    assert_each_behaves_alike(
        "8.5",
        &[
            "unset $v; set n 3",
            "unset -nocomplain $v; set n 3",
            "set z 0; unset z $v; set n 3",
            "puts <[unset $v]>",
            "catch {unset $v} m; puts $m",
            "puts [if 1 {unset $v}]",
            "upvar 0 $v m; set m 9",
            "upvar 0 $v m; puts [info exists m]; unset m; set n 3",
            "set level 0; upvar $level $v m; incr m",
            "puts [upvar 0 $v m]; incr m",
            "upvar #0 $v m; incr m",
            "upvar \\#0 $v m; incr m",
            "puts [upvar #0 $v m]; incr m",
            "if {[catch {upvar #0 $v m}]} {puts e}; incr m",
            "puts [catch {upvar 0 $v m; incr m}]",
            "namespace upvar :: $v m; catch {incr m}",
            "puts [namespace upvar :: $v m]; catch {incr m}",
        ],
    );
}

/// A command in an `incr` amount, a `switch` subject or a quoted operand of an
/// expression is evaluated like any other.
#[test]
fn a_command_in_any_word_may_reach_any_variable() {
    assert_each_behaves_alike(
        "8.4",
        &[
            "set t 0; incr t [set $v]; puts $t",
            "set t 0; incr t 1[foreach $v 77 {}]; puts $t",
            "set t 0; incr t [unset $v]1; puts $t",
            "switch [set $v] {41 {puts yes}}",
            "switch [foreach $v 77 {}] {{} {puts $n}}",
            "switch [unset $v] {{} {puts gone}}",
            "if {\"[set $v]\" eq \"41\"} {puts y}",
            "if {0} {} elseif {\"[set $v]\" eq \"41\"} {puts y}",
            "while {\"x[foreach $v 77 {}]\" ne \"x\"} {}",
            "puts [expr {\"[set $v]\" + 1}]",
            "expr {\"[set $v]\" + 1}",
        ],
    );
}

/// The word that lists a handler's variables, and a computed selector, are
/// read before the body runs, and name no variable of their own spelling.
#[test]
fn the_word_that_names_a_handlers_variables_is_read() {
    let programs = [
        "proc p {} {set v n; try {error a} on error $v {}; puts [info exists v]; puts $v$n}\np\n",
        "proc p {} {set v n; try {} on error $v {}; set v 5; puts $v}\np\n",
        "proc p {} {set c X; try {error a b X} trap $c {} {puts hit}; set c 3; puts $c}\np\n",
        "proc p {} {set v n; set w v; try {error 5} on error [set $w] {}; puts $n}\np\n",
        "set v n\ntry {error a} on error $v {}\nputs [catch {foo x}]\nputs $v\n",
    ];
    for (series, tclsh) in tclshs_from("8.6") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

/// An alias of an element whose index is computed reaches every element, and
/// one made inside another command is as good as one that is not.
#[test]
fn an_alias_of_a_computed_element_reaches_the_array() {
    let bodies = [
        "upvar 0 a($i) m\nincr m\nif {[info exists a(x)]} {puts $a(x)} else {puts no}",
        "upvar 0 a($i) m\nset m 5\nif {![info exists a(x)]} {set a(x) 0}\nputs $a(x)",
        "set a(x) 1\nif {[catch {upvar 0 a($i) m}]} return\nset m 5\nset a(x) 7\nputs $m",
        "time {upvar 0 a($i) m}\nset a(x) 1\nset m 5\nputs $a(x)",
        "puts [upvar 0 a($i) m]\nset a(x) 1\nif {[info exists m]} {puts yes} else {puts no}",
        "puts [catch {upvar 0 ::ns::$i m}]\nset m 5\nset ::ns::x 7\nputs $m",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for body in bodies {
            let source = format!("namespace eval ns {{}}\nproc p {{i}} {{\n{body}\n}}\np x\n");
            rewrite_behaves_alike(&source, series, &tclsh);
            assert_eq!(unset_reads(&source), 0, "{source}");
        }
    }
}

/// Another word of the command may write the variable the binding word reads,
/// and a handler binds only the first two names of its list.
#[test]
fn a_binding_word_is_read_whatever_the_other_words_write() {
    let mut programs = Vec::new();
    for body in [
        "set v n\nforeach $v [set v u] {}",
        "set v n\nforeach $v {1 2} q [set v u] {}",
        "set v n\nforeach q [set v u] $v {1 2} {}\nputs $u",
        "foreach q [set v u] $v {1 2} {}\nputs $u",
        "set o 5\nset v {e z}\ncatch {foreach \"$v o\" {1 2 3} {}}\nputs $o",
    ] {
        programs.push(("8.4", format!("{body}\nputs end\n")));
        programs.push(("8.4", format!("proc p {{}} {{\n{body}\nputs end\n}}\np\n")));
    }
    for body in [
        "set v n\ntry {error a} on error $v {} on ok [set v u] {}",
        "set v {a b}\ndict for \"$v\" [set v {a b}] {}",
        "set o 5\nset v {e z}\ntry {error x} on error \"$v o\" {}\nputs $o",
        "set n 41\nset {n n n} q\ntry {error x} on error ${n n n} {}\nputs $n",
    ] {
        programs.push(("8.6", format!("{body}\nputs end\n")));
        programs.push(("8.6", format!("proc p {{}} {{\n{body}\nputs end\n}}\np\n")));
    }
    for (since, source) in programs {
        for (series, tclsh) in tclshs_from(since) {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
        assert_eq!(unset_reads(&source), 0, "{source}");
    }
}

/// #3381
#[test]
fn a_nested_script_may_reach_any_variable() {
    assert_each_behaves_alike(
        "8.6",
        &[
            "if {[catch {set $v} r]} {puts none} else {puts $r}",
            "puts [catch {set $v} r]$r",
            "if {[catch {puts [set $v]}]} {puts none}",
            "if {[catch {incr $v} r]} {puts none} else {puts $r}",
            "puts [catch {lindex [set $v] 0} r]$r",
            "puts [catch {expr {[set $v]+1}} r]$r",
            "puts [eval {set $v}]",
            "puts [if {1} {set $v}]",
            "puts [foreach q 1 {puts [set $v]}]",
            "puts [lmap q 1 {set $v}]",
            "puts [try {set $v} finally {}]",
            "while {[catch {set $v 5} r]} {break}; puts $r",
            "switch [if 1 {set $v 3}] {3 {puts three}}",
            "for {set i 0} {$i < [if 1 {set $v 2}]} {incr i} {}",
            "return [catch {set $v} r]$r",
            "return [if 1 {set $v}]",
        ],
    );
}

/// The program from #3341.
#[test]
fn a_computed_loop_variable_replaces_a_constant() {
    let source = "proc p {} {set l {a b}; set v l; foreach $v {1 2} {}; puts \"$l $l\"}\np\n";
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
        assert!(opt_under(source, series).contains("set l {a b}"));
    }
}

/// A name written out, or braced, is no computed name.
#[test]
fn a_literal_name_blocks_nothing() {
    for bind in [
        "foreach q {1 2} {puts $q}",
        "foreach {$v} {1 2} {puts ${$v}}",
        "try {error a} on error m {puts $m}",
        "upvar 0 other m; incr m",
    ] {
        let source = format!("proc p {{v}} {{\nset n 41\n{bind}\nputs $n\n}}\n");
        assert!(opt_under(&source, "8.6").contains("puts 41"), "{source}");
    }
}

/// `upvar #0 $name state` in a procedure aliases no variable of the procedure,
/// however the level is spelled.
#[test]
fn a_global_alias_in_a_procedure_reaches_no_local() {
    for level in ["#0", "\\#0", "1"] {
        let source =
            format!("proc p {{v}} {{\nset n 41\nupvar {level} $v state\nincr state\nputs $n\n}}\n");
        assert!(opt_under(&source, "8.6").contains("puts 41"), "{source}");
    }
}

/// A variable such a loop may set is not reported as read before it is set.
#[test]
fn a_name_a_computed_binding_may_set_is_not_unset() {
    for bind in [
        "foreach $v {1 2} {}",
        "try {error a} on error $v {}",
        "dict filter {a b} script {n q} {expr 1}",
        "puts [catch {foreach $v {1 2} {}}]",
    ] {
        let source = format!("proc p {{v}} {{\n{bind}\nputs $n\n}}\n");
        assert_eq!(unset_reads(&source), 0, "{source}");
    }
}

/// A list a loop walks names no variable: `foreach a $l b $l` binds only `a`
/// and `b`, so the read of `n` is still reported and `n` still folds.
#[test]
fn a_computed_list_names_no_variable() {
    for bind in [
        "foreach a $l b $l {}",
        "foreach {a b} $l c [list 1] {}",
        "foreach a [lindex $l 0] b [lindex $l 1] c $l {}",
        "puts [foreach a $l b $l {}]",
        "lmap a $l b $l {}",
        "dict for {a b} $l {}",
        "try {error a} on error {a b} {}",
    ] {
        let read = format!("proc p {{l}} {{\n{bind}\nputs $n\n}}\n");
        assert_eq!(unset_reads(&read), 1, "{read}");
        let stored = format!("proc p {{l}} {{\nset n 41\n{bind}\nputs $n\n}}\n");
        assert!(opt_under(&stored, "8.6").contains("puts 41"), "{stored}");
    }
}

/// An expansion after a subcommand that isn't known hides no script: the read
/// after `dict none {*}$l` is reported, the one after `dict map {*}$l` not.
#[test]
fn an_unknown_subcommand_runs_no_script() {
    for (command, reads) in [("dict none {*}$l", 1), ("dict map {*}$l", 0)] {
        for text in [command.to_owned(), format!("puts [{command}]")] {
            let source = format!("proc p {{l}} {{\n{text}\nputs $n\n}}\n");
            assert_eq!(unset_reads(&source), reads, "{source}");
        }
    }
}
