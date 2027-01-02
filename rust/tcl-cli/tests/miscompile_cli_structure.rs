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

/// #3422: a store that stays for a rewrite in its own procedure keeps what it
/// reads, and a rewrite in another procedure keeps nothing.
#[test]
fn a_rewrite_in_another_procedure_keeps_no_store() {
    assert_rewrites(
        "8.5",
        &[(
            "proc p1 k {set j 1; set k $j; return [expr {0 || $k}]}\n\
             proc p2 k {set j 1; set k $j; return z}\nputs [p1 3][p2 3]\n",
            "1z\n",
            "proc p2 k {; ; return z}",
        )],
    );
}

/// #3423: `expr` joins its words, so a braced one is read wherever it stands.
#[test]
fn a_braced_word_of_a_joined_expression_is_read() {
    for (value, expected) in [
        ("[expr {$k} + 1]", "2"),
        ("[expr 1 + {$k}]", "2"),
        ("[expr {$k} + {$k}]", "2"),
        ("[expr $j + {$k}]", "5"),
        ("[expr {$k} * $j + {$k}]", "5"),
        ("[string length x[expr {$k} + 1]]", "2"),
        ("$a([expr {$k} + 1])", "two"),
        ("[expr {[string length $k]} + 1]", "2"),
    ] {
        for tail in [
            format!("puts {value}"),
            format!("return [puts {value}]"),
            format!("set r [list {value}]\n    puts $r"),
        ] {
            let source = format!(
                "proc p {{k j}} {{\n    set a(2) two\n    if {{$k == 0}} {{return 0}}\n    \
                 set k 1\n    {tail}\n}}\np 33 4\n"
            );
            assert_rewrites("8.4", &[(&source, &format!("{expected}\n"), "")]);
        }
    }
}

/// #3464: a store read only in an expression inside an array index.
#[test]
fn an_expression_in_an_array_index_is_read() {
    let program = |last: &str| {
        format!("proc p {{}} {{array set a {{1 x}}; set k 1; {last}; return $k}}\nputs [p]\n")
    };
    for last in [
        "return -code ok $a([expr {$k}])",
        "return -code ok x$a([expr {$k}])",
        "return -code ok \"$a([expr {$k} + 0])\"",
        "return -code ok $a([expr {$k}])$k",
    ] {
        let expected = match last {
            _ if last.contains("ok x") => "xx\n",
            _ if last.ends_with("$k") => "x1\n",
            _ => "x\n",
        };
        assert_rewrites("8.4", &[(&program(last), expected, "")]);
    }
}

/// #3463: a brace, `#`, `;` or newline in a quoted word or a `subst` template
/// is text, so a command after it runs.
#[test]
fn a_command_after_a_brace_or_hash_in_a_string_is_seen() {
    let program = |body: &str| format!("proc p {{}} {{set i 0; {body}; puts $i}}\np\n");
    for (body, expected) in [
        ("puts \"x {[incr i]}\"", "x {1}\n1\n"),
        ("puts \"# [incr i]\"", "# 1\n1\n"),
        ("puts \"a; # [incr i]\"", "a; # 1\n1\n"),
        ("puts \"a;{[incr i]}\"", "a;{1}\n1\n"),
        ("puts \"a\n# [incr i]\"", "a\n# 1\n1\n"),
        ("set z \"k {[incr i]}\"; puts $z", "k {1}\n1\n"),
        ("if {\"x {[incr i]}\" eq \"x {1}\"} {puts y}", "y\n1\n"),
        ("foreach e \"x {[incr i]}\" {puts $e}", "x\n1\n1\n"),
        ("puts [string length \"x {[incr i]}\"]", "5\n1\n"),
        ("subst {x {[incr i]}}", "1\n"),
        ("subst {# [incr i]}", "1\n"),
        ("subst {x {y [set i 7]}}", "7\n"),
        (
            "array set b {1 z}; subst -nocommands {a {$b([incr i])}}",
            "1\n",
        ),
        ("puts {x {[incr i]}}", "x {[incr i]}\n0\n"),
    ] {
        assert_rewrites("8.4", &[(&program(body), expected, "")]);
    }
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

/// An `uplevel` body keeps its place, and one several callers share is not
/// rewritten for one of them.
#[test]
fn an_inlined_uplevel_body_keeps_its_text() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc P {body} {uplevel 1 $body}\nproc q {} {P {set k 1; puts $k}}\nq\n",
                "1\n",
                "",
            ),
            (
                "proc P {body} {uplevel 1 $body}\nproc q {} {P {if {1} {puts hi}}}\nq\n",
                "hi\n",
                "",
            ),
            (
                "proc show {} {uplevel 1 {puts $k}}\nproc q {} {set k 1; show}\nproc r {} {set k 2; show}\nq; r\n",
                "1\n2\n",
                "",
            ),
            (
                "proc show {} {uplevel 1 {if {$k > 3} {puts big} else {puts small}}}\nproc q {} {set k 1; show}\nproc r {} {set k 5; show}\nq; r\n",
                "small\nbig\n",
                "",
            ),
        ],
    );
}

