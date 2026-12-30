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
use std::fmt::Write as _;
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
    // A store before the statement is needed by its `unset`.
    programs.push(caller(
        "",
        "switch $g abc a* {unset n} default {}\nset n 1",
        "1\n",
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
        ("puts [switch -- $o a {incr n}]", true),
        ("puts [list {*}$o]", true),
        ("puts [subst -nocommands -novariables $o]", true),
        ("puts [subst $o]", false),
        ("puts [if {*}$o]", false),
    ] {
        let source = format!("proc p {{o}} {{\nset k 7\n{body}\nputs $k\n}}\n");
        let rewritten = opt_under(&source, "8.6");
        assert_eq!(rewritten.contains("puts 7"), folded, "{source}{rewritten}");
    }
}

/// `expr` may skip an operand, so a write in it leaves the store before the
/// statement live (#3089).
#[test]
fn a_write_in_a_skipped_operand_keeps_the_store() {
    let operands = [
        "$n || [@]",
        "!$n && [@]",
        "$n ? 3 : [@]",
        "!$n ? [@] : 3",
        "$n > 5 || (!$n && [@])",
    ];
    let hosts = [
        "expr {@}",
        "set x [expr {@}]",
        "set x [expr {1 + [expr {@}]}]",
    ];
    let writes = ["set k 2", "setk k", "if 1 {set k 2}"];
    let mut programs = Vec::new();
    for host in hosts {
        for operand in operands {
            for write in writes {
                let statement = host.replace('@', &operand.replace('@', write));
                programs.push((
                    format!(
                        "proc setk v {{upvar 1 $v z; set z 2}}\n\
                         proc p n {{set k 0; {statement}; puts $k}}\np 1\np 0\n"
                    ),
                    "0\n2\n".to_owned(),
                ));
            }
        }
    }
    assert_rewrites_keep("8.4", &programs);
}

/// The store that such a write may leave in place is unused where nothing
/// reads the name later (#3089).
#[test]
fn a_store_kept_for_a_skipped_write_is_reported_unused() {
    for statement in [
        "expr {$n && [set k 2]}",
        "puts [expr {$n ? 3 : [set k 2]}]",
        "if {$n && [set k 2]} {puts a}",
        "puts [if {$n} {set k 2}]",
        "expr {$n && [set k 2]}; expr {$n || [set k 3]}",
    ] {
        for (then, count) in [("puts done", 1), ("puts $k", 0)] {
            let source = format!("proc p n {{set k 0; {statement}; {then}}}\np 1\n");
            let mut found = diagnostics_at(&source, "tcl8.6", &[]);
            found.retain(|(_, _, code)| code == "W211");
            assert_eq!(found.len(), count, "{source}: {found:?}");
        }
    }
}

