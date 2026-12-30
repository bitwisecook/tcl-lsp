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

//! W210 in ordinary scripts and procedures: word order, helper writes, caught failures and command identity.

use super::*;

const NONE: [(u64, u64); 0] = [];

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

#[test]
fn w210_ordered_reads_keep_bound_array_indices_3121() {
    for release in RELEASES {
        let dialect = format!("tcl{release}");
        let source = "set k 1\nputs [set a($k) 1]\n";
        assert!(w210_positions(source, &dialect).is_empty(), "{dialect}");
        // tclsh 8.4: `incr` fails on an element that is not set.
        let counts = "proc p {} {\n    set key a\n    puts [incr cnt($key)]\n}\np\n";
        let expected: &[_] = if release == "8.4" { &[(3, 16)] } else { &[] };
        assert_eq!(w210_positions(counts, &dialect), expected, "{dialect}");
        let source = "puts [set a($k) 1]\nset k 1\n";
        assert_eq!(w210_positions(source, &dialect), [(1, 13)], "{dialect}");
        let same_call = "puts [list $k [set a($k) 1] [set k 1]]\n";
        assert_eq!(w210_positions(same_call, &dialect), [(1, 12)], "{dialect}");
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
    let early = split("puts [list $from]\n        foreach {from to} $submatch break");
    let first_pass = split("foreach from $submatch {puts $z; set z $from}");
    let conditional = split("foreach from $submatch {if {$from eq {}} {set z 1}}\n        puts $z");
    let empty = split("foreach {from to} {} break\n        puts $from");
    let guarded = split("while {[info exists z]} {set z 1}\n        puts $z");
    check_w210(&[
        (bound, vec![]),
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
            split("for {set i 0} {$i < 1} {incr i} {set z 1}\n        puts $z"),
            vec![],
        ),
        (
            split("set l {}\n        foreach x $l {set z 1}\n        puts $z"),
            vec![(6, 14)],
        ),
        (
            split("set go 0\n        for {} {$go} {} {foreach x {1 2} {set z 1}}\n        puts $z"),
            vec![(6, 14)],
        ),
        (
            split("foreach from $submatch {puts $z$from}"),
            vec![(4, 38)],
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
    for unrelated in [
        "set i [interp create]\ninterp alias $i add {} ::demo",
        "set calls 0\ntrace add variable calls write {apply {args {}}}",
        "namespace eval m {namespace export add; namespace ensemble create}",
    ] {
        cases.push((demo("puts $g1", unrelated), vec![]));
    }
    check_w210(&cases);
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
    assert_eq!(w210_positions(before_read, "tcl8.6"), NONE);
    assert_eq!(w210_positions(after_read, "tcl8.6").len(), 1);
    assert_eq!(w210_positions(after_unset, "tcl8.6").len(), 1);
}

#[test]
fn w210_distinguishes_an_existence_query_in_a_frozen_loop_2954() {
    let script = "proc p {opt} {\n    if {$opt eq \"m\"} {set x 1}\n    \
                  while {[set err [gets stdin l]]} { if {[info exists x]} { break } }\n}\n";
    assert_eq!(w210_positions(script, "tcl8.6"), NONE);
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
    assert_eq!(w210_positions(&source(present, "puts $x"), "tcl8.6"), NONE);
}

/// The shapes #2845, #2871 and #2885 fixed that had no test of their own.
/// Pinned tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree on each, with
/// `foo` defined outside the file as `proc foo {} { set ::g 7 }`:
///
/// - a `global` array and a helper that `uplevel 1 {set a(j) 1}`s both print
///   `1` (#2845);
/// - the loop that sets `g` on one branch before the read, after `foo`,
///   prints `7` then `1`; the same loop in a procedure after `foo` raises
///   `can't read "g": no such variable` at `puts $g` (#2871).
#[test]
fn w210_shapes_the_five_fixes_left_untested() {
    let w210 = |source: &str, dialect: &str| -> Vec<(u64, u64)> {
        diagnostics_at(source, dialect, &[])
            .into_iter()
            .filter(|(_, _, code)| code == "W210")
            .map(|(line, column, _)| (line, column))
            .collect()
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
    ];
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in &cases {
            assert_eq!(w210(source, dialect), *expected, "{dialect}: {source}");
        }
    }
}
