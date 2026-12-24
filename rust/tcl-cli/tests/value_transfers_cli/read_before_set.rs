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
        let after = "proc p {line} {\n    puts [list [eval {if {[regexp {(a)} $line -> start]} {}; puts $start}] [set dummy 1]]\n}\np b\n";
        assert_eq!(w210_positions(after, &dialect), [(2, 67)], "{dialect}");
        let unmatched =
            "proc p {line} {\n    regexp {a} $line m\n    puts [list $m [set n 1]]\n}\np b\n";
        assert_eq!(w210_positions(unmatched, &dialect), [(3, 16)], "{dialect}");
        let rebound = "proc noout args {return 1}\nset target noout\ninterp alias {} regexp {} $target\nproc p {line} {\n    while {[regexp {(a)} $line -> start]} {\n        set start [lindex $start 0]\n        break\n    }\n}\np abc\n";
        assert_eq!(w210_positions(rebound, &dialect), [(6, 27)], "{dialect}");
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
    assert_eq!(w210_positions(rebound, "tcl8.4"), NONE);
    assert_eq!(w210_positions("incr z\n", "tcl8.4"), [(1, 1)]);
    assert_eq!(w210_positions("incr z\n", "tcl8.5"), NONE);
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