/// #3302: what a call hands back or sees through another procedure needs a frame
/// of its own.
#[test]
fn a_recursion_that_shows_its_frames_keeps_them() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}\nputs [catch {foreach i {1 2} {f 2; puts $i}} m]:$m\n",
                "1:invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return -code return x}; return [f [expr {$n-1}]]}\nproc g {} {f 2; return after}\nputs [g]\n",
                "after\n",
                "",
            ),
            (
                "proc h {} {return [info level]}\nproc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}\nputs [f 3]\n",
                "5\n",
                "",
            ),
            (
                "set k 0\nproc f {n} {if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nf 2; puts $k\n",
                "2\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [subst {$k}]}; set k 1; return [f [expr {$n-1}]]}\nputs [catch {f 2} m]:$m\n",
                "1:can't read \"k\": no such variable\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [expr \\$k+1]}; set k 1; return [f [expr {$n-1}]]}\nputs [catch {f 2} m]:$m\n",
                "1:can't read \"k\": no such variable\n",
                "",
            ),
            (
                "proc h {} {return -code break}\nproc f {n} {if {$n == 1} {h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nputs [catch {f 2} m]:$m\n",
                "1:invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 1} {::break}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nputs [catch {f 2} m]:$m\n",
                "1:invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc cmp {a b} {upvar k k; if {[info exists k]} {return -1}; return [string compare $a $b]}\nproc f {n} {set r [lsort -command cmp {b a}]; set k 1; if {$n == 0} {return $r}; return [f [expr {$n-1}]]}\nputs [f 1]\n",
                "a b\n",
                "",
            ),
            (
                "proc h {} {upvar 1 k k; return [info exists k]}\ninterp alias {} hh {} h\nproc f {n} {set r [hh]; set k 1; if {$n == 0} {return $r}; return [f [expr {$n-1}]]}\nputs [f 1]\n",
                "0\n",
                "",
            ),
            (
                "proc tr args {puts fire}\nproc f {n} {trace add variable n write tr; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nputs [f 2]\n",
                "x\n",
                "",
            ),
            (
                "proc f {n} {foreach v [list [info exists v]] {puts $v}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nputs [f 2]\n",
                "0\n0\n0\nx\n",
                "",
            ),
        ],
    );
}

/// #3302, with a return level and a linked namespace variable.
#[test]
fn a_return_level_or_a_linked_name_keeps_the_frames() {
    assert_rewrites(
        "8.5",
        &[
            (
                "proc f {n} {if {$n == 0} {return -level 2 boom}; return [f [expr {$n-1}]]}\nproc g {} {f 2; return z}\nputs [g]\n",
                "z\n",
                "",
            ),
            (
                "namespace eval ns {variable v 0}\nproc ns::f {n} {if {$n == 2} {variable v}; set v $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}\nns::f 2; puts $ns::v\n",
                "2\n",
                "",
            ),
            (
                "namespace eval N {variable a 1}\nproc f {n} {if {$n == 1} {namespace upvar N a v}; set v $n; if {$n == 0} {return $v}; return [f [expr {$n-1}]]}\nputs [f 1]$N::a\n",
                "01\n",
                "",
            ),
        ],
    );
}

/// #3312: a dead word that is an argument stays one, whatever stands before it.
#[test]
fn a_dead_word_stays_an_argument() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} { set b 1; foreach i {1 2} { if \"$b == 2\" break; puts $i } }\np\n",
                "1\n2\n",
                "",
            ),
            (
                "proc p {} { set b 1; foreach i {1 2} { if {$i == 9} {puts n} elseif \"$b == 2\" continue; puts $i } }\np\n",
                "1\n2\n",
                "",
            ),
            (
                "proc p {} { return ok; while {[incr w] < 3} { puts x } }\nputs [catch p m]$m\n",
                "0ok\n",
                "",
            ),
            ("if {1} {puts a\\ }\nputs b\n", "a \nb\n", ""),
        ],
    );
}

