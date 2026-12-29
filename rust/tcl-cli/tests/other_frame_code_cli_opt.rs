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

//! `tcl opt` around code that runs in another frame and touches the names of
//! this one: a procedure or a lambda a nested script calls, a `-command`
//! prefix, an `uplevel #N` body (#3347), a lambda no summary covers
//! (#3297), and a link to a global (#3436).

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};

const PROCEDURES: &str = "\
proc gset {} {set ::n 5; return 1}
proc gread {} {return $::n}
proc up {} {upvar 1 n x; incr x; return 1}
proc up2 {} {upvar 2 n x; incr x; return 1}
proc drop {} {uplevel 1 {unset n}; return 1}
proc cmp {a b} {upvar 1 n x; incr x; string compare $a $b}
proc show {a b} {upvar 1 n x; puts $x; string compare $a $b}
proc pure {a b} {string compare $a $b}
proc elsewhere {} {set a 1; set r [uplevel #0 {set a 2}]; puts $a$r}
proc relink {} {set a 1; upvar 0 a b; set b 2; puts $a}
";

/// The store before `used`, the read after it and the later store.
fn around(used: &str) -> [String; 2] {
    let body = format!("set n 1; {used}; puts [catch {{set n}} m]$m; set n 7; puts $n");
    [
        format!("{PROCEDURES}{body}\n"),
        format!("{PROCEDURES}proc p {{}} {{{body}}}\nset n 3\np\nputs [catch {{set n}} m]$m\n"),
    ]
}

/// #3347
#[test]
fn a_nested_call_touches_the_names_its_code_reaches() {
    for (series, tclsh) in tclshs_from("8.5") {
        for called in [
            "eval {gset}",
            "eval {gread}",
            "eval {up}",
            "catch {drop}",
            "if 1 {up}",
            "foreach q 1 {gset}",
            "expr {[gset] + 1}",
            "apply {{} {up2}}",
            "apply {{} {gread}}",
            "apply {{} {upvar 1 n x; incr x}}",
            "apply {{} {uplevel 1 {incr n}}}",
            "apply {{} {apply {{} {gset}}}}",
            "uplevel #0 {set n 5}",
            "uplevel #0 {up}",
            "uplevel #1 {incr n}",
            "namespace eval :: {set n 5}",
            "namespace eval k {incr n}",
            "lsort -command cmp {b a}",
            "lsort -command show {b a}",
        ] {
            for used in [
                format!("puts [catch {{{called}}} m]$m"),
                format!("catch {{puts [{called}]}}"),
                format!("if {{[catch {{{called}}}]}} {{puts y}}"),
            ] {
                for source in around(&used) {
                    rewrite_behaves_alike(&source, series, &tclsh);
                }
            }
        }
        for called in [
            "eval {gset}",
            "eval {up}",
            "apply {{} {up2}}",
            "uplevel #0 {up}",
        ] {
            for used in [
                format!("puts [{called}]"),
                format!("if {{[{called}]}} {{puts y}}"),
            ] {
                for source in around(&used) {
                    rewrite_behaves_alike(&source, series, &tclsh);
                }
            }
        }
    }
}

/// #3297
#[test]
fn an_applied_lambda_may_read_a_name_no_summary_states() {
    for (series, tclsh) in tclshs_from("8.5") {
        for body in [
            "set x 1; apply {{} {h2}}; set x 5; puts $x",
            "set x 3; set n x; apply {{n} {upvar 1 $n v; puts $v}} $n",
            "set f {{} {upvar 1 x v; puts $v}}; set x 3; apply $f",
            "set x 3; apply $g",
        ] {
            let source = format!(
                "proc h2 {{}} {{upvar 2 x v; puts $v}}\n\
                 proc p {{g}} {{{body}}}\np {{{{}} {{upvar 1 x v; puts $v}}}}\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3507
#[test]
fn a_call_in_an_expression_or_template_reaches_its_callers() {
    for (series, tclsh) in tclshs_from("8.5") {
        for word in ["expr {[%] + 1}", "subst {[%]}", "expr {1 ? [%] : 0}"] {
            for called in ["gset", "gread", "global n; incr n", "expr {[gset] + 1}"] {
                let word = word.replace('%', called);
                for body in [
                    format!("puts [{word}]"),
                    format!("set r [{word}]"),
                    format!("if {{[{word}] ne \"q\"}} {{puts y}}"),
                    format!("return [{word}]"),
                ] {
                    let source = format!(
                        "{PROCEDURES}proc w {{}} {{{body}}}\n\
                         set n 1\nw\nputs $n\nset n 7\nputs $n\n"
                    );
                    rewrite_behaves_alike(&source, series, &tclsh);
                }
            }
        }
    }
}

/// #3436
#[test]
fn a_global_written_through_any_link_is_seen() {
    for (series, tclsh) in tclshs_from("8.5") {
        for link in [
            "upvar 0 ::n m",
            "upvar 0 $t m",
            "upvar 0 a b; upvar 0 ::n m",
            "variable n; upvar 0 n m",
            "upvar #0 n k; upvar 0 k m",
            "upvar #0 n m",
            "namespace upvar :: n m",
        ] {
            for call in [
                "f ::n",
                "g",
                "set z [f ::n]",
                "if {[f ::n] > 3} {puts y}",
                "if {[catch {f ::n}]} {puts c}",
                "set rc [catch {g} e]",
                "puts [eval {f ::n}]",
            ] {
                let source = format!(
                    "proc f {{t}} {{{link}; set m 77}}\nproc g {{}} {{f ::n}}\n\
                     set n 41\n{call}\nputs $n\nset n 3\nputs $n\n"
                );
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}

/// A script at the global frame is read inside brackets and conditions too
/// (#3407).
#[test]
fn a_global_store_that_a_bracketed_global_script_reads_is_kept() {
    for (series, tclsh) in tclshs_from("8.4") {
        for body in [
            "set z [uplevel #0 {expr {$x + 1}}]; return $z",
            "return [uplevel #0 {format $x}]",
            "return [uplevel #0 {expr {[set x] + 1}}]",
            "return [uplevel #0 {uplevel #0 {incr x}}]",
            "return [uplevel #0 [list uplevel #0 {format $x}]]",
            "return [namespace eval :: {format $x}]",
            "if {[uplevel #0 {expr {$x > 1}}]} {return big}; return small",
            "while {[uplevel #0 {expr {$x < 1}}]} {}; return ok",
        ] {
            let source = format!("proc p {{}} {{{body}}}\nset x 5\nputs [p]\nset x 6\nputs $x\n");
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// Code that touches no name of this frame keeps no store.
#[test]
fn harmless_code_in_another_frame_keeps_no_store() {
    for used in [
        "puts [lsort -command pure {b a}]",
        "puts [apply {{a} {expr {$a + 1}}} 2]",
        "puts [eval {pure a b}]",
        "puts [uplevel #0 {set other 1}]",
        "apply {{a} {puts $a}} 2",
        "relink",
        "elsewhere",
    ] {
        let source = format!("{PROCEDURES}proc p {{}} {{set n 1; {used}; set n 5; puts $n}}\np\n");
        let optimised = statements_of(&opt_under(&source, "8.6"));
        assert!(!optimised.contains("set n 1"), "{optimised}");
    }
}

/// A store that code in another frame reads is not reported dead.
#[test]
fn a_store_read_from_another_frame_is_not_dead() {
    for (used, dead) in [
        ("puts [lsort -command show {b a}]", false),
        ("apply $f", false),
        ("puts [lsort -command pure {b a}]", true),
    ] {
        let source = format!("{PROCEDURES}proc p {{f}} {{set n 1; {used}; set n 7; puts $n}}\n");
        let found = diagnostics_at(&source, "tcl8.6", &["W220"])
            .iter()
            .any(|(_, _, code)| code == "W220");
        assert_eq!(found, dead, "{used}");
    }
}
