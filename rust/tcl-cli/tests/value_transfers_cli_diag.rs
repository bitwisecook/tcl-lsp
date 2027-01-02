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

//! The value-transfer design's `tcl diag` and `tcl explore` witnesses:
//! the diagnostics and SCCP views the shipped binary prints for its programs.
//! Shared helpers live in `common/mod.rs`.

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/program_four.rs"]
mod program_four;

#[path = "common/w210_hidden_reads.rs"]
mod w210_hidden_reads;

use common::{RELEASES, run_tcl, tcl, tclshs_from};
use program_four::{PROGRAM_FOUR_ARMS, PROGRAM_FOUR_BUILD, scratch_workspace};
use reports::{diagnostics_at, run_tclsh};

#[test]
fn same_frame_alias_reads_follow_word_evaluation_2658() {
    let source = |words| {
        format!("proc p {{}} {{\n    upvar 0 target alias\n    puts [list {words}]\n}}\np\n")
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let w210 = |script: &str| {
            diagnostics_at(script, dialect, &[])
                .into_iter()
                .filter(|(_, _, code)| code == "W210")
                .map(|(line, column, _)| (line, column))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            w210(&source("$target [set alias 7]")),
            [(3, 16)],
            "{dialect}"
        );
        for words in [
            "[set target] [set alias 7] $target",
            "$target [set alias 7] $target",
            "[set alias $target] $target",
        ] {
            assert!(
                w210(&source(words)).iter().any(|(line, _)| *line == 3),
                "{dialect}: {words}"
            );
        }
        assert!(
            w210(&source("[set alias 7] $target")).is_empty(),
            "{dialect}"
        );
    }
}

/// A write through a link sets its target for the rest of the call's words,
/// whatever hosts them, and a read before it still warns.
#[test]
fn w210_reads_after_a_write_through_a_link_3124() {
    let hosts = [
        ("puts [list ", "]"),
        ("set r [list ", "]"),
        ("return [list ", "]"),
        ("lappend r ", ""),
        ("foreach i 1 {puts [list ", "]}"),
        ("if 1 {puts [list ", "]}"),
        ("puts \"", "\""),
        ("set n 0; puts [list ", "]"),
    ];
    // Tcl 8.4 has no `incr` of an unset variable.
    let writers = ["set alias 7", "append alias 7", "lappend alias 7"];
    let links = [
        ("upvar 0 target alias", "target"),
        ("upvar 0 target a1; upvar 0 a1 alias", "target"),
        ("upvar 0 target alias; upvar 0 target b", "b"),
        ("upvar 0 target(k) alias", "target(k)"),
    ];
    let mut cases = Vec::new();
    for (link, read) in links {
        for (open, close) in hosts {
            for writer in writers {
                let body = format!("{open}[{writer}] ${read}{close}");
                cases.push((format!("proc p {{}} {{{link}\n{body}\n}}\np\n"), Vec::new()));
            }
        }
    }
    for (open, close) in hosts {
        let body = format!("{open}$target [set alias 7]{close}");
        let column = u64::try_from(open.len() + 1).expect("a column");
        cases.push((
            format!("proc p {{}} {{upvar 0 target alias\n{body}\n}}\np\n"),
            vec![(2, column)],
        ));
    }
    cases.push((
        "proc p {} {global g\nputs [list $g [set k 1]]\n}\nset g 1\np\n".to_owned(),
        Vec::new(),
    ));
    check_w210(&cases);
}

/// A constant that the first commands of a caught script set is there wherever
/// the script stops.
#[test]
fn w210_reads_after_a_catch_that_starts_with_a_set_3559() {
    let caught = |body: &str| format!("proc q {{x}} {{\ncatch {{{body}}}\nreturn $p\n}}\nq 1\n");
    let mut cases = Vec::new();
    for body in [
        "set p 1; if {$x} {puts a}",
        "set k 2; set p 1; if {$x} {error a}",
        "set p 1; while {$x} {error a}",
        "set p 1; foreach i $x {error $i}",
        "set p 1; switch $x {a {error a}}",
        "set p 1; eval {if {$x} {error a}}",
        "set p 1; if {$x} {set r 1}; set s 1",
    ] {
        cases.push((caught(body), Vec::new()));
    }
    for body in [
        "set p [foo]; if {$x} {error a}",
        "if {$x} {error a}; set p 1",
        "error a; set p 1; if {$x} {puts a}",
        "set p 1; if {$x} {unset p}",
    ] {
        cases.push((caught(body), vec![(3, 8)]));
    }
    check_w210(&cases);
}

/// A procedure that computes a command its text states writes its own locals
/// only, so a global of that name is still unset.
#[test]
fn w210_reads_after_a_procedure_that_states_its_command_3142() {
    let make = |body: &str| format!("proc Make {{}} {{{body}}}\nMake\nputs $absent\n");
    let run =
        |words: &str| format!("proc Run {{args}} {{eval $args}}\nRun {words}\nputs $absent\n");
    let mut cases = Vec::new();
    for source in [
        make("set c set; $c absent 1"),
        make("set c lappend; $c absent 1; return $absent"),
        run("set absent 1"),
        run("global absent"),
        "proc Run {label args} {puts $label; eval $args}\nRun a set absent 1\nputs $absent\n"
            .to_owned(),
    ] {
        cases.push((source, vec![(3, 6)]));
    }
    for source in [
        make("set c set; $c ::absent 1"),
        make("global absent; set c set; $c absent 1"),
        make("set c global; $c absent; set absent 1"),
        make("set c set; set c global; $c absent; set absent 1"),
        make("set c set; upvar 0 c d; set d global; $c absent; set absent 1"),
        run("set ::absent 1"),
        run("variable absent 1"),
        run("uplevel {set absent 1}"),
        run("eval {set ::absent 1}"),
        run("setter"),
        "proc Run {args} {uplevel 1 $args}\nRun set absent 1\nputs $absent\n".to_owned(),
        "proc Run {args} {set args {set ::absent 1}; eval $args}\nRun a\nputs $absent\n".to_owned(),
        "proc set2 {} {set ::absent 1}\nproc Run {args} {eval $args}\nRun set2; puts $absent\n"
            .to_owned(),
    ] {
        cases.push((source, Vec::new()));
    }
    check_w210(&cases);
}

fn w210_positions(source: &str, profile: &str) -> Vec<(u64, u64)> {
    diagnostics_at(source, profile, &["W210"])
        .into_iter()
        .filter_map(|(line, column, code)| (code == "W210").then_some((line, column)))
        .collect()
}

#[test]
fn w210_ordered_reads_keep_bound_array_indices_3121() {
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for source in [
            "set k 1\nputs [set a($k) 1]\n",
            "proc p {} {\n    set key a\n    puts [incr cnt($key)]\n}\np\n",
        ] {
            assert!(
                w210_positions(source, &dialect).is_empty(),
                "{dialect}: {source}"
            );
        }
        let source = "puts [set a($k) 1]\nset k 1\n";
        assert_eq!(w210_positions(source, &dialect), [(1, 13)], "{dialect}");
        let same_call = "puts [list $k [set a($k) 1] [set k 1]]\n";
        assert_eq!(w210_positions(same_call, &dialect), [(1, 12)], "{dialect}");
    }
}

#[test]
fn w210_ordered_reads_keep_reaching_bindings_3122() {
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for source in [
            "proc p {l} {\n    set n 0\n    foreach a $l {\n        puts [list $a [incr n]]\n    }\n}\np {x y}\n",
            "proc p {b} {\n    set n 0\n    binary scan $b H32 hex\n    puts [list $hex [incr n]]\n}\np 0123456789abcdef0123456789abcdef\n",
            "proc p {b} {\n    set n 0\n    scan $b %s hex\n    puts [list $hex [incr n]]\n}\np abcd\n",
            "proc p {line} {\n    while {[regexp {(a)} $line -> start]} {\n        set start [lindex $start 0]\n        break\n    }\n}\np abc\n",
        ] {
            assert!(
                w210_positions(source, &dialect).is_empty(),
                "{dialect}: {source}"
            );
        }
        let source = "proc p {} {\n    puts [list $a [incr n]]\n    set a 1\n}\np\n";
        assert_eq!(w210_positions(source, &dialect), [(2, 16)], "{dialect}");
        let other = "proc p {line} {\n    while {[regexp {(a)} $line -> start]} {\n        puts [list $start $other]\n        break\n    }\n}\np abc\n";
        assert_eq!(w210_positions(other, &dialect), [(3, 27)], "{dialect}");
        // What `regexp` was given counts as set for a later command (#3770).
        let after = "proc p {line} {\n    puts [list [eval {if {[regexp {(a)} $line -> start]} {}; puts $start}] [set dummy 1]]\n}\np b\n";
        assert_eq!(w210_positions(after, &dialect), [], "{dialect}");
        let unmatched =
            "proc p {line} {\n    regexp {a} $line m\n    puts [list $m [set n 1]]\n}\np b\n";
        assert_eq!(w210_positions(unmatched, &dialect), [], "{dialect}");
        let never = unmatched.replace("$line m", "b m");
        assert_eq!(w210_positions(&never, &dialect), [(3, 16)], "{dialect}");
        let alone = never.replace(" [set n 1]", "");
        assert_eq!(w210_positions(&alone, &dialect), [(3, 16)], "{dialect}");
        let rebound = "proc noout args {return 1}\nset target noout\ninterp alias {} regexp {} $target\nproc p {line} {\n    while {[regexp {(a)} $line -> start]} {\n        set start [lindex $start 0]\n        break\n    }\n}\np abc\n";
        assert_eq!(w210_positions(rebound, &dialect), [(6, 27)], "{dialect}");
    }
}

/// Assert the W210 positions of each `(source, expected)` pair on every
/// release, one `tcl diag` over all of them at a time.
fn check_w210<S: AsRef<str>>(cases: &[(S, Vec<(u64, u64)>)]) {
    check_w210_on(&RELEASES, cases);
}

fn check_w210_on<S: AsRef<str>>(releases: &[&str], cases: &[(S, Vec<(u64, u64)>)]) {
    for release in releases {
        let dialect = format!("tcl{release}");
        let mut args = vec!["diag", "--json", "--dialect", &dialect, "--enable", "W210"];
        for (source, _) in cases {
            args.extend(["--source", source.as_ref()]);
        }
        let output = tcl().args(&args).output().expect("failed to spawn tcl");
        let reports: Vec<serde_json::Value> =
            serde_json::from_slice(&output.stdout).expect("diag JSON");
        assert_eq!(reports.len(), cases.len(), "{dialect}");
        for ((source, expected), report) in cases.iter().zip(&reports) {
            let found: Vec<_> = report["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .filter(|diagnostic| diagnostic["code"] == "W210")
                .map(|diagnostic| {
                    (
                        diagnostic["line"].as_u64().expect("a line"),
                        diagnostic["column"].as_u64().expect("a column"),
                    )
                })
                .collect();
            assert_eq!(found, *expected, "{dialect}: {}", source.as_ref());
        }
    }
}

#[test]
fn w210_ordered_loops_bind_what_every_pass_binds_3154() {
    let split = |body: &str| {
        format!(
            "proc p {{str re}} {{\n    set start 0\n    while {{[regexp -start $start -indices -- $re $str match submatch]}} {{\n        {body}\n        set start [expr {{[lindex $match 1] + 1}}]\n    }}\n}}\np a-b {{(-)}}\n"
        )
    };
    let bound = split("foreach {from to} $submatch break\n        puts [list $from $to]");
    let body_bound = split("foreach from $submatch {set z $from}\n        puts [list $z]");
    let early = split("puts [list $from]\n        foreach {from to} $submatch break");
    let first_pass = split("foreach from $submatch {puts $z; set z $from}");
    let conditional = split("foreach from $submatch {if {$from eq {}} {set z 1}}\n        puts $z");
    let empty = split("foreach {from to} {} break\n        puts $from");
    let guarded = split("while {[info exists z]} {set z 1}\n        puts $z");
    check_w210(&[
        (bound, vec![]),
        (body_bound, vec![]),
        (early, vec![(4, 20)]),
        (first_pass, vec![(4, 38)]),
        (conditional, vec![(5, 14)]),
        (empty, vec![(5, 14)]),
        (guarded, vec![(5, 14)]),
        (
            split("set go 0\n        while {$go} {set z 1}\n        puts $z"),
            vec![(6, 14)],
        ),
        (
            split("for {set i 0} {$i < 0} {incr i} {set z 1}\n        puts $z"),
            vec![(5, 14)],
        ),
        (
            split("for {set i 0} {$i < 1} {incr i} {set z 1}\n        puts $z"),
            vec![],
        ),
        (
            split("set l {}\n        foreach x $l {set z 1}\n        puts $z"),
            vec![(6, 14)],
        ),
    ]);
}

#[test]
fn w210_condition_outputs_survive_unrelated_command_changes_3153() {
    let demo = |body: &str, rest: &str| {
        format!(
            "proc demo {{s}} {{\n    while {{[regexp {{(a)}} $s m g1]}} {{\n        {body}\n        break\n    }}\n}}\n{rest}\ndemo aaa\n"
        )
    };
    let mut cases = Vec::new();
    // A trace may bind a name again after its `unset`.
    for (unrelated, unset) in [
        (
            "set i [interp create]\ninterp alias $i add {} ::demo",
            vec![(3, 24)],
        ),
        (
            "set calls 0\ntrace add variable calls write {apply {args {}}}",
            vec![],
        ),
        (
            "namespace eval m {namespace export add; namespace ensemble create}",
            vec![(3, 24)],
        ),
    ] {
        cases.push((demo("puts $g1", unrelated), vec![]));
        cases.push((demo("puts $other", unrelated), vec![(3, 14)]));
        cases.push((demo("unset g1; puts $g1", unrelated), unset));
    }
    // The alias replaces `regexp` itself, so nothing binds the output.
    let rebound = demo(
        "puts $g1",
        "proc noout args {return 1}\nset target noout\ninterp alias {} regexp {} $target",
    );
    cases.push((rebound, vec![(3, 14)]));
    check_w210(&cases);
}

#[test]
fn w210_ordered_reads_keep_channel_binding_after_callback_3123() {
    let source = "proc p {} {\n    set s [socket -async 127.0.0.1 9]\n    chan event $s writable [info coroutine]\n    while {[chan configure $s -connecting]} {\n        update\n    }\n}\np\n";
    for release in &RELEASES[2..] {
        let dialect = format!("tcl{release}");
        assert!(w210_positions(source, &dialect).is_empty(), "{dialect}");
        let missing = "proc p {} {\n    set ch [socket -async 127.0.0.1 9]\n    chan event $ch writable [info coroutine]\n    while {[chan configure $s -connecting]} {\n        update\n    }\n    set s $ch\n}\np\n";
        assert_eq!(w210_positions(missing, &dialect), [(4, 28)], "{dialect}");
    }
}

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
fn w210_accounts_for_opaque_procedure_effects_3098() {
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for prelude in [
            "",
            "package require tcltest\n",
            "namespace eval imported {}; namespace import ::imported::*\n",
        ] {
            for procedure in [
                "set ::c uplevel\nproc Make {args} {$::c #0 {set absent 1}}",
                "set ::code {set ::absent 1}\nproc Make {args} {eval $::code}",
            ] {
                let source = format!("{prelude}{procedure}\nMake new\nputs $absent\n");
                assert!(
                    w210_positions(&source, &dialect).is_empty(),
                    "{dialect}: {source}"
                );
            }
        }
        let source = "package require tcltest\nrename proc ::saved\n\
                      interp alias {} [string trim { proc }] {} ::saved\n\
                      proc Make {args} {uplevel 1 {set absent 1}}\n\
                      proc run {} {Make new; puts $absent}\nrun\n";
        assert!(w210_positions(source, &dialect).is_empty(), "{dialect}");

        let control = "package require tcltest\nproc Make {args} {return 1}\n\
                       Make new\nputs $absent\n";
        assert_eq!(w210_positions(control, &dialect), [(4, 6)], "{dialect}");
        let later_call = "proc Make {body} {uplevel #0 $body}\n\
                          puts $absent\nMake {set absent 1}\n";
        assert_eq!(w210_positions(later_call, &dialect), [(2, 6)], "{dialect}");
        let local = "proc Make {body} {uplevel #0 $body}\n\
                     proc run {} {Make {set ::absent 1}; puts $absent}\nrun\n";
        assert_eq!(w210_positions(local, &dialect), [(2, 42)], "{dialect}");
        let unrelated = "interp alias {} [string trim { unrelated }] {} list\n\
                         proc run {} {puts hi; puts $absent}\nrun\n";
        assert_eq!(w210_positions(unrelated, &dialect), [(2, 28)], "{dialect}");
        let quiet_proc = "proc Quiet {} {return 1}\n\
                          interp alias {} [string trim { unrelated }] {} list\n\
                          proc run {} {Quiet; puts $absent}\nrun\n";
        assert_eq!(w210_positions(quiet_proc, &dialect), [(3, 26)], "{dialect}");
        let eager = "proc Make {body} {uplevel #0 $body}\nMake $absent\n";
        assert_eq!(w210_positions(eager, &dialect), [(2, 6)], "{dialect}");
    }
}

#[test]
fn w210_uses_the_resolved_command_for_name_roles_2954() {
    let rebound = "proc incr {args} {puts side; return 0}\nincr z\n";
    assert!(w210_positions(rebound, "tcl8.4").is_empty());
    assert_eq!(w210_positions("incr z\n", "tcl8.4"), [(1, 1)]);
    assert!(w210_positions("incr z\n", "tcl8.5").is_empty());
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        assert_eq!(
            w210_positions(&rebound.replace("incr z", "incr $absent"), &dialect),
            [(2, 6)],
            "{dialect}"
        );
    }
    assert_eq!(
        w210_positions(&rebound.replace("incr z", "incr z $amount"), "tcl8.4"),
        [(2, 8)],
    );
}

#[test]
fn w210_ignores_the_library_role_for_a_namespace_local_parray_2954() {
    let local = "rename unknown _unknown\n\
                 proc unknown {args} {uplevel 1 {set x 99}; return}\n\
                 namespace eval box {\n    proc parray {name} {puts local}\n    \
                 proc p {} {set x 1; parray a; return $x}\n}\nputs [box::p]\n";
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        assert!(w210_positions(local, &dialect).is_empty(), "{dialect}");
    }
}

#[test]
fn w210_checks_the_read_at_its_place_in_substitution_order_2954() {
    let cases: &[(&str, &[(u64, u64)])] = &[
        ("puts \"[eval {set x 1}] $x\"", &[]),
        ("puts \"[uplevel 0 {set x 1}] $x\"", &[]),
        ("puts \"$x [eval {set x 1}]\"", &[(2, 11)]),
        ("puts \"[uplevel #0 {set x 1}] $x\"", &[(2, 34)]),
        ("set a(k) 1; puts \"$a(j) [set a(j) 1]\"", &[(2, 23)]),
    ];
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        let actual: Vec<_> = cases
            .iter()
            .map(|(body, _)| {
                w210_positions(&format!("proc p {{}} {{\n    {body}\n}}\np\n"), &dialect)
            })
            .collect();
        let expected: Vec<_> = cases.iter().map(|(_, expected)| *expected).collect();
        assert_eq!(actual, expected, "{dialect}");
    }
}

#[test]
fn w210_distinguishes_an_unseen_call_after_a_merge_from_an_unset_2954() {
    let before_read = "if {$argc} {set g 1}; foo; puts $g\n";
    let after_read = "if {$argc} {set g 1}; puts $g; foo\n";
    let after_unset = "foo; if {$argc} {unset -nocomplain g}; puts $g\n";
    assert!(w210_positions(before_read, "tcl8.6").is_empty());
    assert_eq!(w210_positions(after_read, "tcl8.6").len(), 1);
    assert_eq!(w210_positions(after_unset, "tcl8.6").len(), 1);
}

#[test]
fn w210_distinguishes_an_existence_query_in_a_frozen_loop_2954() {
    let script = "proc p {opt} {\n    if {$opt eq \"m\"} {set x 1}\n    \
                  while {[set err [gets stdin l]]} { if {[info exists x]} { break } }\n}\n";
    assert!(w210_positions(script, "tcl8.6").is_empty());
    let value_read = script.replace("{ break }", "{ break }; puts $x");
    assert_eq!(w210_positions(&value_read, "tcl8.6").len(), 1);
}

#[test]
fn w210_distinguishes_an_existence_query_inside_nested_words_2954() {
    let query = "proc p {} {\n    puts [list [info exists missing]]\n    return ok\n}\np\n";
    let read = query.replace("[info exists missing]", "$missing");
    let mixed = query.replace("[info exists missing]", "[info exists missing] $missing");
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        assert!(w210_positions(query, profile).is_empty(), "{profile}");
        assert_eq!(w210_positions(&read, profile), [(2, 16)], "{profile}");
        assert_eq!(w210_positions(&mixed, profile), [(2, 38)], "{profile}");
    }
}

#[test]
fn w210_keeps_eager_reads_when_script_dispatch_is_uncertain_2954() {
    let bodies = [
        r#"puts "[rename eval saved_eval][proc eval args {return ok}][eval {set x 1}] $x""#,
        r#"puts "[rename set saved_set][proc set args {return ok}][eval {set x 1}] $x""#,
        r#"puts "[eval set\ unlike\ 1] $x""#,
    ];
    let counts = bodies.map(|body| {
        let source = format!("proc p {{}} {{\n    {body}\n}}\np\n");
        w210_positions(&source, "tcl8.6").len()
    });
    assert_eq!(counts, [1, 1, 1]);
}

#[test]
fn w210_carries_the_existence_guard_into_a_frozen_loop_2954() {
    let source = |condition, body| {
        format!("proc p {{}} {{\n    while {{{condition}}} {{{body}; break}}\n}}\np\n")
    };
    let present = "[info exists x]";
    let absent = "![info exists x]";
    assert_eq!(
        w210_positions(&source(absent, "puts $x"), "tcl8.6").len(),
        1
    );
    let seeded = source(present, "unset x; puts $x").replace("    while", "    set x 1\n    while");
    assert_eq!(w210_positions(&seeded, "tcl8.6").len(), 1);
    assert!(w210_positions(&source(present, "puts $x"), "tcl8.6").is_empty());
}