/// #3308: a handler that binds the result reads it.
#[test]
fn a_try_body_keeps_the_result_its_handler_reads() {
    assert_rewrites(
        "8.6",
        &[
            (
                "proc p {} {\n try {\n  set n 2\n  if {$n > 5} {puts x}\n } on ok {r} {puts <$r>}\n return q\n}\nputs [p]\n",
                "<>\nq\n",
                "",
            ),
            (
                "proc p {} {try {puts a; set n 2} on ok {r} {puts <$r>}; return q}\nputs [p]\n",
                "a\n<2>\nq\n",
                "",
            ),
            (
                "proc p {} {try {puts a; set n 2} on ok {r} {return <$r>} finally {set z 3}}\nputs [p]\n",
                "a\n<2>\n",
                "",
            ),
        ],
    );
}

/// #3339: a line continuation that ends a body ends its last command.
#[test]
fn a_continuation_at_the_end_of_a_body_goes() {
    assert_rewrites(
        "8.4",
        &[
            ("proc f {} {if {1} {puts a \\\n}}\nf\n", "a\n", ""),
            (
                "proc f {} {if {1} {puts a \\\n}; puts b}\nf\n",
                "a\nb\n",
                "",
            ),
        ],
    );
}

/// #3302: a skipped link, a read inside `catch`, an abbreviated `info`, a trace
/// on the procedure, a computed command and a name that needs braces.
#[test]
fn a_loop_gives_what_each_call_gave() {
    assert_rewrites(
        "8.4",
        &[
            (
                "set x G\nproc f {n} {if {$n == 0} {set x 5; return $x}; global x; return [f [expr {$n-1}]]}\nputs [f 2],$x\n",
                "5,G\n",
                "",
            ),
            (
                "namespace eval N {variable x G; proc f {n} {if {$n == 0} {set x 5; return $x}; variable x; return [f [expr {$n-1}]]}}\nputs [N::f 2],$N::x\n",
                "5,G\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [catch {puts $z}]}; set z 1; f [expr {$n-1}]}\nputs [f 3]\n",
                "1\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [catch {expr {$z}}]}; set z 1; f [expr {$n-1}]}\nputs [f 3]\n",
                "1\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {if {[catch {if {$z} {}}]} {return un}; return set}; set z 1; f [expr {$n-1}]}\nputs [f 3]\n",
                "un\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [info lev]}; f [expr {$n-1}]}\nputs [f 3]\n",
                "4\n",
                "",
            ),
            (
                "proc lv {} {info lev}\nproc f {n} {if {$n == 0} {return [lv]}; f [expr {$n-1}]}\nputs [f 3]\n",
                "5\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [lsort [info loc]]}; set z 1; f [expr {$n-1}]}\nputs [f 3]\n",
                "n\n",
                "",
            ),
            (
                "proc w args {puts enter}\nproc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}\ntrace add execution f enter w\nf 2\n",
                "enter\nenter\nenter\n",
                "",
            ),
            (
                "proc f {{{a b}} n} {if {$n == 0} {return ${a b}}; f 1 [expr {$n-1}]}\nputs [f 9 2]\n",
                "1\n",
                "",
            ),
            (
                "proc up {} {uplevel 1 {set k 5}}\nproc f {n} {set c up; if {$n == 0} {return [info exists k]}; $c; return [f [expr {$n-1}]]}\nputs [f 2]\n",
                "0\n",
                "",
            ),
            (
                "proc f {n w} {if {$n == 0} {return [info $w]}; return [f [expr {$n-1}] $w]}\nputs [f 2 level]\n",
                "3\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}\nforeach i {1 2} {puts $i[catch {f 2} m]$m}\n",
                "11invoked \"break\" outside of a loop\n21invoked \"break\" outside of a loop\n",
                "",
            ),
        ],
    );
}

