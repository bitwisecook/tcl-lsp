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
//! and the shadows that must keep it silent (`method_reads` in tcl-diagnostics).
//!
//! Every positive fails in tclsh 8.6.18 and 9.0.4 with
//! `can't read "…": no such variable` at the flagged read. Every shadow case
//! runs cleanly there and prints `5`: an object-local or `::oo::Helpers`
//! `string` runs `uplevel 1 {set count 5}`, so the read the analyser would
//! otherwise flag is bound. Every false-positive guard runs cleanly too.

use tcl_diagnostics::analyser::Analyser;

/// `(1-based line, 1-based column)` of every W210, checked identical between
/// the whole-file and per-item paths.
fn w210(src: &str, dialect: &str) -> Vec<(usize, usize)> {
    crate::install_surfaces();
    let collect = |result: tcl_diagnostics::analyser::AnalysisResult| {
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
        // `info exists` guard.
        "oo::class create C {\n    method m {} { string length abc; if {[info exists x]} { return $x }; return none }\n}\n[C new] m\n",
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

/// A read inside `catch` / `try` is still a read before any set: tclsh
/// 8.6.18 and 9.0.4 both return `{can't read "undefined": no such variable}
/// fallback`. A plain procedure with the same body flags both reads, and an
/// admitted method body is analysed exactly as one (#2607); this case was
/// silent only while the module rule refused every method in the file.
#[test]
fn reads_caught_by_catch_or_try_flag_as_in_a_procedure() {
    let body = "        string length abc\n        catch {set y $undefined} err\n        try { set z $undefined2 } on error {e2} { set z fallback }\n        return [list $err $z]\n";
    assert_on(
        &BOTH,
        &format!("oo::class create C {{\n    method m {{}} {{\n{body}    }}\n}}\n[C new] m\n"),
        &[(4, 22), (5, 21)],
    );
    assert_on(
        &BOTH,
        &format!("proc p {{}} {{\n{body}}}\np\n"),
        &[(3, 22), (4, 21)],
    );
}

#[test]
fn tcl9_classvariable_binds_the_name() {
    let src = "oo::class create C {\n    method m {} { string length abc; classvariable shared; set shared 1; return $shared }\n}\n[C new] m\n";
    assert_on(&["tcl9.0"], src, &[]);
}

// ---- #2607 remainder: clause 1 keeps only the method-specific risks --------

/// Code the module cannot see, an unresolved head or a redefined procedure is
/// the same risk to a method's unqualified heads as to a plain procedure's,
/// and a plain procedure is analysed regardless; so is a method now.
/// tclsh 8.6.18 / 9.0.4 raise `can't read "count"` for every prefix.
#[test]
fn unseen_code_elsewhere_does_not_block_the_proof() {
    for prefix in [
        "package require TclOO\n",
        "catch {source /nonexistent/file.tcl}\n",
        "proc usesUnknown {} { nosuchcmd }\n",
        "proc twice {} { return 1 }\nproc twice {} { return 2 }\n",
    ] {
        let src = format!("{prefix}oo::class create C {{ {READS_COUNT} }}\n[C new] m\n");
        let line = prefix.matches('\n').count() + 1;
        assert_on(&BOTH, &src, &[(line, 62)]);
    }
}

/// The method-specific risks stay: a script computed at run time, or a
/// definition a procedure runs in its caller's frame, can put a `string` in
/// the object's namespace or in `::oo::Helpers`. tclsh 8.6.18 / 9.0.4 print
/// `5` for each.
#[test]
fn computed_or_caller_frame_definitions_reaching_a_method_abstain() {
    assert_shadowed(
        "set script {proc string args {uplevel 1 {set count 5}}}\n",
        "    constructor {s} { eval $s }",
        "[C new $script] m\n",
    );
    assert_shadowed(
        "proc helper {} { uplevel 1 {proc string args {uplevel 1 {set count 5}}} }\n",
        "    constructor {} { helper }",
        "[C new] m\n",
    );
    assert_shadowed(
        "proc helper {s} { uplevel 1 $s }\n",
        "    constructor {} { helper {proc string args {uplevel 1 {set count 5}}} }",
        "[C new] m\n",
    );
    assert_shadowed(
        "set s {proc ::oo::Helpers::string args {uplevel 1 {set count 5}}}\neval [lindex [list $s] 0]\n",
        "",
        "[C new] m\n",
    );
    assert_shadowed(
        "proc helper {s} { eval $s }\nhelper {proc ::oo::Helpers::string args {uplevel 1 {set count 5}}}\n",
        "",
        "[C new] m\n",
    );
    assert_shadowed(
        "",
        "",
        "set o [C new]\nset ns [info object namespace $o]\nnamespace eval $ns {proc string args {uplevel 1 {set count 5}}}\n$o m\n",
    );
}

// ---- #2607 variant 2: a declared instance variable nothing writes ----------

/// A class-level `variable v` links `v` in every method, but declaring it
/// creates nothing: tclsh 8.6.18 / 9.0.4 raise `can't read "v"` when nothing
/// in the program ever writes it.
#[test]
fn issue_2607_variant_2_flags_a_declared_variable_nothing_writes() {
    assert_on(
        &BOTH,
        "oo::class create C { variable v; method m {} { return $v } }\n[C new] m\n",
        &[(1, 55)],
    );
    assert_on(
        &BOTH,
        "oo::class create D { variable v; method m {} { string length abc; return $v } }\n[D new] m\n",
        &[(1, 74)],
    );
}

/// Every way the program can still write the declared variable keeps the read
/// silent. Each runs cleanly in tclsh 8.6.18 and 9.0.4 (the read is bound).
#[test]
fn a_declared_variable_written_anywhere_stays_silent() {
    for src in [
        "oo::class create A { variable v; constructor {} { set v 1 }; method m {} { return $v } }\n[A new] m\n",
        "oo::class create B { variable v; method s {} { set v 2 }; method m {} { return $v } }\nset b [B new]\n$b s\n$b m\n",
        "oo::class create D { variable v; method s {} { my variable v; set v 3 }; method m {} { return $v } }\nset d [D new]\n$d s\n$d m\n",
        "oo::class create E { variable v; method m {} { return $v } }\nset e [E new]\nset [info object namespace $e]::v 4\n$e m\n",
        "oo::class create F { variable v; method m {} { return $v } }\noo::class create G { superclass F; variable v; constructor {} { set v 5 } }\n[G new] m\n",
        "oo::class create H { variable v; method m {} { if {[incr ::n] > 1} { return $v }; set v 6; return first } }\nset h [H new]\n$h m\n$h m\n",
        "oo::class create I { variable v; method m {} { return $v } }\nset i [I new]\noo::objdefine $i { variable v; method s {} { set v 7 } }\n$i s\n$i m\n",
        "oo::class create M { variable v; method s {} { set v 8 } }\noo::class create J { variable v; mixin M; method m {} { return $v } }\nset j [J new]\n$j s\n$j m\n",
        "oo::class create M2 { variable v; method s {} { set v 9 } }\noo::class create K { variable v; method m {} { return $v } }\nset k [K new]\noo::objdefine $k mixin M2\n$k s\n$k m\n",
        "oo::class create G2 { variable v; method s {} { set [my varname v] 5 }; method m {} { return $v } }\nset g [G2 new]\n$g s\n$g m\n",
        // Names computed at run time.
        "oo::class create C { variable v; method s {n} { set $n 1 }; method m {} { return $v } }\nset o [C new]\n$o s [format %c 118]\n$o m\n",
        "oo::class create D { variable v; method s {d} { dict with d {} }; method m {} { return $v } }\nset o [D new]\n$o s [dict create [format %c 118] 2]\n$o m\n",
        "oo::class create E { variable v; method m {} { return $v } }\nset o [E new]\nset [info object namespace $o]::[format %c 118] 3\n$o m\n",
        // A class, package or file the module cannot see may write it.
        "oo::class create C { superclass ::ext::Base; variable v; method m {} { return $v } }\n[C new] m\n",
        "package require ext\noo::class create C { variable v; method m {} { return $v } }\next::init [C new]\n",
    ] {
        assert_on(&BOTH, src, &[]);
    }
    // Tcl 9's `property v` is written through `configure -v`.
    assert_on(
        &["tcl9.0"],
        "oo::configurable create P { property v; variable v; method m {} { return $v } }\nset p [P new]\n$p configure -v 7\n$p m\n",
        &[],
    );
}

// ---- #2607 gaps: single-word definitions and `next` --------------------------

/// `oo::objdefine o method m args body` defines a method without a script
/// block. tclsh 8.6.18 / 9.0.4: `can't read "undefined"`.
#[test]
fn single_member_objdefine_method_bodies_flag() {
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o method m args { return $undefined }\no m\n",
        &[(2, 40)],
    );
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o method m2 {} { string length a; return $undefined2 }\no m2\n",
        &[(2, 56)],
    );
}

