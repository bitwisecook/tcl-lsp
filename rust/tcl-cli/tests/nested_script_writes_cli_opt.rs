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

//! What a script inside a command substitution writes (#3271): `tcl opt`
//! rewrites around `[if 1 {set n 5}]` or `[subst {[incr n]}]` behave alike
//! under each release's tclsh.

mod common;

#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::{RELEASES, run_tclsh_file, tclshs_from};
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, rewrite_behaves_alike_under};
use std::path::Path;

/// Run each program and its full rewrite under every release from `since`
/// and require the same result, with the paired text as the output.
fn assert_rewrites_keep(since: &str, programs: &[(String, String)]) {
    for (series, tclsh) in tclshs_from(since) {
        for (source, expected) in programs {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert_eq!(
                (original.stdout.as_slice(), original.stderr.as_slice()),
                (expected.as_bytes(), b"".as_slice()),
                "tclsh{series}: {source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

fn procedure(body: &str) -> String {
    format!("proc p {{}} {{\nset n 41\n{body}\nputs $n\n}}\np\n")
}

/// The store before the statement is read, or replaced, by the script.
#[test]
fn a_nested_script_write_is_seen() {
    let scripts = [
        ("if 1 {@}", 1),
        ("if 0 {} elseif 1 {@}", 1),
        ("if 0 {@}", 0),
        ("foreach i {1 2} {@}", 2),
        ("foreach i {} {@}", 0),
        ("for {set i 0} {$i < 2} {incr i} {@}", 2),
        ("for {@} {0} {} {}", 1),
        ("while {[incr w] < 3} {@}", 2),
        ("eval {@}", 1),
        ("eval @", 1),
        ("eval {@} {}", 1),
        ("eval {# x\n} {@}", 0),
        ("foreach i {1 2} {eval break {; @}}", 0),
        ("namespace code {@}", 0),
        ("uplevel 0 {@}", 1),
        ("time {@} 2", 2),
        ("switch a {b - a {@} default {}}", 1),
        ("switch -- a b - a {@}", 1),
        ("switch a \"a \\{@\\}\"", 1),
        ("switch a [list a {@}]", 1),
        ("subst {<[@]>}", 1),
        ("subst -nocommands {[@]}", 0),
        ("if 1 {foreach i 1 {if 1 {@}}}", 1),
        ("string length [if 1 {@}]", 1),
        ("foreach i {1 2} {break; @}", 0),
        ("if 1 \"@; string length \\\"x\\\"\"", 1),
    ];
    let mut programs = Vec::new();
    for (script, times) in scripts {
        let increment = script.replace('@', "incr n");
        let expected = format!("{}\n", 41 + times);
        for host in ["set r [@]", "if {[string length [@]] < 0} {}"] {
            let set_w = if script.contains(" w]") {
                "set w 0\n"
            } else {
                ""
            };
            let body = format!("{set_w}{}", host.replace('@', &increment));
            programs.push((procedure(&body), expected.clone()));
        }
        let overwrite = script.replace('@', "set n 5");
        let set_w = if script.contains(" w]") {
            "set w 0\n"
        } else {
            ""
        };
        programs.push((
            procedure(&format!("{set_w}set r [{overwrite}]")),
            if times == 0 { "41\n" } else { "5\n" }.to_owned(),
        ));
    }
    assert_rewrites_keep("8.4", &programs);
    let newer = [
        ("set r [lmap i {1 2} {incr n}]", "43\n"),
        ("set r [try {error x} on error {} {incr n}]", "42\n"),
        ("set r [try {} finally {incr n}]", "42\n"),
        ("set d {a 1}; set r [dict for {k v} $d {incr n}]", "42\n"),
    ]
    .map(|(body, expected)| (procedure(body), expected.to_owned()));
    assert_rewrites_keep("8.6", &newer);
}

/// Which word holds the script, or what the script is, may not be known: an
/// expanded word, a computed option, a computed or malformed template (#3344).
#[test]
fn a_nested_script_that_cannot_be_located_may_write() {
    let caller = |alias: &str, body: &str, expected: &str| {
        (
            format!(
                "{alias}\nproc p {{o t g}} {{\nset n 41\n{body}\nputs $n\n}}\n\
                 p -nobackslashes {{[incr n]}} -glob\n"
            ),
            expected.to_owned(),
        )
    };
    let bodies = [
        "set r [subst $o {[incr n]}]",
        "set r [subst $t]",
        "set r [subst -nocommands {$d([incr n])}]",
        "catch {puts [subst {a[incr n]b[}]}",
        "set r [switch [set o -exact] a a {incr n}]",
        "set r [switch $g -- abc {a* {incr n} default {}}]",
        "set r [switch $g abc a* {incr n} default {}]",
    ];
    let mut programs = bodies
        .map(|body| caller("", &format!("set d(42) x\n{body}"), "42\n"))
        .to_vec();
    for prefix in [
        "subst {[incr n]}",
        "if 1 {incr n}",
        "eval {incr n}",
        "catch {incr n}",
        "expr {[incr n]}",
        "switch a a {incr n}",
        "switch a {a {incr n}}",
    ] {
        let alias = format!("interp alias {{}} run {{}} {prefix}");
        programs.push(caller(&alias, "set r [run]", "42\n"));
    }
    programs.push(caller(
        "",
        "set r [subst -nocommands $o {[incr n]}]",
        "41\n",
    ));
    assert_rewrites_keep("8.4", &programs);
    let expanded = [
        "if {*}{1 {incr n}}",
        "if 1 {*}{{incr n}}",
        "foreach {*}{i 1 {incr n}}",
        "eval {*}{{incr n}}",
        "catch {*}{{incr n}}",
        "subst {*}{{[incr n]}}",
        "expr {*}{{[incr n]}}",
        "switch {*}{a a {incr n}}",
        "uplevel {*}{0 {incr n}}",
    ]
    .map(|script| caller("", &format!("set r [{script}]"), "42\n"));
    assert_rewrites_keep("8.5", &expanded);
}

/// A computed word that cannot move the script leaves its writes known, and an
/// expansion no script can come from is no barrier.
#[test]
fn a_located_nested_script_is_no_barrier() {
    for (body, folded) in [
        ("puts [switch $o {a {incr n}}]", true),
        ("puts [switch -- $o a {incr n}]", true),
        ("puts [list {*}$o]", true),
        ("puts [dict create {*}$o]", true),
        ("puts [subst -nocommands -novariables $o]", true),
        ("puts [subst $o]", false),
        ("puts [if {*}$o]", false),
    ] {
        let source = format!("proc p {{o}} {{\nset k 7\n{body}\nputs $k\n}}\n");
        let rewritten = opt_under(&source, "8.6");
        assert_eq!(rewritten.contains("puts 7"), folded, "{source}{rewritten}");
    }
}

/// A `catch` in a condition may leave its script before, or without, a write
/// (#3313).
#[test]
fn a_caught_write_in_a_condition_may_not_happen() {
    let programs = [
        (
            "if {[catch {if {[llength {}]} {set n 1}} e]} {puts $e}",
            "41\n",
        ),
        (
            "if {[catch {error x; if {1} {set n 2}}]} {puts caught}",
            "caught\n41\n",
        ),
        (
            "if {[catch {if {1} {return [incr n]}} e]} {puts E}",
            "E\n42\n",
        ),
    ]
    .map(|(body, expected)| (procedure(body), expected.to_owned()));
    assert_rewrites_keep("8.4", &programs);
}

/// `array set` fails on a scalar, so the store that makes it one stays.
#[test]
fn a_nested_array_set_reads_the_scalar_it_fails_on() {
    let body = "catch {puts [eval {array set n {a 1}}]}";
    assert_rewrites_keep("8.4", &[(procedure(body), "41\n".to_owned())]);
    for (series, tclsh) in tclshs_from("8.4") {
        for script in ["eval", "uplevel 0"] {
            let source = format!(
                "proc p {{}} {{set n 41\nputs [{script} {{array set n {{a 1}}}}]\n\
                 puts [array get n]}}\nputs [catch p]\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// A tainted name stays so past a body that may not overwrite it, and what a
/// body stores is judged by that body's own words.
#[test]
fn a_nested_script_keeps_the_taint_a_name_had() {
    let cases = [
        ("puts [if {$c} {set l 4}]; eval $l", vec!["T100"]),
        ("set r [if {$c} {set l 4}]; eval $l", vec!["T100"]),
        (
            "if {[string length [if {$c} {set l 4}]]} {puts x}; eval $l",
            vec!["T100"],
        ),
        ("puts [foreach i $c {set l 4}]; eval $l", vec!["T100"]),
        ("puts [if 1 {set q $l; set b $q}]; eval $b", vec!["T100"]),
        ("puts \"$l [if 1 {set b 2}]\"; eval $b", vec!["T101"]),
        ("puts [if 1 {set b 2}]; eval $b", vec![]),
        (
            "set r [if 1 {gets stdin a; set b [string length $a]}]; eval $b",
            vec![],
        ),
        (
            "set r [if 1 {set q $l; set b [string length $q]}]; eval $b",
            vec![],
        ),
        (
            "set r [if 1 {gets stdin a; set b x[string trim $a]}]; eval $b",
            vec!["T100"],
        ),
        ("set r [if 1 {append b $a; gets stdin a}]; eval $b", vec![]),
        (
            "set r [if 1 {gets stdin a; set a [string length $a]}]; eval $a",
            vec![],
        ),
        ("set r [if 1 {gets stdin a; set b {$a}}]; eval $b", vec![]),
        (
            "set r [if 1 {gets stdin a; catch {set a} b}]; eval $b",
            vec!["T100"],
        ),
        (
            "set r [if 1 {gets stdin a; append a x}]; eval $a",
            vec!["T100"],
        ),
        (
            "set r [if $c {gets stdin a} else {set a 1}]; eval $a",
            vec!["T100"],
        ),
        (
            "set r [catch {eval {gets stdin a; error x; set a 1}}]; eval $a",
            vec!["T100"],
        ),
        (
            "set r [foreach i $c {append b $a; gets stdin a}]; eval $b",
            vec!["T100"],
        ),
    ];
    for (body, expected) in cases {
        let source = format!("proc p {{c}} {{gets stdin l; {body}}}\n");
        let mut found: Vec<_> = diagnostics_at(&source, "tcl8.6", &[])
            .into_iter()
            .map(|(_, _, code)| code)
            .filter(|code| code.starts_with("T10"))
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected, "{source}");
    }
}

/// A procedure or alias with the builtin's name takes the script as data, and
/// a script that runs in another frame does not write this one.
#[test]
fn a_script_that_does_not_run_here_writes_nothing() {
    let shadows = [
        "rename eval saved\nproc eval args {return kept}\n",
        "proc fake args {return kept}\ninterp alias {} eval {} fake\n",
    ];
    let mut programs: Vec<_> = shadows
        .into_iter()
        .map(|before| {
            let source = format!("{before}{}", procedure("puts [eval {incr n}]"));
            (source, "kept\n41\n".to_owned())
        })
        .collect();
    programs.push((
        procedure("set r [namespace eval other {set n 5}]"),
        "41\n".to_owned(),
    ));
    assert_rewrites_keep("8.4", &programs);
    let plain = procedure("set r [string length [if 1 {expr {1 + 1}}]]");
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike_under(&plain, series, &tclsh, "full");
        let optimised = opt_under(&plain, series);
        assert!(optimised.contains("puts 41"), "{optimised}");
    }
}

/// A name such a script reads is live, never read before set: its own command
/// may bind it.
#[test]
fn a_nested_script_adds_no_read_before_set() {
    let quiet = [
        "puts [if 1 {dict with l {set k}}]",
        "puts [foreach {a b} $l {set a; set b}]",
        "puts [foreach x $l {switch $x {1 {set z 1} default {set z 3}}; set z}]",
        "puts [if 1 {set q 1}]$q",
        "puts [lindex [time {set q 1}] 0]\nputs $q",
        "set n 0\nset r [catch {incr n}]\nputs [if {$n} {incr n}]",
        "set n 0\nset r [if 1 {incr n}]\nputs \"$n[if 1 {append n 3}]\"",
        "puts [if 1 {scan $l %s m; set m}]",
        "puts [if 1 {scan $l %s m; set z $m}]",
        "puts [switch -regexp -matchvar m -- $l {k {set z $m} default {}}]",
        "set b 1\nfoo\nputs \"$b [if 1 {set b 2}]\"",
        "set b 1\ncatch $l\nputs \"$b [if 1 {set q 2}]\"",
        "puts [if 1 {array set a {k 1}}]$a(k)",
        "puts [switch -regexp -matchvar m -- $l {k {set m} default {}}]",
    ];
    for series in RELEASES {
        for (body, expected) in quiet.map(|body| (body, 0)).into_iter().chain([
            ("puts [if 1 {string length a}]$missing", 1),
            ("puts $q[if 1 {set q 1}]", 1),
        ]) {
            let source = format!("proc p {{l}} {{\n{body}\n}}\np {{k 1}}\n");
            let mut found = diagnostics_at(&source, &format!("tcl{series}"), &[]);
            found.retain(|(_, _, code)| code == "W210");
            assert_eq!(found.len(), expected, "tcl{series}: {source}{found:?}");
        }
    }
}

/// A nested write keeps the binding a file-level variable already has.
#[test]
fn a_nested_script_unbinds_no_file_level_name() {
    let source = "set n 41\ncatch {set r [time {set n 6}]}\n\
                  if {$argc == 5} {puts five} else {puts other}\n\
                  puts [list $n [eval {string length a}]]\n";
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &[]);
        assert!(
            found.iter().all(|(_, _, code)| code != "W210"),
            "tcl{series}: {found:?}"
        );
    }
}