/// A write that no operand skips still replaces the store before it.
#[test]
fn a_write_in_a_certain_operand_replaces_the_store() {
    let rewritten = opt_under(
        "proc p n {set k 0; expr {[set k 2] || $n}; puts $k}\n",
        "8.6",
    );
    assert!(!rewritten.contains("set k 0"), "{rewritten}");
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
            "set r [if 1 {gets stdin a; append a x}]; eval $a",
            vec!["T100"],
        ),
        (
            "set r [if $c {gets stdin a} else {set a 1}]; eval $a",
            vec!["T100"],
        ),
        (
            "set r [foreach i $c {append b $a; gets stdin a}]; eval $b",
            vec!["T100"],
        ),
        (
            "set r [foreach i $c {set b $q; set q $a; gets stdin a}]; eval $b",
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

/// The scripts of a substitution are judged as the same statements outside
/// one: a value they replace taints nothing, however deep the replacement or
/// the read stands, and one they may keep still does.
#[test]
fn a_nested_script_is_tainted_as_its_plain_form() {
    let scripts = [
        ("if 1 {set a 1; set b $a}", "b", false),
        ("if 1 {if {$c} {gets stdin a}; set a 1}", "a", false),
        ("if 1 {set n [gets stdin a]; set a 1}", "a", false),
        (
            "if 1 {if {[gets stdin a] < 0} {return}; set a 1}",
            "a",
            false,
        ),
        ("if 1 {if {$c} {set a 1} else {set a 2}}", "a", false),
        ("if 1 {gets stdin a; eval {set a 1}}", "a", false),
        ("if 1 {gets stdin a; if 1 {set a 1}}", "a", false),
        ("if 1 {gets stdin a(x); set a(x) 1}", "a(x)", false),
        ("if 1 {gets stdin a; catch {foo}; set a 1}", "a", false),
        (
            "if 1 {gets stdin a; foreach i $c {foo}; set a 1}",
            "a",
            false,
        ),
        ("if 1 {gets stdin a; try {set a 1} finally {}}", "a", false),
        ("if 1 {set a 1; return; gets stdin a}", "a", false),
        ("if {$c} {gets stdin a; return}", "b", false),
        ("foreach i $c {gets stdin a; set b $a; set b 1}", "b", false),
        ("if 1 {gets stdin a; set b $a; set a 2}", "b", true),
        (
            "if 1 {gets stdin a; if {$c} {set a 1}; set b $a; set a 2}",
            "b",
            true,
        ),
        ("if 1 {gets stdin a; if {$c} {set a 1}}", "a", true),
        ("foreach i $c {set b $a; gets stdin a}", "b", true),
        ("dict for {k v} $c {set b $a; gets stdin a}", "b", true),
        ("if 1 {set n [if {$c} {gets stdin a}]}", "a", true),
    ];
    for (script, name, tainted) in scripts {
        for held in ["set a 1; set b 1", "gets stdin a; set b 1"] {
            let [nested, plain] = [format!("set r [{script}]"), script.to_owned()].map(|line| {
                let source = format!("proc p {{c}} {{\n{held}\n{line}\neval ${name}\n}}\n");
                diagnostics_at(&source, "tcl8.6", &[])
                    .iter()
                    .any(|(_, _, code)| code == "T100")
            });
            assert_eq!(nested, plain, "{held}; {script}");
            if held.starts_with("set") {
                assert_eq!(nested, tainted, "{script}");
            }
        }
    }
}

/// The read a warning names is of the value a script stored, not of the one
/// the name held before the statement.
#[test]
fn a_nested_script_that_replaces_a_value_first_reads_no_taint() {
    for (line, expected) in [
        ("puts [if 1 {set a 1; set b $a}]", 0),
        ("puts [if 1 {set b $a; set a 1}]", 0),
        ("puts $a[if 1 {set a 1}]", 1),
        ("puts [if 1 {set a 1; list 1}]$a", 0),
        ("puts \"$a [if 1 {set a 1}]\"", 1),
    ] {
        let source = format!("proc p {{c}} {{\ngets stdin a\n{line}\n}}\n");
        let found = diagnostics_at(&source, "tcl8.6", &[])
            .iter()
            .filter(|(_, _, code)| code == "T101")
            .count();
        assert_eq!(found, expected, "{source}");
    }
}

/// Check the taint warnings of each `(before, line, codes)`.
fn assert_taints<const N: usize>(cases: [(&str, &str, Vec<&str>); N]) {
    for (held, line, expected) in cases {
        let source = format!("proc p {{c}} {{\n{held}\n{line}\n}}\n");
        let found: Vec<_> = diagnostics_at(&source, "tcl8.6", &[])
            .into_iter()
            .map(|(_, _, code)| code)
            .filter(|code| code.starts_with("T10"))
            .collect();
        assert_eq!(found, expected, "{source}");
    }
}

/// The variable a nested loop binds keeps its taint where the loop may run no
/// step.
#[test]
fn a_loop_over_nothing_cleans_no_loop_variable() {
    assert_taints([
        ("gets stdin c", "puts [foreach c {} {}]$c", vec!["T101"]),
        (
            "gets stdin c",
            "puts [foreach c {} {set q 1}]$c",
            vec!["T101"],
        ),
        ("gets stdin c", "puts [lmap c {} {break}]$c", vec!["T101"]),
        (
            "gets stdin c",
            "puts [foreach c $x {set q 1}]$c",
            vec!["T101"],
        ),
        ("gets stdin c", "puts [foreach c 1 {}]$c", vec![]),
        ("gets stdin c", "puts [set c 1; foreach c $x {}]$c", vec![]),
        (
            "gets stdin t",
            "puts [foreach c [list $t] {}]$c",
            vec!["T101", "T101"],
        ),
    ]);
}

/// A script is no evidence of a clean value where the file replaces one of its
/// commands: `proc eval args {…}` need not run its argument.
#[test]
fn a_replaced_builtin_cleans_nothing() {
    let scripts = [
        ("eval", "eval {set c 1}"),
        ("if", "if 1 {set c 1}"),
        ("while", "while 1 {set c 1; break}"),
        ("for", "for {set c 1} 0 {} {}"),
        ("foreach", "foreach c 1 {}"),
        ("foreach", "foreach x 1 {set c 1}"),
        ("lmap", "lmap x 1 {set c 1}"),
        ("switch", "switch a a {set c 1}"),
        ("switch", "switch a {a {set c 1}}"),
        ("time", "time {set c 1}"),
        ("uplevel", "uplevel 0 {set c 1}"),
        ("subst", "subst {[set c 1]}"),
        ("set", "if 1 {set c 1}"),
        ("break", "while 1 {break; set c 1}"),
    ];
    for (name, script) in scripts {
        let definitions = [
            format!("proc {name} args {{}}"),
            format!("rename {name} saved\nproc {name} args {{return kept}}"),
            format!("proc other args {{}}\nrename {name} {{}}\nrename other {name}"),
            format!("interp alias {{}} {name} {{}} other"),
            "rename $argv {}".to_owned(),
        ];
        for definition in definitions {
            let source = format!(
                "{definition}\nproc p {{}} {{\ngets stdin c\nset d [{script}]$c\nputs $d\n}}\np\n"
            );
            let found = diagnostics_at(&source, "tcl8.6", &[]);
            assert!(
                found.iter().any(|(_, _, code)| code == "T101"),
                "{source}{found:?}"
            );
        }
    }
}

/// Each word of a statement is judged by what its place holds when the word is
/// read, before or after the statement's scripts, and a name keeps what the
/// scripts and the statement's own command leave in it.
#[test]
fn a_statements_own_words_are_judged_beside_its_scripts() {
    let cases = [
        // The read is ahead of the script, or behind it.
        (
            "gets stdin a",
            "eval $a [if 1 {set a 1; list 1}]",
            vec!["T100"],
        ),
        (
            "gets stdin a",
            "eval [if 1 {set a 1; list list}] $a",
            vec![],
        ),
        (
            "set a list",
            "eval $a [if 1 {gets stdin a; list 1}]",
            vec![],
        ),
        (
            "gets stdin a",
            "set b $a[if 1 {set a 1}]\neval $b",
            vec!["T100"],
        ),
        ("gets stdin a", "set b [if 1 {set a 1}]$a\neval $b", vec![]),
        // The command adds to what a script left.
        (
            "gets stdin a",
            "set b [if 1 {lappend a 1}]\neval $a",
            vec!["T100"],
        ),
        (
            "set b 1; gets stdin a",
            "read [lindex [if 1 {set b $a; list 1}] 0]\neval $b",
            vec!["T100"],
        ),
        (
            "set b 1",
            "dict set b k [if 1 {gets stdin a; set b $a; list 1}]\neval $b",
            vec!["T100"],
        ),
        // An element, and its array.
        (
            "gets stdin a(x)",
            "puts [if 1 {set a(x) 1; list 1}]$a(x)",
            vec![],
        ),
        (
            "gets stdin x(2)",
            "puts $x(2)[if 1 {set x(2) 1}]",
            vec!["T101"],
        ),
        (
            "set x(1) 1; gets stdin a",
            "list $a [if 1 {set x(2) 1; list 1}]\neval $x(1)",
            vec![],
        ),
        // An element has the taint of its array only where nothing wrote it.
        ("global env", "set x $env(HOME)\nputs $x", vec!["T101"]),
        (
            "global env",
            "puts [if 1 {set x $env(HOME); list 1}]\nputs $x",
            vec!["T101"],
        ),
        (
            "set x(1) 1; gets stdin x(2)",
            "set b $x(1)\neval $b",
            vec![],
        ),
        (
            "set x(1) 1; gets stdin x(2)",
            "puts [if 1 {set b $x(2)}]\neval $b",
            vec!["T100"],
        ),
        (
            "set x(1) 1; gets stdin x(2)",
            "puts [if 1 {set x(1) $x(1)}]\neval $x(1)",
            vec![],
        ),
    ];
    assert_taints(cases);
}

/// The same where the script is inside another, or in the words of a
/// condition, a loop or a `switch`, and for names with two spellings.
#[test]
fn a_script_is_judged_wherever_it_stands() {
    let cases = [
        // A script in a script.
        (
            "gets stdin a; gets stdin b",
            "puts [string length [if 1 {set a $b}]]\neval $a",
            vec!["T100"],
        ),
        // The words of a condition, a loop and a `switch`.
        ("gets stdin a", "if {[if 1 {set a 1}]} {eval $a}", vec![]),
        (
            "set a 1",
            "if {[if 1 {gets stdin a}]} {eval $a}",
            vec!["T100"],
        ),
        (
            "gets stdin a",
            "foreach i [if 1 {set a 1; foo}] {eval $a}",
            vec![],
        ),
        (
            "set a 1",
            "foreach q [if 1 {string length $a; gets stdin a; list 1}] {}\neval $q",
            vec![],
        ),
        (
            "gets stdin a",
            "switch [if 1 {set a 1; foo}] {x {eval $a}}",
            vec![],
        ),
        // Another spelling of the place.
        (
            "upvar 0 a al; gets stdin a; set al 1",
            "puts [if 1 {if {$c} {set a 1}; list 1}]\neval $al",
            vec![],
        ),
        (
            "upvar 0 a al; set a 1; gets stdin al",
            "set n [string length $a[if 1 {if {$c} {set al 1}; list 1}]]\neval $a",
            vec!["T100"],
        ),
        // A script that never ends, and a command that reads in one.
        (
            "gets stdin b",
            "puts [if 1 {return 1; set b 1}]\neval $b",
            vec![],
        ),
        (
            "gets stdin a",
            "puts [if 1 {string length $a; set d 1; set d}]\neval $d",
            vec![],
        ),
        ("gets stdin a", "puts \"x [time {append a 1}] y\"", vec![]),
        // A name only a quoted word can spell.
        (r"gets stdin {b\c}", r"puts [if 1 {set {b\c} 1}]", vec![]),
    ];
    assert_taints(cases);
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

/// Check how often each code of `codes` is given for `body` in a procedure.
fn assert_counts(body: &str, codes: &[(&str, usize)]) {
    for series in RELEASES {
        let source = format!("proc p {{c}} {{\n{body}\n}}\n");
        let found = diagnostics_at(&source, &format!("tcl{series}"), &[]);
        for &(code, expected) in codes {
            let given = found.iter().filter(|(_, _, found)| found == code).count();
            assert_eq!(given, expected, "tcl{series} {code}: {source}{found:?}");
        }
    }
}

/// Check whether the read of `a` on the last line of `host` is a W210 with each script
/// in place of `@`, each in a procedure of its own.
fn assert_reads_unset(host: &str, scripts: &[&str], warned: bool) {
    let mut source = String::new();
    let mut reads = Vec::new();
    for (index, script) in scripts.iter().enumerate() {
        let body = host.replace('@', script);
        writeln!(source, "proc p{index} {{c}} {{\n{body}\n}}").unwrap();
        reads.push(source.lines().count() as u64 - 1);
    }
    let expected = if warned { reads } else { Vec::new() };
    for series in RELEASES {
        let found: Vec<u64> = diagnostics_at(&source, &format!("tcl{series}"), &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, _, _)| line)
            .collect();
        assert_eq!(found, expected, "tcl{series}:\n{source}");
    }
}

/// A nested write that may not happen leaves the name as it was; one on every
/// path sets it.
#[test]
fn a_nested_write_that_may_not_happen_leaves_a_name_unset() {
    let skipped = [
        "if {$c} {set a 1}",
        "if 0 {set a 1}",
        "if {$c} {set a 1} else {list 1}",
        "if {$c} {append a 1}",
        "if {$c} {regexp x y a}",
        "if {$c} {set a(1) 2}",
        "if 1 {if {$c} {set a 1}}",
        "switch $c {x {set a 1}}",
        "foreach q $c {set a 1}",
        "while {$c} {set a 1}",
        "for {set i 0} {$i < $c} {incr i} {set a 1}",
        "catch {if {$c} {set a 1}}",
        "catch {if {$c} {list 1} else {set a 1}}",
        "eval {if {$c} {set a 1}}",
        "interp eval $c {set a 1}",
        "interp eval other {set a 1}",
    ];
    let certain = [
        "if {$c} {set a 1} else {set a 2}",
        "if {$c} {return} else {set a 1}",
        "if 1 {set a 1}",
        "switch $c {x {set a 1} default {set a 2}}",
        "switch x {x {set a 1}}",
        "foreach q {1 2} {set a 1}",
        "while 1 {set a 1; break}",
        "for {set a 1} {$c} {} {}",
        "catch {set a 1}",
        "catch {if {$c} {set a 1} else {set a 2}}",
        "time {set a 1}",
        "interp eval {} {set a 1}",
    ];
    for host in [
        "set r [@]\nputs $a",
        "puts [@]\nputs $a",
        "puts [string trim [@]]\nputs $a",
        "set r [expr {[string length [@]] + 1}]\nputs $a",
        "foreach v [@] {}\nputs $a",
        "return [@]$a",
    ] {
        for (scripts, warned) in [(&skipped[..], true), (&certain[..], false)] {
            assert_reads_unset(host, scripts, warned);
        }
    }
}

/// `incr` reads the name first, and Tcl 8.4 fails there when it is unset.
#[test]
fn a_nested_incr_that_may_not_happen_leaves_a_name_unset() {
    let source = "proc p {c} {\nset r [if {$c} {incr a}]\nputs $a\n}\n";
    for series in RELEASES {
        let found: Vec<u64> = diagnostics_at(source, &format!("tcl{series}"), &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, _, _)| line)
            .collect();
        let expected = if series == "8.4" { 2 } else { 3 };
        assert_eq!(found, [expected], "tcl{series}");
    }
}