/// The route tally, read from `tcl explore --show sccp`: two fused
/// `expr` statements are two expression entries, one nesting a
/// direct-routed `string length`, so `direct 1 · expression 2 ·
/// implementation 0`.
#[test]
fn explore_sccp_prints_the_route_tally() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set r [expr {\"x\"}]; set n [expr {[string length abcdef] * 2}]}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("r#1 = const('x')"), "{text}");
    assert!(text.contains("n#1 = const(12)"), "{text}");
    assert!(
        text.contains("routes entered: direct 1 · expression 2 · implementation 0"),
        "{text}"
    );
}

/// `tcl explore --show sccp` prints the
/// folded type a route's representation evidence states, beside the
/// value, and says nothing where a route states none. `binary format` is
/// the interface page's program (2) — `h#1 = const('ABCDEF')` typed
/// `bytearray (constructed)` — read beside `format`'s `string
/// (constructed)` and `list`'s `list (constructed)` so "types" is
/// not one route's alone; a plain literal constructs nothing and prints
/// no type line at all.
#[test]
fn explore_sccp_prints_folded_types() {
    let binary = run_tcl(&[
        "explore",
        "--source",
        "set h [binary format H* 414243444546]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(binary.contains("h#1 = const('ABCDEF')"), "{binary}");
    assert!(binary.contains("type: bytearray (constructed)"), "{binary}");

    let format = run_tcl(&[
        "explore",
        "--source",
        "set s [format %d 5]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(format.contains("s#1 = const(5)"), "{format}");
    assert!(format.contains("type: string (constructed)"), "{format}");

    let list = run_tcl(&[
        "explore",
        "--source",
        "set l [list a b c]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(list.contains("l#1 = const('a b c')"), "{list}");
    assert!(list.contains("type: list (constructed)"), "{list}");

    let literal = run_tcl(&[
        "explore",
        "--source",
        "set n 5",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(literal.contains("n#1 = const(5)"), "{literal}");
    assert!(!literal.contains("type:"), "{literal}");
}

/// The `tcl explore` witnesses — program (3)'s `incr` route
/// twice, a release-ambiguous decline, and `llength`'s direct route — each
/// hand-verified and pinned here. The decline was
/// `f5-irules`'s until ruling 8 gave iRules its declared 8.4 base: it now
/// folds `incr` over `010` to 9, as tclsh 8.4 does, and `tk`, a profile
/// that declares no release, is the one that declines.
#[test]
fn explore_sccp_prints_the_route_of_each_statement() {
    let program_three = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set n 1; incr n; incr n 2; return $n}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(program_three.contains("n#3 = const(4)"), "{program_three}");
    assert_eq!(
        program_three
            .matches("route incr: direct cell-increment (registry)")
            .count(),
        2,
        "{program_three}"
    );
    assert_eq!(
        program_three.matches("· answer: evaluated").count(),
        2,
        "{program_three}"
    );

    let leading_zero = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set z 010; incr z}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
        "--dialect",
        "tk",
    ]);
    assert!(
        leading_zero.contains("· answer: declined: release-ambiguous: numeral-grammar"),
        "{leading_zero}"
    );
    let irules = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set z 010; incr z}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
        "--dialect",
        "f5-irules",
    ]);
    assert!(irules.contains("z#2 = const(9)"), "{irules}");

    let llength = run_tcl(&[
        "explore",
        "--source",
        "set r [llength {a b}]",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        llength.contains("route llength: direct list-length (registry)"),
        "{llength}"
    );
}

/// An iRules pure function folds through its registry-owned route over the
/// shared core the simulator runs: `b64encode abc` in `RULE_INIT` is
/// `YWJj`, and the statement names the route; `lset` writes the list it
/// computes.
#[test]
fn explore_sccp_folds_the_irules_cores_and_the_list_cell_updates() {
    let irules = run_tcl(&[
        "explore",
        "--dialect",
        "f5-irules",
        "--source",
        "when RULE_INIT {set h [b64encode abc]}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(irules.contains("h#1 = const('YWJj')"), "{irules}");
    assert!(
        irules.contains("route b64encode: direct base64-encode (registry)"),
        "{irules}"
    );
    let lset = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set l {a b c}; lset l 1 B; return $l}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(lset.contains("l#2 = const('a B c')"), "{lset}");
    assert!(
        lset.contains("route lset: direct list-set (registry)"),
        "{lset}"
    );
}

/// `tcl explore --show sccp --text` lists what a statement stores on each
/// completion path: `lassign` over an array `c` stores its first target and
/// stops, and over a place whose kind is not proven it may stop at any of its
/// targets, which its existence transfer lists beside the normal path.
#[test]
fn explore_sccp_prints_what_each_completion_path_stores() {
    let array = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {array set c {k keep}; set a old; lassign {new second} a c}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        array.contains("· answer: evaluated: error after 1 store"),
        "{array}"
    );
    assert!(
        array.contains("· path error after 1 store: write a = new"),
        "{array}"
    );
    assert!(
        array.contains("· path normal: write c(k) = keep"),
        "a statement that stores on its normal path alone lists that one:\n{array}"
    );

    let unproven = run_tcl(&[
        "explore",
        "--source",
        "proc p {c} {set a old; if {$c} {set b 1}; lassign {x y} a b}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        unproven.contains("· path normal: write a = x; write b = y"),
        "{unproven}"
    );
    assert!(
        unproven.contains("· path error: bind a as scalar; may-bind b as scalar"),
        "{unproven}"
    );
}

/// The existence branch decides inside the
/// fixed point — `unset x` leaves `x` provably unbound, so `[info exists
/// x]` folds `False` as an ordinary `Applied` branch — and the `if`'s
/// true block (`puts yes`) is outside `executable blocks`.
#[test]
fn explore_sccp_prints_the_existence_branch_decided() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; unset x; if {[info exists x]} {puts yes}}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        text.contains("branch entry_1: False") && text.contains("condition: [info exists x]"),
        "the existence branch decides inside the fixed point:\n{text}"
    );
    assert!(
        text.contains("executable blocks: entry_1, exit_5, if_end_2, if_next_4"),
        "the true block is outside executable blocks:\n{text}"
    );
    assert!(
        !text.contains("if_then_3"),
        "the if's true block never appears:\n{text}"
    );
}

/// A `foreach` or `lmap` over a list the rung proves empty binds nothing, so
/// a read after it is read before set — from the same fact that folds
/// `[info exists x]` there (#2441); a loop that may run, and a name bound
/// before the loop, stay clean.
#[test]
fn diag_reads_the_variable_of_a_loop_over_an_empty_list() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{c l}} {{\n    {body}\n}}\np 0 a\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        let report = "proc p {} {\n    foreach x {} {}\n    if {[info exists x]} { puts yes }\n    \
                      puts $x\n}\nforeach y {} {}\nputs $y\n";
        assert_eq!(w210_lines(report, dialect), [4, 7], "{dialect}: {report}");
        for (body, expected) in [
            ("foreach x {} {}; puts $x", &[2][..]),
            ("lmap x {} {}; puts $x", &[2]),
            ("foreach {x y} {} {}; puts $y", &[2]),
            ("set e {}; foreach x $e {}; puts $x", &[2]),
            ("foreach x {} {}; if {$c} {set x 1}; puts $x", &[2]),
            ("set x 1; foreach x {} {}; puts $x", &[]),
            ("foreach x {a} {}; puts $x", &[]),
            ("foreach x $l {}; puts $x", &[]),
            ("foreach x {} {}; set x 2; puts $x", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// `tcl explore --show sccp --text` prints the selection the solver makes
/// at an opaque `switch`: over program (4)'s `-glob` form the selected arm
/// and the arm whose body runs are both `default`, with a line naming
/// `baz`'s arm as never selected; a subject that matches names the arm; a
/// subject of two members names one per member; an arm that passes its body
/// on with `-` selects one arm and runs another's; and nothing prints where
/// no selection is made — a parameter subject, and a quoted or braced `-`
/// body under 9.1, which reads two ways there.
#[test]
fn explore_sccp_prints_the_selection() {
    let explore = |source: &str, dialect: &str| {
        run_tcl(&[
            "explore",
            "--source",
            source,
            "--show",
            "sccp",
            "--text",
            "--no-colour",
            "--dialect",
            dialect,
        ])
    };
    let glob = explore(
        &format!("{PROGRAM_FOUR_BUILD}switch -glob -- $acc {PROGRAM_FOUR_ARMS}"),
        "tcl8.6",
    );
    assert!(glob.contains("selection: default"), "{glob}");
    assert!(glob.contains("bodies: default"), "{glob}");
    assert!(glob.contains("arm never selected: baz"), "{glob}");

    let matched = explore(
        "set s foobar\nswitch -glob -- $s {\n    foo*    { puts a }\n    default { puts d }\n}\n",
        "tcl8.6",
    );
    assert!(matched.contains("selection: arm 0"), "{matched}");
    assert!(matched.contains("bodies: arm 0"), "{matched}");

    let finite = explore(
        "proc p {c} {\n    if {$c} { set s foo } else { set s bar }\n    \
         switch -glob -- $s {\n        foo     { puts a }\n        bar     { puts b }\n        \
         default { puts d }\n    }\n}\n",
        "tcl8.6",
    );
    assert!(finite.contains("selection: arm 1, arm 0"), "{finite}");

    let passed_on = explore(
        "set s abc\nswitch -glob -- $s {\n    a*      -\n    b*      { puts ab }\n    \
         default { puts d }\n}\n",
        "tcl9.1",
    );
    assert!(passed_on.contains("selection: arm 0"), "{passed_on}");
    assert!(passed_on.contains("bodies: arm 1"), "{passed_on}");

    let parameter = explore(
        "proc p {x} {\n    switch -glob -- $x {\n        a*      { puts a }\n        \
         default { puts d }\n    }\n}\n",
        "tcl8.6",
    );
    assert!(!parameter.contains("selection:"), "{parameter}");

    let delimited = "set s abc\nswitch -glob -- $s a* {-} b* { puts ab } default { puts d }\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let read = explore(delimited, dialect);
        assert!(read.contains("selection: arm 0"), "{dialect}: {read}");
    }
    for dialect in ["tcl9.1", "tk"] {
        let declined = explore(delimited, dialect);
        assert!(!declined.contains("selection:"), "{dialect}: {declined}");
    }
}

/// A list a builder returns is a container W230 counts: `lrange`, `lreverse`,
/// `lrepeat`, `concat` and `join` each answer on their value route, as each
/// release computes them, and a procedure that shadows the builder is not
/// read as it.
#[test]
fn diag_counts_the_list_a_builder_returns() {
    let reads = "lindex $l 9\nputs [lindex $l 9]\n";
    // (builder, first series that has it)
    let builders = [
        ("lrange {a b c d e} 0 2", "8.4"),
        ("lreverse {c b a}", "8.5"),
        ("lrepeat 3 a", "8.5"),
        ("concat a { b c }", "8.4"),
        ("join {{a b} c}", "8.4"),
    ];
    // (program, first series, past the end where `010` is octal): `010` is 8
    // up to 8.6 and 10 from 9.0, so the `lrange` read is past the end, and
    // W230 reports it, from 9.0 only, and the `lrepeat` read before 9.0 only.
    let release = [
        (
            "set l [lrange {a b c d e f g h i j k l} 010 end]\nputs [lindex $l 3]\n",
            "8.4",
            false,
        ),
        ("set l [lrepeat 010 a]\nputs [lindex $l 9]\n", "8.5", true),
    ];
    let shadowed = "namespace eval shadow {\n    proc lrange {args} { return {a b c d e f g h i j} }\n    proc run {} {\n        set l [lrange {a b c d e} 0 2]\n        puts [lindex $l 9]\n    }\n}\nshadow::run\n";
    let bounds = |program: &str, dialect: &str| {
        diagnostics_at(program, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W230")
            .map(|(line, _, _)| line)
            .collect::<Vec<_>>()
    };
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (builder, first) in builders {
            if series < first {
                continue;
            }
            let program = format!("set l [{builder}]\n{reads}");
            assert_eq!(
                run_tclsh(&tclsh, &program),
                Some((true, "\n".to_owned())),
                "{series}: {program}"
            );
            assert_eq!(bounds(&program, &dialect), [2, 3], "{dialect}: {program}");
        }
        for (program, first, past_when_octal) in release {
            if series < first {
                continue;
            }
            let past = (series < "9.0") == past_when_octal;
            let printed = run_tclsh(&tclsh, program).expect("tclsh runs");
            assert!(printed.0, "{series}: {program}");
            assert_eq!(printed.1 == "\n", past, "{series}: {program}");
            assert_eq!(
                bounds(program, &dialect),
                if past { vec![2] } else { vec![] },
                "{dialect}: {program}"
            );
        }
        assert_eq!(run_tclsh(&tclsh, shadowed), Some((true, "j\n".to_owned())));
        assert!(bounds(shadowed, &dialect).is_empty(), "{dialect}");
    }
}

/// `lrepeat` with a count of 0 raises on 8.5 and is the empty list from 8.6,
/// so its route answers only under a release that decides it.
#[test]
fn diag_reads_an_empty_lrepeat_only_where_the_release_returns_it() {
    let program = "set l [lrepeat 0 a]\nputs <[lindex $l 0]>\n";
    for (series, tclsh) in tclshs_from("8.5") {
        let returns = series >= "8.6";
        let ran = run_tclsh(&tclsh, program).expect("tclsh runs");
        assert_eq!(ran.0, returns, "{series}: {ran:?}");
        let dialect = format!("tcl{series}");
        let reported = diagnostics_at(program, &dialect, &[])
            .into_iter()
            .any(|(line, _, code)| code == "W230" && line == 2);
        assert_eq!(reported, returns, "{dialect}");
    }
}

/// The two applied-reachability consumers through `tcl diag`: a loop whose
/// header the solver decides is W240 or W241 where W242 hinted at its
/// counter, and an iRule's `HTTP::header` after a `HTTP::respond` in an arm
/// that never runs draws no IRULE1201, where one after a live respond does.
#[test]
fn diag_reads_the_decided_loop_header_and_the_dead_respond() {
    let loops = "set n 0\nwhile {$n} {puts \"never runs\"}\nset go 1\nwhile {$go} {puts x}\n\
                 proc p {n} {\n    set i 0\n    while {$i < $n} {puts $i}\n}\n";
    let found = diagnostics_at(loops, "tcl8.6", &["W242"]);
    for expected in [(2, 7, "W240"), (4, 7, "W241"), (7, 11, "W242")] {
        assert!(
            found.contains(&(expected.0, expected.1, expected.2.to_owned())),
            "{expected:?} in {found:?}"
        );
    }
    assert_eq!(
        found.iter().filter(|(_, _, code)| code == "W242").count(),
        1,
        "the decided headers draw no W242: {found:?}"
    );

    let dead = "when HTTP_REQUEST {\n    if {0} { HTTP::respond 200 }\n    \
                HTTP::header insert X-Custom val\n}\n";
    let live = "when HTTP_REQUEST {\n    if {[HTTP::method] eq \"GET\"} { HTTP::respond 200 }\n    \
                HTTP::header insert X-Custom val\n}\n";
    let irules = |source: &str| {
        diagnostics_at(source, "f5-irules", &[])
            .into_iter()
            .filter(|(_, _, code)| code == "IRULE1201")
            .count()
    };
    assert_eq!(irules(dead), 0);
    assert_eq!(irules(live), 1);
}

/// A literal element no write made is read before it is set although
/// another element of its array is set; an element a whole-array, computed,
/// linked or creating write may have made is not (#2374).
#[test]
fn diag_reads_an_element_no_write_made() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    let in_proc = |body: &str| format!("proc p {{}} {{\n    set a(k) 1\n    {body}\n}}\np\n");
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (body, expected) in [
            ("if {[info exists a(k)]} { puts $a(j) }", &[3][..]),
            ("puts $a(j)", &[3]),
            ("puts $a(k)", &[]),
            ("array set a {j 1}; puts $a(j)", &[]),
            ("set n j; set a($n) 1; puts $a(j)", &[]),
            ("foo; puts $a(j)", &[]),
            ("if {[info exists a(j)]} { puts $a(j) }", &[]),
            ("lappend a(j) x; puts $a(j)", &[]),
            ("foreach a(j) {1} {}; puts $a(j)", &[]),
            ("puts \"[eval {set a(j) 1}] $a(j)\"", &[]),
            ("puts [list [uplevel 0 {set a(j) 1}] $a(j)]", &[]),
        ] {
            let source = in_proc(body);
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
        assert_eq!(
            w210_lines("set a(k) 1\nputs $a(j)\n", dialect),
            [2],
            "{dialect}: top level"
        );
        let linked = "proc p {} {\n    upvar 1 arr a\n    set a(k) 1\n    puts $a(j)\n}\n\
                      set arr(j) 1\np\n";
        assert_eq!(
            w210_lines(linked, dialect),
            [0_u64; 0],
            "{dialect}: {linked}"
        );
    }
    let default = "proc p {} {\n    array default set a 0\n    set a(k) 1\n    puts $a(j)\n}\np\n";
    assert_eq!(w210_lines(default, "tcl9.0"), [0_u64; 0], "{default}");
}

/// #2845 with #2879: an existence query under a computed key reads the array
/// as a whole and is no read before set, so a later read of a literal
/// element no write made draws W210 on that read alone. Pinned tclsh
/// 8.4-9.1 run `info exists a($k)` and raise `can't read "a(j)": no such
/// element in array` at the last line.
#[test]
fn diag_reads_an_element_no_write_made_after_a_computed_key_query() {
    let w210_lines = |source: &str, dialect: &str| -> Vec<u64> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter_map(|(line, _, code)| (code == "W210").then_some(line))
            .collect()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (query, expected) in [
            ("info exists a($k)", &[4][..]),
            ("set e [info exists a($k)]", &[4]),
            ("if {[info exists a($k)]} {}", &[4]),
        ] {
            let source =
                format!("proc p {{k}} {{\n    set a(x) 1\n    {query}\n    puts $a(j)\n}}\np x\n");
            assert_eq!(
                w210_lines(&source, dialect),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

/// The reporter's follow-up in #2576: `ldset`'s `upvar` target is a loop
/// variable over the list it is handed, so the call may write any variable of
/// `infoErrorProc`, and W210 is silent for the whole procedure — at
/// `return $msg` as at a statement read. On 8.4 to 9.1 both calls run.
#[test]
fn diag_reads_no_return_after_a_computed_upvar_target() {
    let source = "proc ldset {varList to default} {\n    foreach var $varList {\n        \
                  upvar $var variable\n        set variable $default\n    }\n}\n\
                  proc infoErrorProc {body} {\n    ldset {opts msg} -to {}\n    \
                  foreach line [split $body \"\\n\"] {\n        \
                  lappend opts [string trim $line]\n    }\n    if {[llength $opts]} {\n        \
                  append msg \"some text\"\n    }\n    return $msg\n}\n\
                  puts [infoErrorProc \"a\\nb\"]\nputs [infoErrorProc {}]\n";
    let control = "proc p {c} {\n    if {$c} {\n        set msg x\n    }\n    return $msg\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210 = |source: &str| {
            diagnostics_at(source, dialect, &[])
                .into_iter()
                .filter(|(_, _, code)| code == "W210")
                .map(|(line, column, _)| (line, column))
                .collect::<Vec<_>>()
        };
        assert_eq!(w210(source), [], "{dialect}");
        assert_eq!(w210(control), [(5, 12)], "{dialect}");
    }
}

/// C214: a helper whose caller-frame script spells the one name it writes —
/// `uplevel 1 [list set from 1]`, `uplevel 1 {set from 1}` — may set `from`
/// in its caller and nothing else, so a read of a name neither it nor the
/// caller sets is still read before it is set, as it is with no call. A
/// helper whose caller-frame script is computed (`uplevel 1 $body`), or names
/// a command that is not the registry's (`uplevel 1 [list mystery x]`, a
/// procedure of the module that sets its own caller's `x`), may set any name,
/// and a read after it draws none. On 8.4 to 9.1, `a`, `b` and `c` raise
/// `can't read "nodata"`, and `d`, `e` and `f` print 1, 1 and 2.
#[test]
fn diag_reads_after_a_caller_frame_write_only_the_names_it_spells() {
    let source = "proc F {} {uplevel 1 [list set from 1]}\n\
                  proc G {} {uplevel 1 {set from 1}}\n\
                  proc H {body} {uplevel 1 $body}\n\
                  proc M {} {uplevel 1 [list mystery x]}\n\
                  proc mystery {n} {uplevel 1 [list set $n 2]}\n\
                  proc a {} {F; puts $nodata}\n\
                  proc b {} {puts $nodata}\n\
                  proc c {} {G; puts $nodata}\n\
                  proc d {} {F; G; puts $from}\n\
                  proc e {} {H {set x 1}; puts $x}\n\
                  proc f {} {M; puts $x}\n\
                  foreach p {a b c d e f} {puts \"$p [catch $p]\"}\n";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "a 1\nb 1\nc 1\n1\nd 0\n1\ne 0\n2\nf 0\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [(6, 20), (7, 17), (8, 20)], "{dialect}");
    }
}

/// A caller-frame script that runs more than registry commands writes more
/// than it spells (C214 review). `uplevel 1 {::helper; set from 1}` runs a
/// procedure whose `upvar 1` sets `hidden`; `uplevel 1 [list ::source F]`
/// runs a file that sets it; `uplevel 1 [list ::helper]` runs the procedure
/// again. Each must leave every name possibly set, a computed-head procedure
/// elsewhere in the module included, so a read of `hidden` after the call
/// draws no W210. On 8.4 to 9.1 each call prints the value `hidden` gets.
#[test]
fn diag_reads_after_a_caller_frame_script_that_runs_more_than_it_spells() {
    let file = std::env::temp_dir().join(format!("c214-sourced-{}.tcl", std::process::id()));
    std::fs::write(&file, "set hidden 2\n").expect("write sourced file");
    let path = file.to_string_lossy().into_owned();
    assert!(
        !path.contains([' ', '{', '}', '[', ']', '$', '\\', '"']),
        "{path}"
    );
    let source = format!(
        "proc ::helper {{}} {{upvar 1 hidden h; set h 1}}\n\
         proc unrelated {{cmd}} {{$cmd}}\n\
         proc F {{flag}} {{uplevel 1 {{::helper; set from 1}}; if {{$flag}} {{puts okay}}}}\n\
         proc G {{flag}} {{uplevel 1 [list ::source {path}]; if {{$flag}} {{puts okay}}}}\n\
         proc H {{flag}} {{uplevel 1 [list ::helper]; if {{$flag}} {{puts okay}}}}\n\
         proc a {{flag}} {{F $flag; puts $hidden}}\n\
         proc b {{flag}} {{G $flag; puts $hidden}}\n\
         proc c {{flag}} {{H $flag; puts $hidden}}\n\
         a 0\nb 0\nc 0\n"
    );
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, &source),
            Some((true, "1\n2\n1\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(&source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [], "{dialect}");
    }
    let _ = std::fs::remove_file(&file);
}

/// The #2290 `FromTo` shape, reduced: a helper sets its caller's `from` with
/// `uplevel 1 [list set from $from]`. `list` quotes the substituted value, so
/// the script sets `from` alone, as one that spells its value does
/// (`uplevel 1 [list set from 0]`): a read of `data` after either call, set
/// on one path only, draws a W210. On 8.4 to 9.1 both print `x 0` with an
/// argument and raise `can't read "data"` without one.
#[test]
fn diag_reads_after_a_caller_frame_script_with_a_computed_value() {
    let source = "proc FromTo {d} {\n    \
                  if {[llength $d]} {set from [lindex $d 0]} else {set from 0}\n    \
                  uplevel 1 [list set from $from]\n}\n\
                  proc Fixed {} {uplevel 1 [list set from 0]}\n\
                  proc computed {args} {\n    \
                  if {[llength $args]} {set data [lindex $args 0]}\n    \
                  FromTo {}\n    return [list $data $from]\n}\n\
                  proc spelled {args} {\n    \
                  if {[llength $args]} {set data [lindex $args 0]}\n    \
                  Fixed\n    return [list $data $from]\n}\n\
                  puts [computed x]\nputs [spelled x]\n\
                  puts [catch computed]\nputs [catch spelled]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "x 0\nx 0\n1\n1\n".to_owned())),
            "{series}"
        );
    }
    for dialect in ["tcl8.6", "tcl9.0"] {
        let w210: Vec<(u64, u64)> = diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect();
        assert_eq!(w210, [(9, 18), (14, 18)], "{dialect}");
    }
}

