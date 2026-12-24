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

//! Checks still run after code that the analysis cannot follow.
//!
//! `source`, `eval $argv` and the like may define or replace any command. The
//! code after them is still checked as the builtins it names, whichever body it
//! stands in. tclsh 8.6 and 9.0 raise "wrong # args" for every bare `lindex`
//! here.

use std::process::Command;

/// The `line` of each finding with `code`.
fn lines(source: &str, dialect: &str, code: &str) -> Vec<u64> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    let mut lines: Vec<_> = report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == code)
        .map(|item| item["line"].as_u64().expect("line"))
        .collect();
    lines.dedup();
    lines
}

fn check(source: &str, code: &str, expected: &[u64]) {
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            lines(source, dialect, code),
            expected,
            "{dialect}\n{source}"
        );
    }
}

/// One wrong call in each kind of body, on lines 2 to 9.
const BODIES: &str = "
if {[pid]} {lindex}
puts [catch {lindex} r]
proc p {} {lindex}
namespace eval n {if {[pid]} {lindex}}
proc q {} {if {[pid]} {lindex}}
puts [if {[pid]} {lindex}]
switch [pid] {1 {lindex}}
foreach a $argv {lindex}
";

#[test]
fn every_body_is_checked_after_unknown_code() {
    for first in [
        "",
        "source a.tcl",
        "source [file join [pwd] a.tcl]",
        "package require http",
        "eval $argv",
        "uplevel #0 $argv",
        "foo bar",
        "namespace import foo::*",
        "load x.so",
        "set x [catch {error a} r]; puts $r",
        "puts [exec ls]",
        "vwait forever",
    ] {
        check(
            &format!("{first}{BODIES}"),
            "E002",
            &[2, 3, 4, 5, 6, 7, 8, 9],
        );
    }
}

#[test]
fn method_bodies_are_checked_after_unknown_code() {
    check(
        "source a.tcl\noo::class create C {\n method m {} {\n  lindex\n }\n}\n",
        "E002",
        &[4],
    );
}

#[test]
fn scripts_nested_in_substitutions_are_checked_after_a_caught_error() {
    check(
        "puts [catch {error a} m]\nputs [list [catch {lindex} m] $m]\n",
        "E002",
        &[2],
    );
}

#[test]
fn a_moved_builtin_leaves_its_arguments_unread() {
    check("rename if xif\nsource a.tcl\nif 1 {lindex}\n", "E002", &[]);
}

#[test]
fn output_after_unknown_code_warns_about_input_but_not_constants() {
    let program =
        |body: &str| format!("proc t {{script}} {{\n{body}\n}}\nt {{open f}}\nt {{gets stdin}}\n");
    for tainted in [
        "catch {uplevel 1 $script} r; puts $r",
        "set r [gets stdin]; uplevel 1 $script; puts $r",
        "uplevel 1 $script; gets stdin r; puts stdout $r",
    ] {
        check(&program(tainted), "T101", &[2]);
    }
    let constant = "uplevel 1 $script; foreach r {a b} {puts $r}";
    check(&program(constant), "T101", &[]);
}

/// `eval $a` leaves every later command unproved, `if` and `catch` among them.
#[test]
fn input_in_a_body_after_unknown_code_is_followed() {
    for body in [
        "if {[pid]} {\neval $a}",
        "if {$b} {puts a} {\neval $a}",
        "while {[pid]} {\neval $a}",
        "foreach c $a {\neval $c}",
        "catch {\neval $a}",
        "switch $b {1 {\neval $a}}",
        "if {[pid]} {set c $a; if {$b} {\neval $c}}",
        "if {[pid]} {gets stdin c}\neval $c",
    ] {
        check(
            &format!("gets stdin a; gets stdin b\neval $a; {body}\n"),
            "T100",
            &[2, 3],
        );
    }
    for clean in [
        "if {[pid]} {set c 1\neval $c}",
        "if {[pid]} {set c [string length $a]\neval $c}",
        "foreach c {1 2} {\neval $c}",
    ] {
        check(&format!("gets stdin a\neval $a; {clean}\n"), "T100", &[2]);
    }
}
