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

//! W210, W211 and W213 around scripts known only when they run: scripts handed to the event loop, run-time bodies, caught scripts and commands whose own words fail.

use super::*;
use crate::unit_support::builders::analyse;

/// The text each diagnostic of `code` underlines, in source order.
fn underlined(src: &str, dialect: &str, code: DiagCode) -> Vec<String> {
    let mut spans: Vec<_> = analyse(src, dialect)
        .diagnostics
        .iter()
        .filter(|d| d.code == code)
        .map(|d| d.span)
        .collect();
    spans.sort_by_key(|span| span.start());
    spans
        .iter()
        .map(|span| src[span.as_range()].to_owned())
        .collect()
}

fn check(code: DiagCode, cases: &[(&str, &[&str])]) {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (src, expected) in cases {
            assert_eq!(
                underlined(src, dialect, code),
                *expected,
                "{dialect}: {src}"
            );
        }
    }
}

/// tclsh 8.6.18 and 9.0.5: each call fails with `can't read "a": no such
/// variable`, or runs where nothing is underlined.
#[test]
fn w210_a_command_that_rewrites_its_variable_needs_it_set_3575() {
    check(
        DiagCode::W210,
        &[
            ("lset a 0 1", &["a"]),
            ("proc p {} {lset a 0 1; puts $a}", &["a"]),
            ("proc p {} {append a; puts $a}", &["a"]),
            ("proc p {} {catch {lset a 0 1}}", &["a"]),
            ("proc p {} {set r [lset a 0 1]; return $r}", &["a"]),
            ("proc p {} {set r [if 1 {lset a 0 1}]; puts $a}", &["a"]),
            ("proc p {} {set r [if 1 {append a}]; puts $a}", &["a"]),
            (
                "proc p {v} {if {$v} {set a {1 2}}; lset a 0 1; return $a}",
                &["a"],
            ),
            ("proc p {} {lset a(1) 0 1}", &["a(1)"]),
            ("proc p {} {upvar x a; lset a 0 1; return $a}", &[]),
            ("proc p {} {global a; lset a 0 1; return $a}", &[]),
            ("proc p {} {set a {1 2}; lset a 0 1; return $a}", &[]),
            ("proc p {l} {foreach x $l {lappend a $x}; lset a 0 1}", &[]),
            ("proc p {} {if {[info exists a]} {lset a 0 1}}", &[]),
            ("proc p {} {expr {[info exists a] ? [lset a 0 1] : 0}}", &[]),
            (
                "proc p {} {set r [expr {[info exists a] ? [lset a 0 1] : 0}]}",
                &[],
            ),
            ("proc p {} {array set a {1 2}; lset a(1) 0 1}", &[]),
        ],
    );
}

#[test]
fn w210_a_command_that_creates_its_variable_needs_nothing_set() {
    check(
        DiagCode::W210,
        &[
            ("lappend a\nputs $a", &[]),
            ("proc p {} {lappend a; return $a}", &[]),
            ("proc p {} {lappend a 1; append e x; incr b}", &[]),
            (
                "proc p {} {dict set c 1 2; dict lappend d 1 2; dict incr f 1}",
                &[],
            ),
            ("proc p {} {dict unset a 1; puts $a}", &[]),
            (
                "package require struct::set\nproc p {} {struct::set add a {1 2}; struct::set include b 2}",
                &[],
            ),
        ],
    );
    let incr = "proc p {} {incr a; puts $a}";
    assert_eq!(underlined(incr, "tcl8.4", DiagCode::W210), ["a"]);
    assert_eq!(underlined(incr, "tcl8.5", DiagCode::W210), [""; 0]);
    for src in ["proc p {} {lpop a}", "proc p {} {ledit a 0 0 x}"] {
        assert_eq!(underlined(src, "tcl9.0", DiagCode::W210), ["a"], "{src}");
    }
}