/// The #2290 report, reduced: `measure` stores whether `data` exists, and
/// gives it a value where it does not; and it sets `type` on each path its
/// outer condition lets through. A call of `FromTo` between them sets `from`
/// and `to` alone, so neither read draws a W210. A `FromTo` whose script names
/// the variable, or runs a value, may set any name, and draws none either.
#[test]
fn w210_reads_across_a_caller_frame_script_keep_existence_proofs_2290() {
    let measure = |helper: &str, read: &str| {
        format!(
            "proc FromTo {{a b}} {{{helper}}}\n\
             proc measure {{given low high}} {{\n\
             if {{$given}} {{set data payload}}\n\
             if {{$low}} {{set min 1}}\n\
             if {{$high}} {{set max 1}}\n\
             set vectors [expr {{![info exists data]}}]\n\
             if {{$vectors}} {{set data {{}}}}\n\
             if {{[info exists min] || [info exists max]}} {{\n\
             FromTo 1 2\n\
             if {{[info exists min]}} {{set type min}} elseif {{[info exists max]}} {{set type max}}\n\
             return [list $data $from $to $type]\n\
             }}\n\
             puts {read}\n\
             }}\n\
             foreach given {{0 1}} {{measure $given 0 1; measure $given 1 0}}\n\
             measure 1 0 0\n"
        )
    };
    let stores = "uplevel 1 [list set from $a]; uplevel 1 [list set to $b]";
    let chain = |between: &str| {
        format!(
            "proc pick {{low high}} {{\n\
             if {{$low}} {{set min 1}}\n\
             if {{$high}} {{set max 1}}\n\
             if {{[info exists min] || [info exists max]}} {{\n\
             {between}\n\
             if {{[info exists min]}} {{set type min}} elseif {{[info exists max]}} {{set type max}}\n\
             return $type\n\
             }}\n\
             }}\n\
             pick 0 1\n"
        )
    };
    check_w210(&[
        (chain("puts reading"), Vec::new()),
        (
            format!(
                "proc Put {{v}} {{uplevel 1 [list set x $v]}}; {}",
                chain("Put 1")
            ),
            Vec::new(),
        ),
        (chain("unset -nocomplain max"), vec![(7, 8)]),
        (chain("if {$low} {unset min}"), vec![(7, 8)]),
        (measure(stores, "$data"), Vec::new()),
        (measure(stores, "$from"), vec![(13, 6)]),
        (
            "proc Put {name} {uplevel 1 [list set $name 1]}\nproc p {} {Put x; puts $x}\np\n"
                .to_owned(),
            Vec::new(),
        ),
        (
            "proc Do {args} {uplevel 1 [list eval $args]}\nproc p {} {Do set x 1; puts $x}\np\n"
                .to_owned(),
            Vec::new(),
        ),
        (
            "proc Put {v} {uplevel 1 [list set x $v]}\nproc p {} {puts $x; Put 1}\np\n".to_owned(),
            vec![(2, 17)],
        ),
    ]);
}

/// A loop or `if` merge whose entry operand is a top-level name nothing has
/// set, reached only after code the module cannot see (#2335): the code may
/// have set the name, so a read of the merge draws no W210, as a read of the
/// name straight after the code draws none. On 8.4 to 9.1, with `foo` a
/// `proc foo {} { set ::g 7 }` the file does not hold, the loop prints 7 then
/// 1 and the `if` prints 7; without that `foo`, each control below raises
/// `can't read "g"` where it is reported.
#[test]
fn diag_reads_a_merge_after_code_the_module_cannot_see() {
    let body = "while {1} {\n    puts $g\n    if {$g == 1} break\n    set g 1\n}\n";
    let w210 = |source: &str, dialect: &str| {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect::<Vec<_>>()
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        for source in [
            format!("foo\n{body}"),
            "foo\nforeach i {1 2} {\n    puts $g\n    set g $i\n}\n".to_owned(),
            "foo\nif {[llength $argv]} { set g 1 }\nputs $g\n".to_owned(),
        ] {
            assert_eq!(w210(&source, dialect), [], "{dialect}: {source}");
        }
        for (source, line) in [
            (body.to_owned(), 2),
            (
                "while {1} {\n    puts $g\n    foo\n    if {$g == 1} break\n    set g 1\n}\n"
                    .to_owned(),
                2,
            ),
            (format!("foo\nunset -nocomplain g\n{body}"), 4),
            (format!("if {{[llength $argv]}} foo\n{body}"), 3),
            (
                "foo\nif {[llength $argv]} { unset g }\nputs $g\n".to_owned(),
                3,
            ),
        ] {
            assert_eq!(
                w210(&source, dialect).first().map(|&(at, _)| at),
                Some(line),
                "{dialect}: {source}"
            );
        }
    }
}

/// A `for` proven true at entry runs at least once, whatever its test
/// after the step decides: a body that moves the counter past its bound
/// runs once (no W240, no W242), and only the loop false at entry is W240.
#[test]
fn diag_reads_the_entry_test_of_a_rotated_for() {
    let source = r"for {set i 0} {$i < 3} {incr i} {set i 5}
puts $i
for {set j 3} {$j < 3} {incr j} {error unexpected}
puts $j
for {set a 0} {$a < 3} {incr a} {set a 100}
for {set b 0} {$b < 3} {incr b} {incr b 50}
for {set c 0} {$c < 3} {incr c} {set d [incr c 5]}
for {set e 0} {$e < 3} {incr e} {foreach e {100} {}}
proc q {} { uplevel 1 {set f 100} }
for {set f 0} {$f < 3} {incr f} {q}
puts [list $a $b $c $d $e $f]
proc maybe_break {stop} {
    for {set count 0} {$count < 3} {incr count} {
        if {$stop} break
        set count 5
    }
    return $count
}
proc maybe_continue {skip} {
    for {set count 0} {$count < 3} {incr count} {
        set count 5
        if {$skip} continue
    }
    return $count
}
puts [list [maybe_break 0] [maybe_break 1] [maybe_continue 0] [maybe_continue 1]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, "6\n3\n101 51 6 5 101 101\n6 0 6 6\n".to_owned())),
            "tclsh{series}"
        );
    }
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, column, code)| (*line, *column, code.as_str()))
            .collect();
        assert_eq!(loops, [(3, 15, "W240")], "tcl{series}: {found:?}");
    }
}

/// A loop bound `$n` or step `$s` that nothing in the loop writes is read
/// as the integer the unit proves it holds where the loop starts, as a
/// literal is: each counter here moves away from its bound, so the loop
/// never ends. A guard stops each pass after 1000 under tclsh.
#[test]
fn diag_reads_a_proven_loop_bound_and_step() {
    let source = r"proc p {} { set i 0; while {$i < 10} {incr i -1} }
proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s} }
proc t {} { set n 10; set s -1; for {set i 0} {$n > $i} {incr i $s} {} }
proc u {n} { set i 0; while {$i < $n} {incr i -1} }
";
    for series in RELEASES {
        let found = diagnostics_at(source, &format!("tcl{series}"), &["W242"]);
        let loops: Vec<_> = found
            .iter()
            .filter(|(_, _, code)| matches!(code.as_str(), "W240" | "W241" | "W242"))
            .map(|(line, _, code)| (*line, code.as_str()))
            .collect();
        assert_eq!(
            loops,
            [(1, "W241"), (2, "W241"), (3, "W241"), (4, "W241")],
            "tcl{series}: {found:?}"
        );
    }
    let guarded = r"proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1; if {$i < -1000} {return away}} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s; if {$i < -1000} {return away}} }
puts [list [q] [r]]
";
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, guarded),
            Some((true, "away away\n".to_owned())),
            "tclsh{series}"
        );
    }
}

/// The ordered evaluation state's exit evidence: `tcl explore --show sccp`
/// over the expression that reads `x`, increments it and reads it again
/// prints the expression's value, 5, as `r#1` and the last write the
/// expression made, 2, as `x#2`.
#[test]
fn explore_sccp_prints_the_ordered_state() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; set r [expr {$x + [incr x] + $x}]; return $x}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("r#1 = const(5)"), "{text}");
    assert!(text.contains("x#2 = const(2)"), "{text}");
}

/// The completion paths' exit evidence: `tcl explore --show sccp` over a
/// procedure that keeps the code of a `catch` in a substitution prints the
/// code, 1, as `c#1` and the message the script raised, `boom`, as `m#1`, and
/// the route the command was run on, `catch-protected`, answering `evaluated`.
#[test]
fn explore_sccp_prints_what_a_catch_completed_with() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set c [catch {error boom} m]; return $c}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("c#1 = const(1)"), "{text}");
    assert!(text.contains("m#1 = const('boom')"), "{text}");
    assert!(
        text.contains("route catch: direct catch-protected (registry)"),
        "{text}"
    );
    assert!(text.contains("· answer: evaluated"), "{text}");
}

/// A `catch` the flow graph lowers into a procedure's blocks — straight-line
/// statements — ends at a statement with no words of its own, and the solver
/// evaluates the `catch` as it does the one the graph keeps whole:
/// `tcl explore --show sccp` over `catch {set v 1} r` prints `r#1` as the 1 its
/// script returned, and over `set x 1; catch {incr x} m` prints `m#1` as 2 and
/// `x#2` as 2, where the state after the script would give 3.
#[test]
fn explore_sccp_prints_what_a_flattened_catch_returned() {
    let result = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {catch {set v 1} r; return $r}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(result.contains("r#1 = const(1)"), "{result}");
    assert!(
        result.contains("route catch: direct catch-protected (registry)"),
        "{result}"
    );
    assert!(result.contains("· answer: evaluated"), "{result}");

    let before = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; catch {incr x} m; return $m}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(before.contains("m#1 = const(2)"), "{before}");
    assert!(before.contains("x#2 = const(2)"), "{before}");
}

/// The absent-cell table's `unset` line through `tcl explore --show sccp`:
/// `unset p nosuch q` unbinds `p`, raises on the absent name and leaves `q`,
/// so the route answers an error after one store, and that store is the
/// unbinding of `p`.
#[test]
fn explore_sccp_prints_what_an_unset_stores_before_its_error() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set p 1; set q 2; unset p nosuch q}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(
        text.contains("route unset: direct variable-unset (registry)"),
        "{text}"
    );
    assert!(
        text.contains("· answer: evaluated: error after 1 store"),
        "{text}"
    );
    assert!(
        text.contains("· path error after 1 store: unbind p"),
        "{text}"
    );
}

/// The ordered-state witness whose expression raises after a write, in a
/// procedure, where the `catch` is lowered into blocks: `tcl explore --show
/// sccp` proves `x` 2 on the error path — the expression's route answers an
/// error after one store, the write of 2 — and so `x` after the `catch`.
#[test]
fn explore_sccp_prints_x_exact_on_the_error_path() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc p {} {set x 1; catch {expr {[incr x] + [error mid]}} msg; return $x}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    assert!(text.contains("route expr: expression tcl.expr"), "{text}");
    assert!(
        text.contains("· answer: evaluated: error after 1 store"),
        "{text}"
    );
    assert!(
        text.contains("· path error after 1 store: write x = 2"),
        "{text}"
    );
    assert!(text.contains("x#3 = const(2)"), "{text}");
    assert!(text.contains("msg#1 = const('mid')"), "{text}");
}

#[test]
fn explore_counts_namespace_substitutions_as_reads() {
    let source = r"
namespace eval ::ns {}
proc x {arg} {return $::seen}
proc qualified {arg} {return $::ns::v}
proc via_global {arg} {global seen; return $seen}
proc via_variable {arg} {variable seen; return $seen}
proc via_set {arg} {return [set ::seen]}
proc caller {arg} {return [x $arg]}
proc local {seen} {return $seen}
proc literal {arg} {return {$::seen}}
";
    let output = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--json",
    ]);
    let result: serde_json::Value = serde_json::from_str(&output).expect("explorer JSON");
    let summaries = result["interprocedural"]
        .as_array()
        .expect("procedure summaries");
    for (name, pure) in [
        ("::x", false),
        ("::qualified", false),
        ("::via_global", false),
        ("::via_variable", false),
        ("::via_set", false),
        ("::caller", false),
        ("::local", true),
        ("::literal", true),
    ] {
        let summary = summaries
            .iter()
            .find(|row| row["name"] == name)
            .expect(name);
        assert_eq!(summary["pure"].as_bool(), Some(pure), "{summary}");
        assert_eq!(summary["writesGlobal"].as_bool(), Some(false), "{summary}");
    }
}

#[test]
fn explore_uses_the_array_base_to_classify_namespace_effects() {
    let source = r#"
namespace eval ::ns {}
proc local {v} {set a(::seen) $v; return $a(::seen)}
proc outer {v} {set ::a(seen) $v; return $::a(seen)}
proc plain {v} {set a(seen) $v; return $a(seen)}
proc linked {v} {global b; set b(::seen) $v; return $b(::seen)}
proc global_link {v} {global ::ns::c; set c(::seen) $v; return $c(::seen)}
proc namespace_link {v} {variable ::ns::d; set d(::seen) $v; return $d(::seen)}
proc dynamic_link {v suffix} {global ::ns::e$suffix; set e1(::seen) $v; return $e1(::seen)}
proc quoted_link {v} {global "::ns::f"; set f(::seen) $v; return $f(::seen)}
proc quoted_declaration {} {global "::ns::c"; return ok}
proc escaped_declaration {} {variable ::ns::\x64; return ok}
proc empty_declaration {} {global ::; return ok}
proc empty_link {v} {global ::; set {} $v; return [set {}]}
proc expanded_declaration {} {global {*}{::ns::c}; return ok}
proc expanded_link {v} {global {*}{::ns::g}; set g(::seen) $v; return $g(::seen)}
proc dynamic_expansion {names} {global {*}$names; return ok}
"#;
    let output = run_tcl(&[
        "explore",
        "--source",
        source,
        "--show",
        "interproc",
        "--json",
    ]);
    let result: serde_json::Value = serde_json::from_str(&output).expect("explorer JSON");
    let summaries = result["interprocedural"]
        .as_array()
        .expect("procedure summaries");
    for (name, pure, writes_global) in [
        ("::local", true, false),
        ("::outer", false, true),
        ("::plain", true, false),
        ("::linked", false, true),
        ("::global_link", false, true),
        ("::namespace_link", false, true),
        ("::dynamic_link", false, true),
        ("::quoted_link", false, true),
        ("::quoted_declaration", false, false),
        ("::escaped_declaration", false, false),
        ("::empty_declaration", false, false),
        ("::empty_link", false, true),
        ("::expanded_declaration", false, false),
        ("::expanded_link", false, true),
        ("::dynamic_expansion", false, true),
    ] {
        let summary = summaries
            .iter()
            .find(|row| row["name"] == name)
            .expect(name);
        assert_eq!(summary["pure"].as_bool(), Some(pure), "{summary}");
        assert_eq!(
            summary["writesGlobal"].as_bool(),
            Some(writes_global),
            "{summary}"
        );
    }
}

/// `tcl explore --show sccp` prints what `bump n` leaves in `::p`'s `n` as
/// `const(2)`, the call applying `bump`'s summary.
#[test]
fn explore_sccp_prints_what_a_call_leaves_in_its_name_argument() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc bump {name} {upvar 1 $name v; incr v}; proc p {} {set n 1; bump n; return $n}",
        "--show",
        "sccp",
        "--text",
        "--no-colour",
    ]);
    let p = text.split("function ::p").nth(1).expect("::p's section");
    assert!(p.contains("n#2 = const(2)"), "{text}");
}

/// Through the shipped binary, `tcl explore --show interproc` prints, among
/// a caller's globals, the global it writes through
/// a qualified or aliased `Name` argument — `bump ::g`, `upvar #0 g x; bump
/// x`, `global g; bump g` — and says a caller whose argument names a place
/// the summary cannot name has none.
#[test]
fn explore_interproc_prints_the_global_a_name_argument_writes() {
    let text = run_tcl(&[
        "explore",
        "--source",
        "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\nset g 1\n\
         proc c {} {bump ::g; return $::g}\nproc d {} {upvar #0 g x; bump x}\n\
         proc e {} {global g; bump g}\n\
         proc f {c} {if {$c} {upvar #0 g x} else {upvar #0 k x}; bump x}\nputs [c]\n",
        "--show",
        "interproc",
        "--text",
        "--no-colour",
    ]);
    let transfer = |caller: &str| {
        text.split(&format!("{caller} arity"))
            .nth(1)
            .and_then(|section| section.lines().find(|line| line.contains("transfer:")))
            .unwrap_or_default()
            .to_owned()
    };
    for caller in ["::c", "::d", "::e"] {
        assert!(
            transfer(caller)
                .ends_with("transfer: globals: ::g binds a scalar · completes: ok or error"),
            "{caller}: {text}"
        );
    }
    assert!(
        transfer("::f").ends_with("transfer: none — a call is a barrier"),
        "{text}"
    );
}

/// `tcl diag` already reports an operator the release lacks (W003), and an
/// unreachable-branch claim (I230) never rests on a condition the release
/// cannot evaluate: `$x ni {1 2}` raises under tclsh 8.4.
#[test]
fn diag_reports_an_operator_the_release_lacks_and_decides_nothing_with_it() {
    let source = "set x 3\nputs [expr {2**3}]\nif {$x ni {1 2}} { puts no }\n";
    let tcl84 = diagnostics_at(source, "tcl8.4", &[]);
    assert!(tcl84.contains(&(2, 14, "W003".to_owned())), "{tcl84:?}");
    assert!(
        tcl84
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "W003"),
        "{tcl84:?}"
    );
    assert!(
        !tcl84.iter().any(|(_, _, code)| code == "I230"),
        "{tcl84:?}"
    );
    let tcl85 = diagnostics_at(source, "tcl8.5", &[]);
    assert!(
        !tcl85.iter().any(|(_, _, code)| code == "W003"),
        "{tcl85:?}"
    );
    assert!(
        tcl85
            .iter()
            .any(|(line, _, code)| *line == 3 && code == "I230"),
        "{tcl85:?}"
    );
}

/// `tcl diag` over several inputs reads them as one program, so a parameter
/// takes the value every call in them passes, but only in a procedure code in
/// them can enter. A library whose procedures only each other, or nothing, in
/// it call is entered from the script that loads it (#2522): the recursion
/// `up`/`relay`, the cycle `a`/`b`/`c` and an `a` called only by a `b` nothing
/// calls fold no condition beside a file that never calls in, though every
/// call they hold passes `0`. A loader that passes `1` takes each condition
/// under tclsh 8.4 to 9.1. Beside a file that calls `b`, `a` is entered, and
/// its condition folds (I230).
#[test]
fn diag_seeds_no_procedure_only_its_own_library_calls() {
    let libraries = [
        (
            "proc up {n} {if {$n} {return nonzero}; relay 0}\nproc relay {n} {up 0}\n",
            "puts [up 1]\n",
            "nonzero\n",
        ),
        (
            "proc a {n} {b 0}\nproc b {n} {c 0}\nproc c {n} {if {$n} {return c-nonzero}; a 0}\n",
            "puts [c 1]\n",
            "c-nonzero\n",
        ),
        (
            "proc a {x} {if {$x} {return yes}; return no}\nproc b {} {a 0}\n",
            "puts [a 1]\n",
            "yes\n",
        ),
    ];
    let diag_beside = |name: &str, library: &str, other: &str| {
        let workspace = scratch_workspace(name, None);
        std::fs::write(workspace.join("lib.tcl"), library).expect("the library");
        std::fs::write(workspace.join("other.tcl"), other).expect("the other input");
        let output = tcl()
            .current_dir(&workspace)
            .args(["diag", "lib.tcl", "other.tcl"])
            .output()
            .expect("failed to spawn tcl binary");
        String::from_utf8(output.stdout).expect("utf-8 stdout")
    };
    let folded: Vec<String> = libraries
        .iter()
        .enumerate()
        .map(|(index, (library, ..))| {
            (
                library,
                diag_beside(&format!("library-{index}"), library, "puts other\n"),
            )
        })
        .filter(|(_, report)| report.contains("I230"))
        .map(|(library, report)| format!("{library}{report}"))
        .collect();
    assert!(folded.is_empty(), "{}", folded.join("\n"));
    for (library, loader, printed) in libraries {
        for (series, tclsh) in tclshs_from("8.4") {
            assert_eq!(
                run_tclsh(&tclsh, &format!("{library}{loader}")),
                Some((true, printed.to_owned())),
                "tclsh{series}: {library}{loader}"
            );
        }
    }
    let entered = diag_beside("library-entered", libraries[2].0, "puts [b]\n");
    assert!(entered.contains("I230"), "{entered}");
}

/// The shapes #2845, #2871 and #2885 fixed that had no test of their own.
/// Pinned tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree on each, with
/// `foo` defined outside the file as `proc foo {} { set ::g 7 }`:
///
/// - a `global` array and a helper that `uplevel 1 {set a(j) 1}`s both print
///   `1` (#2845);
/// - the loop that sets `g` on one branch before the read, after `foo`,
///   prints `7` then `1`; the same loop in a procedure after `foo` raises
///   `can't read "g": no such variable` at `puts $g` (#2871);
/// - after `ldset`, whose `upvar` target is computed, the `return $msg`,
///   `puts $msg` and `set r $msg; return $r` forms all run (a2, a5, a6 of
///   #2885). The a3 shape hands `ldset` only `opts`, so the return raises
///   `can't read "msg"` and draws W210 at the read (#2960).
#[test]
fn w210_shapes_the_five_fixes_left_untested() {
    let w210 = |source: &str, dialect: &str| -> Vec<(u64, u64)> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect()
    };
    let ldset = "proc ldset {varList to default} {\n    foreach var $varList {\n        \
                 upvar $var variable\n        set variable $default\n    }\n}\n";
    let info_error = |names: &str, tail: &str| {
        format!(
            "{ldset}proc infoErrorProc {{body}} {{\n    ldset {{{names}}} -to {{}}\n    \
             if {{[llength $opts]}} {{\n        append msg \"some text\"\n    }}\n    \
             {tail}\n}}\nputs [infoErrorProc \"a\\nb\"]\nputs [infoErrorProc {{}}]\n"
        )
    };
    let cases: Vec<(String, &[(u64, u64)])> = vec![
        (
            "set a(j) 1\nproc p {} {\n    global a\n    set a(k) 1\n    puts $a(j)\n}\np\n".into(),
            &[],
        ),
        (
            "proc h {} { uplevel 1 {set a(j) 1} }\nproc p {} {\n    set a(k) 1\n    h\n    \
             puts $a(j)\n}\np\n"
                .into(),
            &[],
        ),
        (
            "foo\nforeach i {1 2} {\n    if {$i == 2} { set g 1 }\n    puts $g\n}\n".into(),
            &[],
        ),
        (
            "proc p {} {\n    foo\n    while {1} {\n        puts $g\n        \
             if {$g == 1} break\n        set g 1\n    }\n}\np\n"
                .into(),
            &[(4, 14)],
        ),
        (info_error("opts msg", "return $msg"), &[]),
        (info_error("opts msg", "puts $msg"), &[]),
        (info_error("opts msg", "set r $msg; return $r"), &[]),
        (info_error("opts", "return $msg"), &[(12, 12)]),
    ];
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in &cases {
            assert_eq!(w210(source, dialect), *expected, "{dialect}: {source}");
        }
    }
}