/// A builtin the file replaces says nothing of the others beside it: `pid`
/// here is a procedure of its namespace.
#[test]
fn a_replaced_builtin_beside_a_write_leaves_the_write_known() {
    let replaced = "namespace eval n {}\nproc n::pid {} {return 1}\nproc n::list args {return 1}\n";
    for (body, expected) in [
        (
            "while {[catch {foreach q $c {puts [list [pid] $q]}} m]} {puts $m}",
            0,
        ),
        ("if {[catch {pid} m]} {puts $m}", 0),
        ("if {[catch {set x [pid]; list $x} m]} {puts $m}", 0),
        (
            "set r [if {$c} {pid; set a 1} else {pid; set a 2}]\nputs $a",
            0,
        ),
        ("set r [if {$c} {pid; set a 1}]\nputs $a", 1),
        ("set r [catch {pid; set a 1}]\nputs $a", 0),
        ("set r [pid [set a 1]]\nputs $a", 0),
    ] {
        let source = format!("{replaced}proc n::p {{c}} {{\n{body}\n}}\n");
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        let given = found.iter().filter(|(_, _, code)| code == "W210").count();
        assert_eq!(given, expected, "{source}{found:?}");
    }
}

/// The read of `b`'s source may fail before `a` is set.
#[test]
fn a_caught_script_that_may_stop_early_leaves_a_name_unset() {
    assert_counts("puts [catch {set b $a; set a 1}]", &[("W210", 1)]);
}