/// A loop is still written where nothing tells the calls apart.
#[test]
fn an_ordinary_recursion_becomes_a_loop() {
    // Several parameters are set by `lassign`, which 8.5 added.
    assert_rewrites(
        "8.5",
        &[
            (
                "package require Tcl\nproc gcd {a b} {if {$b == 0} {return $a}; return [gcd $b [expr {$a % $b}]]}\nputs [gcd 12 18]\n",
                "6\n",
                "while {1}",
            ),
            (
                "proc fact {n {a 1}} {if {$n < 0} {return -code error \"bad n\"}; if {$n == 0} {return $a}; return [fact [expr {$n-1}] [expr {$a*$n}]]}\nputs [fact 5][catch {fact -1} m]$m\n",
                "1201bad n\n",
                "while {1}",
            ),
            (
                "set g 0\nproc f {n} {global g; incr g; if {$n == 0} {return $g}; return [f [expr {$n-1}]]}\nputs [f 2]\n",
                "3\n",
                "while {1}",
            ),
            (
                "package require Tcl\nproc walk {l {acc {}}} {if {[llength $l] == 0} {return $acc}; set h [lindex $l 0]; return [walk [lrange $l 1 end] [concat $h $acc]]}\nputs [walk {a b c}]\n",
                "c b a\n",
                "while {1}",
            ),
        ],
    );
}

/// #3302: a `return` whose options reach past its caller, or are not known,
/// counts the calls a loop would merge.
#[test]
fn a_return_that_climbs_frames_stays_a_call() {
    assert_rewrites(
        "8.5",
        &[
            (
                "proc f {n o} {if {$n == 0} {return {*}$o}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 {-code break x}} m]$m\n",
                "1invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -code $o x}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 break} m]$m\n",
                "1invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -level 2 $o}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 y} m]$m\n",
                "0y\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -code 03 $o}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 y} m]$m\n",
                "1invoked \"break\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -options $o v}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 {-code 4}} m]$m\n",
                "1invoked \"continue\" outside of a loop\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -code return $o}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 y} m]$m\n",
                "0y\n",
                "",
            ),
            (
                "proc f {n o} {if {$n == 0} {return -code error -errorcode {A B} $o}; return [f [expr {$n-1}] $o]}\nputs [catch {f 2 y} m]$m$errorCode\n",
                "1yA B\n",
                "while {1}",
            ),
        ],
    );
}

/// #3444: a quoted clause list is the word's value, not its source text.
#[test]
fn a_quoted_clause_list_runs_what_it_escapes() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set v 1; switch a \"a {puts \\[set v\\]}\"}\np\n",
                "1\n",
                "set v 1;",
            ),
            (
                "proc p {} {set v 1; switch -exact -- a \"b {} default {puts \\[set v\\]}\"}\np\n",
                "1\n",
                "set v 1;",
            ),
            (
                "proc p {} {set v 1; switch a \"a - b {puts \\[info exists v\\]}\"}\np\n",
                "1\n",
                "set v 1;",
            ),
            (
                "proc p {} {switch {a b} \"a\\\\ b {return yes} default {return no}\"}\nputs [p]\n",
                "yes\n",
                "",
            ),
        ],
    );
}

/// #3479: an object, or the member command of `info`, looks at the frame.
#[test]
fn a_command_the_module_does_not_describe_keeps_the_recursion() {
    assert_rewrites(
        "8.6",
        &[
            (
                "oo::class create C {method lv {v} {upvar 1 $v k; puts [info exists k]}}\nC create c\n\
                 proc f {n} {c lv k; if {$n == 0} {return done}; set k 1; return [f [expr {$n-1}]]}\n\
                 puts [f 2]\n",
                "0\n0\n0\ndone\n",
                "",
            ),
            (
                "oo::class create C {method lv {} {return [info level]}}\nC create c\n\
                 proc f {n} {if {$n == 0} {return [c lv]}; return [f [expr {$n-1}]]}\nputs [f 3]\n",
                "5\n",
                "",
            ),
            (
                "proc f {n} {if {$n == 0} {return [::tcl::info::level]}; return [f [expr {$n-1}]]}\n\
                 puts [f 3]\n",
                "4\n",
                "",
            ),
            (
                "proc log {m} {puts $m}\n\
                 proc f {n} {log {hello world}; if {$n == 0} {return done}; f [expr {$n-1}]}\nputs [f 1]\n",
                "hello world\nhello world\ndone\n",
                "while {1}",
            ),
        ],
    );
}

/// #3488: recursion that nothing ends stays an error.
#[test]
fn a_recursion_without_an_end_is_no_loop() {
    assert_rewrites(
        "8.4",
        &[(
            "proc f {n} {return [f [expr {$n+1}]]}\nputs [catch {f 1}]\n",
            "1\n",
            "",
        )],
    );
}