#[test]
fn w210_caught_helper_writes_are_not_proven_missing_3084() {
    let helpers = "proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}\n\
proc one {n x} {upvar 1 $n v; set v $x}\n\
proc bad {n x} {error no; upvar 1 $n v; set v $x}\n";
    let q = |body: &str| format!("{helpers}proc q {{}} {{\n{body}\n}}\nq\n");
    let silent = [
        q("catch {h {a b} 1}\nputs $a$b"),
        q("catch {h {a b} 1} m\nputs $a"),
        q("catch {puts x; h {a b} 1}\nputs $a"),
        q("catch {catch {h {a b} 1}}\nputs $a"),
        q("catch {set r [one a 1]}\nputs $a"),
        q("foreach i {1 2} {catch {h {a b} $i}}\nputs $a"),
        format!("{helpers}catch {{h {{a b}} 1}}\nputs $a\n"),
    ];
    let warns = [
        (q("catch {h {a b} 1}\nputs $c"), (6, 6)),
        (q("puts $a\ncatch {h {a b} 1}"), (5, 6)),
        (q("catch {error x; h {a b} 1}\nputs $a"), (6, 6)),
        (q("catch {return; h {a b} 1}\nputs $a"), (6, 6)),
        (q("catch {h {a b} 1; unset a}\nputs $a"), (6, 6)),
        (q("catch {bad a 1}\nputs $a"), (6, 6)),
        (q("catch {puts x; set a 1}\nputs $a"), (6, 6)),
        (
            format!("{helpers}catch {{h {{a b}} 1; unset a}}\nputs $a\n"),
            (5, 6),
        ),
    ];
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|(source, at)| (source, vec![at])))
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_a_helper_write_in_a_try_body_is_not_proven_missing_3084() {
    let helper = "proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}\n";
    let q = |body: &str| format!("{helper}proc q {{}} {{\n{body}\n}}\nq\n");
    check_w210_on(
        &["8.6", "9.0", "9.1"],
        &[
            (q("try {h {a b} 1} finally {}\nputs $a"), vec![]),
            (q("try {h {a b} 1} on error {} {}\nputs $a"), vec![]),
            (q("try {h {a b} 1} on error {} {}\nputs $c"), vec![(4, 6)]),
            // A handler runs only when the body leaves with its code.
            (q("try {} on error {} {h {a b} 1}\nputs $a"), vec![(4, 6)]),
            (
                q("catch {try {} on error {} {h {a b} 1}}\nputs $a"),
                vec![(4, 6)],
            ),
            (
                q("try {h {a b} 1} on error {} {} on ok {} {unset a}\nputs $a"),
                vec![(4, 6)],
            ),
            (q("try {error x} on error {} {h {a b} 1}\nputs $a"), vec![]),
            (
                q("catch {try {puts x} on ok {} {h {a b} 1}}\nputs $a"),
                vec![],
            ),
            (
                q("try {error x} on ok {} - on error {} {h {a b} 1}\nputs $a"),
                vec![],
            ),
            (
                q("try {} on error {} {} finally {h {a b} 1}\nputs $a"),
                vec![],
            ),
            (
                q("catch {try {error x} on error {} {h {a b} 1}}\nputs $a"),
                vec![],
            ),
            (
                q("catch {try {error x} on return {} {h {a b} 1}}\nputs $a"),
                vec![(4, 6)],
            ),
            (
                q("catch {try {error x} trap X {} {h {a b} 1}}\nputs $a"),
                vec![(4, 6)],
            ),
            (
                q("catch {try {return} on error {} {h {a b} 1}}\nputs $a"),
                vec![(4, 6)],
            ),
            (
                q("catch {try {error x} on return {} {} on error {} {h {a b} 1}}\nputs $a"),
                vec![],
            ),
            (
                q("catch {try {error x} on return {} {}; h {a b} 1}\nputs $a"),
                vec![(4, 6)],
            ),
            (
                q("catch {try {error x} on return {} {} finally {h {a b} 1}}\nputs $a"),
                vec![],
            ),
        ],
    );
}

#[test]
fn w210_a_caught_helper_that_writes_nothing_still_warns_3084() {
    let sets = "proc h n {upvar 1 $n v; set v 1}\n";
    let mut cases = Vec::new();
    for (procs, caught) in [
        ("proc h n {upvar 1 $n v; puts $v}\n", "h a"),
        ("proc h n {upvar 1 $n v; unset -nocomplain v}\n", "h a"),
        ("proc h n {upvar 1 $n v; error no; set v 1}\n", "h a"),
        ("proc h n {upvar 1 $n v; return; set v 1}\n", "h a"),
        (
            "proc h n {set m [string length $n]; upvar 1 $n v; error $m; set v 1}\n",
            "h a",
        ),
        (
            "proc h n {return -code error x; upvar 1 $n v; set v 1}\n",
            "h a",
        ),
        (sets, "h a; catch {unset a}"),
        (sets, "h a; if {[clock seconds]} {unset a}"),
        (sets, "if {[clock seconds]} {h a}"),
        (sets, "switch [clock seconds] 1 {h a}"),
        (sets, "for {set i 0} {$i < 1} {unset a; incr i} {h a}"),
        (sets, "for {} {1} {h a} {break}"),
        (sets, "while {1} {return}; h a"),
        (sets, "foreach i {1 2} {return}; h a"),
        (sets, "for {set i 0} {$i < 1} {incr i} {return}; h a"),
    ] {
        let line = u64::try_from(procs.lines().count()).unwrap() + 2;
        cases.push((
            format!("{procs}catch {{{caught}}}\nputs $a\n"),
            vec![(line, 6)],
        ));
        cases.push((
            format!("{procs}proc q {{}} {{catch {{{caught}}}\nputs $a}}\nq\n"),
            vec![(line, 6)],
        ));
    }
    let undone = format!("{sets}proc u n {{upvar 1 $n v; unset v}}\n");
    cases.push((
        format!("{undone}catch {{h a; u a}}\nputs $a\n"),
        vec![(4, 6)],
    ));
    cases.push((
        format!("{sets}catch {{if {{[clock seconds]}} {{h a}} else {{h a}}}}\nputs $a\n"),
        vec![],
    ));
    cases.push((
        format!("{sets}catch {{foreach x [list 1] {{h a}}}}\nputs $a\n"),
        vec![],
    ));
    for caught in [
        "foreach i {1 2} {if {$i} {continue} else {continue}}; h a",
        "for {set i 0} {$i < 1} {h a; incr i} {continue}",
        "foreach i [list] {return}; h a",
        "while {1} {if {[clock seconds]} {break}; return}; h a",
        "catch {if {[clock seconds]} {error a} else {error b}}; h a",
    ] {
        cases.push((format!("{sets}catch {{{caught}}}\nputs $a\n"), vec![]));
    }
    let fails = "proc h n {upvar 1 $n v; set v 1; error no}\n";
    cases.push((format!("{fails}catch {{h a}}\nputs $a\n"), vec![]));
    cases.push((
        format!("{sets}catch {{unset -nocomplain a; h a}}\nputs $a\n"),
        vec![],
    ));
    check_w210(&cases);
}