/// A nested `scan`, `regexp` or `binary scan` that stores nothing leaves the
/// name as it was. One whose literal words prove the store sets it.
#[test]
fn a_nested_command_that_stores_nothing_leaves_a_name_unset() {
    let hosts = [
        "set r [if 1 {@}]\nputs $a",
        "set r [eval {@}]\nputs $a",
        "puts [if {$c} {@} else {@}]\nputs $a",
        "switch [if 1 {@}] {zz {}}\nputs $a",
        "set r [catch {if 1 {@}}]\nputs $a",
    ];
    let skipped = [
        "scan x %d a",
        "scan $c %d a",
        "scan 1 {%d %d} b a",
        "regexp z y a",
        "regexp -indices $c y a",
        "binary scan {} c a",
        "binary scan $c c a",
        "if {[scan x %d a]} {}",
        "list [regexp $c y a]",
        "set b 1; scan $c %d a",
    ];
    let certain = [
        "scan 5 %d a",
        "regexp (.) y b a",
        "binary scan ab c a",
        "if {[scan 5 %d a]} {}",
        "scan $c %d a; set a 1",
        "regsub z $c x a",
        "gets stdin a",
        "append a x",
        "lappend a x",
        "catch {error x} a",
    ];
    for host in hosts {
        assert_reads_unset(host, &skipped, true);
        assert_reads_unset(host, &certain, false);
    }
    assert_reads_unset(
        "set r [if 1 {@}]\nputs $a",
        &["if {![regexp z y a]} {return}"],
        false,
    );
}