/// `never` links the name and leaves it unset; a dictionary that is not set
/// fails the call before its body runs.
#[test]
fn w210_a_call_that_fails_or_only_links_sets_nothing_3575() {
    check(
        DiagCode::W210,
        &[
            (
                "proc never {v} {upvar 1 $v x; return 1}\nproc p {} {never a; puts $a}",
                &["$a"],
            ),
            (
                "proc never {v} {upvar 1 $v x; return 1}\nproc p {} {set r [never a]; puts $a}",
                &["$a"],
            ),
            (
                "proc p {} {catch {dict with d {set a 1}}; puts $a}",
                &["d", "$a"],
            ),
            (
                "proc p {} {set r [catch {dict with d {set a 1}}]; puts $a}",
                &["d", "$a"],
            ),
            ("proc p {} {dict with d {puts $a}}", &["d"]),
            ("proc p {d} {dict with d {}; puts $a}", &[]),
            ("proc p {} {set d [helper]; dict with d {}; puts $a}", &[]),
            ("proc p {} {upvar x d; dict with d {}; puts $a}", &[]),
            ("proc p {} {helper d; dict with d {}; puts $a}", &[]),
        ],
    );
}

/// tclsh 8.6.18: `puts $x` runs where the check passes, and each underlined
/// read fails with `can't read "x": no such variable`.
#[test]
fn w210_an_existence_check_after_an_unset_answers_for_what_follows_it() {
    let checked = [
        ("unset x; if {[info exists x]} {puts $x}", &[][..]),
        ("catch {unset x}; if {[info exists x]} {puts $x}", &[]),
        (
            "catch {unset x}; if {![info exists x]} {return}; puts $x",
            &[],
        ),
        ("unset x; if {[info exists x] && $x} {puts $x}", &[]),
        ("unset x; return [expr {[info exists x] ? $x : 0}]", &[]),
        (
            "unset x; set y [expr {[info exists x] ? $x : 0}]; return $y",
            &[],
        ),
        ("unset x; expr {[info exists x] ? $x : 0}", &[]),
        ("unset x; while {[info exists x]} {puts $x; unset x}", &[]),
        ("unset x; return [expr {$x ? [info exists x] : 0}]", &["$x"]),
        ("if {[info exists x]} {unset x; puts $x}", &["$x"]),
        ("unset x; if {[info exists x]} {unset x; puts $x}", &["$x"]),
        (
            "unset x; catch {expr {[info exists x] + [error e]}}; puts $x",
            &["$x"],
        ),
        ("eval $::s; eval {unset x}; puts $x", &["$x"]),
    ];
    let sources: Vec<_> = checked
        .iter()
        .map(|(body, _)| format!("proc p {{}} {{set x 1; {body}}}"))
        .collect();
    let expected = checked.iter().map(|(_, at)| *at);
    let cases: Vec<_> = sources.iter().map(String::as_str).zip(expected).collect();
    check(DiagCode::W210, &cases);
}

/// What a run-time script set in the pass of a loop before no longer matters
/// after an `unset`. tclsh 8.6.18: `can't read "f": no such variable`.
#[test]
fn w210_an_unset_ends_what_a_run_time_script_may_have_set_3574() {
    crate::install_surfaces();
    for unset in ["catch {unset f}", "unset -nocomplain f"] {
        for run in [
            "set r [switch $t $body]",
            "switch $t $body",
            "set r [if {$t} $body]",
        ] {
            for (body, expected) in [
                (format!("{unset}; puts $f; {run}"), &["$f"][..]),
                (format!("{unset}; {run}; puts $f"), &[]),
            ] {
                for src in [
                    format!("proc m {{n t body}} {{\n{body}\n}}"),
                    format!("proc m {{n t body}} {{\nwhile {{[incr n -1]}} {{{body}}}\n}}"),
                ] {
                    assert_eq!(
                        underlined(&src, "tcl8.6", DiagCode::W210),
                        expected,
                        "{src}"
                    );
                }
            }
        }
    }
    check(
        DiagCode::W210,
        &[
            (
                "proc m {t b} {set r [switch $t $b]; catch {helper; unset f}; puts $f}",
                &[],
            ),
            (
                "proc m {t b} {set r [switch $t $b]; catch {unset g f}; puts $f; switch $t $b}",
                &[],
            ),
            (
                "proc m {n t b} {foreach i $n {catch {unset f}; if {[info exists f]} {puts $f}; lappend f 1; puts $f; switch $t $b}}",
                &[],
            ),
        ],
    );
}

