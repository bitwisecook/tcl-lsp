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

//! Programs from which `tcl opt` once removed or moved a command that still
//! mattered, run beside their rewrite under each release's tclsh.

mod common;

use common::{run_tcl, run_tclsh_file, tclshs_from};
use std::path::Path;

/// Under every release from `since`, `source` prints `expected` and its
/// rewrite does all that `source` does. The rewrite holds `rewritten` (empty
/// where nothing need fire).
fn assert_rewrites(since: &str, cases: &[(&str, &str, &str)]) {
    for (series, tclsh) in tclshs_from(since) {
        let tclsh = Path::new(&tclsh);
        for (source, expected, rewritten) in cases {
            let original = run_tclsh_file(tclsh, source).expect("run original");
            assert!(original.success(), "tclsh{series}:\n{source}");
            assert_eq!(
                String::from_utf8_lossy(&original.stdout),
                *expected,
                "tclsh{series}:\n{source}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "full",
                "--dialect",
                &format!("tcl{series}"),
            ]);
            assert_eq!(
                run_tclsh_file(tclsh, &optimised).expect("run rewrite"),
                original,
                "tclsh{series}:\n{source}\n=>\n{optimised}"
            );
            assert!(
                optimised.contains(rewritten),
                "tcl{series}: expected `{rewritten}` in\n{optimised}"
            );
        }
    }
}

/// #3308: a script's result is its last command's.
#[test]
fn a_last_command_keeps_its_result() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {\n    set n 2\n    if {$n > 5} {puts x}\n}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {set n 2; if {$n < 5} {# none\n}}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {set n 2; if {$n < 5} {set m 4; while {0} {puts x}}}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {set n 2; switch $n {5 {puts x}}}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {set n 2; for {set i 0} {0} {incr i} {puts x}}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {catch {set n 2; if {0} {puts x}} m; return $m}\nputs <[p]>\n",
                "<>\n",
                "",
            ),
            (
                "proc p {} {set x 2; set n [expr {$x ? 116 : $n}]}\nputs <[p]>\n",
                "<116>\n",
                "",
            ),
            (
                "proc p {} {set n 2; if {$n > 5} {puts x}; return ok}\nputs <[p]>\n",
                "<ok>\n",
                "return ok",
            ),
        ],
    );
}

/// #3310: a store read by a store that stays, stays.
#[test]
fn a_dead_chain_goes_whole_or_not_at_all() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {b} {\n    if {0 + $b} {puts $b}\n    set a 1\n    set b $a\n    \
                 return ok\n}\nputs [p 1]\n",
                "1\nok\n",
                "",
            ),
            (
                "proc p {b} {\n    if {0 + $b} {puts $b}\n    set z 1; set a $z; set c $a; \
                 set b $c\n    return ok\n}\nputs [p 1]\n",
                "1\nok\n",
                "",
            ),
            (
                "proc p {} {set a 3; if {2} {incr a} else {return no}; return ok}\nputs [p]\n",
                "ok\n",
                "",
            ),
        ],
    );
}

/// #3312: an unreachable body that is a bare word leaves a word behind.
#[test]
fn an_unreachable_bare_body_stays_a_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {foreach i {1 2} {set b 5; set b 1; if {$b eq \"\"} break; puts $i}}\np\n",
                "1\n2\n",
                "",
            ),
            (
                "proc p {} {set b 5; set b 1; if {$b ne \"\"} {} else break\n return ok}\n\
                 puts [p]\n",
                "ok\n",
                "",
            ),
        ],
    );
}

/// #3334: the text of a body that takes its command's place.
#[test]
fn an_unwrapped_body_keeps_its_text() {
    assert_rewrites(
        "8.4",
        &[
            (
                "if {1} {puts a; # note}; puts b\n",
                "a\nb\n",
                "puts a; # note\n",
            ),
            ("if {1} {# note}; puts b\n", "b\n", "# note\n"),
            (
                "proc p {} {\n    if {1} {\n        puts \"a\n        b\"\n    }\n}\np\n",
                "a\n        b\n",
                "proc p {} {\n    puts \"a\n        b\"\n}",
            ),
            (
                "proc p {x} {\n    if {1} {\n        if {$x} {\n            puts a\n        }\n    \
                 }\n}\np 1\n",
                "a\n",
                "    if {$x} {\n        puts a\n    }\n",
            ),
        ],
    );
}

/// #3302: one frame in place of a frame for each call.
#[test]
fn a_loop_for_a_recursion_needs_no_frame_of_each_call() {
    let recurse = |body: &str, call: &str| {
        format!("proc f {{n}} {{\n    {body}\n    return [f [expr {{$n-1}}]]\n}}\nputs [{call}]\n")
    };
    for (body, expected) in [
        ("lappend acc $n; if {$n == 0} {return $acc}", "0\n"),
        ("if {$n == 0} {return [info exists k]}; set k 1", "0\n"),
        ("set a($n) 1; if {$n == 0} {return [array size a]}", "1\n"),
        (
            "if {$n == 3} {set k 1}; if {$n == 0} {return [catch {set k}]}",
            "1\n",
        ),
        ("if {$n == 0} {return [info level]}", "4\n"),
        ("if {$n == 0 || [info level] > 2} {return $n}", "1\n"),
        (
            "set k 1; if {$n == 0} {return [lsort [info locals]]}",
            "k n\n",
        ),
        (
            "set v q$n; if {$n == 0} {return [info exists q1]}; set $v 1",
            "0\n",
        ),
    ] {
        assert_rewrites("8.4", &[(&recurse(body, "f 3"), expected, "f [expr")]);
    }
    assert_rewrites(
        "8.4",
        &[
            (
                &recurse("if {$n == 1} break; if {$n == 0} {return x}", "catch {f 3}"),
                "1\n",
                "f [expr",
            ),
            (
                &recurse("set k [expr {$n * 2}]; if {$n == 0} {return $k}", "f 3"),
                "0\n",
                "while {1}",
            ),
            (
                "proc f {args} {if {[llength $args] == 0} {return e}; if {$args eq \"b c\"} \
                 {return no}; if {[llength $args] == 1} {return $args}; return [f {b c}]}\n\
                 puts [f 1 2]\n",
                "{b c}\n",
                "f {b c}",
            ),
            (
                &format!(
                    "set c info\n{}",
                    recurse("global c; if {$n == 0} {return [$c level]}", "f 3")
                ),
                "4\n",
                "f [expr",
            ),
        ],
    );
}

/// #3339: a `switch` is replaced by the body Tcl would run. A quoted clause
/// list with an escape is not that text, and an array element is a value, not
/// its spelling.
#[test]
fn a_switch_is_selected_by_what_it_reads() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set long 1; switch a \"a {puts \\$long}\"}\np\n",
                "1\n",
                "switch a",
            ),
            (
                "proc p {name} {set kind(q) 0; switch -exact -- $kind($name) \
                 {0 {puts zero} default {puts d}}}\np q\n",
                "zero\n",
                "switch -exact",
            ),
        ],
    );
}
