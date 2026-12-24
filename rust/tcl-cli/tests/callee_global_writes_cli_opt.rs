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

//! `tcl opt` keeps a global or namespace variable that a called procedure
//! writes, by whatever route the name or the code reaches it (#3085, #3169).

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/rewrite.rs"]
mod rewrite;

use common::tclshs_from;
use reports::{diagnostics_at, run_tclsh};
use rewrite::{opt_under, rewrite_behaves_alike};

const BUMP: &str = "proc bump {n} {upvar 1 $n v; incr v}\n";

/// Each of `procedures` makes the call `c` write the global `g`, which the
/// top level set to `1` before the call and prints after it.
fn assert_global_is_kept(first: &str, procedures: &[&str]) {
    for (series, tclsh) in tclshs_from(first) {
        for body in procedures {
            let source = format!("{BUMP}{body}\nset g 1\nc\nputs $g\n");
            assert_prints(&tclsh, series, &source, "2\n");
        }
    }
}

fn assert_prints(tclsh: &str, series: &str, source: &str, printed: &str) {
    assert_eq!(
        run_tclsh(tclsh, source),
        Some((true, printed.to_owned())),
        "tclsh{series}: {source}"
    );
    rewrite_behaves_alike(source, series, tclsh);
}

#[test]
fn a_name_forwarded_to_a_linking_callee_may_be_a_global_3085() {
    assert_global_is_kept(
        "8.4",
        &[
            "proc w {n} {bump $n}\nproc c {} {w ::g}",
            "proc w {n} {bump $n}\nproc x {n} {w $n}\nproc c {} {x ::g}",
            "proc deep {n} {upvar 2 $n v; incr v}\nproc mid {n} {deep $n}\nproc c {} {mid ::g}",
            "proc w {n} {return [bump $n]}\nproc c {} {set r [w ::g]}",
            "proc w {n} {if {[bump $n]} {}}\nproc c {} {w ::g}",
            "proc w {{n ::g}} {bump $n}\nproc c {} {w}",
            "proc w {args} {foreach n $args {bump $n}}\nproc c {} {w ::g}",
            "proc w {n} {bump ::$n}\nproc c {} {w g}",
            "interp alias {} al {} bump\nproc w {n} {al $n}\nproc c {} {w ::g}",
        ],
    );
}

#[test]
fn a_computed_name_for_a_linking_callee_may_be_a_global_3085() {
    assert_global_is_kept(
        "8.4",
        &[
            "proc c {} {set n ::g; bump $n}",
            "proc c {} {bump ::[set x g]}",
            "proc c {} {bump [lindex {::g} 0]}",
            "proc b {} {set k ::g; upvar 1 $k v; incr v}\nproc c {} {b}",
            "proc c {} {after 0 {bump ::g}; update}",
            "proc w {args} {bump ::g}\ntrace add variable z write w\nproc c {} {set ::z 1}",
        ],
    );
}

#[test]
fn a_linking_callee_run_at_the_global_frame_writes_a_global_3085() {
    assert_global_is_kept(
        "8.4",
        &[
            "proc c {} {uplevel #0 {bump g}}",
            "proc c {} {uplevel #0 [list bump g]}",
            "proc c {} {uplevel #0 {if {1} {bump g}}}",
            "proc c {} {uplevel #0 {set z [bump g]}}",
            "proc m {} {uplevel 1 {bump g}}\nproc c {} {uplevel #0 m}",
            "proc m {} {uplevel 1 {bump g}}\nproc c {} {global g; m}",
        ],
    );
}

#[test]
fn a_command_prefix_a_procedure_passes_may_write_a_global_3085() {
    let compare = "proc cmp {a b} {incr ::g; string compare $a $b}\n";
    let programs = [
        "proc c {} {lsort -command cmp {a b}}",
        "proc c {} {return [lsort -command cmp {a b}]}",
        "proc c {} {lsort -command [list cmp] {a b}}",
        "proc c {} {after 0 {lsort -command cmp {a b}}; update}",
    ]
    .map(|body| format!("{compare}{body}"));
    assert_global_is_kept("8.4", &programs.each_ref().map(String::as_str));
}

