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

//! `tcl opt` over an expression whose text Tcl substitutes first: `expr $c`,
//! `if $c`, `while $c` and `for {} $c`. The value can read, write or unset any
//! name (#3296, #3338, #3345), unless it is a number or text with nothing to
//! substitute.

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};

/// Values that read, write or unset `n`.
const TEXTS: [&str; 4] = [
    "{$n==1}",
    "{[incr n]}",
    "{[unset n; expr 1]}",
    "{[info exists n]}",
];

const USES: [&str; 8] = [
    "puts [expr $c]",
    "puts [expr $c + 1]",
    "expr $c",
    "if $c {puts y} else {puts z}",
    "while $c {break}",
    "puts [while $c {break}]",
    "for {} $c {} {break}",
    "puts [catch {expr $c} m]$m",
];

/// #3296 and #3345
#[test]
fn an_expression_held_in_a_variable_may_touch_any_name() {
    for (series, tclsh) in tclshs_from("8.4") {
        for used in USES {
            for text in TEXTS {
                let source = format!(
                    "proc p {{}} {{set n 1; set c {text}; {used}; puts [catch {{set n}} m]$m; set n 5; puts $n}}\n\
                     proc q {{c}} {{set n 1; {used}; set n 5; puts $n}}\np\nq {text}\n"
                );
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}

/// #3338
#[test]
fn a_store_is_not_moved_past_a_condition_that_may_read_it() {
    for (series, tclsh) in tclshs_from("8.4") {
        for used in [
            "if $c {puts $n}",
            "if 1 {if $c {puts $n}}",
            "while $c {puts $n; break}",
        ] {
            let source = format!("proc p {{c}} {{set n 1; {used}}}\np {{$n==1}}\n");
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// The value comes from outside the text of the script that reads it.
#[test]
fn a_value_given_elsewhere_may_touch_any_name() {
    let after = "set n 5; puts $n";
    for (series, tclsh) in tclshs_from("8.4") {
        for source in [
            format!(
                "set c 1\nset n 1\nafter 0 {{set c {{$n+7}}; set done 1}}\nvwait done\nputs [expr $c]\n{after}\n"
            ),
            format!(
                "proc h {{}} {{set ::c {{$n+7}}}}\nset c 1\nset n 1\nafter 0 h\nafter 10\nupdate\nputs [expr $c]\n{after}\n"
            ),
            format!(
                "set c {{$n+7}}\nproc p {{}} {{set n 1; if {{[clock seconds] < 0}} {{set ::c 1}}; puts [expr $::c]; {after}}}\np\n"
            ),
            format!(
                "set c {{$n+7}}\nproc p {{}} {{global c; set n 1; if {{[clock seconds] < 0}} {{set c 1}}; puts [expr $c]; {after}}}\np\n"
            ),
            format!(
                "proc f {{x}} {{return {{$n+7}}}}\nrename llength old\ninterp alias {{}} llength {{}} f\nproc p {{}} {{set n 1; puts [expr [llength x]]; {after}}}\np\n"
            ),
            format!(
                "proc w {{v}} {{upvar 1 $v c; set c {{$n+7}}}}\nproc p {{}} {{set n 1; set c 1; w c; puts [expr $c]; {after}}}\np\n"
            ),
        ] {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// The text an expression evaluates may only become active once joined, or
/// reach the expression through a link, a function or another command name.
#[test]
fn text_that_becomes_active_may_touch_any_name() {
    let body =
        |body: &str| format!("proc p {{}} {{set n 5; {body}; set n 8; return $r,$n}}\nputs [p]\n");
    for (series, tclsh) in tclshs_from("8.5") {
        for source in [
            body("set x n; set r [expr $$x]"),
            body("set x n; set r no; if $$x {set r yes}"),
            body("set a \"$\"; set b n; set r [expr $a$b]"),
            body("set c 1; upvar 0 c d; set d {$n}; set r [expr $c]"),
            body("set r [expr {*}{$n + 1}]"),
            format!("rename expr ex\n{}", body("set c {$n}; set r [ex $c]")),
            format!(
                "interp alias {{}} = {{}} expr\n{}",
                body("set c {$n}; set r [= $c]")
            ),
            format!(
                "proc tcl::mathfunc::cur {{}} {{upvar 1 n n; set n}}\n{}",
                body("set c cur(); set r [expr $c]")
            ),
            format!(
                "rename incr old\nproc incr {{v}} {{upvar 1 $v x; set x {{$n}}}}\n{}",
                body("set c 1; incr c; set r [expr $c]")
            ),
            body("set c 1; lassign [list [incr c] {$n}] r c; set r [expr $c]"),
        ] {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3408: an option only a variable spells makes the result a value's text.
#[test]
fn a_result_an_unread_option_selects_is_no_number() {
    for (series, tclsh) in tclshs_from("8.4") {
        for call in ["lsearch $o {a $n} {$*}", "regexp $o {.+} {$n}"] {
            let source = format!(
                "proc p {{o}} {{set n 5; set c [{call}]; set r [expr $c]; set n 8; return $r,$n}}\n\
                 puts [p -inline]\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3408: a read trace a procedure sets on a global gives it other text.
#[test]
fn a_trace_a_procedure_sets_changes_the_text() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (init, call) in [
            ("proc init {} {trace add variable ::c read cb}", "init"),
            (
                "proc init {} {global c; trace add variable c read cb}",
                "init",
            ),
            (
                "proc init {} {upvar #0 c x; trace add variable x read cb}",
                "init",
            ),
            ("proc init {v} {trace add variable $v read cb}", "init ::c"),
            (
                "proc init {} {trace add variable ::c read cb}",
                "set r [init]",
            ),
        ] {
            let source = format!(
                "proc cb args {{set ::c {{$n}}}}\n{init}\nset n 5\nset c 1\n{call}\n\
                 puts [expr $c]\nset n 8\nputs $n\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// A word that escapes its `$` and `[` is known text the expression evaluates.
#[test]
fn an_escaped_command_touches_the_names_it_spells() {
    let bump = "proc bump {} {upvar 1 n n; incr n 4}";
    for (series, tclsh) in tclshs_from("8.4") {
        for used in [
            r#"set r [expr "\[incr n\]"]"#,
            r#"set r [expr "\[set n 9\]"]"#,
            r#"set r 1; expr "\[incr n\]""#,
            r#"set r 0; if "\[incr n\] > 1" {set r 1}"#,
            r#"set r 0; while "\[incr n\] < 9" {incr r}"#,
            r#"set r [expr "\[bump\]"]"#,
            r"set r [expr \[incr n\]]",
            r#"set r [expr "\[incr" "n\]"]"#,
            r#"set r [expr "\[eval {incr n}\]"]"#,
            r#"set r [expr "\133incr n\135"]"#,
            r#"set r [expr "\$n + 1"]"#,
            r"set k 1; set r [expr $k + \$n]",
        ] {
            let source = format!(
                "{bump}\nproc p {{}} {{set n 5; {used}; puts $n; set n 8; return $r,$n}}\nputs [p]\n"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// A number, or text with nothing to substitute, runs nothing.
#[test]
fn an_expression_over_numbers_keeps_no_store() {
    for used in [
        "set i 2; puts [expr $i * 3]",
        "for {set i 0} {$i < 3} {incr i} {puts [expr $i + 1]}",
        "puts [expr [llength $l] + 1]",
        "set k [string length $l]; if $k {puts y}",
        "foreach x {1 2 3} {puts [expr $x * 2]}",
        "set y [expr {$l * 2}]; puts [expr $y + 1]",
        "set t yes; if $t {puts y}",
        "set i 1; puts [expr \"$i + [incr i]\"]",
        r#"puts [expr "\[llength {a b}\]"]"#,
    ] {
        let source = format!("proc p {{l}} {{set n 1; {used}; set n 5; puts $n}}\np 4\n");
        let optimised = statements_of(&opt_under(&source, "8.6"));
        assert!(!optimised.contains("set n 1"), "{optimised}");
    }
}

#[test]
fn a_name_such_an_expression_may_read_is_not_reported_unread() {
    let source = "proc p {c} {set n 1; if $c {puts y}; set n 5; puts $n}\n";
    let codes: Vec<String> = diagnostics_at(source, "tcl8.6", &["W211", "W220"])
        .into_iter()
        .map(|(_, _, code)| code)
        .collect();
    assert_eq!(codes, ["W100"]);
}

/// #3570: a condition is replaced whole, the closer of its last `[…]` or
/// `${…}` included.
#[test]
fn an_unbraced_condition_is_replaced_whole() {
    for (series, tclsh) in tclshs_from("8.4") {
        for condition in [
            "![info exists a]",
            "![info exists b]",
            "-[info exists a]",
            "![info exists a]||[info exists b]",
            "![info exists a]&&1",
            "![string length abc]",
            "!$a",
            "!${a}",
            "!$e(x)",
            "!${e(x)}",
            "\"![info exists a]\"",
            "\"$a == 3\"",
            "\"3 == $a\"",
            "\"3 == ${a}\"",
            "[info exists a]",
        ] {
            for command in [
                "if % {puts z} else {puts w}",
                "if % then {puts z}",
                "if $c {puts q} elseif % {puts z} else {puts w}",
                "while % {puts z; break}",
                "for {} % {} {puts z; break}",
                "puts [expr %]",
            ] {
                let used = command.replace('%', condition);
                let source = format!(
                    "proc p {{c}} {{set a 3; set e(x) 3; {used}; puts end}}\np 0\n\
                     proc q {{a c}} {{set e(x) 0; {used}; puts end}}\nq 1 0\n"
                );
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}