#[test]
fn w210_a_constraint_about_something_else_still_warns_3144() {
    let guarded = |setup: &str, constraint: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints {{{constraint}}} -body {{\nputs ${body}}}\n"
        )
    };
    let c = |value: &str| format!("::tcltest::testConstraint c [{value}]");
    let warns = [
        guarded(
            &format!(
                "array set x {{k 1}}; {}; array unset x",
                c("info exists x(k)")
            ),
            "c",
            "x(k)",
        ),
        guarded(&c("string equal x x"), "c", "x"),
        guarded(&c("expr {![catch {package require http}]}"), "c", "http"),
        guarded(&c("info exists x"), "c || unix", "x"),
        guarded(
            &format!("set x 1; {}; unset x", c("info exists x")),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "proc have p {{set x $p; string length $x}}; {}",
                c("have foo")
            ),
            "c",
            "x",
        ),
        guarded(
            "::tcltest::testConstraint x [expr {[llength {a}]}]",
            "x",
            "x",
        ),
    ];
    let silent = [
        guarded(&c("info exists x"), "c && unix", "x"),
        guarded(&c("llength [info vars x]"), "c", "x"),
        guarded(
            "foreach v {x y} {::tcltest::testConstraint has$v [info exists $v]}",
            "hasx",
            "x",
        ),
        format!(
            "package require tcltest\n{}\nset g c\n::tcltest::test t d -constraints $g -body {{puts $x}}\n",
            c("info exists x")
        ),
        guarded(
            "::tcltest::testConstraint c \\\n    [info exists x]",
            "c",
            "x",
        ),
        guarded(
            &format!("proc have {{}} {{global x; info exists x}}; {}", c("have")),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "namespace eval n {{proc have {{}} {{info exists ::x}}}}; {}",
                c("n::have")
            ),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "if {{[info exists x]}} {{set h 1}} else {{set h 0}}; {}",
                c("expr {$h}")
            ),
            "c",
            "x",
        ),
    ];
    let line = |source: &String| u64::try_from(source.lines().count()).unwrap();
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|source| {
            let at = (line(&source), 6);
            (source, vec![at])
        }))
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_qualified_names_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs {body}}}\n"
        )
    };
    let other = [
        format!("namespace eval ::n {{variable x 1}}; {c} [info exists ::n::x]"),
        format!("namespace eval ::n {{variable x 1; {c} [info exists x]}}"),
        format!(
            "namespace eval ::n {{variable x 1; proc have {{}} {{variable x; info exists x}}}}; {c} [::n::have]"
        ),
    ];
    let same = [
        format!("{c} [info exists ::x]"),
        format!("namespace eval ::n {{{c} [info exists x]}}"),
        format!("proc ::have {{}} {{global x; info exists x}}; {c} [have]"),
    ];
    let warns = other
        .iter()
        .map(|setup| (source(setup, "$x"), vec![(4, 6)]));
    let silent = same.iter().map(|setup| (source(setup, "$x"), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_only_what_writes_their_value_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs {body}}}\n"
        )
    };
    let warns = [
        (format!("set a(k) 1; {c} [info exists a(k)]"), "$a(j)"),
        (
            format!("set h(j) [info exists x]; set h(k) 1; {c} $h(k)"),
            "$x",
        ),
        (
            format!("set y 1; list y [info exists x]; {c} [info exists y]"),
            "$x",
        ),
        (
            format!("set stdout 1; puts stdout [info exists x]; {c} $stdout"),
            "$x",
        ),
    ];
    let silent = [
        (format!("{c} [info exists a(j)]"), "$a(j)"),
        (format!("{c} [array exists a]"), "$a(j)"),
        (format!("set k j; {c} [info exists a($k)]"), "$a(j)"),
        (
            format!("set k j; set h($k) [info exists x]; {c} $h(j)"),
            "$x",
        ),
        (
            format!("array set h [list k [info exists x]]; {c} $h(k)"),
            "$x",
        ),
        (format!("regexp {{.}} [info exists x] h; {c} $h"), "$x"),
        (
            format!("proc put {{v n}} {{upvar 1 $n o; set o $v}}; put [info exists x] h; {c} $h"),
            "$x",
        ),
    ];
    let warns = warns
        .iter()
        .map(|(setup, body)| (source(setup, body), vec![(4, 6)]));
    let silent = silent
        .iter()
        .map(|(setup, body)| (source(setup, body), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_the_calls_and_writes_that_reach_them_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &String| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
        )
    };
    let have = "proc have {} {global x; info exists x}";
    let same = "proc same {a b} {string equal $a $b}";
    let warns = [
        format!("{have}; namespace eval n {{proc have {{}} {{return 1}}}}; {c} [n::have]"),
        format!("{c} [string equal {{$x}} {{$x}}]"),
        format!("{same}; {c} [same x x]"),
        format!("{same}; {c} [same {{$x}} {{$x}}]"),
        format!("{same}; set y 1; same y [info exists x]; {c} $y"),
        format!("set y 1; {c} $y; set y [info exists x]"),
        format!("set y [info exists x]; set y 1; {c} $y"),
    ];
    let silent = [
        format!("{have}; namespace eval n {{proc go {{}} {{have}}}}; {c} [n::go]"),
        format!(
            "namespace eval n {{namespace export have; {have}}}; namespace import n::have; {c} [have]"
        ),
        format!(
            "proc a n {{upvar 1 $n v; b v}}; proc b n {{upvar 1 $n w; info exists w}}; {c} [a x]"
        ),
        format!("proc run s {{uplevel 1 $s}}; run {{set y [info exists x]}}; {c} $y"),
        format!("set y 0; if {{[info exists x]}} {{set y 1}}; {c} $y"),
        format!("set y [info exists x]; if {{0}} {{set y 1}}; {c} $y"),
        format!("set y [info exists x]; incr y 0; {c} $y"),
        format!("set y [info exists x]; {c} $y; set y 0"),
        format!("{c} [subst {{[info exists x]}}]"),
    ];
    let warns = warns.iter().map(|setup| (source(setup), vec![(4, 6)]));
    let silent = silent.iter().map(|setup| (source(setup), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_only_what_runs_and_which_variable_it_writes_3144() {
    let c = "::tcltest::testConstraint c";
    let x = "[info exists x]";
    let source = |setup: &String| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
        )
    };
    let warns = [
        format!("set y 1; namespace eval n {{variable y 1; set y {x}}}; {c} $y"),
        format!("set y 1; namespace eval n {{variable y}}; namespace eval n {{set y {x}}}; {c} $y"),
        format!(
            "namespace eval n {{}}; set y 1; set n::y 2; namespace eval n {{set y {x}}}; {c} $y"
        ),
        format!("{c} 1; if {{0}} {{{c} {x}}}"),
        format!("{c} 1; if {{1}} {{}} elseif {{[info exists q]}} {{{c} {x}}} else {{{c} {x}}}"),
        format!("{c} 1; while {{0}} {{{c} {x}}}"),
        format!("{c} 1; for {{set i 0}} {{0}} {{incr i}} {{{c} {x}}}"),
        format!("set y 1; if {{0}} {{set y {x}}}; {c} $y"),
    ];
    let silent = [
        format!("set y 0; namespace eval n {{set y {x}; variable y 1}}; {c} $y"),
        format!("set y 0; namespace eval n {{variable y 1; unset y; set y {x}}}; {c} $y"),
        format!(
            "set y 0; namespace eval n {{if {{[info exists q]}} {{variable y}}; set y {x}}}; {c} $y"
        ),
        format!("set y {x}; namespace eval n {{{c} $y; variable y 1}}"),
        format!("namespace eval n {{variable y 1; set y {x}}}; {c} $n::y"),
        // Reachable only where `x` is set, which is what the test is about.
        format!("set y 0; if {{{x}}} {{set y 1}}; {c} $y"),
        format!("set has {x}; set y 0; if {{$has}} {{set y 1}}; {c} $y"),
        format!("{c} 0; if {{0}} {{}} elseif {{1}} {{{c} {x}}}"),
        format!("{c} 0; for {{set i 0}} {{$i < 1}} {{incr i}} {{{c} {x}}}"),
        format!("proc p {{}} {{uplevel #0 {{{c} {x}}}}}; {c} 0; p"),
        format!("proc p {{}} {{uplevel #0 {{set y {x}}}}}; p; {c} $y"),
        format!("{c} [apply {{{{}} {{info exists ::x}}}}]"),
    ];
    let warns = warns.iter().map(|setup| (source(setup), vec![(4, 6)]));
    let silent = silent.iter().map(|setup| (source(setup), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

/// `test` guarded by constraint `c`, after `setup`, with `TC` spelling the
/// registering command: a line with a W210 at its body's `$x`, or none.
fn guarded_after(setup: &str, warns: bool) -> (String, Vec<(u64, u64)>) {
    let setup = setup.replace("TC ", "::tcltest::testConstraint ");
    let source = format!(
        "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
    );
    (source, if warns { vec![(4, 6)] } else { vec![] })
}

/// A guard is about a procedure's own variable only if made in its frame.
#[test]
fn w210_guards_keep_procedure_frames_apart_3144() {
    let within = |setup: &str, constraints: &str, warns: bool| {
        let setup = setup.replace("TC ", "::tcltest::testConstraint ");
        let source = format!(
            "package require tcltest\n{setup}\n\
             ::tcltest::test t d -constraints {constraints} -body {{\nputs $x}}\n}}\np\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        within("set x 1; proc p {} {", "{[info exists x]}", true),
        within("proc p {} {", "{[info exists x]}", false),
        within("set x 1; TC c [info exists x]; proc p {} {", "c", true),
        within("proc p {} {TC c [info exists x]", "c", false),
        within("proc p {} {set y [info exists x]; TC c $y", "c", false),
        within("proc p {} {set y 1; TC c $y", "c", true),
        within("proc p {} {TC c [info exists ::x]", "c", true),
        within(
            "proc p {} {set y [info exists x]; set y 1; TC c $y",
            "c",
            true,
        ),
        within(
            "proc p {} {set y 1; TC c $y; set y [info exists x]",
            "c",
            true,
        ),
        within("proc p {} {TC c [info exists x]; TC c 1", "c", true),
        within(
            "proc p {} {set y 0; foreach i {1 2} {TC c $y; set y [info exists x]}",
            "c",
            false,
        ),
    ]);
}

/// A procedure may give a constraint's variable its value.
#[test]
fn w210_guards_follow_globals_set_by_procedures_3144() {
    let sets = "proc r args {set ::y [info exists ::x]}";
    let cases = [
        (format!("{sets}; set ::y 0; r; TC c $y"), false),
        (
            "proc r {} {global y; set y [info exists ::x]}; set y 0; r; TC c $y".to_owned(),
            false,
        ),
        (
            format!("{sets}; proc q {{}} {{r}}; set ::y 0; q; TC c $y"),
            false,
        ),
        (
            format!("{sets}; trace add variable z write r; set ::y 1; set z 1; TC c $y"),
            false,
        ),
        // Never called, called too early or too late, or its own variable.
        (format!("{sets}; set ::y 1; TC c $y"), true),
        (format!("{sets}; r; set ::y 1; TC c $y"), true),
        (format!("{sets}; set ::y 1; TC c $y; r"), true),
        (
            "proc r {} {set y [info exists ::x]}; set y 1; r; TC c $y".to_owned(),
            true,
        ),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_constraint_expressions_are_read_by_their_structure_3144() {
    let source = |constraints: &str, warns: bool| {
        let source = format!(
            "package require tcltest\n::tcltest::testConstraint c [info exists x]; \
             ::tcltest::testConstraint t 1\n\
             ::tcltest::test t d -constraints {{{constraints}}} -body {{\nputs $x}}\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        // An operator or a parenthesis in a string is only text.
        source(r#""(" eq "(" || [info exists x]"#, true),
        source(r#""&&" eq "&&" || [info exists x]"#, true),
        source(r#""(" eq "(" && [info exists x]"#, false),
        source("c || t", true),
        source("!(c && !t) || t", true),
        source("!(!c || !t)", false),
        source("0 || [info exists x]", false),
        // Without `$` or `[`, every word names a constraint, a number too.
        source("c == 1", true),
        source("c != 1", false),
        source("c & t", false),
        source("c ? t : 0", false),
        source("1 ? 1 : [info exists x]", true),
        source("0 ? 1 : [info exists x]", false),
    ]);
}

#[test]
fn w210_guards_read_names_as_tcl_does_3144() {
    let key = |setup: &str, name: &str, warns: bool| {
        let source = format!(
            "package require tcltest\n{setup}; ::tcltest::testConstraint c [info exists {name}]\n\
             ::tcltest::test t d -constraints c -body {{\nputs $a(j)}}\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        // Braces make the key `$k` itself.
        key("set {a($k)} 1", "{a($k)}", true),
        key("set k j", "a($k)", false),
        key("set k j", "{a(j)}", false),
        guarded_after("TC \\x63 [info exists x]", false),
        guarded_after("TC c 1; TC c\\  [info exists x]", true),
        guarded_after("set h(k) 1; set {h($k)} [info exists x]; TC c $h(k)", true),
        guarded_after(
            "set {h($k)} 1; set h(k) [info exists x]; TC c ${h($k)}",
            true,
        ),
        // An escaped `$` substitutes nothing.
        guarded_after("TC c 1; TC \\$other [info exists x]", true),
        guarded_after("set o c; TC c 1; TC $o [info exists x]", false),
        guarded_after(
            "set h(\\$k) 1; set h(k) [info exists x]; TC c $h(\\$k)",
            true,
        ),
        guarded_after("set h(\\$k) [info exists x]; TC c $h(\\$k)", false),
        guarded_after("set n {$q}; TC c 1; TC $n [info exists x]", true),
        guarded_after("set {h($k)} [info exists x]; TC c ${h($k)}", false),
        guarded_after(
            "set k k; set h(z) 1; set h($k) [info exists x]; TC c $h(k)",
            false,
        ),
        guarded_after("set {$q} [info exists x]; TC c [set {$q}]", false),
        guarded_after(
            "proc have {} {global \\x78; info exists x}; TC c [have]",
            false,
        ),
    ]);
}

#[test]
fn w210_a_constraint_on_a_global_says_nothing_of_a_local_3144() {
    let source = |setup: &str, open: &str, close: &str| {
        format!(
            "package require tcltest\n{setup}; ::tcltest::testConstraint c [info exists x]\n\
             {open}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n{close}\n"
        )
    };
    check_w210(&[
        (source("set x 1", "proc p {} {", "}; p"), vec![(5, 6)]),
        (
            source("set x 1", "namespace eval n {proc p {} {", "}}; n::p"),
            vec![(5, 6)],
        ),
        (source("", "proc p {} {global x", "}; p"), vec![]),
        (source("", "proc p {} {upvar #0 x x", "}; p"), vec![]),
        (source("", "proc p {} {variable x", "}; p"), vec![]),
        (source("", "proc p {} {uplevel 1 {", "}}; p"), vec![]),
    ]);
    check_w210_on(
        &["8.6", "9.0", "9.1"],
        &[(
            source(
                "set x 1",
                "oo::class create K {method m {} {",
                "}}; [K new] m",
            ),
            vec![(5, 6)],
        )],
    );
}

/// A `test` in a script that stands elsewhere than the call that runs it is
/// read from the script's own text.
#[test]
fn w210_a_test_in_a_carried_script_is_replayed() {
    let test = |body: &str| format!("::tcltest::test t d -body {{{body}}}");
    let passed =
        |body: &str| format!("proc h b {{uplevel 1 $b}}\nproc p {{}} {{h {{\n{body}\n}}}}\np\n");
    let held = |body: &str| format!("proc p {{}} {{set c {{\n{body}\n}}; eval $c}}\np\n");
    for body in [
        "set x 1; puts $x",
        "set x 1; switch -- $x {1 {puts $x} default {puts a}}",
        "puts [list [set x 1] $x]",
    ] {
        for source in [passed(&test(body)), held(&test(body))] {
            let found = w210_positions(&format!("package require tcltest\n{source}"), "tcl8.6");
            assert!(found.is_empty(), "{source}");
        }
    }
    let source = format!("package require tcltest\n{}", passed(&test("puts $x")));
    assert_eq!(w210_positions(&source, "tcl8.6"), [(4, 33)]);
}

#[test]
fn w210_a_registration_no_call_reaches_is_not_in_force_3144() {
    let never = "proc never {} {TC c [info exists ::x]}";
    let cases = [
        (format!("{never}; TC c 1"), true),
        (format!("TC c 1; {never}"), true),
        (format!("namespace eval n {{{never}}}; TC c 1"), true),
        (format!("{never}; TC c 1; never"), false),
        (format!("{never}; proc q {{}} {{never}}; TC c 1; q"), false),
        (format!("{never}; set cmd never; TC c 1; $cmd"), false),
        (format!("{never}; never"), false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_a_guard_calls_the_definition_in_force_3144() {
    let (asks, constant) = ("proc have {} {info exists ::x}", "proc have {} {return 1}");
    let top = "proc top {} {have}";
    let cases = [
        (format!("{top}; {asks}; {constant}; TC c [top]"), true),
        (format!("{top}; {constant}; {asks}; TC c [top]"), false),
        (
            format!("namespace eval n {{{asks}; {constant}; TC c [have]}}"),
            true,
        ),
        (
            format!("{top}; {asks}; if {{[info exists q]}} {{{constant}}}; TC c [top]"),
            false,
        ),
        (format!("{top}; {asks}; TC c [top]; {constant}"), false),
        (format!("{top}; {constant}; TC c [top]; {asks}"), true),
        (
            format!("{top}; {constant}; catch {{{asks}; TC c [top]}}"),
            false,
        ),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_only_what_a_removal_names_is_removed_3144() {
    let cases = [
        ("TC c [info exists x]; array unset a x", false),
        ("TC c [info exists x]; array unset x a", false),
        ("TC c [info exists x]; array unset x", false),
        ("TC c [info exists x]; set d {x 1}; dict unset d x", false),
        ("set x 1; TC c [info exists x]; unset -nocomplain x", true),
        ("set z 1; set x 1; TC c [info exists x]; unset z x", true),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

#[test]
fn w210_a_bracketed_script_runs_with_its_command_3144() {
    let cases = [
        ("set x 1; TC c [info exists x]; set i [unset x]", true),
        ("TC c [info exists x]; set i [TC c 1]", true),
        ("set y [info exists ::x]; set i [set y 1]; TC c $y", true),
        (
            "TC c [info exists ::x]; ::tcltest::test a d -body {} -result [TC c 1]",
            true,
        ),
        (
            "set y [info exists ::x]; ::tcltest::test a d -body {} -result [set y 1]; TC c $y",
            true,
        ),
        ("TC c [info exists x]; subst {[TC c 1]}", true),
        ("TC c [info exists x]; subst -nocommands {[TC c 1]}", false),
        ("TC c [info exists x]; expr {1 + [TC c 1]}", true),
        ("TC c [info exists x]; if {[TC c 1]} {}", true),
        ("TC c [info exists x]; expr {0 && [TC c 1]}", false),
        (
            "TC c [info exists x]; expr {(0 && [TC c 1]) || [TC c 1]}",
            true,
        ),
        (
            "TC c 1; if {1} {} elseif {[TC c [info exists ::x]]} {}",
            true,
        ),
        ("TC c 1; expr {1 ? 5 : [TC c [info exists ::x]]}", true),
        ("TC c 1; foreach i {} {TC c [info exists x]}", true),
        ("TC c 1; foreach i {} j 1 {TC c [info exists x]}", false),
        // Whether the bracket runs rests on the rest of the expression.
        ("TC c 1; expr {[info exists ::x] || [TC c 0]}", false),
        // Braces and quotes around a command's name are not part of it.
        (
            "TC c [info exists x]; {::tcltest::testConstraint} c 1",
            true,
        ),
        ("set y [info exists x]; \"set\" y 1; TC c $y", true),
        ("{::tcltest::testConstraint} c [info exists x]", false),
        ("TC c [expr {1 || [info exists x]}]", true),
        ("TC c [expr {0 || [info exists x]}]", false),
        (
            "set y [info exists x]; TC c [expr {(0 && $y) || $y}]",
            false,
        ),
        (
            "proc p {} {if {1 || [info exists ::x]} {return 1}}; TC c [p]",
            true,
        ),
        (
            "set i [info exists x]; array set a {0 0 1 1}; TC c $a($i)",
            false,
        ),
        (
            "set i 1; set j [info exists x]; array set a {0 0 1 1}; TC c $a($i)",
            true,
        ),
        (
            "TC c [info exists x]; if {[info exists q]} {} elseif {[TC c 1]} {}",
            false,
        ),
        ("TC c [info exists x]; set i {[unset x]}", false),
        (
            "TC c [info exists x]; expr {[info exists q] ? [unset x] : 1}",
            false,
        ),
        (
            "TC c [info exists x]; if {[info exists q]} {set i [unset x]}",
            false,
        ),
        ("TC c [lindex [list [set y [info exists x]] $y] 1]", false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

/// Unbraced words run first, and constant quoted ones are read as braced ones.
#[test]
fn w210_guards_follow_the_order_words_run_in_3144() {
    let cases = [
        ("if {[TC c 1]} {} elseif [TC c [info exists ::x]] {}", true),
        ("if {[TC c [info exists ::x]]} {} elseif [TC c 1] {}", false),
        (
            "if {[set y 1]} {} elseif [set y [info exists ::x]] {}; TC c $y",
            true,
        ),
        (r#"TC c [info exists ::x]; expr "\[TC c 1\]""#, true),
        // The escaped bracket of a template may run anything (#3506).
        (r#"TC c [info exists ::x]; subst "\[TC c 1\]""#, false),
        (r#"TC c [info exists ::x]; catch "TC c 1""#, true),
        (r#"TC c 0; if 1 "TC c [info exists ::x]""#, false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

/// Nothing after a command that never completes normally runs.
#[test]
fn w210_guards_stop_where_their_script_does_3144() {
    let cases = [
        ("TC c 1; catch {return; TC c [info exists ::x]}", true),
        (
            "TC c 1; catch {set z [error e]; TC c [info exists ::x]}",
            true,
        ),
        (
            "TC c 0; catch {catch {error e}; TC c [info exists ::x]}",
            false,
        ),
        (
            "TC c 0; set o ok; catch {return -code $o; TC c [info exists ::x]}",
            false,
        ),
        ("proc p {} {return 1; info exists ::x}; TC c [p]", true),
        (
            "TC c 1; catch {set z [error e][TC c [info exists ::x]]}",
            true,
        ),
        (
            "TC c 0; catch {set z [TC c [info exists ::x]][error e]}",
            false,
        ),
        ("TC c [info exists ::x]; catch {TC c [error e]}", false),
        ("TC c [catch {set z [error e][info exists ::x]}]", true),
        ("TC c [catch {expr {[error e] + [info exists ::x]}}]", true),
        (
            "TC c 0; set y 0; catch {set z [set y [info exists ::x]][error e]}; TC c $y",
            false,
        ),
        ("TC c 0; subst {[return 1][TC c [info exists ::x]]}", false),
        // Words come before their command, and a name must be certain.
        ("TC [format c [TC c 1]] [info exists ::x]", false),
        ("TC c [info exists ::x]; TC [string map {c d} c] 1", false),
        ("set n c; TC c [info exists ::x]; TC $n 1", true),
        (
            "switch -- a a {set z 1} default {set z 0}; TC c [info exists x]",
            false,
        ),
        // An error ends a template and its command, a `break` the template.
        (
            "TC c 1; catch {subst {[error e][TC c [info exists ::x]]}}",
            true,
        ),
        ("TC c 1; subst {[break][TC c [info exists ::x]]}", true),
        (
            "TC c 0; catch {subst {[break]}; TC c [info exists ::x]}",
            false,
        ),
        ("TC c [catch {subst {[error e][info exists ::x]}}]", true),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

#[test]
fn w210_a_computed_constraint_names_what_reaches_the_test_3144() {
    let source = |before: &str, after: &str| {
        format!(
            "package require tcltest\n\
             ::tcltest::testConstraint c 1; ::tcltest::testConstraint hasx [info exists x]\n\
             {before}\n::tcltest::test t d -constraints $g -body {{\nputs $x}}\n{after}\n"
        )
    };
    check_w210(&[
        (source("set g c", "set g hasx"), vec![(5, 6)]),
        (source("set g hasx; set g c", ""), vec![(5, 6)]),
        (source("set g hasx", "set g c"), vec![]),
        (source("set g {c || hasx}", ""), vec![(5, 6)]),
        (source("set g {c && hasx}", ""), vec![]),
        (source("set g c; lappend g hasx", ""), vec![]),
    ]);
}

#[test]
fn w210_constraints_ignore_words_and_values_they_do_not_rest_on_3144() {
    let warns = [
        // A word of the command around it is not a variable.
        "foreach v {x y} {TC c 1}",
        "switch x {x {TC c 1}}",
        "namespace eval x {TC c 1}",
        "if {[string equal x x]} {TC c 1}",
        "foreach item {TC c [info exists x]} {}; TC c 1",
        // A later value replaces it.
        "namespace eval n {TC c [info exists ::x]; TC c 1}",
        "namespace eval n {variable y; set y [info exists ::x]; set y 1; TC c $y}",
        "namespace eval n {variable y 1; TC c $y; set y [info exists ::x]}",
        "TC c [info exists x]; catch {TC c 1}",
        "set y [info exists x]; lassign {1 2} y z; TC c $y",
        "set msg [info exists x]; TC c [expr {![catch {expr 1} msg]}]",
        "foreach n {x y} {if {[info exists $n]} {puts $n}}; foreach n {1} {TC c $n}",
        "set x 1; TC c [info exists x]; catch {unset x}",
        // A removal after the read changes nothing it read.
        "set y [info exists ::x]; namespace eval n {variable y 1; TC c $y; unset y}",
        // Text `subst` is told to leave alone.
        "TC c [string equal [subst -novariables {$x}] {$x}]",
        "TC c [string equal [subst -nocommands {[info exists x]}] {[info exists x]}]",
        // A branch a constant condition selects runs.
        "TC c [info exists x]; if {1} {TC c 1}",
        "set y [info exists ::x]; if {0} {} else {set y 1}; TC c $y",
        // A braced name is not computed.
        "TC c 1; TC {$other} [info exists x]",
        // Blanks are part of a name.
        "TC c 1; TC { c } [info exists x]",
        "TC c [info exists x]; TC \\x63 1",
        // A computed name is another constraint's.
        "TC c 1; foreach v {x y} {TC has$v [info exists $v]}",
        "TC c 1; foreach v {x y} {TC $v [info exists $v]}",
        // A list is not a script.
        "set y 1; foreach i {{set y [info exists x]}} {puts $i}; TC c $y",
    ];
    check_w210(&warns.map(|setup| guarded_after(setup, true)));
}

#[test]
fn w210_constraints_follow_other_constraints_wrappers_and_held_names_3144() {
    let silent = [
        // Another constraint's value.
        "TC a [info exists x]; TC c [::tcltest::testConstraint a]",
        "TC a [info exists x]; TC c [expr {[::tcltest::testConstraint a] && 1}]",
        "TC c 0; TC a [info exists x]; if {[::tcltest::testConstraint a]} {TC c 1}",
        // A procedure that registers what it is given, or runs later.
        "proc reg {n v} {TC $n $v}; reg c [info exists x]",
        "proc reg {} {TC c [info exists ::x]}; TC c 0; reg",
        // A write or registration in a substitution.
        "set r [catch {set y [info exists x]}]; TC c $y",
        "set r [catch {TC c [info exists x]}]",
        // A variable that holds the name.
        "set v x; TC c [info exists $v]",
        "set names {c x}; foreach n $names {TC $n [info exists x]}",
        "set ok 1; foreach v {x y} {if {![info exists $v]} {set ok 0}}; TC c $ok",
        "proc has n {info exists ::$n}; TC c [has x]",
        "foreach {n v} {c x} {TC $n [info exists $v]}",
        "TC c [subst -novariables {[info exists x]}]",
        // A branch that may not run.
        "TC c [info exists x]; if {0} {TC c 1}",
        "TC c [info exists x]; if {[info exists x]} {} elseif {1} {TC c 1}",
        // An arm named like a command.
        "proc have op {switch -- $op {set {info exists ::x} default {return 0}}}; TC c [have set]",
        "set y 0; switch -- set {set {set y [info exists x]}}; TC c $y",
        // A name with a space in it is one name.
        "set {my y} [info exists x]; TC c ${my y}",
    ];
    check_w210(&silent.map(|setup| guarded_after(setup, false)));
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
fn w210_guarded_test_bodies_wait_on_their_constraint_3144() {
    let c = "::tcltest::testConstraint";
    let t = "::tcltest::test t d";
    let source = |setup: &str, guard: &str| {
        format!("package require tcltest\n{setup}\n{t} {guard} -body {{\nputs $x\n}}\n")
    };
    let silent = [
        source(&format!("{c} hasx [info exists x]"), "-constraints hasx"),
        source(
            &format!("{c} hasx [info exists x]"),
            "-constraints {unix hasx}",
        ),
        source(
            &format!("{c} hasx [expr {{[info exists x] && 1}}]"),
            "-constraints hasx",
        ),
        source(
            &format!("{c} nox [expr {{![info exists x]}}]"),
            "-constraints {!nox}",
        ),
        source(
            &format!("if {{[info exists x]}} {{{c} hasx 1}}"),
            "-constraints hasx",
        ),
        source(
            &format!("set h [info exists x]\n{c} hasx $h\n"),
            "-constraints hasx",
        ),
        source(
            &format!("proc hx {{}} {{info exists ::x}}\n{c} hasx [hx]"),
            "-constraints hasx",
        ),
        source(&format!("{c} never 0"), "-constraints never"),
        source("", "-constraints {[info exists x]}"),
        format!("package require tcltest\n{c} hasx [info exists x]\n{t} hasx {{puts $x}} {{}}\n"),
    ];
    let warns = [
        source("", "-constraints unix"),
        source(&format!("{c} always 1"), "-constraints always"),
        source(
            &format!("{c} nox [expr {{![info exists x]}}]"),
            "-constraints nox",
        ),
        source(&format!("{c} hasx [info exists x]"), "-constraints {!hasx}"),
        source(&format!("{c} hasy [info exists y]"), "-constraints hasy"),
        source(
            &format!("{c} u2 [string equal $tcl_platform(platform) unix]"),
            "-constraints u2",
        ),
    ];
    // The next test runs whatever the constraint found.
    let later = format!(
        "package require tcltest\n{c} hasx [info exists x]\n{t} -constraints hasx -body {{puts $x}}\n{t} -body {{puts $x}}\n"
    );
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|source| (source, vec![(4, 6)])))
        .chain([(later, vec![(4, 33)])])
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_a_test_body_honours_every_existence_guard_3290() {
    let guarded = |body: &str, at: Option<(u64, u64)>| {
        let source = format!(
            "package require tcltest\n::tcltest::test t d -body {{\n\
             if {{$argc}} {{set x 1; set y 1; set a(k) 1}}\n{body}\n}}\n"
        );
        (source, at.into_iter().collect::<Vec<_>>())
    };
    let cases = [
        guarded("if {[info exists a(k)]} {puts $a(k)}", None),
        guarded("if {![info exists a(k)]} {puts no} else {puts $a(k)}", None),
        guarded("if {![info exists a(k)]} return\nputs $a(k)", None),
        guarded("if {[info exists x] && [info exists y]} {puts $x$y}", None),
        guarded(
            "if {![info exists x] || ![info exists y]} return\nputs $x$y",
            None,
        ),
        guarded("if {[info exists x] && $x > 0} {puts $x}", None),
        guarded(
            "unset -nocomplain a\nif {[info exists a(k)]} {puts $a(k)}",
            None,
        ),
        guarded("puts $a(k)", Some((4, 6))),
        guarded("if {![info exists a(k)]} {puts $a(k)}", Some((4, 32))),
        guarded("if {[info exists a(j)]} {puts $a(k)}", Some((4, 31))),
        guarded(
            "if {[info exists x] || [info exists y]} {puts $y}",
            Some((4, 47)),
        ),
        guarded("if {[info exists x]} {puts hi}\nputs $x", Some((5, 6))),
    ];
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
        tests("if {$argc} {set ::x 1} else {set ::x 2}"),
        tests("set x 1; if {$argc} {set ::x 2}"),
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
        tests("set ::x 1; if {$argc} {unset ::x}"),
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

/// The words of a `foreach` header are evaluated once, before the body runs,
/// so what the body does to the list variable does not change the elements.
#[test]
fn a_foreach_body_does_not_change_the_elements_3515() {
    let program = |setup: &str, body: &str| {
        format!(
            "proc mk {{x}} {{return [$x a]}}\nproc q {{n}} {{\n    set l {{}}\n    {setup}\n    foreach p $l {{\n        puts [expr {{$p - 2}}]\n        {body}\n    }}\n}}\nq {{a b c}}\n"
        )
    };
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.1"] {
        let s101 = |setup: &str, body: &str| {
            diagnostics_at(&program(setup, body), dialect, &[])
                .iter()
                .any(|(_, _, code)| code == "S101")
        };
        for body in ["puts done", "mk 1", "lappend l x", "set l abc"] {
            assert!(!s101("lappend l [llength $n]", body), "{dialect}: {body}");
        }
        assert!(s101("lappend l [list $n]", "mk 1"), "{dialect}");
    }
}

/// Elements with a computed key share one array, but no value: one that holds
/// a list and another that holds a string do not shimmer.
#[test]
fn elements_with_a_computed_key_do_not_shimmer() {
    for body in [
        "array unset c\n        for {set i 0} {$i < $n} {incr i} {lappend c($i) [list $i]}\n        \
         for {set i 0} {$i < $n} {incr i} {set c($i) [string trim $c($i)]}",
        "array unset c\n        for {set i 0} {$i < $n} {incr i} {lappend c($i) [list $i]}\n        \
         for {set i 0} {$i < $n} {incr i} {set c($i) [other $c($i)]}",
    ] {
        let source = format!(
            "proc p {{n}} {{\n    foreach pass {{1 2 3}} {{\n        {body}\n    }}\n    \
             return [array get c]\n}}\n"
        );
        let found = diagnostics_at(&source, "tcl8.6", &[]);
        assert!(
            found.iter().all(|(_, _, code)| !code.starts_with("S10")),
            "{source}: {found:?}"
        );
    }
}

/// #3516: `tcl opt` keeps a store that a call to unseen code may read. The store
/// is still reported as unused where the call does not name the variable, and
/// where no path leads from the store to the call.
#[test]
fn an_unused_store_is_reported_beside_an_unseen_call_3516() {
    let unused = [
        "proc p {r} {other $r; if {$r} {set q 1} else {set q 2}; return $r}\n",
        "proc p {r} {if {$r} {other $r; set q 1}; return $r}\n",
        "proc ::m::rf {a b} {return [list $a $b]}\n\
         proc ::m::p {r} {if {$r} {set q [::m::rf $r 1]}; return $r}\n",
        "proc p {a} {set q 1; catch {return x {*}$a}}\n",
        "proc p {a} {if {$a} {set q 1}; catch {return -options $a x}}\n",
        "proc p {r} {if {$r} {set q 1}; other $r}\n",
        "proc p {r} {if {$r} {set q 1} else {set q 2}; other $r; return $r}\n",
        "proc p {r} {foreach i $r {other $i; if {$i} {set q 1}}; return $r}\n",
        "proc p {r} {while {$r} {set q 1; incr r -1}; other $r}\n",
        "proc p {r} {if {$r} {set q [other $r]}; return [other 2]}\n",
        "oo::class create k {method f {h m} {\n\
         if {$m} {if {$h} {tailcall my error 4}; set q 1}\n\
         if {$h} {my varname p}}}\n",
        "oo::class create k {method f {c m l} {\n\
         if {$c} {foreach q $l {tailcall h}; set v [h]}\n\
         my varname $m; return 1}}\n",
        "oo::class create k {method f {c m l} {\n\
         if {$c} {if {$l} {tailcall h}; set v 1}; catch {my foo $m}; return 1}}\n",
        "proc p {r} {if {$r} {set q 1} else {set q 2}; catch {other $r}; return $r}\n",
    ];
    let read = [
        "proc p {r} {if {$r} {set q 1}; other q}\n",
        "proc p {r} {if {$r} {set q 1} else {set q 2}; other $r q; return $r}\n",
        "proc show n {upvar 1 $n v; puts $v}\n\
         proc p {r} {if {$r} {set q 1} else {set q 2}; foreach n q {show $n}}\n",
        "proc p {r} {if {$r} {set q 1} else {set q 2}; catch {eval $r}; return $r}\n",
    ];
    for (sources, reported) in [(&unused[..], true), (&read[..], false)] {
        for source in sources {
            let found = diagnostics_at(source, "tcl8.6", &[]);
            let unused = found.iter().any(|(_, _, code)| code == "W211");
            assert_eq!(unused, reported, "{source}: {found:?}");
        }
    }
}

/// A literal that a command builds on in place is parsed once, so neither
/// the merge nor the loop converts the accumulator back and forth.
#[test]
fn a_literal_accumulator_does_not_shimmer_3155() {
    let codes = |script: &str| {
        let mut codes: Vec<_> = diagnostics_at(script, "tcl8.6", &[])
            .into_iter()
            .map(|(_, _, code)| code)
            .filter(|code| matches!(code.as_str(), "S100" | "S101" | "S102"))
            .collect();
        codes.sort();
        codes
    };
    let looped = |setup: &str, build: &str, read: &str| {
        format!("{setup}\nforeach i {{1 2 3 4 5}} {{\n    if {{$i % 2}} {{{build}}}\n}}\n{read}\n")
    };
    let length = "puts [llength $ys]";
    let mut clean: Vec<String> = [
        "set ys {a b}",
        "set ys {x}",
        "set ys {0}",
        "set ys abc",
        "set ys \"a b\"",
        "set e0 {}; set ys $e0",
        "set e0 {a b}; set ys $e0",
        "if {[llength $argv]} {set ys {}} else {set ys [list x]}",
    ]
    .iter()
    .map(|setup| looped(setup, "lappend ys $i", length))
    .collect();
    for setup in ["set ys {}", "set ys \"\"", "set ys {a b}"] {
        clean.push(looped(setup, "dict set ys $i 1", "puts [dict size $ys]"));
        clean.push(looped(
            setup,
            "dict lappend ys $i 1",
            "puts [dict size $ys]",
        ));
    }
    let first = looped("set ys {}", "lappend ys $i", "");
    clean.push(looped(&first, "lappend ys $i", length));
    clean.push("set ys {a b}; if {[llength $argv]} {lappend ys c}; puts [llength $ys]\n".into());
    clean.push(looped(
        "array set a {x {}}",
        "lappend a(x) $i",
        "puts [llength $a(x)]",
    ));
    let swap = "lappend ys $i}; set t $ys; set ys $zs; set zs $t; if 0 {";
    clean.push(looped("set ys {}; set zs {a b}", swap, length));
    let by_copy = "set t $ys; lappend t $i; set ys $t";
    clean.push(looped("set ys {}", by_copy, length));
    for script in clean {
        assert!(codes(&script).is_empty(), "{:?}\n{script}", codes(&script));
    }
    // The literal is parsed again on every pass, or is not a list.
    for (script, code) in [
        (
            "set ys {}\nforeach i {1 2 3} {\n    lappend ys $i\n    set ys \"$ys,\"\n}\nputs $ys\n",
            "S102",
        ),
        (
            "if {[llength $argv]} {set ys abc} else {set ys [list a b]}\nputs [llength $ys]\n",
            "S100",
        ),
    ] {
        assert!(
            codes(script).iter().any(|c| c == code),
            "{:?}\n{script}",
            codes(script)
        );
    }
}

/// #3373: a command that writes the variable it substitutes reads it first.
/// Each program raises `can't read` exactly where it is reported.
#[test]
fn w210_a_command_reads_a_word_before_it_writes_the_variable_3373() {
    let reported = [
        ("regsub b $n X n", 10),
        ("scan $n %d n", 6),
        ("regexp x $n n", 10),
        ("binary scan $n a n", 13),
        ("append n $n", 10),
        ("lappend n x$n", 12),
        ("incr n $n", 8),
        ("append n(k) $n(k)", 13),
        ("append n $n[set n 1]", 10),
    ];
    let silent = [
        "append n [set n 1]$n",
        "append n [set n 1] $n",
        "append n {$n}",
        "lappend n 1 2",
        "set n 4; regsub 4 $n 5 n",
        "set n 4; append n $n; incr n $n",
        "if {[catch {set n}]} {set n 1}; append n $n",
        "puts [append n x]$n",
    ];
    let mut cases: Vec<(String, Vec<(u64, u64)>)> = reported
        .iter()
        .map(|(body, column)| {
            (
                format!("proc a {{}} {{\n{body}\n}}\na\n"),
                vec![(2, *column)],
            )
        })
        .collect();
    cases.extend(
        silent
            .iter()
            .map(|body| (format!("proc a {{}} {{\n{body}\n}}\na\n"), Vec::new())),
    );
    check_w210(&cases);
    let with_lassign = "proc a {} {\nlassign $n n\n}\na\n";
    check_w210_on(&RELEASES[1..], &[(with_lassign, vec![(2, 9)])]);

    for (series, tclsh) in tclshs_from("8.4") {
        for (source, expected) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            assert_eq!(
                run.success(),
                expected.is_empty(),
                "tclsh{series}: {source}"
            );
        }
    }
}

/// #3466: `subst -nocommands` runs no command of its template, but for one in
/// an array index.
#[test]
fn w210_subst_without_commands_writes_nothing_3466() {
    let cases: Vec<(String, Vec<(u64, u64)>)> = [
        ("subst -nocommands {[set i 7]}", true),
        ("subst -nocommands {{[set i 7]}}", true),
        ("subst -novariables -nocommands {x {[set i 7]}}", true),
        ("subst {[set i 7]}", false),
        ("subst {x {[set i 7]}}", false),
        ("subst -novariables {[set i 7]}", false),
        (
            "array set a {7 1}; subst -nocommands {$a([set i 7])}",
            false,
        ),
    ]
    .into_iter()
    .map(|(call, unset)| {
        let source = format!("proc p {{}} {{\n{call}\nputs $i\n}}\np\n");
        (source, if unset { vec![(3, 6)] } else { Vec::new() })
    })
    .collect();
    check_w210(&cases);
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, expected) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            assert_eq!(
                run.success(),
                expected.is_empty(),
                "tclsh{series}: {source}"
            );
        }
    }
}

/// #3467: a query in a top-level `catch` body is no read.
#[test]
fn w210_a_query_in_a_top_level_catch_is_no_read_3467() {
    check_w210(&[
        ("catch {info exists x} h\nputs $h\n", vec![]),
        ("catch {info exists x}\n", vec![]),
        ("catch {set y [info exists x]}\n", vec![]),
        ("catch {array exists x}\n", vec![]),
        ("catch {puts $x}\n", vec![(1, 1)]),
        ("catch {info exists x; puts $x}\n", vec![(1, 1)]),
        ("catch {info exists x; set x}\n", vec![(1, 1)]),
    ]);
}

/// #3468: an imported `testConstraint` guards wherever it is called.
#[test]
fn w210_an_imported_test_constraint_in_a_block_guards_the_body_3468() {
    let program = |import: &str, call: &str| {
        format!(
            "package require tcltest\n{import}\n{call}\n\
             test a {{}} -constraints hasX -body {{ set x }} -result 1\n"
        )
    };
    let every = "namespace import ::tcltest::*";
    let named = "namespace import -force ::tcltest::test ::tcltest::testConstraint";
    let mut cases = Vec::new();
    for import in [every, named] {
        for call in [
            "testConstraint hasX [info exists x]",
            "if {1} { testConstraint hasX [info exists x] }",
            "foreach c {hasX} { testConstraint $c [info exists x] }",
        ] {
            cases.push((program(import, call), vec![]));
        }
        cases.push((
            program(import, "if {1} { testConstraint hasX 1 }"),
            vec![(4, 41)],
        ));
    }
    check_w210(&cases);
}

/// #3275: the `on ok` handler runs wherever the body completes normally.
#[test]
fn w210_an_ok_handler_of_a_try_binds_3275() {
    let cases = [
        ("try {puts x} on ok {} {set a 1}", false),
        ("try {puts x} on ok {a} {}", false),
        (
            "try {puts x} on error {} {return} on ok {} {set a 1}",
            false,
        ),
        (
            "try {puts x} on error {} {set a 2} on ok {} {set a 1}",
            false,
        ),
        ("try {set q 1} on ok {} {set a 1} finally {puts z}", false),
        ("try {puts x} on error {} - on ok {} {set a 1}", false),
        ("try {puts x} on 0 {} {set a 1}", false),
        ("try {break} on ok {} {set a 1} on break {} {}", true),
        ("try {puts x} on error {} {set a 1}", true),
        ("try {puts x} on ok {} {if {$c} {set a 1}}", true),
    ]
    .map(|(body, unset)| {
        let source = format!("proc p {{c}} {{\n{body}\nputs $a\n}}\np 0\n");
        (source, if unset { vec![(3, 6)] } else { Vec::new() })
    });
    check_w210_on(&["8.6", "9.0", "9.1"], &cases);
    for (series, tclsh) in tclshs_from("8.6") {
        for (source, expected) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            assert_eq!(
                run.success(),
                expected.is_empty(),
                "tclsh{series}: {source}"
            );
        }
    }
}

/// #3083: an existence query at any depth of a condition is no read.
#[test]
fn w210_a_nested_query_in_a_condition_is_no_read_3083() {
    let cases = [
        ("if {[string length [info exists x]]} {}", false),
        ("if {[llength [array names x]]} {}", false),
        (
            "while {[string length [list [info exists x]]] > 9} {}",
            false,
        ),
        ("if {[string length [list [info exists x] $x]]} {}", true),
        (
            "if {[string length [list [info exists x] [set x]]]} {}",
            true,
        ),
        ("if {[string length [info exists x]] && $x} {}", true),
    ]
    .map(|(body, reads)| (format!("proc p {{}} {{\n{body}\n}}\np\n"), reads));
    for release in ["8.4", "8.6", "9.1"] {
        for (source, reads) in &cases {
            let found = w210_positions(source, &format!("tcl{release}"));
            assert_eq!(!found.is_empty(), *reads, "tcl{release}: {source}");
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, reads) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            assert_eq!(run.success(), !reads, "tclsh{series}: {source}");
        }
    }
}

/// #3288: a test body's `unset` counts whichever spelling bound the variable.
#[test]
fn w210_a_test_that_unsets_a_qualified_global_3288() {
    let read = "::tcltest::test t d -body {puts $x}";
    let cases = [
        ("set ::x 1\n::tcltest::test s d -body {unset x}", true),
        ("set ::x 1\n::tcltest::test s d -body {unset ::x}", true),
        (
            "set ::x 1\n::tcltest::test s d -body {} -cleanup {unset x}",
            true,
        ),
        (
            "set ::x 1\n::tcltest::test s d -body {unset x}\nputs hi",
            true,
        ),
        ("set ::x 1\n::tcltest::test s d -body {puts $x}", false),
        (
            "set ::x 1\n::tcltest::test s d -body {unset x; set x 2}",
            false,
        ),
        (
            "set ::x 1\n::tcltest::test s d -body {unset x}\nset ::x 2",
            false,
        ),
        (
            "set ::x 1\n::tcltest::test s d -body {unset x}\nset x 2",
            false,
        ),
        (
            "set ::x 1\n::tcltest::test s d -body {unset x}\n::tcltest::test u d -body {set x 2}",
            false,
        ),
        (
            "set ::x 1\n::tcltest::test s d -constraints never -body {unset x}",
            false,
        ),
    ]
    .map(|(before, unset)| {
        let source = format!("package require tcltest\n{before}\n{read}\n");
        (source, unset)
    });
    for release in ["8.4", "8.6", "9.1"] {
        for (source, unset) in &cases {
            let found = w210_positions(source, &format!("tcl{release}"));
            assert_eq!(!found.is_empty(), *unset, "tcl{release}: {source}");
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, unset) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stdout).contains("can't read \"x\"");
            assert_eq!(missing, *unset, "tclsh{series}: {source}");
        }
    }
}

/// Checks each program's W210 against whether tclsh finds `x` unset.
fn check_missing_x(cases: &[(&str, bool)]) {
    for release in ["8.4", "8.6", "9.1"] {
        for (source, unset) in cases {
            let found = w210_positions(source, &format!("tcl{release}"));
            assert_eq!(!found.is_empty(), *unset, "tcl{release}: {source}");
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, unset) in cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            let output = [run.stdout, run.stderr].concat();
            let missing = String::from_utf8_lossy(&output).contains("can't read \"x\"");
            assert_eq!(missing, *unset, "tclsh{series}: {source}");
        }
    }
}

/// #3118, #3469: a test body that ran on every path to a read may have bound
/// the variable, whether plain code or a later test reads it.
#[test]
fn w210_a_test_binds_for_code_after_it_3118_3469() {
    check_missing_x(&[
        (
            "package require tcltest\n::tcltest::test a {} -body {set x 1}\nputs $x\n",
            false,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -body {set ::x 1}\nputs $x\n",
            false,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -body {set x 1}\nif {1} {puts $x}\n",
            false,
        ),
        (
            "package require tcltest\nif {1} {::tcltest::test a {} -body {set x 1}}\n::tcltest::test b {} -body {puts $x}\n",
            false,
        ),
        (
            "package require tcltest\nputs $x\n::tcltest::test a {} -body {set x 1}\n",
            true,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -body {set y 1}\nputs $x\n",
            true,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -constraints never -body {set x 1}\nputs $x\n",
            true,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -body {set x 1}\nunset x\nputs $x\n",
            true,
        ),
        (
            "package require tcltest\n::tcltest::test a {} -body {set x 1}\n::tcltest::test b {} -body {unset x}\nputs $x\n",
            true,
        ),
        (
            "package require tcltest\nif {0} {::tcltest::test a {} -body {set x 1}}\n::tcltest::test b {} -body {puts $x}\n",
            true,
        ),
    ]);
}

/// #3274: a rename keeps what the command does with an unset name.
#[test]
fn w210_a_renamed_query_is_no_read_3274() {
    check_missing_x(&[
        (
            "rename info add\nproc p {} {\n    add exists x\n}\np\n",
            false,
        ),
        (
            "rename info add\nproc p {} {\n    add exists x\n    puts $x\n}\np\n",
            true,
        ),
        ("rename set put\nproc p {} {\n    put x\n}\np\n", true),
    ]);
}

/// #3513: a command held in a variable may bind a name it is given before it
/// runs the script beside it, as `$tree walk root n {…}` does.
#[test]
fn w210_a_computed_command_binds_the_name_it_is_given_3513() {
    let silent = [
        "$t walk root -type dfs n {puts [$t depth $n]}",
        "$t walk root n {puts $n}",
        "$q query tree withatt type terminal over n {puts [$t depth $n]}",
        "$t each {k v} {puts [list $k $v]}",
        "[tree] walk root n {puts $n}",
        "$t each a {puts $a(1)}",
    ];
    let reported = [
        "$t each m {puts $n}",
        "$t each {puts $n}",
        "$t each {list n $n}",
        "$t each n $n {puts $n}",
        "$t each n \"puts $n\"",
        "$n each n {puts $n}",
        "puts $n; $t each n {puts $n}",
        "$t each n {puts $n}; puts $m",
    ];
    for release in RELEASES {
        for (bodies, reports) in [(&silent[..], false), (&reported[..], true)] {
            for body in bodies {
                let source = format!("proc p {{t q}} {{\n    {body}\n}}\n");
                let found = w210_positions(&source, &format!("tcl{release}"));
                assert_eq!(!found.is_empty(), reports, "tcl{release}: {source}");
            }
        }
    }
}

/// An `asn` decoder writes the variables it is given, so a later command that
/// reads and writes one of them finds it set.
#[test]
fn w210_an_asn_decoder_sets_its_result() {
    for (body, reported) in [
        (
            "::asn::asnGetBitString data bits\n    scan $bits %b bits",
            false,
        ),
        ("::asn::asnPeekByte data tag\n    puts $tag", false),
        ("::asn::asnGetNull data\n    puts $tag", true),
    ] {
        let source = format!("proc p {{data}} {{\n    {body}\n}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}");
    }
    // It reads its data as well, so the store ahead of it is not dead.
    let source = "proc p {k} {\n    set data [string trim $k]\n    \
                  ::asn::asnGetByte data tag\n    puts $tag$data\n}\n";
    assert_eq!(diagnostics_at(source, "tcl8.6", &["W220"]), []);
}

/// #3099: a computed command may bind a name it was given.
#[test]
fn w210_a_computed_command_binds_for_code_after_it_3099() {
    check_missing_x(&[
        ("proc p {} {set cmd set; $cmd x 1; puts $x}\np\n", false),
        (
            "proc p {} {set cmd set; if {1} {$cmd x 1}; puts $x}\np\n",
            false,
        ),
        (
            "proc p {} {set cmd set; [string index $cmd 0]et x 1; puts $x}\np\n",
            false,
        ),
        ("proc p {} {set cmd set; $cmd y 1; puts $x}\np\n", true),
        ("proc p {} {set cmd set; puts $x; $cmd x 1}\np\n", true),
        (
            "proc p {} {set cmd set; $cmd x 1; unset x; puts $x}\np\n",
            true,
        ),
    ]);
}

/// #3514: a name passed to a package's command counts as set after the call,
/// and only after it.
#[test]
fn w210_a_package_command_may_set_the_name_it_is_given_3514() {
    for (body, reported) in [
        ("cmdline::getopt argv {v} o val; puts $o$val", false),
        // The call fails for its number of words, and `o` stays unset.
        ("catch {cmdline::getopt argv {v} o}; puts $o", true),
        ("catch {htmlparse::parse -incvar o $argv}; puts $o", false),
        ("if {[cmdline::getopt argv {v} o]} {puts $o}", false),
        ("puts $o; cmdline::getopt argv {v} o", true),
        ("cmdline::getopt argv {v} val; puts $o", true),
    ] {
        let source = format!("proc p {{argv}} {{\n    {body}\n}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}");
    }
}

/// A computed word given to a package's command says nothing about a variable
/// whose name the file also spells elsewhere, here as a parameter (#3675).
#[test]
fn a_computed_word_for_a_package_command_hides_no_unset_or_unused_variable() {
    let source = "proc a {html total} {return $html$total}\n\
                  proc p {html} {\n    htmlparse::parse -cmd list $html\n    puts $total\n}\n\
                  proc q {html} {\n    set total 1\n    htmlparse::parse -cmd list $html\n}\n";
    let mut found = diagnostics_at(source, "tcl8.6", &["W210", "W211"]);
    found.retain(|(_, _, code)| code == "W210" || code == "W211");
    let codes: Vec<_> = found.iter().map(|(_, _, code)| code.as_str()).collect();
    assert_eq!(codes, ["W210", "W211"], "{found:?}");
}

/// An `unset` in a nested script after `dict with` or `dict update` takes the
/// variable away again; a later dictionary command may set it once more.
#[test]
fn w210_an_unset_in_a_nested_script_follows_a_dictionary_command() {
    let mut cases = Vec::new();
    for writer in ["dict with d {}", "dict update d x x {}"] {
        for unset in [
            "catch {unset x}",
            "if {[llength $d] > 1} {unset x}",
            "try {unset x} finally {}",
            "switch -- 1 {1 {unset x}}",
            "foreach i {1} {unset x}",
        ] {
            let program = |body: &str| format!("proc p {{d}} {{\n    {body}\n}}\np {{x 1}}\n");
            cases.push((
                program(&format!("{writer}\n    {unset}\n    puts $x")),
                true,
            ));
            let again =
                format!("set e $d\n    {writer}\n    {unset}\n    dict with e {{}}\n    puts $x");
            cases.push((program(&again), false));
        }
    }
    for (source, unset) in &cases {
        let found = w210_positions(source, "tcl8.6");
        assert_eq!(!found.is_empty(), *unset, "{source}");
    }
    for (series, tclsh) in tclshs_from("8.6") {
        for (source, unset) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            let error = String::from_utf8_lossy(&run.stderr).into_owned();
            let missing = error.contains("can't read \"x\"");
            assert_eq!(missing, *unset, "tclsh{series}: {source}{error}");
        }
    }
}

/// #3724: a script known only at run time may set a variable read after its
/// loop, unless an `unset` follows it on every path (#3574), but not one read
/// before it.
#[test]
fn w210_a_script_run_in_a_loop_may_set_a_variable_3724() {
    let mut cases = Vec::new();
    for run in [
        "set rc [catch $s msg]",
        "append out [subst $t]",
        "set r [if 1 $s]",
        "set r [time $s]",
        "set r [try $s]",
    ] {
        for (body, unset) in [
            (format!("foreach i {{1 2}} {{\n{run}\n}}"), false),
            (format!("if {{$c}} {{\n{run}\n}}"), false),
            (
                format!("foreach i {{1 2}} {{\n{run}\nunset -nocomplain x\n}}"),
                true,
            ),
            (format!("foreach i {{1 2}} {{\nputs $x\n{run}\n}}"), true),
        ] {
            let source =
                format!("proc p {{s t c}} {{\n{body}\nputs $x\n}}\np {{incr x}} {{[incr x]}} 1\n");
            cases.push((source, unset));
        }
    }
    for (source, unset) in &cases {
        let found = w210_positions(source, "tcl8.6");
        assert_eq!(!found.is_empty(), *unset, "{source}");
    }
    for (series, tclsh) in tclshs_from("8.6") {
        for (source, unset) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stderr).contains("can't read \"x\"");
            assert_eq!(missing, *unset, "tclsh{series}: {source}");
        }
    }
}

/// So does one that a command by itself or a condition runs (#3724), and an
/// `unset` that follows it on some path to the read takes the variable away.
#[test]
fn w210_a_script_run_by_a_statement_or_a_condition_may_set_a_variable_3724() {
    let bodies = [
        ("catch $s", false),
        ("foreach i {1 2} {catch $s err}", false),
        ("if {[catch $s err]} {puts bad}", false),
        ("foreach i {1 2} {if {![catch $s]} {puts fine}}", false),
        ("if {$c && [catch $s err]} {puts bad}", false),
        ("if {0} {} elseif {[catch $s]} {puts bad}", false),
        ("while {[catch $s]} {break}", false),
        ("if {[subst $t] eq {}} {puts bad}", false),
        ("foreach i {1 2} {unset -nocomplain x; catch $s}", false),
        ("if {[catch $s]} {puts bad} else {unset x; set x 1}", false),
        ("if {[catch $s]} {puts bad}; unset x", true),
        ("if {[catch $s]} {puts bad} else {unset x}", true),
        (
            "set rc [catch $s]; if {$rc} {puts bad} else {unset x}",
            true,
        ),
        ("foreach i {1 2} {catch $s; unset x}", true),
        ("puts $x; foreach i {1 2} {catch $s}", true),
        ("if {[catch {uplevel 1 $s}]} {puts bad}", true),
        ("if {[catch {string length $s}]} {puts bad}", true),
        ("catch [list set x $c]", false),
        ("catch [list eval $s]", false),
        ("catch [list package require $c]", true),
        ("foreach i {1 2} {catch [list string length $s]}", true),
        ("catch $s; set r [if 1 {set y $x}]", false),
        ("catch $s; set r [if 1 {unset x; set y $x}]", true),
        ("catch $s; set r [if 1 {unset x; set y 1}]", true),
    ];
    assert_x_read_unset(&bodies);
}

/// A command that writes a computed name (`eval $s`, `set $n 1`) silences a read
/// only where it may have run before, and an `unset` after it that always runs
/// brings the W210 back.
#[test]
fn w210_a_write_of_a_computed_name_silences_only_what_it_may_precede() {
    assert_x_read_unset(&[
        ("eval $s", false),
        ("catch {eval $s}", false),
        ("catch {eval $s; puts $x}", false),
        ("set [lindex $s 1] 1", false),
        ("set r [set [lindex $s 1] 1]$x", false),
        ("unset -nocomplain x; set rc [catch {eval $s} m]", false),
        ("set rc [catch {eval $s} m]; if {$c > 1} {unset x}", false),
        (
            "set rc [catch {eval $s} m]; catch {expr {1 / ($c - 1)}; unset x}",
            false,
        ),
        (
            "foreach i {1 2} {if {$i > 1} {puts $x}; unset -nocomplain x; catch {eval $s}}",
            false,
        ),
        ("eval $s; unset -nocomplain x", true),
        ("uplevel 0 $s; unset -nocomplain x", true),
        ("catch {eval $s}; unset -nocomplain x", true),
        ("set rc [catch {eval $s} m]; unset -nocomplain x", true),
        ("if {[catch {eval $s}]} {puts bad}; unset x", true),
        ("set [lindex $s 1] 1; unset x", true),
        ("puts $x; eval $s", true),
        ("puts $x; catch {eval $s}", true),
        ("puts $x; set [lindex $s 1] 1", true),
    ]);
}

/// An arm of a `switch` with patterns reads what a command substituted in it
/// has set before, and nothing else.
#[test]
fn w210_a_switch_arm_reads_what_a_substitution_in_it_has_set() {
    let arms = [
        ("set rc [catch {error a} x]", false),
        ("set rc [catch {error a} x]; if {$rc} {puts $x}", false),
        ("puts $x; set rc [catch {error a} x]", true),
        ("if {$c > 1} {set rc [catch {error a} x]}", true),
        ("set rc [catch {error a} x]; puts [catch {unset x}]", true),
        (
            "foreach i {1 2} {puts $x; set rc [catch {error a} x]}",
            true,
        ),
    ];
    let bodies = arms.map(|(arm, unset)| {
        let body = format!(
            "switch -glob -- $c {{1* {{{arm}; puts $x; return}} default {{return}}}}\nset x 1"
        );
        (body, unset)
    });
    let bodies: Vec<_> = bodies
        .iter()
        .map(|(body, unset)| (body.as_str(), *unset))
        .collect();
    assert_x_read_unset(&bodies);
}

/// The name in `[set [pick a]]` is what the command returns, not its text.
#[test]
fn w210_a_name_a_command_computes_is_not_its_text() {
    for (read, warned) in [
        ("puts [set [pick a]]", false),
        ("puts [set b[pick]]", false),
        ("puts [set [pick a](m)]", false),
        ("if {[set [pick a]]} {}", false),
        ("puts [info exists [pick]]", false),
        ("puts [set {[pick a]}]", true),
        ("puts [set [set zz]]", true),
    ] {
        let source = format!("proc p {{}} {{\n{read}\n}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), warned, "{source}");
    }
}

/// Check that the analyser reports `$x` as read before set after exactly those
/// procedure bodies where tclsh fails to read it.
fn assert_x_read_unset(bodies: &[(&str, bool)]) {
    let cases = bodies.iter().map(|(body, unset)| {
        let source = format!(
            "proc p {{s t c}} {{\n{body}\nputs $x\n}}\np {{incr x}} {{[string range [incr x] 1 0]}} 1\n"
        );
        (source, *unset)
    });
    let cases: Vec<_> = cases.collect();
    for (source, unset) in &cases {
        let found = w210_positions(source, "tcl8.6");
        assert_eq!(!found.is_empty(), *unset, "{source}");
    }
    for (series, tclsh) in tclshs_from("8.6") {
        for (source, unset) in &cases {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stderr).contains("can't read \"x\"");
            assert_eq!(missing, *unset, "tclsh{series}: {source}");
        }
    }
}

/// A `test` body after such a script reads what the script may have set, and an
/// `unset` in it or in an earlier one still shows (#3724).
#[test]
fn w210_a_test_after_a_script_that_is_data_is_still_read_3724() {
    for (script, unset) in [
        ("test a-1 {} {puts $x} {}", false),
        ("test a-1 {} {set x 1; unset x; puts $x} {}", true),
        ("test a-1 {} {unset x} {}\ntest a-2 {} {puts $x} {}", true),
        (
            "test a-1 {} {unset x} {}\ncatch $s\ntest a-2 {} {puts $x} {}\nputs $x",
            false,
        ),
        ("unset -nocomplain x\ntest a-1 {} {puts $x} {}", true),
    ] {
        for run in ["catch $s", "set r [catch $s]", "if {[catch $s]} {puts bad}"] {
            let source = format!(
                "package require tcltest\nnamespace import tcltest::*\nset s {{set x 1}}\n{run}\n{script}\n"
            );
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), unset, "{source}");
        }
    }
    let after = "set s {set x 1}\ncatch $s\ntcltest::test a-1 {} {unset x} {}\nputs $x\n";
    assert_eq!(w210_positions(after, "tcl8.6").len(), 1);
}

/// Where nothing before the write in a caught script of the global frame can
/// fail, a nested `catch` included, the write happens (#3673), after an `unset`
/// and in a loop over a literal list too (#3729).
#[test]
fn w210_a_nested_catch_does_not_stop_a_caught_global_script() {
    let bodies = [
        ("catch {open /no/such}; set a 1", false),
        ("catch {error e} m; append a 1", false),
        ("set zz [catch {error e}]; incr a 2", false),
        ("catch {return}; lappend a 1", false),
        ("catch {set a 1; error e}", false),
        ("open /no/such; set a 1", true),
        ("catch {open /no/such}; incr a x", true),
        ("catch {open /no/such}; set a [open /no/such]", true),
        ("catch {open /no/such}; error e; set a 1", true),
        ("catch {error e; set a 1}", true),
        ("catch {open /no/such}; set a 1; unset a", true),
        ("catch {unset a}; set a 1", false),
        ("catch {foreach i {1 2} {set a 1}}", false),
        ("set a 1; catch {unset a}", true),
        ("unset a; set a 1", true),
        ("foreach i {} {set a 1}", true),
        ("foreach i {1 2} {break; set a 1}", true),
        ("foreach i {1 2} {continue; set a 1}", true),
        ("foreach i {1 2} {if {$i} break; set a 1}", true),
        ("foreach i {1 2} {catch {break}; set a 1}", false),
        ("catch {return; set a 1}", true),
        ("return; set a 1", true),
    ];
    for (body, unset) in bodies {
        for host in ["namespace eval ::", "uplevel #0"] {
            let source = format!("catch {{{host} {{{body}}}}}\nputs $a\n");
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), unset, "{source}");
            for (series, tclsh) in tclshs_from("8.6") {
                let run = common::run_tclsh_file(std::path::Path::new(&tclsh), &source)
                    .expect("run the control");
                let missing = String::from_utf8_lossy(&run.stderr).contains("can't read");
                assert_eq!(missing, unset, "tclsh{series}: {source}");
            }
        }
    }
}

/// What `scan`, `binary scan` or `regexp` is given to write counts as set for
/// the later commands of the same bracket, as it does for two statements.
#[test]
fn w210_a_later_command_of_one_bracket_reads_what_scan_was_given() {
    let brackets = [
        ("scan $c %c r; set r", false),
        ("scan $c %c r; expr {$r + 1}", false),
        ("scan $c %c r; format %x $r", false),
        ("scan $c %c%c r s; list $r", false),
        ("scan $c %c r; string length x; set r", false),
        ("binary scan $c H* r; set r", false),
        ("regexp {(.)} $c -> r; set r", false),
        ("eval {scan $c %c r; set r}", false),
        ("if {[regexp a $c r]} {puts z}; set r", false),
        ("catch {scan $c %c r; error x}; set r", false),
        ("scan $c %c r; unset r; scan $c %c r; set r", false),
        ("catch {error x} m; set r", true),
        ("string length $c; set r", true),
        ("scan $c %c q; set r", true),
        ("scan b x%c r; set r", true),
        ("set r; scan $c %c r", true),
        ("scan $c %c r; unset r; set r", true),
        ("scan $c %c r; unset r; scan b x%c q; set r", true),
        ("catch {error x; scan $c %c r}; set r", true),
        ("if {$c eq {b}} {scan $c %c r}; set r", true),
        (
            "if {$c eq {b}} {} else {scan $c %c r; unset r}; set r",
            true,
        ),
        ("if {![regexp b $c r]} {puts z; set r}", true),
        ("if {[scan b$c x%c r] < 1} {puts z; set r}", true),
        ("expr {[regexp b $c r] || $r eq {a}}", true),
    ];
    for (bracket, unset) in brackets {
        let source = format!("proc p {{c}} {{\n    puts [{bracket}]\n}}\np a\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), unset, "{source}");
        for (series, tclsh) in tclshs_from("8.6") {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), &source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stderr).contains("can't read");
            assert_eq!(missing, unset, "tclsh{series}: {source}");
        }
    }
}

/// Words are substituted from left to right, so a later word of the command
/// reads what a bracket before it gave to `scan`; an earlier word does not.
#[test]
fn w210_a_later_word_reads_what_scan_was_given_in_a_bracket() {
    let commands = [
        ("puts \"[scan $c %c r] $r\"", false),
        ("puts [scan $c %c r][set r]", false),
        ("puts [list [scan $c %c r] $r]", false),
        ("puts [list [scan $c %c r] [set r]]", false),
        ("puts [list [scan $c %c r] x$r]", false),
        ("puts [list [scan $c %c r] {*}$r]", false),
        ("puts [list [regexp {(.)} $c -> r] $r]", false),
        ("puts [list $r [scan $c %c r]]", true),
        ("puts \"$r [scan $c %c r]\"", true),
        ("puts [set r][scan $c %c r]", true),
        ("puts [list [scan $c %c q] $r]", true),
        ("puts [list [scan $c %c r] [unset r] $r]", true),
        ("puts [list [scan b x%c r] $r]", true),
        ("puts [switch [regexp b $c r] {0 {set r}}]", true),
        ("puts [if [regexp b $c r] {set r} else {set r}]", true),
    ];
    for (command, unset) in commands {
        let source = format!("proc p {{c}} {{\n    {command}\n}}\np a\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), unset, "{source}");
        for (series, tclsh) in tclshs_from("8.6") {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), &source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stderr).contains("can't read");
            assert_eq!(missing, unset, "tclsh{series}: {source}");
        }
    }
}

/// What `regexp` was given in an earlier statement counts as set where a
/// bracket reads it too, not only where `$r` does.
#[test]
fn w210_a_bracket_reads_what_an_earlier_regexp_was_given() {
    let bodies = [
        ("regexp {(.)} $c -> r; puts [set r]", false),
        ("regexp {(.)} $c -> r; puts [string length [set r]]", false),
        ("regexp {(.)} $c -> r; puts \"a[set r]\"", false),
        (
            "regexp {(.)(.)} ${c}b -> r s; puts [list [set r] [set s]]",
            false,
        ),
        ("regexp {(.)} $c -> r; puts x; puts [set r]", false),
        ("set z [regexp {(.)} $c -> r]; puts [set r]", false),
        ("puts [set r]; regexp {(.)} $c -> r", true),
        ("regexp {(.)} $c -> q; puts [set r]", true),
        ("regexp {(.)} $c -> r; unset r; puts [set r]", true),
        ("regexp b a r; puts [set r]", true),
        ("if {$c eq {b}} {regexp {(.)} $c -> r}; puts [set r]", true),
        ("puts [expr {[regexp b $c r] || $r eq {a}}]", true),
        ("puts [expr {[regexp b $c r] || [set r] eq {a}}]", true),
        ("if {[regexp b $c r] || [set r] eq {a}} {puts x}", true),
    ];
    for (body, unset) in bodies {
        let source = format!("proc p {{c}} {{\n    {body}\n}}\np a\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), unset, "{source}");
        for (series, tclsh) in tclshs_from("8.6") {
            let run = common::run_tclsh_file(std::path::Path::new(&tclsh), &source)
                .expect("run the control");
            let missing = String::from_utf8_lossy(&run.stderr).contains("can't read");
            assert_eq!(missing, unset, "tclsh{series}: {source}");
        }
    }
}

/// A script built by `list` has a known command wherever it stands: a loop's or
/// a condition's own commands are no part of it.
#[test]
fn w210_a_script_built_by_list_counts_where_its_command_may_set_a_variable() {
    let hosts = [
        "if {[catch SCRIPT m]} {puts $m}",
        "if {$c eq {}} {} elseif {[catch SCRIPT]} {puts e}",
        "while {[catch SCRIPT]} {break}",
        "if {[string length [if 1 SCRIPT]]} {puts y}",
        "if {$c ne {}} SCRIPT",
        "set n 0; while {[incr n] < 3} SCRIPT",
        "for {set i 0} {$i < 1} {incr i} SCRIPT",
        "for {set i 0} {$i < 2} SCRIPT {incr i}",
    ];
    let scripts = [
        ("[list puts $c]", 1),
        ("[list string length $c]", 1),
        ("[list if 1 {puts $c}]", 1),
        ("[list incr z]", 1),
        ("[list set z(b) 1]", 1),
        ("[list if 1 {incr z}]", 1),
        ("[list eval {incr z}]", 1),
        ("[list if 1 [list incr z]]", 1),
        ("[list if 1 [list set b $c]]", 0),
        ("[list helper z]", 1),
        ("[list helper b]", 0),
        ("[list other $c]", 1),
        ("[list elsewhere $c z]", 1),
        ("[list elsewhere $c b]", 0),
        ("[list after 1 $c]", 1),
        ("[list runner $c]", 0),
        ("[list runner {set b 1}]", 0),
        ("[list set b 1]", 0),
        ("[list append b $c]", 0),
        ("[list unset -nocomplain b]", 1),
        ("[namespace code [list puts $c]]", 1),
        ("[namespace code {set b 1}]", 1),
        ("[list $c x]", 1),
        ("[list {*}$c]", 0),
        ("[list eval $c]", 0),
        ("$c", 0),
    ];
    for host in hosts {
        for (script, expected) in scripts {
            let host = host.replace("SCRIPT", script);
            let source = format!(
                "proc helper {{name}} {{upvar 1 $name v; set v 1}}\n\
                 proc other {{text}} {{puts $text}}\n\
                 proc runner {{script}} {{uplevel 1 $script}}\n\
                 proc q {{c}} {{\n    {host}\n    puts $b\n}}\n"
            );
            // The body of an `if` is read, and may not run.
            let skipped = host == "if {$c ne {}} [list set b 1]";
            let expected = if skipped { 1 } else { expected };
            let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
            let count = found.iter().filter(|(_, _, code)| code == "W210").count();
            assert_eq!(count, expected, "{source}");
        }
    }
}

/// At the top level, a script for the global frame sets the same variables.
#[test]
fn w210_a_built_script_for_a_frame_sets_the_globals_there() {
    let scripts = [
        ("[list namespace eval :: {set b 1}]", 0),
        ("[list namespace eval :: [list set b 1]]", 0),
        ("[list namespace eval :: set b 1]", 0),
        ("[list uplevel #0 [list set b 1]]", 0),
        ("[list namespace eval nn {set ::b 1}]", 0),
        ("[namespace code {set b 1}]", 0),
        ("[list namespace eval :: {incr z}]", 1),
        ("[list uplevel #0 [list incr z]]", 1),
        ("[namespace code {incr z}]", 1),
    ];
    let condition = "if {[catch SCRIPT m]} {puts $m}";
    for host in ["catch SCRIPT", "if 1 SCRIPT", condition] {
        for (script, expected) in scripts {
            // A script for another frame in a condition may still set any name.
            let expected = if host == condition { 0 } else { expected };
            let host = host.replace("SCRIPT", script);
            let source = format!("set z 0\n{host}\nputs $b\n");
            let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
            let count = found.iter().filter(|(_, _, code)| code == "W210").count();
            assert_eq!(count, expected, "{source}");
        }
    }
}

/// A `try` with a clause built by `list` keeps what its other clauses set, and
/// `{*}[list set b 1]` sets `b`.
#[test]
fn w210_what_a_try_or_an_expanded_command_sets_in_any_case_is_set() {
    let commands = [
        ("try {set b 1} finally [list close $f]", 0),
        ("try {set b 1} on error {} [list puts $f]", 0),
        ("try {puts $f} finally [list set b 1]", 0),
        ("try {set b 1} finally [list unset b]", 1),
        ("try {set b 1; unset b} finally [list close $f]", 1),
        ("try {if {$f} {set b 1}} finally [list close $f]", 1),
        ("try {foreach b $f {}} finally [list close $f]", 1),
        ("try {error x; set b 1} finally [list close $f]", 1),
        (
            "try {puts $f} on error {} {set b 1} finally [list close $f]",
            1,
        ),
        ("if {$f} {try {set b 1} finally [list close $f]}", 1),
        ("{*}[list set b $f]", 0),
        ("{*}[list puts $f]", 1),
        ("{*}[list unset b]", 1),
        ("if {$f} {{*}[list set b 1]}", 1),
    ];
    for (command, expected) in commands {
        let source = format!("proc p {{f}} {{\n    {command}\n    puts $b\n}}\n");
        let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
        let count = found.iter().filter(|(_, _, code)| code == "W210").count();
        assert_eq!(count, expected, "{source}");
    }
}

/// A body that runs later in a frame of its own reads its parameters there, not
/// a global (#3734). A method defined outside its type may read any variable
/// that the type declares elsewhere.
#[test]
fn w210_the_body_of_a_macro_a_method_or_a_lambda_has_its_own_variables() {
    let given = "puts $n$d$args";
    let of_snit = "puts $n$d$args$self$selfns$win$type$options(-c)$mine";
    let unset = "puts $n$d$args$zz";
    let definitions = [
        ("snit::macro m {n {d 1} args} {BODY}", given, 1),
        ("lambda@ :: {n {d 1} args} {BODY}", given, 1),
        ("::report::defstyle s {n {d 1} args} {BODY}", given, 1),
        ("snit::method dog bark {n {d 1} args} {BODY}", of_snit, 0),
        (
            "snit::typemethod dog make {n {d 1} args} {BODY}",
            of_snit,
            0,
        ),
        ("lambda {n {d 1} args} {BODY}", given, 0),
    ];
    for (definition, set, warned) in definitions {
        for (body, expected) in [(set, 0), (unset, warned)] {
            let source = format!("{}\n", definition.replace("BODY", body));
            let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
            let count = found.iter().filter(|(_, _, code)| code == "W210").count();
            assert_eq!(count, expected, "{source}");
        }
    }
}

/// `list` builds the patterns and scripts of a `switch`, not a command.
#[test]
fn w210_a_pattern_list_that_is_data_may_set_a_variable() {
    let switches = [
        ("switch $c [list 1 $x default {list 3}]", 0),
        ("switch $c [list 1 {set b 5}]", 0),
        ("switch -- $c [list 1 $x 2 $c]", 0),
        ("switch -exact -- $c [list 1 $x default {}]", 0),
        ("switch $c $x", 0),
        ("switch $c 1 $x", 0),
        ("switch -glob -- $c [list 1 $x]", 0),
        ("switch -- $c {1 {incr z} default {list 3}}", 1),
    ];
    let hosts = [
        "SWITCH",
        "catch {SWITCH}",
        "if {$c} {SWITCH}",
        "if {$c} {puts 1} else {SWITCH}",
        "if {[string length [SWITCH]]} {puts 1}",
        "if {[catch {SWITCH} m]} {puts $m}",
        "while {[catch {SWITCH}]} {break}",
        "foreach i {1 2} {SWITCH}",
        "eval {SWITCH}",
    ];
    for host in hosts {
        for (switch, expected) in switches {
            let host = host.replace("SWITCH", switch);
            let source = format!("proc q {{c x}} {{\n    {host}\n    puts $b\n}}\n");
            let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
            let count = found.iter().filter(|(_, _, code)| code == "W210").count();
            assert_eq!(count, expected, "{source}");
        }
    }
}

/// The same for one that a command joins, runs in a frame it selects, or takes
/// as a clause after a computed subject; one that surely raises an error ends
/// the code around it.
#[test]
fn w210_a_built_script_of_eval_namespace_or_switch_counts_for_its_names() {
    for (host, global_too) in [
        ("catch {eval SCRIPT}", true),
        ("eval SCRIPT", true),
        ("if {[catch {eval SCRIPT}]} {puts e}", false),
        ("while {[catch {eval SCRIPT}]} {break}", false),
        ("switch $c 0 SCRIPT 1 {}", true),
        ("namespace eval :: SCRIPT", true),
        ("namespace eval space SCRIPT", true),
    ] {
        for (script, in_proc, at_top) in [
            ("[list puts $c]", 1, 1),
            ("[list incr z]", 1, 1),
            ("[list set ::b 1]", 0, 0),
            // A computed command may set any global.
            ("[list $c x]", 1, 0),
            ("$c", 0, 0),
        ] {
            let body = format!("{}\nputs $b\n", host.replace("SCRIPT", script));
            let local = !host.starts_with("namespace") && !script.contains("::");
            let sources = [
                local.then(|| (format!("proc q {{c}} {{\nset z 0\n{body}}}\n"), in_proc)),
                global_too.then(|| (format!("set c [gets stdin]; set z 0\n{body}"), at_top)),
            ];
            for (source, expected) in sources.into_iter().flatten() {
                let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
                let count = found.iter().filter(|(_, _, code)| code == "W210").count();
                assert_eq!(count, expected, "{source}");
            }
        }
    }
    for source in [
        "proc q {c} {eval [list error $c]; puts $b}",
        "set c 1; namespace eval :: [list error $c]; puts $b",
    ] {
        assert!(
            diagnostics_at(source, "tcl8.6", &["W210"]).is_empty(),
            "{source}"
        );
    }
}

/// A read that no script known only at run time can precede, and one after an
/// `unset` that follows the script, keep their warning, in a procedure and at
/// the top level (#3724).
#[test]
fn w210_a_read_no_script_can_supply_is_reported_at_every_level() {
    let bodies = [
        ("puts $x; if {$c} $s", true),
        ("puts $x; catch $s", true),
        ("puts $x; while {$c} $s", true),
        ("if {$c} $s; unset x; puts $x", true),
        ("catch $s; unset -nocomplain x; puts $x", true),
        ("catch $s; catch {unset x}; puts $x", true),
        ("catch $s; catch {unset x} m; puts $x", true),
        ("if {$c} $s; catch {unset -nocomplain x}; puts $x", true),
        ("catch $s; catch {set x 2; unset x}; puts $x", true),
        ("catch $s; catch {catch {unset x}}; puts $x", true),
        ("foreach i {1 2} {catch $s; catch {unset x}; puts $x}", true),
        ("catch {catch $s; unset x}; puts $x", true),
        ("puts $x; set rc [catch {eval $s} m]", true),
        ("catch {eval $s}; catch {unset x}; puts $x", true),
        ("catch {eval $s}; unset x; puts $x", true),
        ("catch {eval $s}; puts $x", false),
        (
            "catch $s; foreach i {1 2} {puts $x; unset x; catch $s}",
            false,
        ),
        (
            "catch $s; foreach i {1 2} {puts $x; unset x; catch {eval $s}}",
            false,
        ),
        ("catch {catch $s}; puts $x", false),
        (
            "catch {eval $s}; catch {if {$c > 1} {unset x}}; puts $x",
            false,
        ),
        (
            "catch {eval $s}; catch {expr {1 / ($c - 1)}; unset x}; puts $x",
            false,
        ),
        ("catch $s; puts $x", false),
        ("if {$c} $s; puts $x", false),
        ("catch {unset x}; catch $s; puts $x", false),
        ("catch $s; catch {unset y}; puts $x", false),
        ("catch $s; catch {unset x}; catch $s; puts $x", false),
    ];
    for (body, unset) in bodies {
        for source in [
            format!("set s {{set x 1}}\nset c 1\n{body}\n"),
            format!("proc p {{s c}} {{\n{body}\n}}\np {{set x 1}} 1\n"),
        ] {
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), unset, "{source}");
            for (series, tclsh) in tclshs_from("8.6") {
                let run = common::run_tclsh_file(std::path::Path::new(&tclsh), &source)
                    .expect("run the control");
                let missing = String::from_utf8_lossy(&run.stderr).contains("can't read \"x\"");
                assert_eq!(missing, unset, "tclsh{series}: {source}");
            }
        }
    }
}

/// #3574: a script that runs later in a loop does not hide that an `unset` or
/// a read inside `catch` finds no variable on the first pass.
#[test]
fn a_later_script_does_not_hide_a_caught_first_pass_3574() {
    for (body, code) in [
        ("catch {unset f}\nset r [switch $t $s]", Some("W213")),
        ("catch {puts $f}\nset r [switch $t $s]", Some("W210")),
        ("try {unset f} on error {} {}\ncatch $s", Some("W213")),
        ("catch {set q 1; unset f}\nset r [if 1 $s]", Some("W213")),
        ("catch {catch $s; unset f}", None),
        ("set r [switch $t $s]\ncatch {unset f}", None),
        ("set r [switch $t $s]\ncatch {puts $f}", None),
    ] {
        let source = format!(
            "proc p {{s t}} {{\nforeach i {{1 2}} {{\n{body}\n}}\n}}\np {{a {{set f 1}}}} a\n"
        );
        let found: Vec<_> = diagnostics_at(&source, "tcl8.6", &["W210", "W213"])
            .into_iter()
            .map(|(_, _, code)| code)
            .filter(|code| code == "W210" || code == "W213")
            .collect();
        assert_eq!(found, Vec::from_iter(code.map(str::to_owned)), "{source}");
    }
}

/// #3228: a helper binds the name it is given where its other path raises, or
/// where only a loop that makes no pass leaves it unset.
#[test]
fn w210_a_helper_binds_a_name_on_every_path_that_returns_3228() {
    for (source, reported) in [
        (
            "proc h {c v x} {upvar $v o; if {$c} {set o $x} else {error bad}}\nproc u {} {h 1 g 5; return $g}\nu\n",
            false,
        ),
        (
            "proc parserange {range startvar endvar} {\n    upvar $startvar start $endvar end\n    set rangelist [split $range :]\n    switch -- [llength $rangelist] {\n        1 {set start $range; set end $range}\n        2 {foreach {start end} $rangelist break}\n        default {error \"bad range\"}\n    }\n}\nproc fetch {range} {\n    parserange $range start end\n    return \"$start:$end\"\n}\nputs [fetch 1:2]\n",
            false,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach s $x break}\nproc p x {h a $x; return $a}\np 1\n",
            false,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {set s $q}}\nproc p x {h a $x; return $a}\np 1\n",
            false,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {foreach r $q {set s $r}}}\nproc p x {h a $x; return $a}\np 1\n",
            false,
        ),
        (
            "proc h {v x} {upvar 1 $v s; while {$x > 0} {incr x -1; set s $x}}\nproc p x {h a $x; return $a}\np 1\n",
            false,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {if {$q} {set s $q}}}\nproc p x {h a $x; return $a}\np 0\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {if {$q} break; set s $q}}\nproc p x {h a $x; return $a}\np 1\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; if {$x} {set s 1}}\nproc p x {h a $x; return $a}\np 0\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; if {$x} {return}; set s 1}\nproc p x {h a $x; return $a}\np 1\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {set s 1}; unset s}\nproc p x {h a $x; return $a}\np 1\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q {} {set s 1}}\nproc p x {h a $x; return $a}\np 1\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; foreach q $x {regexp z $q s}}\nproc p x {h a $x; return $a}\np 1\n",
            true,
        ),
        (
            "proc h {v x} {upvar 1 $v s; switch $x {1 {set s 1} 2 {foreach s $x break} default {return}}}\nproc p x {h a $x; return $a}\np 3\n",
            true,
        ),
        (
            "proc g {v x} {upvar 1 $v s; if {$x} {set s 1}}\nproc h {v x} {upvar 1 $v s; g s $x}\nproc p x {h a $x; return $a}\np 0\n",
            true,
        ),
    ] {
        let found = w210_positions(source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}");
    }
}

