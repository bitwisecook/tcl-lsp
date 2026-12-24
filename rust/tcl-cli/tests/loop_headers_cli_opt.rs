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

//! `tcl opt` and a loop's header: the first test of a `for` reads its init, a
//! `foreach` over an empty list keeps its variables, and a list word is
//! rewritten in place.

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};

const LEAVES: [&str; 5] = [
    "break",
    "return R",
    "error boom",
    "puts in; break",
    "continue",
];

fn all_behave_alike(bodies: &[String]) {
    for (series, tclsh) in tclshs_from("8.4") {
        for body in bodies {
            let source = format!("proc p {{d}} {{{body}}}\nputs [catch {{p {{}}}} m]$m\n");
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3311
#[test]
fn a_for_whose_body_always_leaves_keeps_its_init() {
    let mut bodies: Vec<String> = LEAVES
        .iter()
        .filter(|leave| **leave != "continue")
        .flat_map(|leave| {
            ["$i < 4", "($i + 1) < 4 && 1", "$a(k) < 4"].map(|condition| {
                format!(
                    "set a(k) 0; for {{set i 0}} {{{condition}}} {{incr i}} {{{leave}}}; puts z"
                )
            })
        })
        .collect();
    bodies.push("for {set i 0} {$i < 4} {incr i} {if {$i} {return A} else {return B}}".to_owned());
    all_behave_alike(&bodies);

    let (series, tclsh) = tclshs_from("8.4").pop().expect("a tclsh");
    rewrite_behaves_alike(
        "for {set i 0} {$i < 4} {incr i} {break}\nputs done\n",
        series,
        &tclsh,
    );
}

/// #3314
#[test]
fn a_foreach_over_an_empty_list_keeps_its_variables() {
    let bodies: Vec<String> = LEAVES
        .iter()
        .flat_map(|leave| {
            [
                format!("set l 08; foreach l {{}} {{{leave}}}; puts $l"),
                format!("set l 08; foreach l $d {{{leave}}}; puts $l"),
                format!("set l 08; set c {{}}; foreach l $c {{{leave}}}; puts $l"),
                format!("set l 08; set x 7; foreach l {{}} {{x y}} $d {{{leave}}}; puts $l$x"),
                format!("set l 08; foreach o a {{foreach l $d {{{leave}}}}}; puts $l"),
            ]
        })
        .collect();
    all_behave_alike(&bodies);
}

/// #3305
#[test]
fn a_list_word_is_rewritten_in_place() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (value, list, written) in [
            ("10", "$c", "foreach l 10 {"),
            ("abc", "$c", "foreach l abc {"),
            ("{a b}", "$c", "foreach l {a b} {"),
            ("{}", "$c", "foreach l {} {"),
            ("10", "{$c}", "foreach l {$c} {"),
        ] {
            let source = format!(
                "proc p {{}} {{set c {value}; foreach l {list} {{puts $l}}; puts ok}}\np\n"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert!(optimised.contains(written), "{source}\n{optimised}");
        }
        rewrite_behaves_alike(
            "proc p {} {set c 10; foreach {i x} $c m $c {puts $i$x$m}; puts ok}\np\n",
            series,
            &tclsh,
        );
    }
}

/// A list the solver knows an element of always binds its variable.
#[test]
fn a_store_a_loop_always_replaces_is_still_removed() {
    let source = "proc p {} {set c {a b}; set l 08; foreach l $c {break}; puts $l}\np\n";
    let optimised = statements_of(&opt_under(source, "8.6"));
    assert!(!optimised.contains("set l 08"), "{source}\n{optimised}");
}

/// A store a header reads or keeps is not reported unread, and a variable an
/// empty list leaves unset is not reported read before it is set.
#[test]
fn a_header_draws_no_false_report() {
    for body in [
        "set l 8; foreach l {} {return 1}; puts $l",
        "foreach l $d {break}; puts $l",
        "for {set i 0} {$i < 4} {incr i} {break}",
    ] {
        let source = format!("proc p {{d}} {{{body}}}\n");
        let reported = diagnostics_at(&source, "tcl8.6", &["W210", "W220"]);
        assert!(
            !reported
                .iter()
                .any(|(_, _, code)| code == "W210" || code == "W220"),
            "{source}\n{reported:?}"
        );
    }
}

/// O107 deletes commands, never a word of one.
#[test]
fn a_loop_that_never_runs_keeps_its_condition() {
    for condition in ["$i < 3", "[incr i] < 3"] {
        for (head, tail) in [("for {} {", "} {} {puts a}"), ("while {", "} {puts a}")] {
            let source =
                format!("proc p {{}} {{set i 0; return $i; {head}{condition}{tail}}}\np\n");
            let optimised = opt_under(&source, "8.6");
            assert!(
                optimised.contains(&format!("{{{condition}}}")),
                "{optimised}"
            );
        }
    }
}
