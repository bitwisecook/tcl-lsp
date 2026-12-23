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

//! A builtin reached through a rename, an alias or another builtin's name
//! keeps its variable reads and writes: what `tcl opt` rewrites around such a
//! call behaves alike under each release's tclsh.

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/rewrite.rs"]
mod rewrite;

use common::{RELEASES, run_tclsh_file, tclshs_from};
use reports::diagnostics_at;
use rewrite::{opt_under, rewrite_behaves_alike, rewrite_behaves_alike_under, statements_of};
use std::path::Path;

/// Run `source` and its full rewrite under one release and require the same
/// result, with `expected` as the original's output.
fn assert_rewrite_keeps(source: &str, expected: &str, (series, tclsh): (&str, &str)) -> String {
    let original = run_tclsh_file(Path::new(tclsh), source).expect("run original");
    assert!(
        original.success() && original.stderr.is_empty(),
        "{original:?}"
    );
    assert_eq!(
        original.stdout,
        expected.as_bytes(),
        "tclsh{series}: {source}"
    );
    let optimised = statements_of(&opt_under(source, series));
    let rewritten = run_tclsh_file(Path::new(tclsh), &optimised).expect("run rewrite");
    assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
    optimised
}

/// #3237: a direct call reads what the builtin it reaches reads, however many
/// renames or aliases lead there and wherever they are declared.
#[test]
fn a_direct_call_through_several_bindings_keeps_its_reads() {
    let bindings = [
        ("rename incr plus\nrename plus add\n", ""),
        ("rename incr plus\n", "interp alias {} add {} plus\n"),
        ("", "rename incr plus\nrename plus add\n"),
        ("interp alias {} plus {} incr\nrename plus add\n", ""),
        ("rename incr a\nrename a b\ninterp alias {} add {} b\n", ""),
        // Either branch reads the cell, so neither may lose the store.
        (
            "if {[clock seconds] > 0} {rename incr add} else {rename append add}\n",
            "",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (before, after) in bindings {
            let source = format!(
                "{before}proc p {{}} {{set unused 33; set n 41; add n 1; puts $n}}\n{after}p\n"
            );
            let optimised = assert_rewrite_keeps(&source, "42\n", (series, &tclsh));
            if after.is_empty() {
                assert!(!optimised.contains("set unused 33"), "{optimised}");
            }
        }
        for (builtin, body, expected) in [
            ("append", "set n 41; add n x; puts $n", "41x\n"),
            ("lset", "set n {a b}; add n 1 X; puts $n", "a X\n"),
            ("regexp", "set n 41; add q abc n; puts $n", "41\n"),
            ("info", "set n 41; puts [add exists n]", "1\n"),
            ("foreach", "set n 41; add x {1 2} {incr n}; puts $n", "43\n"),
            ("if", "set n 41; add 1 {incr n}; puts $n", "42\n"),
            ("catch", "set n 41; add {incr n}; puts $n", "42\n"),
        ] {
            let source =
                format!("rename {builtin} via\nrename via add\nproc p {{}} {{{body}}}\np\n");
            assert_rewrite_keeps(&source, expected, (series, &tclsh));
        }
    }
}

/// #3239: a builtin's name that a rename or an alias gave to another builtin
/// has that builtin's variable roles.
#[test]
fn a_name_taken_from_a_builtin_has_the_roles_of_the_command_it_reaches() {
    let bindings = [
        "rename lassign saved\nrename incr lassign\n",
        "rename lassign saved\ninterp alias {} lassign {} incr\n",
        "if {[clock seconds] > 0} {rename lassign saved; rename incr lassign}\n",
    ];
    let programs = [
        ("puts [lassign n 1]; puts ${1}", "42\nkeep\n"),
        ("lassign n 1; puts ${1}; puts $n", "keep\n42\n"),
        ("if {[lassign n 1] > 3} {puts ${1}}; puts $n", "keep\n42\n"),
    ];
    for (series, tclsh) in tclshs_from("8.5") {
        for before in bindings {
            for (body, expected) in programs {
                let source = format!("{before}proc p {{}} {{set n 41; set 1 keep; {body}}}\np\n");
                assert_rewrite_keeps(&source, expected, (series, &tclsh));
            }
        }
    }
}

/// #3236: a renamed or aliased command that only writes its variable is seen
/// to write it in a substitution, and to leave it alone where it may not run.
#[test]
fn a_nested_rebound_write_is_seen() {
    let programs = [
        ("rename regexp add", "puts [add b abc n]; puts $n", "1\nb\n"),
        (
            "rename regexp add",
            "puts [add q abc n]; puts $n",
            "0\n41\n",
        ),
        ("rename scan add", "puts [add 7 %d n]; puts $n", "1\n7\n"),
        (
            "rename scan add",
            "if {[add 7 %d n]} {puts $n}; puts $n",
            "7\n7\n",
        ),
        (
            "rename regexp via; rename via add",
            "switch [add b abc n] {1 {puts one}}; puts $n",
            "one\nb\n",
        ),
        (
            "interp alias {} add {} set n",
            "puts [add 5]; puts $n",
            "5\n5\n",
        ),
        (
            "interp alias {} add {} set",
            "set f 0; puts [expr {$f && [add n 5]}]; puts $n",
            "0\n41\n",
        ),
        (
            "interp alias {} add {} set",
            "puts [catch {error x; add n 5}]; puts $n",
            "1\n41\n",
        ),
        (
            "rename catch add",
            "puts [add {error x} n]; puts $n",
            "1\nx\n",
        ),
        (
            "if {[clock seconds] > 0} {rename expr add} else {rename list add}",
            "puts [add {[incr n] + 1}]; puts $n",
            "43\n42\n",
        ),
        (
            "if {[clock seconds] > 0} {rename regexp add} else {rename string add}",
            "puts [add b abc n]; puts $n",
            "1\nb\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (before, body, expected) in programs {
            let source = format!("{before}\nproc p {{}} {{set n 41; {body}}}\np\n");
            assert_rewrite_keeps(&source, expected, (series, &tclsh));
        }
    }
}

/// #3238: a computed variable name blinds the function whichever name the
/// command that takes it is called by.
#[test]
fn a_rebound_builtin_with_a_computed_name_keeps_every_store() {
    let programs = [
        ("rename incr add", "puts [add $v]", "42\n"),
        ("rename incr via; rename via add", "puts [add $v]", "42\n"),
        ("interp alias {} add {} incr", "return [add $v]", "42\n"),
        ("rename incr add", "set r [add $v]; puts $r", "42\n"),
        ("rename incr add", "if {[add $v] > 1} {puts y}", "y\n"),
        ("rename incr add", "puts [expr {[add $v] + 1}]", "43\n"),
        ("rename append add", "puts [add $v x]", "41x\n"),
        ("rename info add", "puts [add exists $v]", "1\n"),
        ("rename info add", "puts [lsort [add locals]]", "n v\n"),
        ("rename subst add", "puts [add \\$$v]", "41\n"),
        ("interp alias {} add {} set", "add $v 5; puts $n", "5\n"),
        (
            "rename regexp add",
            "puts [add b abc $v]; puts $n",
            "1\nb\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (before, body, expected) in programs {
            for late in [false, true] {
                let (first, last) = if late { ("", before) } else { (before, "") };
                let call = if body.starts_with("return") {
                    "puts [p n]"
                } else {
                    "p n"
                };
                let source =
                    format!("{first}\nproc p {{v}} {{set n 41; {body}}}\n{last}\n{call}\n");
                assert_rewrite_keeps(&source, expected, (series, &tclsh));
            }
        }
    }
}

/// The plain builtin and a procedure that takes its name keep the folds and
/// eliminations they had.
#[test]
fn plain_and_shadowed_builtins_still_optimise() {
    for (series, tclsh) in tclshs_from("8.4") {
        let plain = "proc p {} {set unused 33; set n 41; incr n; puts $n}\np\n";
        let optimised = rewrite_behaves_alike(plain, series, &tclsh);
        assert!(
            optimised.contains("puts 42") && !optimised.contains("set unused 33"),
            "{optimised}"
        );
        let shadowed = "rename incr plus\nproc incr {v} {return kept}\n\
             proc p {} {set unused 33; set n 41; puts [incr n]; puts $n}\np\n";
        let optimised = assert_rewrite_keeps(shadowed, "kept\n41\n", (series, &tclsh));
        assert!(!optimised.contains("set unused 33"), "{optimised}");
        for profile in ["readability", "standard", "aggressive"] {
            rewrite_behaves_alike_under(plain, series, &tclsh, profile);
            rewrite_behaves_alike_under(shadowed, series, &tclsh, profile);
        }
    }
}

/// A builtin that accepts an unset variable accepts it under another name
/// too, and a real read before set beside one is still reported.
#[test]
fn a_rebound_builtin_reads_before_set_as_the_plain_one_does() {
    let programs = [
        ("info", "if {[C exists x]} {puts y}", false),
        ("append", "puts [C s x]\nputs $s", false),
        ("lappend", "if {[llength [C s x]]} {puts $s}", false),
        ("unset", "C -nocomplain x\nputs done", false),
        ("set", "puts [C x 1]\nputs $x", false),
        ("scan", "puts [C 7 %d x]\nputs $x", false),
        ("catch", "puts [C {error x} m]\nputs $m", false),
        ("set", "puts [C x]", true),
        ("append", "C s y\nputs $s$x", true),
        ("append", "puts [C s $x]", true),
    ];
    for series in RELEASES {
        for (builtin, body, reports) in programs {
            for binding in [
                format!("rename {builtin} add"),
                format!("rename {builtin} via; rename via add"),
                format!("interp alias {{}} add {{}} {builtin}"),
            ] {
                let body = body.replacen('C', "add", 1);
                let source = format!("{binding}\nproc p {{}} {{\n{body}\n}}\np\n");
                let found = diagnostics_at(&source, &format!("tcl{series}"), &["W210"]);
                let count = found.iter().filter(|(_, _, code)| code == "W210").count();
                assert_eq!(count, usize::from(reports), "{source}\n{found:?}");
            }
        }
    }
}