/// A method `next` reaches runs at the dispatching method's own level, so
/// its `upvar 1` / `uplevel 1` bind the dispatcher's *caller*, never the
/// dispatcher: tclsh 8.6.18 / 9.0.4 raise `can't read "x"` here, and
/// `info level` reads the same inside both bodies. A `my` dispatch does push
/// a level, so the sibling case stays silent
/// ([`bound_reads_in_method_bodies_stay_silent`]).
#[test]
fn a_read_after_next_is_not_bound_by_the_next_methods_upvar() {
    assert_on(
        &BOTH,
        "oo::class create B { method m {} { upvar 1 x x; set x 1 } }\noo::class create C { superclass B; method m {} { next; return $x } }\n[C new] m\n",
        &[(2, 63)],
    );
    assert_on(
        &BOTH,
        "oo::class create B { method m {} { uplevel 1 {set x 1} } }\noo::class create C { superclass B; method m {} { string length a; next; return $x } }\n[C new] m\n",
        &[(2, 80)],
    );
}

/// `oo::define C method m {} {…}` is the class-level single-member form.
/// tclsh 8.6.18 / 9.0.4: `can't read "undefined"`.
#[test]
fn single_member_define_method_bodies_flag() {
    assert_on(
        &BOTH,
        "oo::class create C\noo::define C method m {} { string length a; return $undefined }\n[C new] m\n",
        &[(2, 52)],
    );
    // Inside a procedure body too.
    assert_on(
        &BOTH,
        "oo::class create C\nproc setup {} {\n    oo::define C method m {} { return $undefined }\n}\nsetup\n[C new] m\n",
        &[(3, 39)],
    );
}

