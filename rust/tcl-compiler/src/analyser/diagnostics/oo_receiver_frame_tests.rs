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

//! W210 inside `TclOO` method bodies that call unqualified commands (#2607),
//! and the shadows that must keep it silent ([`crate::receiver_frame`]).
//!
//! Every positive fails in tclsh 8.6.18 and 9.0.4 with
//! `can't read "…": no such variable` at the flagged read. Every shadow case
//! runs cleanly there and prints `5`: an object-local or `::oo::Helpers`
//! `string` runs `uplevel 1 {set count 5}`, so the read the analyser would
//! otherwise flag is bound. Every false-positive guard runs cleanly too.

use crate::analyser::Analyser;

/// `(1-based line, 1-based column)` of every W210, checked identical between
/// the whole-file and per-item paths.
fn w210(src: &str, dialect: &str) -> Vec<(usize, usize)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(usize, usize)> = result
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "W210")
            .map(|d| {
                let off = d.span.start() as usize;
                let before = &src[..off];
                let line = before.matches('\n').count() + 1;
                let col = off - before.rfind('\n').map_or(0, |i| i + 1) + 1;
                (line, col)
            })
            .collect();
        out.sort_unstable();
        out
    };
    let whole = collect(Analyser::new().analyse(src, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(src, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item disagree on {src}");
    whole
}

fn assert_on(dialects: &[&str], src: &str, expected: &[(usize, usize)]) {
    for dialect in dialects {
        assert_eq!(w210(src, dialect), expected, "{dialect}\n{src}");
    }
}

const BOTH: [&str; 2] = ["tcl8.6", "tcl9.0"];

/// The shadowed method every shadow case shares: without the shadow, `count`
/// is never bound and tclsh raises `can't read "count"`.
const READS_COUNT: &str = "method m {} { string length abc; return $count }";

// ---- positives -------------------------------------------------------------

#[test]
fn issue_2607_repro_variant_1_flags_the_unbound_read() {
    let src = "oo::class create C {\n    method m {} { return $count }\n}\n[C new] m\n";
    assert_on(&BOTH, src, &[(2, 26)]);
}

#[test]
fn unbound_read_after_an_unqualified_call_flags() {
    let src = format!("oo::class create C {{ {READS_COUNT} }}\n[C new] m\n");
    assert_on(&BOTH, &src, &[(1, 62)]);
}

#[test]
fn constructor_destructor_and_class_method_bodies_flag() {
    assert_on(
        &BOTH,
        "oo::class create C {\n    constructor {} { string length abc; set y $undefined }\n}\nC new\n",
        &[(2, 47)],
    );
    assert_on(
        &BOTH,
        "oo::class create C {\n    destructor { string length abc; puts $undefined }\n}\n[C new] destroy\n",
        &[(2, 42)],
    );
    assert_on(
        &BOTH,
        "oo::class create C {\n    self method m {} { string length abc; return $missing }\n}\nC m\n",
        &[(2, 50)],
    );
}

// ---- shadows: the proof must abstain --------------------------------------

fn assert_shadowed(prefix: &str, class_body: &str, suffix: &str) {
    let src =
        format!("{prefix}oo::class create C {{\n{class_body}\n    {READS_COUNT}\n}}\n{suffix}");
    assert_on(&BOTH, &src, &[]);
}

#[test]
fn my_eval_defining_an_object_local_command_abstains() {
    assert_shadowed(
        "",
        "    constructor {} { my eval {proc string args {uplevel 1 {set count 5}}} }",
        "[C new] m\n",
    );
}

#[test]
fn exported_or_forwarded_eval_abstains() {
    assert_shadowed(
        "",
        "",
        "oo::define C export eval\nset o [C new]\n$o eval {proc string args {uplevel 1 {set count 5}}}\n$o m\n",
    );
    assert_shadowed(
        "",
        "",
        "set o [C new]\noo::objdefine $o export eval\n$o eval {proc string args {uplevel 1 {set count 5}}}\n$o m\n",
    );
    assert_shadowed(
        "",
        "    forward e my eval\n    constructor {} { my e {proc string args {uplevel 1 {set count 5}}} }",
        "[C new] m\n",
    );
}

#[test]
fn commands_created_in_a_computed_object_namespace_abstain() {
    assert_shadowed(
        "",
        "",
        "set o [C new]\nproc [info object namespace $o]::string args {uplevel 1 {set count 5}}\n$o m\n",
    );
    assert_shadowed(
        "",
        "",
        "set o [C new]\nnamespace eval [info object namespace $o] {proc string args {uplevel 1 {set count 5}}}\n$o m\n",
    );
    assert_shadowed(
        "",
        "    constructor {} { namespace eval [self namespace] {proc string args {uplevel 1 {set count 5}}} }",
        "[C new] m\n",
    );
    assert_shadowed(
        "",
        "    constructor {} { namespace inscope [namespace current] {proc string args {uplevel 1 {set count 5}}} }",
        "[C new] m\n",
    );
}

#[test]
fn a_relative_proc_defined_inside_a_method_abstains() {
    assert_shadowed(
        "",
        "    constructor {} { proc string args {uplevel 1 {set count 5}} }",
        "[C new] m\n",
    );
}

#[test]
fn a_helpers_namespace_definition_abstains() {
    let shadow = "proc shadowstring args {uplevel 1 {set count 5}}\n";
    assert_shadowed(
        "proc ::oo::Helpers::string args {uplevel 1 {set count 5}}\n",
        "",
        "[C new] m\n",
    );
    assert_shadowed(
        &format!("{shadow}interp alias {{}} ::oo::Helpers::string {{}} ::shadowstring\n"),
        "",
        "[C new] m\n",
    );
    assert_shadowed(
        &format!("{shadow}rename ::shadowstring ::oo::Helpers::string\n"),
        "",
        "[C new] m\n",
    );
}

#[test]
fn namespace_resolution_changes_abstain() {
    let lib = "namespace eval ::shadow { namespace export string; proc string args {uplevel 1 {set count 5}} }\n";
    assert_shadowed(
        lib,
        "    constructor {} { namespace path ::shadow }",
        "[C new] m\n",
    );
    assert_shadowed(
        lib,
        "    constructor {} { namespace import ::shadow::string }",
        "[C new] m\n",
    );
}

// ---- false-positive guards --------------------------------------------------

#[test]
fn bound_reads_in_method_bodies_stay_silent() {
    for src in [
        // Class-level `variable`, written by the constructor.
        "oo::class create C {\n    variable count\n    constructor {} { set count 0 }\n    method m {} { incr count; return $count }\n}\n[C new] m\n",
        // Class-level `variable` written by a sibling method only.
        "oo::class create C {\n    variable v\n    constructor {} { my setv }\n    method setv {} { set v 3 }\n    method m {} { string length abc; return $v }\n}\n[C new] m\n",
        // `my variable` and `variable` inside the body.
        "oo::class create C {\n    constructor {} { my variable x; set x 1 }\n    method m {} { my variable x; string length abc; return $x }\n}\n[C new] m\n",
        "oo::class create C {\n    constructor {} { variable x; set x 1 }\n    method m {} { variable x; string length abc; return $x }\n}\n[C new] m\n",
        // `upvar`, `global`, `namespace upvar`.
        "oo::class create C {\n    method m {n} { upvar 1 $n v; string length abc; return $v }\n}\nset q 1\n[C new] m q\n",
        "set g 1\nnamespace eval ::ns { variable nv 2 }\noo::class create C {\n    method m {} { global g; namespace upvar ::ns nv local; string length abc; return [list $g $local] }\n}\n[C new] m\n",
        // `info exists` guard, `catch`, `try`.
        "oo::class create C {\n    method m {} { string length abc; if {[info exists x]} { return $x }; return none }\n}\n[C new] m\n",
        "oo::class create C {\n    method m {} {\n        string length abc\n        catch {set y $undefined} err\n        try { set z $undefined2 } on error {e2} { set z fallback }\n        return [list $err $z]\n    }\n}\n[C new] m\n",
        // A sibling method binding the caller's frame through `upvar 1`.
        "oo::class create C {\n    method setx {} { upvar 1 x x; set x 1 }\n    method m {} { my setx; string length abc; return $x }\n}\n[C new] m\n",
        // Constructor and destructor reading a class variable.
        "oo::class create C {\n    variable d\n    constructor {a} { set d $a; string length abc }\n    destructor { string length abc; set d {} }\n    method m {} { return $d }\n}\nset o [C new 4]\n$o m\n$o destroy\n",
        // `my varname` then `my variable`.
        "oo::class create C {\n    method m {} { set [my varname q] 7; my variable q; string length abc; return $q }\n}\n[C new] m\n",
        // `dict with` unpacking.
        "oo::class create C {\n    method m {d} { string length abc; dict with d {}; foreach {k v} $d { lappend out $k }; return [list $out $a] }\n}\n[C new] m {a 1}\n",
        // An `oo::objdefine` variable written by another per-object method.
        "oo::object create o\noo::objdefine o {\n    variable w\n    method init {} { set w 5 }\n    method m {} { string length abc; return $w }\n}\no init\no m\n",
    ] {
        assert_on(&BOTH, src, &[]);
    }
}

#[test]
fn tcl9_classvariable_binds_the_name() {
    let src = "oo::class create C {\n    method m {} { string length abc; classvariable shared; set shared 1; return $shared }\n}\n[C new] m\n";
    assert_on(&["tcl9.0"], src, &[]);
}