/// #3592: a call runs whichever definition its name has then. One in a branch
/// that did not run leaves the first in force, with what that rebinds, so
/// neither `tcl opt` nor `tcl minify` may read `if` as Tcl's own after it.
#[test]
fn a_definition_in_a_branch_hides_nothing_the_first_rebinds_3592() {
    let takes = "proc change {} {rename if saved; proc if {a b} {puts \"<$a|$b>\"}}\n";
    let used = "if {1   +  1} {puts    hello}\n";
    let calls = [
        "if {$flag} {proc change {} {}}\nchange",
        "if {!$flag} {} else {proc change {} {}}\nchange",
        "if {$flag} {rename change {}}\ncatch change",
        "if {$flag} {interp alias {} change {} list}\nchange",
        "foreach i [string repeat x $flag] {proc change {} {}}\nchange",
        "proc go {} {if {$::flag} {proc change {} {}}}\ngo\nchange",
        "catch {list a; change}",
        "catch \"list a; change\"",
        "rename change other\nproc change {} {}\n\
         if {!$flag} {rename change {}; interp alias {} change {} other}\nchange",
    ]
    .map(|call| format!("{takes}{call}\n"));
    let flag = "set flag 0\nif {[info exists env(FLAG)]} {set flag 1}\n";
    let top = calls.iter().map(|call| format!("{flag}{call}{used}"));
    let called = calls
        .iter()
        .map(|call| format!("{flag}proc use {{}} {{{used}}}\n{call}use\n"));
    assert_taken_over("8.4", &top.chain(called).collect::<Vec<_>>());
    // Tcl 8.4 goes on in the body it compiled before the call.
    let inside = calls
        .iter()
        .map(|call| format!("{flag}proc main {{}} {{global flag\n{call}{used}}}\nmain\n"));
    assert_taken_over("8.5", &inside.collect::<Vec<_>>());
}

/// What gives `if` to a procedure that prints its words.
const TAKES: &str = "rename if saved; proc if {a b} {puts \"<$a|$b>\"}";
const USED: &str = "if {1   +  1} {puts    hello}\n";

/// Each of `calls` after `ahead`, before a use of `if`, in a procedure and not.
fn before_a_use(ahead: &str, calls: &[&str]) -> Vec<String> {
    calls
        .iter()
        .flat_map(|call| {
            [
                format!("{ahead}{call}\n{USED}"),
                format!("{ahead}proc use {{}} {{{USED}}}\n{call}\nuse\n"),
            ]
        })
        .collect()
}

/// #3795: an arm of `switch` runs in this frame, like a branch of `if`.
#[test]
fn a_definition_in_a_switch_arm_is_read_3795() {
    let ahead = "set flag [llength [pid]]\nproc change {} {}\n";
    let define = format!("proc change {{}} {{{TAKES}}}");
    let defines = format!("{{{define}}}");
    let calls = [
        format!("switch $flag {{1 {defines}}}\nchange"),
        format!("switch $flag {{0 {{}} default {defines}}}\nchange"),
        format!("switch $flag {{1 - 2 {defines} default {{}}}}\nchange"),
        format!("switch -glob -- $flag 1 {defines} 2 {{}}\nchange"),
        format!("proc go {{}} {{switch $::flag {{1 {defines}}}}}\ngo\nchange"),
        format!("{define}\nswitch $flag {{1 {{change}}}}"),
        format!("{define}\nswitch $flag {{1 change 2 {{}}}}"),
    ];
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    assert_taken_over("8.4", &before_a_use(ahead, &calls));
}

/// #3794: a branch that may not run can give the name away too.
#[test]
fn a_command_replaced_only_in_a_branch_keeps_its_words_3794() {
    let ahead = format!("set flag [llength [pid]]\nproc change {{}} {{{TAKES}}}\n");
    let calls = [
        format!("if {{$flag}} {{{TAKES}}}"),
        "if {$flag} change".to_owned(),
        "if {$flag} {change}".to_owned(),
        "switch $flag {1 change}".to_owned(),
        "while {$flag} {set flag 0; change}".to_owned(),
        "proc go {} {if {$::flag} {change}}\ngo".to_owned(),
    ];
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    assert_taken_over("8.4", &before_a_use(&ahead, &calls));
}