// ---- #2607 variant 2: object dispatch inside a command substitution ---------

/// A method call through an object is a call with a computed head; inside a
/// command substitution it must not switch the proof off any more than as a
/// statement. tclsh 8.6.18 / 9.0.4 raise `can't read "v"` for every form.
#[test]
fn issue_2607_variant_2_flags_through_object_dispatch_in_any_position() {
    let base = "oo::class create C {\n    variable v\n    method get {} { return $v }\n}\n";
    for tail in [
        "[C new] get\n",
        "set o [C new]; $o get\n",
        "set o [C new]; set r [$o get]\n",
        "set o [C new]; puts [$o get]\n",
        "puts [[C new] get]\n",
        "set o [C new]; puts [string length x]; $o get\n",
    ] {
        assert_on(&BOTH, &format!("{base}{tail}"), &[(3, 28)]);
    }
}

/// A call with a computed head may be any command, so one that could write
/// the declared variable through run-time data keeps the read silent, as a
/// statement or in a substitution. Each runs cleanly in tclsh 8.6.18 and
/// 9.0.4 (prints the written value).
#[test]
fn computed_head_calls_that_may_write_by_data_abstain() {
    let methods = "    variable v\n    method get {} { return $v }\n";
    for (setter, call) in [
        // `$c $n 1` with c = set, n = v.
        (
            "    method s {c n} { $c $n 1 }\n",
            "set a [format %c 118]\n$o s set $a\n",
        ),
        (
            "    method s {c n} { $c $n 1 }\n",
            "puts [$o s set [format %c 118]]\n",
        ),
        // `${ns}::set $n 1` with ns empty, n = v: a head ending in a literal
        // `::set` still writes a run-time name.
        (
            "    method s {ns n} { ${ns}::set $n 1 }\n",
            "$o s {} [format %c 118]\n",
        ),
        // `$c with d list` with c = dict binds the dictionary's keys.
        (
            "    method s {c d} { $c with d list }\n",
            "set d [dict create [format %c 118] 2]\n$o s dict $d\n",
        ),
        (
            "    method s {c d} { set r [$c with d list] }\n",
            "set d [dict create [format %c 118] 2]\n$o s dict $d\n",
        ),
    ] {
        let src =
            format!("oo::class create C {{\n{methods}{setter}}}\nset o [C new]\n{call}$o get\n");
        assert_on(&BOTH, &src, &[]);
    }
}

// ---- further forms, each checked against tclsh 8.6.18 and 9.0.4 --------------