/// #3148: a script in a quoted word is read as one in braces is, and what an
/// `uplevel` helper sets inside a `catch` stays set after it.
#[test]
fn w210_a_quoted_script_or_a_caught_uplevel_sets_its_names_3148() {
    let helpers = [
        "uplevel 1 {set absent 1}",
        "uplevel 1 \"set absent 1\"",
        "eval \"set ::absent 1\"",
        "uplevel #0 \"set absent 1\"",
    ];
    let calls = [
        "Make",
        "catch {Make}",
        "catch {Make} r",
        "if {1} {Make}",
        "if {[clock seconds]} {Make} else {Make}",
        "foreach q {1 2} {Make}",
        "switch a {a {Make} default {Make}}",
        "try {Make} finally {set q 1}",
        "while 1 {Make; break}",
    ];
    for helper in helpers {
        for call in calls {
            let source = format!("proc Make {{}} {{{helper}}}\n{call}\nputs $absent\n");
            let found = w210_positions(&source, "tcl8.6");
            assert!(found.is_empty(), "{source}{found:?}");
        }
    }
    for (body, reported) in [
        ("eval \"set a 1\"", false),
        ("if {1} {eval \"set a 1\"}", false),
        ("catch {eval \"set a 1\"}", false),
        ("eval \"set b 1\"", true),
        ("eval \"unset -nocomplain a\"", true),
        ("catch {error no; eval \"set a 1\"}", true),
        ("uplevel 1 \"set a 1\"", true),
        ("if {$c} {eval \"set a 1\"}", true),
    ] {
        let source = format!("proc p c {{\n{body}\nputs $a\n}}\np 0\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}");
    }
}