/// #3818: the procedure that gives the name away is called out of sight.
#[test]
fn a_hidden_call_gives_the_name_away_3818() {
    let ahead = format!("proc change args {{{TAKES}}}\n");
    let calls = [
        "uplevel #0 change",
        "proc go {} {uplevel change}\ngo",
        "uplevel #0 change now",
        "proc go {} {uplevel 1 change}\ngo",
        "proc go {} {uplevel 1 {list a; change}}\ngo",
        "set w change\n$w",
        "proc go w {$w}\ngo change",
        "proc go w {uplevel #0 $w}\ngo change",
        "set w change\ncatch $w",
        "after 0 change\nupdate",
        "set w change\nafter 0 $w\nupdate",
        "proc go {} {after idle change}\ngo\nupdate",
        "after 0 {after 0 {after 0 change; time {time {set v 1}}}; update}\nupdate",
        "trace add variable v write change\nset v 1",
        "proc cmp {a b} {change; return 0}\nlsort -command cmp {a b}",
        "subst {a [change] b}",
        "subst -novariables {$a[change]}",
    ];
    assert_taken_over("8.4", &before_a_use(&ahead, &calls));
    assert_taken_over("8.6", &before_a_use(&ahead, &["coroutine co change"]));
    let calls = [
        "apply {{} {change}}",
        "apply {x {change $x}} 1",
        "proc go {} {apply {{} change}}\ngo",
        "set f {{} {change}}\napply $f",
        "namespace eval n {}\napply {{} {::change} n}",
        "trace add variable v write {change ;#}\nset v 1",
    ];
    assert_taken_over("8.5", &before_a_use(&ahead, &calls));
    // The callback is there before the procedure.
    let calls = [format!("after 0 change\n{ahead}update")];
    assert_taken_over("8.4", &before_a_use("", &[&calls[0]]));
}

/// #3818: a procedure passes the name of the one that does it on.
#[test]
fn a_name_passed_on_is_a_call_3818() {
    let ahead = format!("proc change args {{{TAKES}}}\n");
    let calls = |bodies: &[&str]| -> Vec<String> {
        bodies
            .iter()
            .map(|body| format!("proc go args {{set w [lindex $args 0]; {body}}}\ngo change"))
            .chain(bodies.iter().map(|body| format!("set w change\n{body}")))
            .collect()
    };
    let bodies = [
        "::$w",
        "\"$w\"",
        "[set w]",
        "eval $w",
        "eval $w now",
        "eval [list $w]",
        "uplevel #0 [list $w]",
        "uplevel #0 $w",
        "catch $w m",
        "time $w",
        "namespace eval :: $w",
        "namespace eval :: change",
        "interp eval {} $w",
        "foreach c $w {$c}",
    ];
    let programs = |calls: &[String]| {
        let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
        before_a_use(&ahead, &calls)
    };
    assert_taken_over("8.4", &programs(&calls(&bodies)));
    assert_taken_over("8.5", &programs(&calls(&["{*}$w"])));
}

/// #3818: a procedure that ran before the change runs again after it.
#[test]
fn a_procedure_called_again_reads_the_later_command_3818() {
    let programs = ["change", "after 0 change\nupdate"].map(|call| {
        format!("proc change {{}} {{{TAKES}}}\nproc use {{}} {{{USED}}}\nuse\n{call}\nuse\n")
    });
    assert_prints("8.4", &programs, "hello\n<1   +  1|puts    hello>\n");
}

/// #3826: the name that is given away comes from a variable whose value the
/// text shows.
#[test]
fn a_computed_name_is_taken_over_3826() {
    let wrap = "proc wrap {name {to old}} {rename $name $to\n\
         proc $name args {puts <[join $args |]>}}\n";
    let calls = [
        "wrap if",
        "wrap if saved",
        "foreach c {nosuch1 if} {catch {wrap $c}}",
        "proc both {a b} {wrap $b}\nboth 1 if",
        "set name if\nrename $name old_$name\nproc $name args {puts <[join $args |]>}",
        "set from if\nset name $from\nproc ::$name args {puts <[join $args |]>}",
        "foreach {name to} {if o} {rename $name $to\nproc ${name} args {puts <[join $args |]>}}",
        "proc late args {puts <[join $args |]>}\nset name if\ninterp alias {} $name {} late",
    ];
    assert_taken_over("8.4", &before_a_use(wrap, &calls));
}

/// Gives the command it is told to a procedure that prints its words.
const WRAP: &str = "proc wrap name {catch {rename $name old_$name}\n\
     proc $name args {puts <[join $args |]>}}\n";