/// A condition's own command may leave the name, which its branches know. One
/// deeper in the condition's script may leave it for good.
#[test]
fn a_script_in_a_condition_may_leave_a_name_unset() {
    let host = "if {[@] ne {zz}} {list 1}\nputs $a";
    let skipped = [
        "if 1 {scan x %d a}",
        "if 1 {list [regexp $c y a]}",
        "if 1 {if {[scan $c %d a]} {}}",
    ];
    assert_reads_unset(host, &skipped, true);
    let known = [
        "scan $c %d a",
        "if 1 {scan $c %d a}",
        "catch {regexp $c y a}",
    ];
    assert_reads_unset(host, &known, false);
    assert_reads_unset("if {[@]} {\nputs $a", &["regexp $c y a"], false);
}

/// A procedure that writes its caller's variable on some paths alone leaves
/// the name as it was.
#[test]
fn a_nested_call_that_may_not_write_leaves_a_name_unset() {
    let source = |script: &str| {
        format!(
            "proc maybe {{v c}} {{upvar 1 $v x; if {{$c}} {{set x 1}}}}\n\
             proc always {{v}} {{upvar 1 $v x; set x 1}}\n\
             proc p {{c}} {{\n{script}\nputs $a\n}}\np 0\n"
        )
    };
    for (script, expected) in [
        ("set r [if 1 {maybe a $c}]", 1),
        ("set r [eval {maybe a 0}]", 1),
        ("puts [if 1 {if {[maybe a $c] ne {}} {}}]", 1),
        ("switch [if 1 {maybe a $c}] {zz {}}", 1),
        ("if {[if 1 {maybe a $c}] ne {zz}} {}", 1),
        ("set r [if 1 {maybe a $c; set a 1}]", 0),
        ("set r [if 1 {always a}]", 0),
        ("set r [if {$c} {maybe a 1; always a} else {always a}]", 0),
        ("switch [if 1 {always a}] {zz {}}", 0),
        ("if {[if 1 {always a}] ne {zz}} {}", 0),
    ] {
        let source = source(script);
        for series in RELEASES {
            let found = diagnostics_at(&source, &format!("tcl{series}"), &[]);
            let given = found.iter().filter(|(_, _, code)| code == "W210").count();
            assert_eq!(given, expected, "tcl{series}: {source}{found:?}");
        }
    }
}