/// #3535: a failure or a jump that runs a `finally` clause does not go on to
/// the code after the `try`, so only the clause itself reads what it left
/// unset.
#[test]
fn w210_only_a_completed_try_reaches_the_code_after_finally_3535() {
    for (body, reported) in [
        ("try {puts x; set a 1} finally {puts z}", false),
        (
            "set f [open x]\ntry {set a [read $f]} finally {close $f}",
            false,
        ),
        ("try {puts x} finally {set a 1}", false),
        ("try {puts x} on ok {} {set a 1} finally {puts z}", false),
        (
            "try {puts x; set a 1} finally {if {$c} {puts z}; regexp x y a}",
            false,
        ),
        ("try {if {$c} {return}; set a 1} finally {puts z}", false),
        (
            "try {try {puts x; set a 1} finally {puts z}} finally {puts w}",
            false,
        ),
        (
            "if {$c} {try {puts x; set a 1} finally {puts z}} else {set a 2}",
            false,
        ),
        (
            "while 1 {try {puts x; if {$c} break; set a 1} finally {puts z}; puts $a}\nset a 1",
            false,
        ),
        ("try {puts x; set a 1} finally {puts $a}", true),
        ("try {puts x; if {$c} {set a 1}} finally {puts z}", true),
        (
            "try {puts x; set a 1} on error {} {} finally {puts z}",
            true,
        ),
        (
            "catch {try {puts x; error e; set a 1} finally {puts z}}",
            true,
        ),
        ("try {puts x; set a 1} finally {unset -nocomplain a}", true),
        (
            "while 1 {try {puts x; if {!$c} break; set a 1} finally {puts z}; break}",
            true,
        ),
        (
            "try {try {puts x; set a 1} finally {puts z}} on error {} {}",
            true,
        ),
    ] {
        for read in ["puts $a", "return $a"] {
            let source = format!("proc p c {{\n{body}\n{read}\n}}\np 0\n");
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), reported, "{source}");
        }
    }
}