/// #3826: the name reaches the procedure through a script, a list, an array, a
/// link to another frame or a parameter of a lambda.
#[test]
fn a_name_passed_on_by_a_script_or_a_variable_is_taken_over_3826() {
    let calls = [
        "uplevel #0 [list wrap if]",
        "set z {wrap if}; eval $z",
        "set z [list wrap if]; if {1} $z",
        "set z [list wrap if]; namespace eval n $z",
        "set z wrap; puts -nonewline {}; $z if",
        "foreach z {{wrap if}} {eval $z}",
        "array set a {x if}; wrap $a(x)",
        "set i x; set a($i) if; wrap $a(x)",
        "set q i; append q f; wrap $q",
        "set q {}; lappend q i f; wrap [join $q {}]",
        "foreach c {i f} {append q $c}; wrap $q",
        "set q if; wrap [set q]",
        "wrap [string range xif 1 end]",
        "proc pass args {eval wrap $args}; pass if",
        "proc pass args {wrap [lindex $args 1]}; pass x if",
        "proc pass v {upvar 1 $v n; wrap $n}; set q if; pass q",
        "proc pass {} {global q; wrap $q}; set ::q if; pass",
        "proc pass a {uplevel 1 [list wrap $a]}; pass if",
        "proc pass s {uplevel 1 $s}; set q if; pass {wrap $q}",
        "namespace eval n {variable q if; proc pass {} {variable q; wrap $q}}; n::pass",
        "after 0 wrap if; update",
        "set z [list wrap if]; after 0 $z; update",
    ];
    assert_taken_over("8.4", &before_a_use(WRAP, &calls));
    let later = [
        "apply {n {wrap $n}} if",
        "set l {n {wrap $n}}; apply $l if",
        "apply {{x args} {wrap [lindex $args 0]}} x if",
        "lassign {if} q; wrap $q",
        "proc pass args {wrap {*}$args}; pass if",
        "dict set d x if; wrap [dict get $d x]",
    ];
    assert_taken_over("8.5", &before_a_use(WRAP, &later));
}

/// #3826: a definition that is put together as a list or a string.
#[test]
fn a_definition_built_as_a_list_is_taken_over_3826() {
    let body = "{puts <[join $args |]>}";
    let calls = [
        format!("proc go a {{uplevel #0 [list proc $a args {body}]}}\ngo if"),
        format!("proc go a {{after 0 [list proc $a args {body}]}}\ngo if\nupdate"),
        format!("proc go {{a b}} {{uplevel #0 [list proc $a args $b]}}\ngo if {body}"),
        format!("proc go {{a b}} {{eval \"proc $a args {{$b}}\"}}\ngo if {body}"),
        format!(
            "proc go {{a b}} {{set c [list proc $a args $b]; eval $c}}\ngo if [join {{{body}}}]"
        ),
        format!("set z {{rename if saved; proc if args {body}}}\neval $z"),
        format!("eval [list proc make n {{rename $n saved; proc $n args {body}}}]\nmake if"),
        format!("set c proc; $c if args {body}"),
    ];
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    assert_taken_over("8.4", &before_a_use(WRAP, &calls));
}

/// #3826: a call of `expr` isn't folded where a script that is put together
/// replaces the command.
#[test]
fn expr_replaced_by_a_built_script_is_not_folded_3826() {
    let body = "{return <[join $args |]>}";
    let changes = [
        format!("set a expr\nafter 0 [list proc $a args {body}]\nupdate"),
        format!("set z {{proc expr args {body}}}\neval $z"),
        format!("set z [list proc expr args {body}]\neval $z"),
        format!("proc go a {{proc $a args {body}}}\nuplevel #0 [list go expr]"),
    ];
    let programs: Vec<String> = changes
        .iter()
        .map(|change| format!("{change}\nputs [expr {{1   +  1}}]\n"))
        .collect();
    assert_prints("8.4", &programs, "<1   +  1>\n");
}

