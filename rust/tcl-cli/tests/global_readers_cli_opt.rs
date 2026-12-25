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

//! `tcl opt` keeps a global a script in another namespace or frame reads, and
//! follows a link to a global however the link spells it.

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, statements_of};

/// `reader` between two stores of `g`, under each release from `from`.
fn keeps_what_it_reads(from: &str, setup: &str, readers: &[&str]) {
    for (series, tclsh) in tclshs_from(from) {
        for reader in readers {
            let source = format!("{setup}set g 3\n{reader}\nset g 4\nputs $g\n");
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3335
#[test]
fn a_namespace_body_reads_a_global() {
    keeps_what_it_reads(
        "8.4",
        "",
        &[
            "namespace eval n {puts $::g}",
            "namespace eval n {puts [set ::g]}",
            "namespace eval n {variable v $::g; puts $v}",
            "namespace eval n {set r [list $::g]; puts $r}",
            "namespace eval n {proc q {} {puts $::g}; q}",
            "namespace eval n {namespace eval m {puts $::g}}",
            "namespace eval n {upvar #0 g z; puts $z}",
            "namespace eval :: {puts $g}",
            "namespace eval n {}; namespace inscope n {puts $::g}",
            "set b {puts $::g}; namespace eval n $b",
            "set r [namespace eval n {set ::g}]; puts $r",
            "if {[clock seconds]} {namespace eval n {puts $::g}}",
        ],
    );
    keeps_what_it_reads(
        "8.4",
        "",
        &["namespace eval n {catch {puts $g} m; puts $m}"],
    );
}

/// #3335
#[test]
fn a_script_at_the_global_frame_reads_a_global() {
    keeps_what_it_reads(
        "8.4",
        "",
        &["uplevel #0 {puts $g}", "uplevel #0 {puts $::g}"],
    );
    keeps_what_it_reads(
        "8.5",
        "",
        &[
            "apply {{} {puts $::g}}",
            "apply {{} {global g; puts $g}}",
            "apply {{} {puts [set ::g]} ::n}",
        ],
    );
}

/// #3335: a procedure the script calls reads the global.
#[test]
fn a_script_calls_a_procedure_that_reads_a_global() {
    let procedure = "proc p {} {puts $::g}\n";
    keeps_what_it_reads(
        "8.4",
        procedure,
        &[
            "namespace eval n {p}",
            "namespace eval n {set r [p]}",
            "namespace eval n {if {[p] eq {}} {puts y}}",
            "uplevel #0 {p}",
            "interp eval {} {p}",
        ],
    );
    keeps_what_it_reads("8.5", procedure, &["apply {{} {p}}"]);
}

/// #3349
#[test]
fn a_link_to_a_global_is_followed_however_it_is_spelt() {
    for (from, link) in [
        ("8.4", "upvar #0 g z"),
        ("8.4", "upvar 0 ::g z"),
        ("8.4", "upvar 0 g z"),
        ("8.5", "namespace upvar :: g z"),
    ] {
        keeps_what_it_reads(from, "", &[&format!("{link}; puts $z")]);
        keeps_what_it_reads(from, &format!("{link}\n"), &["puts $z"]);
        for (series, tclsh) in tclshs_from(from) {
            rewrite_behaves_alike(
                &format!("set g 3\n{link}\nset z 5\nputs $g\n"),
                series,
                &tclsh,
            );
        }
    }
}

/// #3355: a failing command writes `errorInfo` and `errorCode`.
#[test]
fn a_failing_command_writes_the_error_globals() {
    for (series, tclsh) in tclshs_from("8.4") {
        for source in [
            "set errorCode none\ncatch {error boo {} {A B}}\nputs $errorCode\n",
            "set errorInfo zz\ncatch {error boo}\nputs [string range $errorInfo 0 2]\n",
            "set errorCode none\ncatch {error boo {} {A B}}\nif {$errorCode eq {none}} {puts bad} else {puts ok}\n",
            "set errorCode 1\ncatch {error boo {} 5}\nputs [expr {$errorCode + 1}]\n",
            "set errorCode none\nif {[catch {error boo {} {A B}}]} {puts $errorCode}\n",
            "proc p {} {if {[catch {error boo {} {A B}}]} {puts $::errorCode}}\np\n",
            "proc p {} {while {![catch {error boo {} {A B}}]} {}; puts $::errorCode}\np\n",
        ] {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
    // A procedure's own `errorCode` is an ordinary local.
    let local = "proc p {} {set errorCode none; catch {error boo}; puts $errorCode}\np\n";
    assert!(statements_of(&opt_under(local, "8.6")).contains("puts none"));
}

/// A script that names no variable of this level reads none, and a definition
/// runs nothing.
#[test]
fn a_store_no_script_reads_is_still_removed() {
    for body in [
        "namespace eval n {puts hi}",
        "namespace eval n {variable v 1}",
        "namespace eval n {proc q {} {return 1}}",
        "proc q {} {return $::g}",
    ] {
        let source = format!("set g 3\n{body}\nset g 4\nputs $g\n");
        let optimised = statements_of(&opt_under(&source, "8.6"));
        assert!(!optimised.contains("set g 3"), "{source}\n{optimised}");
    }
}

/// The store is not reported unread either.
#[test]
fn a_global_a_namespace_body_reads_is_not_reported_unread() {
    let source = "set g 3\nnamespace eval n {puts $::g}\nset g 4\nputs $g\n";
    let reported = diagnostics_at(source, "tcl8.6", &["W220"]);
    assert!(
        !reported.iter().any(|(_, _, code)| code == "W220"),
        "{reported:?}"
    );
}

/// #3406
#[test]
fn a_procedure_reads_a_global_its_argument_spells() {
    for (procedures, text) in [
        ("proc q {c} {if $c {return 1}; return 0}", "{$::g > 2}"),
        ("proc q {c} {return [expr $c]}", "{$::g > 2}"),
        ("proc q {c} {eval $c}", "{expr {$::g > 2}}"),
        ("proc q {v} {set $v}", "::g"),
        (
            "proc r {c} {return [expr $c]}; proc q {c} {r $c}",
            "{$::g > 2}",
        ),
        ("interp alias {} = {} expr; proc q {c} {= $c}", "{$::g > 2}"),
    ] {
        keeps_what_it_reads(
            "8.4",
            &format!("{procedures}\n"),
            &[
                &format!("puts [q {text}]"),
                &format!("if {{[q {text}]}} {{puts y}}"),
                &format!("proc p {{}} {{return [q {text}]}}; puts [p]"),
            ],
        );
    }
}

/// #3406
#[test]
fn a_procedure_that_spells_its_reads_keeps_no_other_global() {
    let source = "proc q {c} {if {$c} {return 1}; return [expr {$c + 1}]}\n\
                  set g 3\nputs [q 0]\nset g 4\nputs $g\n";
    let optimised = statements_of(&opt_under(source, "8.6"));
    assert!(!optimised.contains("set g 3"), "{optimised}");
}

/// #3407: a script a procedure runs at the global frame reads the global.
#[test]
fn a_procedure_runs_a_script_that_reads_a_global() {
    for script in [
        "uplevel #0 {puts $g}",
        "uplevel #0 {puts [set g]}",
        "uplevel #0 {if {$g} {puts y}}",
        "uplevel #0 {catch {puts $g}}",
        "uplevel #0 {eval $::code}",
        "uplevel #0 {upvar 0 g z; puts $z}",
        "uplevel #0 [list eval {puts $g}]",
        "uplevel #0 [list if {$g} {puts y}]",
        "uplevel #0 [list r]",
        "uplevel #0 set g",
        "uplevel #0 \"puts \\$g\"",
        "if 1 {uplevel #0 {puts $g}}",
        "namespace eval :: {puts $g}",
    ] {
        keeps_what_it_reads(
            "8.4",
            &format!(
                "set code {{puts $g}}\nproc r {{}} {{global g; puts $g}}\nproc p {{}} {{{script}}}\n"
            ),
            &["p", "if 1 {p}", "puts [p]"],
        );
    }
}

/// A script the module can read keeps no more than it reads.
#[test]
fn a_known_script_at_the_global_frame_keeps_no_other_global() {
    for script in [
        "uplevel #0 [list puts hi]",
        "uplevel #0 {puts hi}",
        "if 1 {uplevel #0 [list puts hi]}",
    ] {
        let source = format!("proc p {{}} {{{script}}}\nset g 3\np\nset g 4\nputs $g\n");
        let optimised = statements_of(&opt_under(&source, "8.6"));
        assert!(!optimised.contains("set g 3"), "{source}\n{optimised}");
    }
}

/// A script the top level runs in another frame, or in a namespace, evaluates
/// text that names a global.
#[test]
fn a_script_at_the_top_level_evaluates_an_expression_a_variable_holds() {
    keeps_what_it_reads(
        "8.4",
        "set c {$g > 2}\n",
        &[
            "uplevel #0 {puts [expr $::c]}",
            "uplevel #0 {if $c {puts y}}",
            "uplevel #0 {while $c {puts y; break}}",
            "uplevel #0 {set r [expr $c]; puts $r}",
            "uplevel #0 {catch {expr $c} m; puts $m}",
            "uplevel #0 {uplevel #0 {puts [expr $c]}}",
            "if 1 {uplevel #0 {puts [expr $c]}}",
            "namespace eval :: {puts [expr $c]}",
            "namespace eval n {puts [expr $::c]}",
            "namespace eval n {namespace eval m {if $::c {puts y}}}",
        ],
    );
}

/// A procedure whose expressions can hold only numbers reads no global.
#[test]
fn a_procedure_that_evaluates_numbers_keeps_no_global() {
    for body in [
        "if ![info exists a] {puts z}",
        "if [string length $a] {puts z}",
        "foreach x 1 {if [catch {set a}] continue}",
        "for {set i 0} {$i < 2} {incr i} {puts [expr $i + 1]}",
    ] {
        let source = format!("proc r {{a}} {{{body}}}\nset g 3\nr 1\nset g 4\nputs $g\n");
        let optimised = statements_of(&opt_under(&source, "8.6"));
        assert!(!optimised.contains("set g 3"), "{source}\n{optimised}");
    }
}

/// What a value could spell keeps a store, and hides no warning.
#[test]
fn a_store_a_callee_reads_only_by_value_is_still_reported() {
    for (body, call) in [
        ("return [expr $a * 2]", "r 1"),
        ("if ![info exists a] {puts z}", "r 1"),
        ("uplevel #0 $a", "r {}"),
        ("namespace eval n {puts hi}", "r 1"),
        ("", "uplevel #0 {puts [expr $argc + 1]}"),
    ] {
        let source =
            format!("proc r {{a}} {{{body}}}\nset h 1\n{call}\nset g 3\nset g 4\nputs $g\n");
        let codes: Vec<(u64, String)> = diagnostics_at(&source, "tcl8.6", &["W211", "W220"])
            .into_iter()
            .filter(|(_, _, code)| code == "W211" || code == "W220")
            .map(|(line, _, code)| (line, code))
            .collect();
        assert_eq!(codes.len(), 2, "{source}\n{codes:?}");
    }
}