#[test]
fn a_lambda_a_procedure_applies_may_write_a_global_3085() {
    assert_global_is_kept(
        "8.5",
        &[
            "proc c {} {apply {{} {incr ::g}}}",
            "proc c {} {apply {{} {upvar #0 g v; incr v}}}",
            "proc c {} {apply {{n} {bump $n}} ::g}",
            "proc w {} {incr ::g}\nproc c {} {apply {{} {w}}}",
            "namespace eval m {proc w {} {incr ::g}}\nproc c {} {apply {{} {w} ::m}}",
            "proc c {} {apply {{} {apply {{} {incr ::g}}}}}",
            "proc c {} {apply {{} {uplevel 1 {incr ::g}}}}",
            "proc c {} {lsort -command {apply {{a b} {incr ::g; string compare $a $b}}} {a b}}",
            "proc cmp {a b} {incr ::g; string compare $a $b}\n\
             proc c {} {set o {-command cmp}; lsort {*}$o {a b}}",
        ],
    );
    assert_global_is_kept(
        "8.6",
        &[
            "proc w {} {incr ::g}\nproc c {} {coroutine k w}",
            "proc w {n} {bump $n}\nproc c {} {coroutine k w ::g}",
        ],
    );
}

/// A command the IR keeps whole still runs its body in the procedure's frame.
#[test]
fn a_body_word_of_a_command_kept_whole_may_write_a_global_3287() {
    assert_global_is_kept(
        "8.4",
        &[
            "proc c {} {set r [if 1 {incr ::g}]}",
            "proc c {} {set r [switch a {a {incr ::g}}]}",
            "proc c {} {set r [switch -- a a {incr ::g}]}",
            "proc i {b} {if 1 $b}\nproc c {} {i {incr ::g}}",
        ],
    );
    assert_global_is_kept(
        "8.5",
        &[
            "proc w {} {incr ::g}\nproc c {} {set d {a 1}; dict with d {w}}",
            "proc c {} {set d {a 1}; dict with d {global g; incr g}}",
            "proc c {} {set d {a 1}; dict with d {upvar #0 g v}; incr v}",
            "proc c {} {set d {a 1}; dict with d {bump ::g}}",
            "proc c {} {set d {a 1}; dict with d {apply {{} {incr ::g}}}}",
            "proc c {} {set d {a 1}; dict update d a x {incr ::g}}",
            "proc c {} {dict filter {a 1} script {k v} {incr ::g; expr 1}}",
            "proc c {} {uplevel #0 {set d {a 1}; dict with d {incr g}}}",
        ],
    );
}

#[test]
fn a_computed_bound_variable_may_be_a_global_3287() {
    let programs = [
        (
            "8.4",
            "proc c {n} {foreach $n {4 2} {}}\nset g 1\nc ::g\nputs $g\n",
        ),
        (
            "8.4",
            "proc c {n} {catch {error 2} $n}\nset g 1\nc ::g\nputs $g\n",
        ),
        (
            "8.5",
            "proc c {n} {switch -regexp -matchvar $n -- 2 {2 {}}}\nset g 1\nc ::g\nputs $g\n",
        ),
        (
            "8.5",
            "proc c {} {switch -regexp -matchvar ::g -- 2 {2 {}}}\nset g 1\nc\nputs $g\n",
        ),
        (
            "8.6",
            "proc c {n} {try {error 2} on error $n {}}\nset g 1\nc ::g\nputs $g\n",
        ),
    ];
    for (first, source) in programs {
        for (series, tclsh) in tclshs_from(first) {
            assert_prints(&tclsh, series, source, "2\n");
        }
    }
}

#[test]
fn a_coroutine_command_runs_above_the_global_frame_3287() {
    assert_global_is_kept(
        "8.6",
        &[
            "proc c {} {coroutine k bump g}",
            "proc w {} {uplevel 1 {incr g}}\nproc c {} {coroutine k w}",
            "namespace eval ns {proc w {n} {upvar 1 $n v; incr v}\n\
             proc c {} {coroutine k w g}}\nproc c {} {ns::c}",
        ],
    );
}