/// #3818: a program with more hidden calls or a deeper nesting than is
/// followed may replace any command from there on.
#[test]
fn a_call_past_the_limit_may_replace_any_command_3818() {
    let spare = "proc spare {} {rename nosuch x}\n";
    let change = format!("proc change {{}} {{{TAKES}}}\n");
    let go = "proc go name {catch {rename $name old_$name}\n\
         proc $name args {puts <[join $args |]>}}\n";
    let hidden = "time {catch spare}\n".repeat(512);
    let plain = (0..512)
        .map(|n| format!("go nosuch{n}\n"))
        .collect::<Vec<_>>()
        .concat();
    let spares = (0..513)
        .map(|n| format!("proc h{n} {{}} {{rename foo{n} {{}}}}\nproc foo{n} {{}} {{}}\nh{n}\n"))
        .collect::<Vec<_>>()
        .concat();
    let deep = format!("{}change{}", "catch {".repeat(17), "}".repeat(17));
    let calls = [
        format!("{spare}{change}{hidden}time change"),
        format!("{spare}{change}{hidden}after 0 change\nupdate"),
        format!("{change}{spares}change"),
        format!("{go}{plain}go if"),
        format!("{go}{plain}proc pass {{}} {{go if}}\npass"),
        format!("{change}{deep}"),
        deep.replace("change", TAKES),
    ];
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    assert_taken_over("8.4", &before_a_use("", &calls));
}

/// #3826: a variable with more values, or a name with more combinations of
/// them, than are followed may name any command.
#[test]
fn a_name_past_the_limit_may_be_any_command_3826() {
    let names = (0..64)
        .map(|n| format!("nosuch{n} "))
        .collect::<Vec<_>>()
        .concat();
    let set = (0..70)
        .map(|n| format!("set v{n} x\nset v{n} {{}}\n"))
        .collect::<Vec<_>>()
        .concat();
    let word = (0..70)
        .map(|n| format!("$v{n}"))
        .collect::<Vec<_>>()
        .concat();
    let calls = [
        format!(
            "foreach c {{{names}if}} {{catch {{rename $c old_$c}}\n\
             proc $c args {{puts <[join $args |]>}}}}"
        ),
        format!("{set}proc if{word} args {{puts <[join $args |]>}}"),
    ];
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    assert_taken_over("8.4", &before_a_use("", &calls));
}

/// `tcl opt` and `tcl minify` keep the words that the procedure `if` prints.
fn assert_taken_over(since: &str, programs: &[String]) {
    assert_prints(since, programs, "<1   +  1|puts    hello>\n");
}

/// Each of `programs` prints `expected`, as do its rewrite and its short form.
fn assert_prints(since: &str, programs: &[String], expected: &str) {
    let cases: Vec<(&str, &str, &str)> = programs
        .iter()
        .map(|source| (source.as_str(), expected, ""))
        .collect();
    assert_rewrites(since, &cases);
    for (series, tclsh) in tclshs_from(since) {
        let dialect = format!("tcl{series}");
        for source in programs {
            let minified = run_tcl(&["minify", "--source", source, "--dialect", &dialect]);
            let output = run_tclsh_file(Path::new(&tclsh), &minified).expect("run minified");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "tclsh{series}:\n{source}\n=>\n{minified}"
            );
        }
    }
}

/// #3531: the summary after the program stays a comment.
#[test]
fn a_line_break_in_a_message_does_not_end_the_comment() {
    assert_rewrites(
        "8.4",
        &[(
            "switch \"a\\nputs INJ\" {\"a\\nputs INJ\" {puts same}}\n",
            "same\n",
            "O112  Eliminate switch",
        )],
    );
}

/// #3520: `set n 5` runs the namespace's own `set`, so it replaces nothing.
#[test]
fn a_shadowed_builtin_keeps_the_store_before_it() {
    const SET: &str = "namespace eval w {proc set {a b} {return $b$b}}\n";
    let cases = [
        ("set n 5; puts $n", "41\n0\n"),
        ("set n 5; if {$n == 5} {puts a} else {puts b}", "b\n0\n"),
        ("set n [expr {2 + 3}]; puts $n", "41\n0\n"),
        ("set n 5; return $n", "041\n"),
    ];
    for (body, output) in cases {
        let source =
            format!("{SET}proc w::p {{}} {{::set n 41; {body}}}\nputs [catch {{w::p}} m]$m\n");
        assert_rewrites("8.4", &[(&source, output, "::set n 41")]);
    }
}

/// #3521: binding an element fails where its array is a scalar.
#[test]
fn a_scalar_a_handler_binds_an_element_of_is_kept() {
    for (since, script) in [
        ("8.4", "catch {error x} k(1)"),
        ("8.5", "catch {set z 1} r k(1)"),
        ("8.4", "set i 1; catch {error x} k($i)"),
        ("8.6", "try {error x} on error {k(1)} {}"),
    ] {
        let source = format!("proc p {{}} {{set k 1; {script}; return x}}\nputs [catch {{p}}]\n");
        assert_rewrites(since, &[(&source, "1\n", "set k 1")]);
    }
}