/// #3126, #3152: words run left to right, so a read ahead of the write beside
/// it is of an unset variable.
#[test]
fn w210_a_read_ahead_of_the_write_beside_it_is_reported_3126() {
    for (body, reported) in [
        ("expr {$x + [set x 1]}", true),
        ("expr {[set x 1] + $x}", false),
        ("set y [expr {$x + [set x 1]}]", true),
        ("set y [set x 1]$x", false),
        ("set y $x[set x 1]", true),
        ("while {$x && [set x 1]} {}", true),
        ("while {[set x 0] || $x} {}", false),
        ("if {$x && [set x 1]} {}", true),
        ("if {[set x 1] && $x} {}", false),
        (
            "if {[clock seconds]} {} elseif {$x ? [set x 1] : 2} {}",
            true,
        ),
        ("foreach v [list $x [set x 1]] {}", true),
        ("foreach v [list [set x 1] $x] {}", false),
        ("switch $x[set x 1] {a {}}", true),
        ("puts [list $x [gets stdin x]]", true),
        ("puts [list [gets stdin x] $x]", false),
        ("puts [list $x [regexp a a x]]", true),
        ("puts [list $x [lassign 1 x]]", true),
        ("puts [list $x [catch {} x]]", true),
        ("puts [list [catch {} x] $x]", false),
        ("foreach i {1 2} {puts [incr a($x)]; set x 1}", true),
        ("foreach i {1 2} {puts [append a($x) 1]; set x 1}", true),
        ("set k a; puts [list [incr c($k)] $x]", true),
        ("set k a; puts [list [incr c($k)] $k $c(a)]", false),
    ] {
        let source = format!("proc p {{}} {{{body}}}\np\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
    }
}

/// #3143: an array a script starts holds only the elements it gave it.
#[test]
fn w210_an_array_a_test_body_starts_has_no_other_element_3143() {
    for (body, reported) in [
        ("regexp {a} a m(1); puts $m(2)", true),
        ("regexp {a} a m(1); puts $m(1)", false),
        ("regexp {a} a m(1); set k 2; set m($k) 1; puts $m(2)", false),
        ("array set m {2 b}; regexp {a} a m(1); puts $m(2)", false),
    ] {
        let source = format!(
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {{d}} -body {{{body}}}\n"
        );
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
    }
}

/// #3270: a helper that takes a list of names sets those and no other.
#[test]
fn w210_a_helper_given_a_list_of_names_sets_those_3270() {
    let helper = "proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\n";
    for (body, reported) in [
        ("h {a b}; puts $a$b", false),
        ("h {a b}; puts $c", true),
        ("h $l; puts $c", false),
    ] {
        let source = format!("{helper}proc q {{l}} {{{body}}}\nq {{a b}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
    }
}

/// #3279, #3280, #3470: a caught script sets nothing past where it certainly
/// leaves.
#[test]
fn w210_a_caught_script_that_leaves_first_sets_nothing_3279() {
    let helpers = "proc bad {} {error no}\n\
                   proc h n {upvar 1 $n v; set v 1}\n\
                   proc late n {bad; upvar 1 $n v; set v 1}\n\
                   proc worse {} {bad}\n\
                   proc later n {worse; upvar 1 $n v; set v 1}\n\
                   proc early n {upvar 1 $n v; set v 1; bad}\n";
    for (script, reported) in [
        ("while {1} {foreach i {1} {return}}; h a", true),
        ("while {1} {foreach i {1} {break}; break}; h a", false),
        ("try {while {1} {return}} on error {} {}; h a", true),
        ("for {return} {1} {} {h a; break}", true),
        (
            "try {h a; error x} on error {} {return} finally {unset a}",
            true,
        ),
        ("try {error x} on error {} {return} finally {h a}", false),
        ("late a", true),
        ("later a", true),
        ("early a", false),
        ("h a [error x]", true),
        ("h a", false),
    ] {
        for run in [
            format!("catch {{{script}}}\nputs $a\n"),
            format!("proc p {{}} {{\ncatch {{{script}}}\nputs $a\n}}\np\n"),
        ] {
            let source = format!("{helpers}{run}");
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
        }
    }
}

/// #3541: a script a computed command is given may set the name in a `switch`
/// arm.
#[test]
fn w210_a_switch_arm_of_a_given_script_binds_3541() {
    for (script, reported) in [
        (
            "switch -- $n {a {set v 1} default {set v 2}}; puts $v",
            false,
        ),
        ("switch -- $n {a {puts 1} default {puts 2}}; puts $v", true),
    ] {
        let source = format!("proc p {{t}} {{\n    $t walk root n {{{script}}}\n}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
    }
}

/// The right side of `&&`, `||` and `?:` sees what the left side did on the
/// way to it, in a procedure and in a test body alike.
#[test]
fn w210_a_condition_passes_on_what_its_left_side_wrote_3126() {
    for (body, reported) in [
        ("if {[scan $c %d x] == 1 && $x} {puts $x}", false),
        ("if {[scan $c %d%d x y] == 1 && $y} {}", true),
        ("if {[scan $c %d x] != 1 || $x} {puts 1}", false),
        ("if {[regexp a $c x] && $c && $x} {puts $x}", false),
        ("puts [expr {[regexp a $c x] || $x eq {a}}]", true),
        ("puts [expr {[regexp a $c x] ? $x : {}}]", false),
        ("puts [expr {![regexp a $c x] ? $x : {}}]", true),
        ("if {$c && [set x 1] && $x} {puts 1}", false),
        ("if {$c && [set x 1] || $x} {puts 1}", true),
        ("if {$c && ([set x 1] || $c) && $x} {puts 1}", false),
        ("if {$c && ($c || [set x 1]) && $x} {puts 1}", true),
        ("if {!($c && [set x 1])} {} elseif {$x} {}", false),
        ("if {![catch {set x [foo]}] && $x} {puts 1}", false),
        ("if {[catch {set x [foo]}] == 0 && $x} {puts 1}", false),
        ("if {[catch {if {$c} {set x 1}}] == 0 && $x} {}", true),
    ] {
        for source in [
            format!("proc p {{c}} {{{body}}}\n"),
            format!("package require tcltest\nset c 1\n::tcltest::test t d -body {{{body}}}\n"),
        ] {
            let found = w210_positions(&source, "tcl8.6");
            assert_eq!(!found.is_empty(), reported, "{source}{found:?}");
        }
    }
}

/// #3126: a condition that also writes says nothing of the names bound on
/// every path to it. The forms are Tcllib's.
#[test]
fn w210_a_condition_that_writes_keeps_the_names_bound_before_it_3126() {
    let test = "if {[file executable $x] && ![info exists var($x)]} {set var($x) .}";
    for body in [
        format!("set x 1; while {{[string equal a $x]}} {{set x 2}}; {test}"),
        format!(
            "foreach x $c {{while {{[string equal a $c]}} {{set x 2}}; {test}; if {{[catch {{exec $x}} d]}} {{continue}}}}"
        ),
        "foreach x $c {if {[string equal [set mask [foo $x]] {}]} {set y 1}}".to_string(),
        "array set parts {}; set x {a(.)}; if {![regexp $x $c match parts(host)]} {error $c}"
            .to_string(),
        "set x [foo]; set f [open $x w]; puts $f 1; close $f; set r [catch {exec sh $x} res]"
            .to_string(),
        "dict for {x h} [foo] {if {[catch {open $x} fd]} {set o {}} else {set o [read $fd]}}"
            .to_string(),
        "if {$c && [binary scan $c S x] && [expr {$x & 0xFFE0}] == 65504} {puts 1}".to_string(),
    ] {
        let source = format!("proc p {{c}} {{{body}}}\n");
        let found = w210_positions(&source, "tcl8.6");
        assert!(found.is_empty(), "{source}{found:?}");
    }
    let source = format!("proc p {{c}} {{while {{[string equal a $c]}} {{set x 2}}; {test}}}\n");
    assert!(!w210_positions(&source, "tcl8.6").is_empty(), "{source}");
}

/// #3413: a store silences only the handlers that may run after it.
#[test]
fn w210_a_handler_ahead_of_every_store_reads_nothing_3413() {
    let handler = |head: &str, body: &str| format!("when {head} {{\n    {body}\n}}\n");
    let accepted =
        |priority: u32, body: &str| handler(&format!("CLIENT_ACCEPTED priority {priority}"), body);
    let (read, store) = ("log local0. $v", "set v 1");
    for (source, reported) in [
        (
            handler("CLIENT_ACCEPTED", "pool $v")
                + &handler("HTTP_REQUEST", store)
                + &handler("HTTP_RESPONSE", read),
            vec![(2, 10)],
        ),
        (
            accepted(100, read) + &accepted(200, store) + &accepted(300, read),
            vec![(2, 17)],
        ),
        (
            handler("HTTP_REQUEST", store) + &handler("HTTP_RESPONSE", read),
            vec![],
        ),
    ] {
        assert_eq!(w210_positions(&source, "f5-irules"), reported, "{source}");
    }
}

/// #3397: a later event reads through a link, a computed name or a query.
#[test]
fn w211_a_read_that_does_not_name_the_variable_uses_the_store_3397() {
    let program = |store: &str, read: &str| {
        format!("when CLIENT_ACCEPTED {{\n    {store}\n}}\nwhen HTTP_REQUEST {{\n    {read}\n}}\n")
    };
    let unused = |source: &str| {
        diagnostics_at(source, "f5-irules", &["W211"])
            .iter()
            .any(|(_, _, code)| code == "W211")
    };
    for (store, read) in [
        ("set v a1", "upvar 0 v w; log local0. $w"),
        ("set v a1", "set n v; log local0. [set $n]"),
        ("set v a1", "log local0. [info vars]"),
        ("set v(k) a1", "log local0. [array get v]"),
        ("set v(k) a1", "log local0. [array names v]"),
        ("set v(k) a1", "log local0. [array size v]"),
        ("set v(k) a1", "log local0. [array exists v]"),
    ] {
        let source = program(store, read);
        assert!(!unused(&source), "{source}");
    }
    let source = program("set v a1", "log local0. a");
    assert!(unused(&source), "{source}");
}

/// A procedure whose name is computed is reported on as one with a name of its
/// own: what the file's other procedures are told stays the same (#3568). `r`
/// has the misspelling of Tcllib's `pki.tcl`.
#[test]
fn a_computed_definition_leaves_the_other_reports_alone_3568() {
    let others = "proc p {} {\n    set prefix 1\n    puts x\n}\n\
                  proc q {} {\n    set y 1\n    puts x\n    set y 2\n    puts $y\n}\n\
                  proc r {l} {\n    set qualifers [list]\n    if {$l ne {}} {lappend qualifiers $l}\n    \
                  puts x\n    return [list policy $qualifiers]\n}\n\
                  proc s {} {\n    set a abc\n    puts x\n    incr a\n    return $a\n}\n";
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for (computed, literal) in [
            (
                "foreach n {a b} {proc $n {} {return 1}}",
                "foreach n {a b} {proc a {} {return 1}}",
            ),
            (
                "proc def {n b} {uplevel 1 [list proc $n {} $b]}",
                "proc def {n b} {uplevel 1 [list proc a {} $b]}",
            ),
            (
                "proc def {n b} {proc $n {} $b}",
                "proc def {n b} {proc a {} $b}",
            ),
        ] {
            let reports = |definer: &str| {
                let found = diagnostics_at(&format!("{definer}\n{others}"), &dialect, &[]);
                found
                    .into_iter()
                    .filter(|(line, _, _)| *line > 1)
                    .collect::<Vec<_>>()
            };
            let found = reports(computed);
            for code in ["S100", "W210", "W211", "W220"] {
                assert!(
                    found.iter().any(|(_, _, reported)| reported == code),
                    "{dialect}: {code}: {computed}: {found:?}"
                );
            }
            assert_eq!(found, reports(literal), "{dialect}: {computed}");
        }
    }
}

/// A procedure whose name is computed does not cancel an `info exists` guard
/// (#3644). A computed `rename` or alias, and a procedure named `info`, do.
#[test]
fn a_computed_definition_keeps_an_existence_guard_3644() {
    let readers = |write: &str| {
        "proc p {b} {\n    if {$b ne {}} {W}\n    if {[info exists m]} {puts $m}\n}\n\
                   proc q {b} {\n    if {$b ne {}} {W}\n    if {![info exists m]} {return}\n    puts $m\n}\n\
                   proc r {b} {\n    if {$b ne {}} {W}\n    puts $m\n}\n"
        .replace('W', write)
    };
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for (definer, write, expected) in [
            ("proc mk {n} {proc $n {} {}}", "set m 1", &[13][..]),
            (
                "proc mk {} {proc [namespace current]::g {} {}}",
                "append m 1",
                &[13],
            ),
            ("proc mk {n} {rename $n old}", "set m 1", &[4, 9, 13]),
            (
                "proc mk {n} {interp alias {} $n {} set}",
                "set m 1",
                &[4, 9, 13],
            ),
            // The call on line 8 runs that procedure, which reads no `m`.
            ("proc info {args} {return 1}", "set m 1", &[4, 9, 13]),
        ] {
            let found = diagnostics_at(
                &format!("{definer}\n{}", readers(write)),
                &dialect,
                &["W210"],
            );
            let lines: Vec<_> = found
                .iter()
                .filter(|(_, _, code)| code == "W210")
                .map(|(line, _, _)| *line)
                .collect();
            assert_eq!(lines, expected, "{dialect}: {definer}: {found:?}");
        }
    }
}

/// A caught error gives `errorInfo` and `errorCode` a value (#3663). Each
/// reported read stops with `no such variable` in Tcl 8.5 to 9.1, and none of
/// the others does. Tcl 8.4 sets both at startup.
#[test]
fn a_caught_error_sets_the_error_variables_3663() {
    let read = "puts $errorInfo";
    let set = [
        "catch {error boom} msg; puts $errorCode",
        "if {[catch {error boom} msg]} {puts $errorInfo}",
        "set failed [catch {expr {1/0}}]; puts $errorInfo",
        "catch {catch {error a}}; puts $errorInfo",
        "catch {catch {error a}; puts $errorInfo}",
        "eval {catch {error a}}; puts $errorInfo",
        "namespace eval n {catch {error a}}; puts $errorInfo",
        "set s {error a}; catch $s; puts $errorInfo",
        "proc p {} {catch {error a}}; proc q {} {p}; q; puts $errorInfo",
        "foreach a {1 2} {catch {error a}; puts $errorInfo}",
        "unset -nocomplain errorInfo; catch {error a}; puts $errorInfo",
        "catch {string nosuch x}; puts $errorInfo",
        "package require tcltest\n\
         tcltest::test t {} {list [catch {expr 2/0}] $errorCode} {}",
    ];
    let absent = [
        "puts $errorInfo; catch {error a}",
        "catch {set y 1}; puts $errorInfo",
        "catch {return -code error a}; puts $errorInfo",
        "catch {string length a}; puts $errorInfo",
        "catch {expr {1 + 1}}; puts $errorInfo",
        "catch {error a}; unset errorInfo; puts $errorInfo",
        "if 0 {catch {error a}}; puts $errorInfo",
        "set a 0; if {$a} {catch {error a}}; puts $errorInfo",
        "set a 0; if {$a && [catch {error a}]} {}; puts $errorInfo",
        "proc p {} {catch {error a}}; puts $errorInfo",
        "after 1 {catch {error a}}; puts $errorInfo",
        "package require tcltest\n\
         tcltest::test t {} -body {catch {set y 1}; puts $errorCode}",
    ];
    let count = |source: &str, dialect: &str| {
        let found = diagnostics_at(source, dialect, &["W210"]);
        found.iter().filter(|(_, _, code)| code == "W210").count()
    };
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        for source in set {
            assert_eq!(count(source, &dialect), 0, "{dialect}: {source}");
        }
        for source in absent {
            let unset = source.contains("unset errorInfo");
            let expected = usize::from(release != "8.4" || unset);
            assert_eq!(count(source, &dialect), expected, "{dialect}: {source}");
        }
        if release != "8.4" && release != "8.5" {
            for (script, expected) in [
                (format!("try {{error a}} on error {{}} {{{read}}}"), 0),
                (format!("try {{error a}} finally {{{read}}}"), 0),
                (format!("try {{set y 1}} finally {{{read}}}"), 1),
            ] {
                assert_eq!(count(&script, &dialect), expected, "{dialect}: {script}");
            }
        }
    }
}

/// A command without effects in a bracket of `test` leaves the test's scripts
/// readable in the order they run (Tk's `winMsgbox.test`).
#[test]
fn a_bracket_without_effects_in_a_test_keeps_its_scripts_in_order_3663() {
    let test = |name: &str, body: &str, result: &str| {
        format!(
            "test {name} d -constraints win -setup {{unset -nocomplain info}} \
             -body {{{body}}} -result {result}\n"
        )
    };
    let count = |tests: &str| {
        let source = format!(
            "package require tcltest\nnamespace import ::tcltest::*\nset w [gets stdin]\n{tests}"
        );
        let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
        found.iter().filter(|(_, _, code)| code == "W210").count()
    };
    let set = "array set info $w; puts $info(k)";
    for result in [
        "ok",
        "[list ok [string repeat a 80]]",
        "[string repeat a 80]",
    ] {
        let both = test("a", set, "x") + &test("b", set, result);
        assert_eq!(count(&both), 0, "{result}");
        for absent in ["puts $info(k)", "puts $info(k); array set info $w"] {
            assert_eq!(count(&test("a", absent, result)), 1, "{result}: {absent}");
        }
    }
}