/// The result of the `catch` says whether its script came to the `set`.
#[test]
fn w210_a_branch_on_a_result_speaks_for_what_was_set_with_it() {
    check(
        DiagCode::W210,
        &[
            (
                "proc p {f} {set rc [catch {set fd [open $f]}]; if {!$rc} {close $fd}}",
                &[],
            ),
            (
                "proc p {f} {set rc [catch {set fd [open $f]}]; if {$rc} {return}; close $fd}",
                &[],
            ),
            (
                "proc p {f} {set rc [catch {set fd [open $f]} e]; if {$rc} {error $e} else {close $fd}}",
                &[],
            ),
            (
                "proc p {f} {set rc [catch {set fd [open $f]}]; close $fd}",
                &["$fd"],
            ),
        ],
    );
}

/// tclsh 8.6.18 runs each without an error: `p` is set before anything in the
/// script can fail.
#[test]
fn w210_a_caught_script_sets_what_it_starts_with_3559() {
    check(
        DiagCode::W210,
        &[
            (
                "proc q {x} {catch {set p 1; if {$x} {puts a}}; list $p}",
                &[],
            ),
            (
                "proc q {x} {catch {set p 1; if {$x} {puts [string length a]}}; list $p}",
                &[],
            ),
            (
                "proc q {x} {catch {set p 1; while {$x} {puts a; break}}; list $p}",
                &[],
            ),
            (
                "proc q {x} {catch {set p 1; foreach q $x {puts $q}}; list $p}",
                &[],
            ),
            (
                "proc q {x} {catch {set p 1; if {$x} {puts a}} e; list $p}",
                &[],
            ),
            (
                "proc clock {a} {}\nproc q {x} {catch {set p 1; if {$x} {puts [clock a]}} e; list $p}",
                &[],
            ),
            (
                "proc q {x} {catch {if {$x} {puts a}; set p 1}; list $p}",
                &["$p"],
            ),
        ],
    );
}

#[test]
fn w210_a_loop_sets_what_its_body_does_whatever_the_body_calls() {
    let helper = "proc g {x} {return $x}\n";
    crate::install_surfaces();
    for body in [
        "foreach x $l {lappend s [g $x]}; foreach x $s {puts $x}",
        "foreach x $l {set s [g $x]}; foreach z $s {}",
        "foreach x $l {set s [g $x]}; if {$s} {puts a}",
        "foreach x $l {g $x; set s $x}; foreach z $s {}",
        "while {$l} {set s 1; set l 0}; return $s",
        "while {[gets $l line] >= 0} {set s $line}; puts $s",
        "while 1 {set s 1; if {$l} break}; puts $s",
        "for {set i 0} {$i < $l} {incr i} {set s $i}; puts $s",
    ] {
        for name in ["f", "::c::f"] {
            let src = format!("{helper}proc {name} {{l}} {{{body}}}");
            assert_eq!(underlined(&src, "tcl8.6", DiagCode::W210), [""; 0], "{src}");
        }
    }
}

#[test]
fn w211_a_script_for_the_global_frame_uses_its_variables() {
    check(
        DiagCode::W211,
        &[
            ("set t 1\nafter 0 {puts $t}", &[]),
            ("set t 1\nafter 0 {puts $::t}", &[]),
            ("set t 1\nafter 0 {after 0 {puts $t}}", &[]),
            ("set t 1\nafter idle [list puts $t]", &[]),
            ("set t 1\nfileevent stdin readable {puts $t}", &[]),
            ("set t 1\nuplevel #0 {puts $t}", &[]),
            ("set t 1\nproc p {} {uplevel #0 {puts $t}}", &[]),
            ("set t 1\nproc p {} {after 0 {puts $t}}", &[]),
            ("set t 1\ntrace add variable x write {puts $t;#}", &[]),
            ("set t 1\nafter 0 {puts a}", &["t"]),
            ("proc p {} {set t 1; after 0 {puts $t}}", &["t"]),
        ],
    );
}