/// The caller-frame summary reads the same bodies.
#[test]
fn a_callee_reaches_its_caller_from_a_body_kept_whole_3287() {
    let programs = [
        "proc c {d} {dict with d {uplevel 1 {set x 2}}}\n\
         proc q {} {set x 1; c {a 1}; return $x}\nputs [q]\n",
        "proc c {d} {dict with d {upvar 1 x y}; set y 2}\n\
         proc q {} {set x 1; c {a 1}; return $x}\nputs [q]\n",
    ];
    for (series, tclsh) in tclshs_from("8.5") {
        for source in programs {
            assert_prints(&tclsh, series, source, "2\n");
        }
    }
}

/// A relative qualified spelling names a namespace variable as an absolute
/// one does.
#[test]
fn a_relative_namespace_variable_is_kept_across_a_writing_callee_3169() {
    let inc = "namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\n";
    let programs = [
        (
            "proc q {} {set ns::n 1; ns::inc; return $ns::n}\nputs [q]\n",
            "2\n",
        ),
        ("set ns::n 1\nns::inc\nputs $ns::n\n", "2\n"),
        // #3160: the write in `q` is spelled out rather than linked.
        (
            "proc q {} {set a::b 4}\nnamespace eval a {}\nset a::b 3\nq\nputs $a::b\n",
            "4\n",
        ),
        (
            "namespace eval a {}\nset a::b 3\nset a:::b 4\nputs $a::b\n",
            "4\n",
        ),
        (
            "namespace eval a {}\nset a::b 3\nincr a:::b\nputs $a::b\n",
            "4\n",
        ),
        (
            "namespace eval a {}\nset a::b 3\nupvar 0 a:::b z\nset z 4\nputs $a::b\n",
            "4\n",
        ),
        (
            "proc q {} {set ns::n 1; ns::inc; if {$ns::n == 1} {return stale}; return ok}\n\
             puts [q]\n",
            "ok\n",
        ),
        (
            "proc m {} {ns::inc}\nproc q {} {set ns::n 1; m; return $ns::n}\nputs [q]\n",
            "2\n",
        ),
        (
            "namespace eval a {namespace eval b {variable n 0; proc inc {} {variable n; incr n}}\n\
             proc q {} {set b::n 1; b::inc; return $b::n}}\nputs [a::q]\n",
            "2\n",
        ),
        (
            "proc w {n} {bump $n}\nproc q {} {set ns::n 1; w ns::n; return $ns::n}\nputs [q]\n",
            "2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed) in programs {
            assert_prints(&tclsh, series, &format!("{BUMP}{inc}{program}"), printed);
        }
    }
}

#[test]
fn a_global_no_callee_can_write_still_folds_3085() {
    let programs = [
        ("8.4", "proc w {n} {bump n; return $n}\nproc c {} {w 3}"),
        (
            "8.4",
            "proc w {n} {upvar 1 $n v; bump v}\nproc c {} {set x 1; w x; return $x}",
        ),
        (
            "8.4",
            "proc cmp {a b} {string compare $a $b}\nproc c {} {lsort -command cmp {a b}}",
        ),
        ("8.4", "proc c {} {set r [catch {set g 5}]}"),
        ("8.4", "proc c {} {set i 0; lsort -index $i {{a b} {c d}}}"),
        ("8.5", "proc c {} {set d {a 1}; dict with d {set g 5}}"),
        ("8.5", "proc c {} {apply {{x} {set g 5; return $x}} 1}"),
    ];
    for (first, body) in programs {
        for (series, tclsh) in tclshs_from(first) {
            let source = format!("{BUMP}{body}\nset g 1\nc\nputs $g\n");
            rewrite_behaves_alike(&source, series, &tclsh);
            let report = opt_under(&source, series);
            assert!(report.contains("puts 1"), "tclsh{series}:\n{report}");
        }
    }
}

/// A write the optimiser now assumes is not one a diagnostic may assume.
#[test]
fn a_local_nothing_sets_is_still_reported_beside_a_called_script_3287() {
    for body in [
        "lsort -command cmp {b a}",
        "lsort -command [list cmp] {b a}",
        "set r [if 1 {cmp a b}]",
    ] {
        let source = format!(
            "proc cmp {{a b}} {{incr ::g; string compare $a $b}}\n\
             proc c {{}} {{{body}; return $unset}}\nset g 1\nc\n"
        );
        let found = diagnostics_at(&source, "tcl8.6", &["W210"]);
        let count = found.iter().filter(|(_, _, code)| code == "W210").count();
        assert_eq!(count, 1, "{source}\n{found:?}");
    }
}
