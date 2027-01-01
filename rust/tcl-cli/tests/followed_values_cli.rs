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
//! Which stores the analyser follows to the reads after them: T100 where input
//! reaches an `eval`, W211 where nothing reads a variable, and the stores
//! `tcl opt` may remove.

use std::process::Command;

const DIALECTS: [&str; 3] = ["tcl8.4", "tcl8.6", "tcl9.0"];

/// The lines with a finding of `code`.
fn found(code: &str, source: &str, dialect: &str) -> Vec<u64> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let mut lines: Vec<u64> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == code)
        .map(|item| item["line"].as_u64().expect("line"))
        .collect();
    lines.dedup();
    lines
}

fn check(code: &str, source: &str, expected: &[u64]) {
    for dialect in DIALECTS {
        assert_eq!(
            found(code, source, dialect),
            expected,
            "{dialect}\n{source}"
        );
    }
}

fn optimised(source: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["opt", "--profile", "full", "--source", source])
        .output()
        .expect("run tcl opt");
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

#[test]
fn a_later_clean_write_through_another_name_wins_3095() {
    check(
        "T100",
        "proc p {} {\n upvar 0 x y\n set y [gets stdin]\n set x {puts clean}\n eval $y\n}\np\n",
        &[],
    );
    check(
        "T100",
        "proc p {} {\n set x [gets stdin]\n upvar 0 x y\n set y {puts clean}\n eval $x\n}\np\n",
        &[],
    );
}

#[test]
fn an_element_written_through_an_array_alias_is_followed_3158() {
    check(
        "T100",
        "proc p {} {\n array set a {k {puts clean}}\n upvar 0 a b\n set b(k) [gets stdin]\n eval $a(k)\n}\np\n",
        &[5],
    );
}

#[test]
fn a_later_write_in_a_loop_reaches_the_next_pass_3094() {
    check(
        "T100",
        "proc p {} {\n set x {puts clean}\n foreach i {1 2} {\n  eval $x\n  set x [gets stdin]\n }\n}\np\n",
        &[4],
    );
}

#[test]
fn writes_that_never_run_are_ignored_3156() {
    for write in [
        "foreach i {} {set y [gets stdin]}",
        "while 0 {set y [gets stdin]}",
        "for {set i 0} {$i < 0} {incr i} {set y [gets stdin]}",
        "if 0 {set y [gets stdin]}",
        "set c 0; if {$c} {set x [gets stdin]}",
    ] {
        let source = format!(
            "proc p {{}} {{\n set x {{puts clean}}\n upvar 0 x y\n {write}\n eval $x\n}}\np\n"
        );
        check("T100", &source, &[]);
    }
    check(
        "T100",
        "proc p {c} {\n set x {puts clean}\n if {$c} {set x [gets stdin]}\n eval $x\n}\np 1\n",
        &[4],
    );
}

/// Before Tcl 9, `set x` in the namespace falls back to the existing `::x`.
#[test]
fn global_in_a_namespace_eval_makes_no_link_3157() {
    let source = "set ::x {puts clean}\nnamespace eval nq {\n global x\n set x [gets stdin]\n eval $::x\n}\n";
    assert_eq!(found("T100", source, "tcl8.4"), [5]);
    assert_eq!(found("T100", source, "tcl8.6"), [5]);
    assert_eq!(found("T100", source, "tcl9.0"), Vec::<u64>::new());
}

#[test]
fn a_nested_increment_leaves_a_counter_clean() {
    check(
        "T100",
        "proc p {chan} {\n gets $chan state(i)\n for {set n 0} {($n + 64) <= 128} {} {\n  use [string range $state(i) $n [incr n 64]]\n }\n}\n",
        &[],
    );
}

#[test]
fn a_nested_loop_over_one_element_leaves_the_others_3095() {
    for command in ["foreach a(k) $t {}", "if 1 {foreach a(k) $t {}}"] {
        let source = format!("set t [gets stdin]\nset a(j) 1\nset r [{command}]\neval $a(j)\n");
        check("T100", &source, &[]);
    }
}

/// Both names of the global are written by the call, in no set order.
#[test]
fn a_call_that_writes_a_global_keeps_the_taint_under_each_name() {
    let source =
        "package require Tk\nproc p {} {\n entry .e -textvariable value\n}\np\neval $::value\n";
    for _ in 0..8 {
        assert_eq!(found("T100", source, "tcl8.6"), [6]);
    }
}

/// `set` may be another command here, which is no read of the variable.
#[test]
fn a_store_that_may_run_another_command_can_still_be_unused_3520() {
    let imports = "namespace eval ::m {namespace import ::other::*}\n";
    for (body, expected) in [
        ("if {$r} {set p 1}", &[2][..]),
        ("if {$r} {set p [g 1]}", &[2]),
        ("set p 1; set p 2; if {$r} {puts $p}", &[]),
        ("if {$r} {set p 1}; puts [info exists p]", &[]),
        ("if {$r} {set p 1}\n g $r", &[2]),
    ] {
        let source = format!("{imports}proc ::m::f {{r}} {{{body}}}\n");
        check("W211", &source, expected);
    }
}

#[test]
fn a_store_before_a_switch_goes_only_where_the_arms_surely_store_3520() {
    let body = "::set r 0; switch -glob -- $y {a* {set r 1} default {set r 2}}; puts $r";
    let program = |own: &str| {
        optimised(&format!(
            "namespace eval n {{{own}\nproc p {{y}} {{{body}}}}}\nn::p ab\n"
        ))
    };
    assert!(!program("").contains("set r 0"));
    assert!(program("proc set args {return}").contains("set r 0"));
}

/// Tcl makes up the name `open` returns, and this end of a socket has its own
/// address. What is read from it and the address of its peer are input.
#[test]
fn a_socket_gives_input_but_for_its_own_address() {
    check("T100", "set c [open f]\neval $c\n", &[]);
    let own = |command: &str| {
        format!("set s [socket localhost 80]\nset d [{command} $s -sockname]\neval $d\n")
    };
    check("T100", &own("fconfigure"), &[]);
    assert!(found("T100", &own("chan configure"), "tcl9.0").is_empty());
    for body in [
        "gets $s d",
        "set d [read $s]",
        "set d [fconfigure $s]",
        "set d [fconfigure $s -peername]",
        "set d [lindex [fconfigure $s -peername] 1]",
        "set d [chan configure $s]",
        "set d [chan configure $s -peername]",
    ] {
        let source = format!("set s [socket localhost 80]\n{body}\neval $d\n");
        check("T100", &source, &[3]);
    }
}

/// `dict with` sets a variable for each key, also for a command that stands in
/// a value beside a loop.
#[test]
fn a_dictionary_key_is_set_for_a_nested_loop_2502() {
    let program = |unset: &str| {
        format!(
            "set style [dict create radius {{8 8}}]\ndict with style {{}}\n{unset}\nset radius [lmap r $radius {{expr {{$r + 1}}}}]\n"
        )
    };
    for dialect in ["tcl8.6", "tcl9.1"] {
        assert_eq!(
            found("W210", &program(""), dialect),
            Vec::<u64>::new(),
            "{dialect}"
        );
        let unset = found("W210", &program("unset radius"), dialect);
        assert_eq!(unset, [4], "{dialect}");
    }
}