/// Text in brackets is not a slice of the document, so the word is reported.
#[test]
fn w211_a_script_handed_over_in_brackets_is_reported_at_its_word() {
    let helper = "proc w {s} {uplevel 1 $s}\n";
    crate::install_surfaces();
    for (rest, expected) in [
        ("proc p {} {puts [w {set x 1}]}", &["[w {set x 1}]"][..]),
        (
            "proc p {} {puts [w {puts [w {set x 1}]}]}",
            &["[w {puts [w {set x 1}]}]"],
        ),
        ("proc p {} {puts [w {set x 1; puts $x}]}", &[]),
        ("proc p {} {upvar 1 a b; set b(1) [foo [set x 1]]}", &[]),
        (
            "proc p {} {upvar 1 a b; set b(1) [foo \\\n [set x 1]]}",
            &[],
        ),
    ] {
        let src = format!("{helper}{rest}");
        assert_eq!(
            underlined(&src, "tcl8.6", DiagCode::W211),
            expected,
            "{src}"
        );
    }
}

/// The value of `$s` may name any variable of the procedure.
#[test]
fn w211_a_computed_script_in_an_expression_may_read_any_variable() {
    crate::install_surfaces();
    for script in [
        "if {[eval $s]} {puts a}",
        "while {[eval $s]} {puts a}",
        "for {} {[uplevel 0 $s]} {} {puts a}",
        "if {[set $s]} {puts a}",
        "puts [expr {[subst $s]}]",
        "expr $s",
    ] {
        let src = format!("proc p {{s}} {{set t 1; {script}}}");
        assert!(
            underlined(&src, "tcl8.6", DiagCode::W211).is_empty(),
            "{src}"
        );
    }
}

/// `puts $o` fails before `puts` runs, so nothing after its words looks at a
/// variable.
#[test]
fn w211_a_command_whose_words_fail_uses_nothing_itself() {
    check(
        DiagCode::W211,
        &[
            ("set t 1\nputs $o", &["t"]),
            ("set t 1\nset y $o", &["t"]),
            ("set t 1\nputs [string length $o]", &["t"]),
            ("set t 1\nputs [string length $t] $o", &[]),
            ("proc f {} {puts a}\nset t 1\nputs $o", &["t"]),
        ],
    );
}

#[test]
fn w211_a_computed_procedure_name_hides_no_other_answer_3568() {
    let made = "foreach n {a b} {proc $n {} {return 1}}\n";
    crate::install_surfaces();
    for (rest, expected) in [
        ("proc q {} {set t 1; puts x}", &["t"][..]),
        ("set t [clock seconds]", &["t"]),
        (
            "proc q {l} {foreach v $l {set last $v}; return $l}",
            &["last"],
        ),
        (
            "proc q {} {global t; set t 1; upvar 1 x y; set y 2; variable z; set z 3}",
            &[],
        ),
        (
            "proc q {} {set t 1; foreach v [info locals] {puts [set $v]}}",
            &[],
        ),
        (
            "proc q {} {set t 1; h}\nproc h {} {upvar 1 t t; puts $t}",
            &[],
        ),
        ("set t 1\nproc q {} {puts $::t}", &[]),
        ("set auto_path 1\nset tcl_precision 3", &[]),
        ("proc q {} {set t 1; subst {$t}}", &[]),
        ("proc q {} {set t 1; eval $::s}", &[]),
        ("proc q {b} {set t 1; switch $b $b}", &[]),
        ("proc q {b} {set t 1; switch $b {a {eval $b}}}", &[]),
        ("proc q {b} {set t 1; switch $b {a {puts x}}}", &["t"]),
        ("set t 1\nsource a.tcl", &[]),
        ("proc q {l} {set last 1; return $l}", &["last"]),
        (
            "proc set {a b} {upvar 1 $a x}\nproc q {} {set t 1; return 1}",
            &[],
        ),
    ] {
        let src = format!("{made}{rest}");
        assert_eq!(
            underlined(&src, "tcl8.6", DiagCode::W211),
            expected,
            "{src}"
        );
    }
}