/// Each nested script is read once, not once for every script around it.
/// Without that, 13 levels took over a minute.
#[test]
fn a_deeply_nested_script_is_read_once() {
    let mut script = "scan $c %d a".to_owned();
    for level in 0..18 {
        script = format!("set q{level} [if {{$c}} {{{script}}}]");
    }
    let source = format!("set c 1\n{script}\nputs $a\n");
    let found = diagnostics_at(&source, "tcl8.6", &[]);
    let warned = found.iter().filter(|(_, _, code)| code == "W210").count();
    assert_eq!(warned, 1, "{source}{found:?}");
}

/// A script known only at run time may write any name from there on, and says
/// nothing of a read that comes before it.
#[test]
fn a_script_known_only_at_run_time_hides_no_earlier_read() {
    let scripts = [
        "if 1 $c",
        "if {$c} {list 1} else $c",
        "switch a a $c",
        "switch a [list a $c]",
        "foreach q {1 2} $c",
        "while {$c} $c",
        "for {set i 0} {$i < 2} {incr i} $c",
        "lmap q {1 2} $c",
        "time $c 5",
        "catch {if 1 $c}",
        "if 1 {time $c}",
    ];
    for host in [
        "puts $a; puts [@]",
        "puts $a; set r [@]",
        "if {$a > 1} {puts x}; return [@]",
        "puts $a; if {[@] ne {}} {puts 1}",
        "puts $a; foreach w {1 2} {puts [@]}",
        "puts $a[@]",
        "if {$c} {puts $a} else {puts [@]}",
    ] {
        assert_reads_unset(host, &scripts, true);
    }
    assert_reads_unset("puts [@]; puts $a", &scripts, false);
    assert_reads_unset("foreach w {1 2} {puts $a; puts [@]}", &scripts, false);
    let body = "puts $a\nset t [time $c]\nreturn $t";
    assert_counts(body, &[("W210", 1)]);
}