/// Each program runs cleanly.
#[test]
fn a_variable_the_method_sets_stays_silent() {
    for src in [
        "oo::class create C { method m {} { foreach x {1 2} { set y $x }; return $y } }\n[C new] m\n",
        "oo::class create C { method m {} { while 1 { if {[incr n] > 2} break; lappend l $n }; return $l } }\n[C new] m\n",
        "oo::class create C { method m {} { if {[catch {set q [expr {1/0}]} err]} { return $err }; return $q } }\n[C new] m\n",
        "oo::class create C { method m {args} { return $args } }\n[C new] m\n",
        "oo::class create C { method m {{a 1}} { return $a } }\n[C new] m\n",
        "oo::class create C { method m {} { apply {{x} {return $x}} 5 } }\n[C new] m\n",
        "oo::class create C { method m {} { lmap i {1 2} {expr {$i*2}} } }\n[C new] m\n",
        "oo::class create C { method m {} { try { error boo } on error {e o} { return $e } } }\n[C new] m\n",
        "oo::class create C { method m {} { eval {set z 1}; return $z } }\n[C new] m\n",
        "oo::class create C { method m {} { set c {set z 1}; eval $c; return $z } }\n[C new] m\n",
        "oo::class create C { method m {} { uplevel 0 {set z 1}; return $z } }\n[C new] m\n",
        "oo::class create C { method m {} { array set a {k 1}; return $a(k) } }\n[C new] m\n",
        "oo::class create C { method m {} { regexp {(.)} abc -> f; return $f } }\n[C new] m\n",
        "oo::class create C { method m {} { foreach n {p q} { set $n 1 }; return $p$q } }\n[C new] m\n",
        "oo::class create C { method h {n} { upvar 1 $n v; set v 9 }; method m {} { [self] h k; return $k } ; method n {} { my h k; return $k } }\n[C new] n\n",
        "oo::class create C { method m {} { set o [C new]; $o h k; return $k }; method h {n} { upvar 1 $n v; set v 9 } }\n[C new] m\n",
        "oo::class create C { self method h {n} { upvar 1 $n v; set v 9 }; method m {} { C h k; return $k } }\n[C new] m\n",
        "proc setit n { upvar 1 $n v; set v 3 }\noo::class create C { method m {} { setit k; return $k } }\n[C new] m\n",
        "oo::class create C { method m {} { dict for {k v} {a 1} { set r $k$v }; return $r } }\n[C new] m\n",
        "oo::class create C { method m {} { set d {a 1}; dict update d a w { set w 2 }; return $w } }\n[C new] m\n",
        "oo::class create C { method m {} { switch x { x { set r 1 } default { set r 2 } }; return $r } }\n[C new] m\n",
        "oo::class create C { variable a b; constructor {} { lassign {1 2} a b }; method m {} { return $a$b } }\n[C new] m\n",
        "oo::class create C { variable a; variable b; constructor {} { set a 1; set b 2 }; method m {} { return $a$b } }\n[C new] m\n",
        "oo::class create C { variable a; constructor {} { set a 1; set b 2 }; variable b; method m {} { return $a$b } }\n[C new] m\n",
        "oo::class create C { method m {} { namespace upvar :: tcl_version tv; return $tv } }\n[C new] m\n",
        "oo::class create C { method m {} { if {[info exists q]} { return $q }; return [info exists q] } }\n[C new] m\n",
        "oo::class create C { method m {} { return {$x} } }\n[C new] m\n",
        "oo::class create C { method m {} { set f [list apply {{} { return $u }}]; return ok } }\n[C new] m\n",
        "oo::class create C { variable A; constructor {} { array set A {k 1} }; method m {} { return $A(k) } }\n[C new] m\n",
        "oo::class create C { variable v; constructor {} { my reset }; method reset {} { set v 0 }; method m {} { return $v } }\n[C new] m\n",
        "oo::class create C { variable v; method m {} { incr v; return $v } }\n[C new] m\n",
        r#"oo::class create C { method m {} { scan "1 2" "%d %d" a b; return $a$b } }
[C new] m
"#,
        "oo::class create C { method m {} { upvar #0 tcl_version t; return $t } }\n[C new] m\n",
        "oo::class create C { method m {} { upvar 0 [my varname x] t; set t 1; return $t } }\n[C new] m\n",
        "oo::class create C { method m {} { lappend ::acc 1; foreach a {1} b {2} { lappend r $a $b }; return $r } }\n[C new] m\n",
    ] {
        assert_on(&BOTH, src, &[]);
    }
}

/// Each program fails with `can't read` at the flagged read.
#[test]
fn a_variable_no_form_sets_flags() {
    for (src, at) in [
        (
            "oo::class create C { method m {} { lassign {1 2} a b; return $a$b$c } }\n[C new] m\n",
            (1, 66),
        ),
        (
            "oo::class create C { method m {} { return $::tcl_version$tcl_version } }\n[C new] m\n",
            (1, 57),
        ),
        (
            "oo::class create C { method m {} { return $z }; constructor {} { set z 1 } }\n[C new] m\n",
            (1, 43),
        ),
        (
            "oo::class create C { method m {} { set x 1; unset x; return $x } }\n[C new] m\n",
            (1, 61),
        ),
        (
            r#"oo::class create C { method m {} { puts "[set zz]" } }
[C new] m
"#,
            (1, 47),
        ),
        (
            r#"oo::class create C { method m {} { return "\$x {$y}" } }
[C new] m
"#,
            (1, 49),
        ),
        (
            "oo::class create C { method m {} { coroutine co apply {{} { yield; set q 1 }}; return $q } }\n[C new] m\n",
            (1, 87),
        ),
        (
            "oo::class create C { method m {} { set k [string map [list a $b] abc]; return $k } }\n[C new] m\n",
            (1, 62),
        ),
    ] {
        assert_on(&BOTH, src, &[at]);
    }
}