/// `interp eval child {…}` runs nothing in this interpreter.
#[test]
fn a_script_for_another_interpreter_writes_nothing_here() {
    for script in [
        "interp eval i {set a 1}",
        "interp eval {i j} {set a 1}",
        "console eval {set a 1}",
    ] {
        let body = format!("puts [expr {{[string length [{script}]] + 1}}]\nputs $a");
        assert_counts(&body, &[("W210", 1), ("S100", 0)]);
        let body = format!("gets stdin a\nputs [string length [{script}]]\nputs $a");
        assert_counts(&body, &[("T101", 1)]);
    }
}

/// A command given a script's result is judged by the script's last command.
#[test]
fn a_sink_is_judged_by_what_its_script_returns() {
    assert_taints([
        ("gets stdin a", "eval [if 1 {set a $a}]", vec!["T100"]),
        (
            "gets stdin a",
            "eval [if 1 {set b $a; set a 1; set b}]",
            vec!["T100"],
        ),
        (
            "gets stdin a",
            "eval [if {$c} {set a 1} else {set a $a}]",
            vec!["T100"],
        ),
        (
            "gets stdin a",
            "eval [if 1 {if 1 {set a $a}}]",
            vec!["T100"],
        ),
        (
            "gets stdin a",
            "eval [if 1 {eval [if 1 {set a $a}]}]",
            vec!["T100"],
        ),
        ("gets stdin a", "puts [if 1 {set a $a}]", vec!["T101"]),
        ("gets stdin a", "puts [if 1 {append a x}]", vec!["T101"]),
        ("gets stdin a", "eval [if 1 {set b $a; set a 1}]", vec![]),
        (
            "gets stdin a",
            "eval [if 1 {set a [string length $a]}]",
            vec![],
        ),
        ("gets stdin a", "eval [foreach q 1 {set a $a}]", vec![]),
        ("gets stdin a", "eval [time {set a $a}]", vec![]),
        ("gets stdin a", "puts [if 1 {unset a}]", vec![]),
        (
            "gets stdin a",
            "puts [string trim [if 1 {set b $a; set a 1}]]",
            vec![],
        ),
        (
            "gets stdin a",
            "puts [interp eval {} {set b $a; set a 1}]",
            vec![],
        ),
        ("gets stdin a", "if {[eval {set a $a}] ne \"\"} {}", vec![]),
    ]);
}

/// A name keeps its taint where a script's writes do not show.
#[test]
fn a_write_that_does_not_show_keeps_the_taint() {
    assert_taints([
        (
            "gets stdin a",
            "puts [time {set a $a}]\nputs $a",
            vec!["T101"],
        ),
        (
            "gets stdin a",
            "set r [interp eval $c {set a 1}]\nputs $a",
            vec!["T101"],
        ),
        (
            "gets stdin a",
            "foreach v [time {set a $a}] {}\nputs $a",
            vec!["T101"],
        ),
        (
            "gets stdin a",
            "if {[time {set a 1}] ne \"\"} {}\nputs $a",
            vec![],
        ),
    ]);
}
