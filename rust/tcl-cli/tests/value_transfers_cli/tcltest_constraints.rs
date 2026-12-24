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

//! W210 in a test its constraints guard: whether the guard says anything of the variable the test reads.

use super::*;

#[test]
fn w210_a_constraint_about_something_else_still_warns_3144() {
    let guarded = |setup: &str, constraint: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints {{{constraint}}} -body {{\nputs ${body}}}\n"
        )
    };
    let c = |value: &str| format!("::tcltest::testConstraint c [{value}]");
    let warns = [
        guarded(
            &format!(
                "array set x {{k 1}}; {}; array unset x",
                c("info exists x(k)")
            ),
            "c",
            "x(k)",
        ),
        guarded(&c("string equal x x"), "c", "x"),
        guarded(&c("expr {![catch {package require http}]}"), "c", "http"),
        guarded(&c("info exists x"), "c || unix", "x"),
        guarded(
            &format!("set x 1; {}; unset x", c("info exists x")),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "proc have p {{set x $p; string length $x}}; {}",
                c("have foo")
            ),
            "c",
            "x",
        ),
        guarded(
            "::tcltest::testConstraint x [expr {[llength {a}]}]",
            "x",
            "x",
        ),
    ];
    let silent = [
        guarded(&c("info exists x"), "c && unix", "x"),
        guarded(&c("llength [info vars x]"), "c", "x"),
        guarded(
            "foreach v {x y} {::tcltest::testConstraint has$v [info exists $v]}",
            "hasx",
            "x",
        ),
        format!(
            "package require tcltest\n{}\nset g c\n::tcltest::test t d -constraints $g -body {{puts $x}}\n",
            c("info exists x")
        ),
        guarded(
            "::tcltest::testConstraint c \\\n    [info exists x]",
            "c",
            "x",
        ),
        guarded(
            &format!("proc have {{}} {{global x; info exists x}}; {}", c("have")),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "namespace eval n {{proc have {{}} {{info exists ::x}}}}; {}",
                c("n::have")
            ),
            "c",
            "x",
        ),
        guarded(
            &format!(
                "if {{[info exists x]}} {{set h 1}} else {{set h 0}}; {}",
                c("expr {$h}")
            ),
            "c",
            "x",
        ),
    ];
    let line = |source: &String| u64::try_from(source.lines().count()).unwrap();
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|source| {
            let at = (line(&source), 6);
            (source, vec![at])
        }))
        .collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_qualified_names_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs {body}}}\n"
        )
    };
    let other = [
        format!("namespace eval ::n {{variable x 1}}; {c} [info exists ::n::x]"),
        format!("namespace eval ::n {{variable x 1; {c} [info exists x]}}"),
        format!(
            "namespace eval ::n {{variable x 1; proc have {{}} {{variable x; info exists x}}}}; {c} [::n::have]"
        ),
    ];
    let same = [
        format!("{c} [info exists ::x]"),
        format!("namespace eval ::n {{{c} [info exists x]}}"),
        format!("proc ::have {{}} {{global x; info exists x}}; {c} [have]"),
    ];
    let warns = other
        .iter()
        .map(|setup| (source(setup, "$x"), vec![(4, 6)]));
    let silent = same.iter().map(|setup| (source(setup, "$x"), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_only_what_writes_their_value_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &str, body: &str| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs {body}}}\n"
        )
    };
    let warns = [
        (format!("set a(k) 1; {c} [info exists a(k)]"), "$a(j)"),
        (
            format!("set h(j) [info exists x]; set h(k) 1; {c} $h(k)"),
            "$x",
        ),
        (
            format!("set y 1; list y [info exists x]; {c} [info exists y]"),
            "$x",
        ),
        (
            format!("set stdout 1; puts stdout [info exists x]; {c} $stdout"),
            "$x",
        ),
    ];
    let silent = [
        (format!("{c} [info exists a(j)]"), "$a(j)"),
        (format!("{c} [array exists a]"), "$a(j)"),
        (format!("set k j; {c} [info exists a($k)]"), "$a(j)"),
        (
            format!("set k j; set h($k) [info exists x]; {c} $h(j)"),
            "$x",
        ),
        (
            format!("array set h [list k [info exists x]]; {c} $h(k)"),
            "$x",
        ),
        (format!("regexp {{.}} [info exists x] h; {c} $h"), "$x"),
        (
            format!("proc put {{v n}} {{upvar 1 $n o; set o $v}}; put [info exists x] h; {c} $h"),
            "$x",
        ),
    ];
    let warns = warns
        .iter()
        .map(|(setup, body)| (source(setup, body), vec![(4, 6)]));
    let silent = silent
        .iter()
        .map(|(setup, body)| (source(setup, body), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_the_calls_and_writes_that_reach_them_3144() {
    let c = "::tcltest::testConstraint c";
    let source = |setup: &String| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
        )
    };
    let have = "proc have {} {global x; info exists x}";
    let same = "proc same {a b} {string equal $a $b}";
    let warns = [
        format!("{have}; namespace eval n {{proc have {{}} {{return 1}}}}; {c} [n::have]"),
        format!("{c} [string equal {{$x}} {{$x}}]"),
        format!("{same}; {c} [same x x]"),
        format!("{same}; {c} [same {{$x}} {{$x}}]"),
        format!("{same}; set y 1; same y [info exists x]; {c} $y"),
        format!("set y 1; {c} $y; set y [info exists x]"),
        format!("set y [info exists x]; set y 1; {c} $y"),
    ];
    let silent = [
        format!("{have}; namespace eval n {{proc go {{}} {{have}}}}; {c} [n::go]"),
        format!(
            "namespace eval n {{namespace export have; {have}}}; namespace import n::have; {c} [have]"
        ),
        format!(
            "proc a n {{upvar 1 $n v; b v}}; proc b n {{upvar 1 $n w; info exists w}}; {c} [a x]"
        ),
        format!("proc run s {{uplevel 1 $s}}; run {{set y [info exists x]}}; {c} $y"),
        format!("set y 0; if {{[info exists x]}} {{set y 1}}; {c} $y"),
        format!("set y [info exists x]; if {{0}} {{set y 1}}; {c} $y"),
        format!("set y [info exists x]; incr y 0; {c} $y"),
        format!("set y [info exists x]; {c} $y; set y 0"),
        format!("{c} [subst {{[info exists x]}}]"),
    ];
    let warns = warns.iter().map(|setup| (source(setup), vec![(4, 6)]));
    let silent = silent.iter().map(|setup| (source(setup), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

#[test]
fn w210_constraints_follow_only_what_runs_and_which_variable_it_writes_3144() {
    let c = "::tcltest::testConstraint c";
    let x = "[info exists x]";
    let source = |setup: &String| {
        format!(
            "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
        )
    };
    let warns = [
        format!("set y 1; namespace eval n {{variable y 1; set y {x}}}; {c} $y"),
        format!("set y 1; namespace eval n {{variable y}}; namespace eval n {{set y {x}}}; {c} $y"),
        format!(
            "namespace eval n {{}}; set y 1; set n::y 2; namespace eval n {{set y {x}}}; {c} $y"
        ),
        format!("{c} 1; if {{0}} {{{c} {x}}}"),
        format!("{c} 1; if {{1}} {{}} elseif {{[info exists q]}} {{{c} {x}}} else {{{c} {x}}}"),
        format!("{c} 1; while {{0}} {{{c} {x}}}"),
        format!("{c} 1; for {{set i 0}} {{0}} {{incr i}} {{{c} {x}}}"),
        format!("set y 1; if {{0}} {{set y {x}}}; {c} $y"),
    ];
    let silent = [
        format!("set y 0; namespace eval n {{set y {x}; variable y 1}}; {c} $y"),
        format!("set y 0; namespace eval n {{variable y 1; unset y; set y {x}}}; {c} $y"),
        format!(
            "set y 0; namespace eval n {{if {{[info exists q]}} {{variable y}}; set y {x}}}; {c} $y"
        ),
        format!("set y {x}; namespace eval n {{{c} $y; variable y 1}}"),
        format!("namespace eval n {{variable y 1; set y {x}}}; {c} $n::y"),
        // Reachable only where `x` is set, which is what the test is about.
        format!("set y 0; if {{{x}}} {{set y 1}}; {c} $y"),
        format!("set has {x}; set y 0; if {{$has}} {{set y 1}}; {c} $y"),
        format!("{c} 0; if {{0}} {{}} elseif {{1}} {{{c} {x}}}"),
        format!("{c} 0; for {{set i 0}} {{$i < 1}} {{incr i}} {{{c} {x}}}"),
        format!("proc p {{}} {{uplevel #0 {{{c} {x}}}}}; {c} 0; p"),
        format!("proc p {{}} {{uplevel #0 {{set y {x}}}}}; p; {c} $y"),
        format!("{c} [apply {{{{}} {{info exists ::x}}}}]"),
    ];
    let warns = warns.iter().map(|setup| (source(setup), vec![(4, 6)]));
    let silent = silent.iter().map(|setup| (source(setup), vec![]));
    let cases: Vec<_> = warns.chain(silent).collect();
    check_w210(&cases);
}

/// `test` guarded by constraint `c`, after `setup`, with `TC` spelling the
/// registering command: a line with a W210 at its body's `$x`, or none.
fn guarded_after(setup: &str, warns: bool) -> (String, Vec<(u64, u64)>) {
    let setup = setup.replace("TC ", "::tcltest::testConstraint ");
    let source = format!(
        "package require tcltest\n{setup}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n"
    );
    (source, if warns { vec![(4, 6)] } else { vec![] })
}

/// A guard is about a procedure's own variable only if made in its frame.
#[test]
fn w210_guards_keep_procedure_frames_apart_3144() {
    let within = |setup: &str, constraints: &str, warns: bool| {
        let setup = setup.replace("TC ", "::tcltest::testConstraint ");
        let source = format!(
            "package require tcltest\n{setup}\n\
             ::tcltest::test t d -constraints {constraints} -body {{\nputs $x}}\n}}\np\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        within("set x 1; proc p {} {", "{[info exists x]}", true),
        within("proc p {} {", "{[info exists x]}", false),
        within("set x 1; TC c [info exists x]; proc p {} {", "c", true),
        within("proc p {} {TC c [info exists x]", "c", false),
        within("proc p {} {set y [info exists x]; TC c $y", "c", false),
        within("proc p {} {set y 1; TC c $y", "c", true),
        within("proc p {} {TC c [info exists ::x]", "c", true),
        within(
            "proc p {} {set y [info exists x]; set y 1; TC c $y",
            "c",
            true,
        ),
        within(
            "proc p {} {set y 1; TC c $y; set y [info exists x]",
            "c",
            true,
        ),
        within("proc p {} {TC c [info exists x]; TC c 1", "c", true),
        within(
            "proc p {} {set y 0; foreach i {1 2} {TC c $y; set y [info exists x]}",
            "c",
            false,
        ),
    ]);
}

/// A procedure may give a constraint's variable its value.
#[test]
fn w210_guards_follow_globals_set_by_procedures_3144() {
    let sets = "proc r args {set ::y [info exists ::x]}";
    let cases = [
        (format!("{sets}; set ::y 0; r; TC c $y"), false),
        (
            "proc r {} {global y; set y [info exists ::x]}; set y 0; r; TC c $y".to_owned(),
            false,
        ),
        (
            format!("{sets}; proc q {{}} {{r}}; set ::y 0; q; TC c $y"),
            false,
        ),
        (
            format!("{sets}; trace add variable z write r; set ::y 1; set z 1; TC c $y"),
            false,
        ),
        // Never called, called too early or too late, or its own variable.
        (format!("{sets}; set ::y 1; TC c $y"), true),
        (format!("{sets}; r; set ::y 1; TC c $y"), true),
        (format!("{sets}; set ::y 1; TC c $y; r"), true),
        (
            "proc r {} {set y [info exists ::x]}; set y 1; r; TC c $y".to_owned(),
            true,
        ),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_constraint_expressions_are_read_by_their_structure_3144() {
    let source = |constraints: &str, warns: bool| {
        let source = format!(
            "package require tcltest\n::tcltest::testConstraint c [info exists x]; \
             ::tcltest::testConstraint t 1\n\
             ::tcltest::test t d -constraints {{{constraints}}} -body {{\nputs $x}}\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        // An operator or a parenthesis in a string is only text.
        source(r#""(" eq "(" || [info exists x]"#, true),
        source(r#""&&" eq "&&" || [info exists x]"#, true),
        source(r#""(" eq "(" && [info exists x]"#, false),
        source("c || t", true),
        source("!(c && !t) || t", true),
        source("!(!c || !t)", false),
        source("0 || [info exists x]", false),
        // Without `$` or `[`, every word names a constraint, a number too.
        source("c == 1", true),
        source("c != 1", false),
        source("c & t", false),
        source("c ? t : 0", false),
        source("1 ? 1 : [info exists x]", true),
        source("0 ? 1 : [info exists x]", false),
    ]);
}

#[test]
fn w210_guards_read_names_as_tcl_does_3144() {
    let key = |setup: &str, name: &str, warns: bool| {
        let source = format!(
            "package require tcltest\n{setup}; ::tcltest::testConstraint c [info exists {name}]\n\
             ::tcltest::test t d -constraints c -body {{\nputs $a(j)}}\n"
        );
        (source, if warns { vec![(4, 6)] } else { vec![] })
    };
    check_w210(&[
        // Braces make the key `$k` itself.
        key("set {a($k)} 1", "{a($k)}", true),
        key("set k j", "a($k)", false),
        key("set k j", "{a(j)}", false),
        guarded_after("TC \\x63 [info exists x]", false),
        guarded_after("TC c 1; TC c\\  [info exists x]", true),
        guarded_after("set h(k) 1; set {h($k)} [info exists x]; TC c $h(k)", true),
        guarded_after(
            "set {h($k)} 1; set h(k) [info exists x]; TC c ${h($k)}",
            true,
        ),
        // An escaped `$` substitutes nothing.
        guarded_after("TC c 1; TC \\$other [info exists x]", true),
        guarded_after("set o c; TC c 1; TC $o [info exists x]", false),
        guarded_after(
            "set h(\\$k) 1; set h(k) [info exists x]; TC c $h(\\$k)",
            true,
        ),
        guarded_after("set h(\\$k) [info exists x]; TC c $h(\\$k)", false),
        guarded_after("set n {$q}; TC c 1; TC $n [info exists x]", true),
        guarded_after("set {h($k)} [info exists x]; TC c ${h($k)}", false),
        guarded_after(
            "set k k; set h(z) 1; set h($k) [info exists x]; TC c $h(k)",
            false,
        ),
        guarded_after("set {$q} [info exists x]; TC c [set {$q}]", false),
        guarded_after(
            "proc have {} {global \\x78; info exists x}; TC c [have]",
            false,
        ),
    ]);
}

#[test]
fn w210_a_constraint_on_a_global_says_nothing_of_a_local_3144() {
    let source = |setup: &str, open: &str, close: &str| {
        format!(
            "package require tcltest\n{setup}; ::tcltest::testConstraint c [info exists x]\n\
             {open}\n::tcltest::test t d -constraints c -body {{\nputs $x}}\n{close}\n"
        )
    };
    check_w210(&[
        (source("set x 1", "proc p {} {", "}; p"), vec![(5, 6)]),
        (
            source("set x 1", "namespace eval n {proc p {} {", "}}; n::p"),
            vec![(5, 6)],
        ),
        (source("", "proc p {} {global x", "}; p"), vec![]),
        (source("", "proc p {} {upvar #0 x x", "}; p"), vec![]),
        (source("", "proc p {} {variable x", "}; p"), vec![]),
        (source("", "proc p {} {uplevel 1 {", "}}; p"), vec![]),
    ]);
    check_w210_on(
        &["8.6", "9.0", "9.1"],
        &[(
            source(
                "set x 1",
                "oo::class create K {method m {} {",
                "}}; [K new] m",
            ),
            vec![(5, 6)],
        )],
    );
}

#[test]
fn w210_a_registration_no_call_reaches_is_not_in_force_3144() {
    let never = "proc never {} {TC c [info exists ::x]}";
    let cases = [
        (format!("{never}; TC c 1"), true),
        (format!("TC c 1; {never}"), true),
        (format!("namespace eval n {{{never}}}; TC c 1"), true),
        (format!("{never}; TC c 1; never"), false),
        (format!("{never}; proc q {{}} {{never}}; TC c 1; q"), false),
        (format!("{never}; set cmd never; TC c 1; $cmd"), false),
        (format!("{never}; never"), false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_a_guard_calls_the_definition_in_force_3144() {
    let (asks, constant) = ("proc have {} {info exists ::x}", "proc have {} {return 1}");
    let top = "proc top {} {have}";
    let cases = [
        (format!("{top}; {asks}; {constant}; TC c [top]"), true),
        (format!("{top}; {constant}; {asks}; TC c [top]"), false),
        (
            format!("namespace eval n {{{asks}; {constant}; TC c [have]}}"),
            true,
        ),
        (
            format!("{top}; {asks}; if {{[info exists q]}} {{{constant}}}; TC c [top]"),
            false,
        ),
        (format!("{top}; {asks}; TC c [top]; {constant}"), false),
        (format!("{top}; {constant}; TC c [top]; {asks}"), true),
        (
            format!("{top}; {constant}; catch {{{asks}; TC c [top]}}"),
            false,
        ),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(&setup, warns)));
}

#[test]
fn w210_only_what_a_removal_names_is_removed_3144() {
    let cases = [
        ("TC c [info exists x]; array unset a x", false),
        ("TC c [info exists x]; array unset x a", false),
        ("TC c [info exists x]; array unset x", false),
        ("TC c [info exists x]; set d {x 1}; dict unset d x", false),
        ("set x 1; TC c [info exists x]; unset -nocomplain x", true),
        ("set z 1; set x 1; TC c [info exists x]; unset z x", true),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

#[test]
fn w210_a_bracketed_script_runs_with_its_command_3144() {
    let cases = [
        ("set x 1; TC c [info exists x]; set i [unset x]", true),
        ("TC c [info exists x]; set i [TC c 1]", true),
        ("set y [info exists ::x]; set i [set y 1]; TC c $y", true),
        (
            "TC c [info exists ::x]; ::tcltest::test a d -body {} -result [TC c 1]",
            true,
        ),
        (
            "set y [info exists ::x]; ::tcltest::test a d -body {} -result [set y 1]; TC c $y",
            true,
        ),
        ("TC c [info exists x]; subst {[TC c 1]}", true),
        ("TC c [info exists x]; subst -nocommands {[TC c 1]}", false),
        ("TC c [info exists x]; expr {1 + [TC c 1]}", true),
        ("TC c [info exists x]; if {[TC c 1]} {}", true),
        ("TC c [info exists x]; expr {0 && [TC c 1]}", false),
        (
            "TC c [info exists x]; expr {(0 && [TC c 1]) || [TC c 1]}",
            true,
        ),
        (
            "TC c 1; if {1} {} elseif {[TC c [info exists ::x]]} {}",
            true,
        ),
        ("TC c 1; expr {1 ? 5 : [TC c [info exists ::x]]}", true),
        ("TC c 1; foreach i {} {TC c [info exists x]}", true),
        ("TC c 1; foreach i {} j 1 {TC c [info exists x]}", false),
        // Whether the bracket runs rests on the rest of the expression.
        ("TC c 1; expr {[info exists ::x] || [TC c 0]}", false),
        // Braces and quotes around a command's name are not part of it.
        (
            "TC c [info exists x]; {::tcltest::testConstraint} c 1",
            true,
        ),
        ("set y [info exists x]; \"set\" y 1; TC c $y", true),
        ("{::tcltest::testConstraint} c [info exists x]", false),
        ("TC c [expr {1 || [info exists x]}]", true),
        ("TC c [expr {0 || [info exists x]}]", false),
        (
            "set y [info exists x]; TC c [expr {(0 && $y) || $y}]",
            false,
        ),
        (
            "proc p {} {if {1 || [info exists ::x]} {return 1}}; TC c [p]",
            true,
        ),
        (
            "set i [info exists x]; array set a {0 0 1 1}; TC c $a($i)",
            false,
        ),
        (
            "set i 1; set j [info exists x]; array set a {0 0 1 1}; TC c $a($i)",
            true,
        ),
        (
            "TC c [info exists x]; if {[info exists q]} {} elseif {[TC c 1]} {}",
            false,
        ),
        ("TC c [info exists x]; set i {[unset x]}", false),
        (
            "TC c [info exists x]; expr {[info exists q] ? [unset x] : 1}",
            false,
        ),
        (
            "TC c [info exists x]; if {[info exists q]} {set i [unset x]}",
            false,
        ),
        ("TC c [lindex [list [set y [info exists x]] $y] 1]", false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

/// Unbraced words run first, and constant quoted ones are read as braced ones.
#[test]
fn w210_guards_follow_the_order_words_run_in_3144() {
    let cases = [
        ("if {[TC c 1]} {} elseif [TC c [info exists ::x]] {}", true),
        ("if {[TC c [info exists ::x]]} {} elseif [TC c 1] {}", false),
        (
            "if {[set y 1]} {} elseif [set y [info exists ::x]] {}; TC c $y",
            true,
        ),
        (r#"TC c [info exists ::x]; expr "\[TC c 1\]""#, true),
        (r#"TC c [info exists ::x]; subst "\[TC c 1\]""#, true),
        (r#"TC c [info exists ::x]; catch "TC c 1""#, true),
        (r#"TC c 0; if 1 "TC c [info exists ::x]""#, false),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

/// Nothing after a command that never completes normally runs.
#[test]
fn w210_guards_stop_where_their_script_does_3144() {
    let cases = [
        ("TC c 1; catch {return; TC c [info exists ::x]}", true),
        (
            "TC c 1; catch {set z [error e]; TC c [info exists ::x]}",
            true,
        ),
        (
            "TC c 0; catch {catch {error e}; TC c [info exists ::x]}",
            false,
        ),
        (
            "TC c 0; set o ok; catch {return -code $o; TC c [info exists ::x]}",
            false,
        ),
        ("proc p {} {return 1; info exists ::x}; TC c [p]", true),
        (
            "TC c 1; catch {set z [error e][TC c [info exists ::x]]}",
            true,
        ),
        (
            "TC c 0; catch {set z [TC c [info exists ::x]][error e]}",
            false,
        ),
        ("TC c [info exists ::x]; catch {TC c [error e]}", false),
        ("TC c [catch {set z [error e][info exists ::x]}]", true),
        ("TC c [catch {expr {[error e] + [info exists ::x]}}]", true),
        (
            "TC c 0; set y 0; catch {set z [set y [info exists ::x]][error e]}; TC c $y",
            false,
        ),
        ("TC c 0; subst {[return 1][TC c [info exists ::x]]}", false),
        // Words come before their command, and a name must be certain.
        ("TC [format c [TC c 1]] [info exists ::x]", false),
        ("TC c [info exists ::x]; TC [string map {c d} c] 1", false),
        ("set n c; TC c [info exists ::x]; TC $n 1", true),
        (
            "switch -- a a {set z 1} default {set z 0}; TC c [info exists x]",
            false,
        ),
        // An error ends a template and its command, a `break` the template.
        (
            "TC c 1; catch {subst {[error e][TC c [info exists ::x]]}}",
            true,
        ),
        ("TC c 1; subst {[break][TC c [info exists ::x]]}", true),
        (
            "TC c 0; catch {subst {[break]}; TC c [info exists ::x]}",
            false,
        ),
        ("TC c [catch {subst {[error e][info exists ::x]}}]", true),
    ];
    check_w210(&cases.map(|(setup, warns)| guarded_after(setup, warns)));
}

#[test]
fn w210_a_computed_constraint_names_what_reaches_the_test_3144() {
    let source = |before: &str, after: &str| {
        format!(
            "package require tcltest\n\
             ::tcltest::testConstraint c 1; ::tcltest::testConstraint hasx [info exists x]\n\
             {before}\n::tcltest::test t d -constraints $g -body {{\nputs $x}}\n{after}\n"
        )
    };
    check_w210(&[
        (source("set g c", "set g hasx"), vec![(5, 6)]),
        (source("set g hasx; set g c", ""), vec![(5, 6)]),
        (source("set g hasx", "set g c"), vec![]),
        (source("set g {c || hasx}", ""), vec![(5, 6)]),
        (source("set g {c && hasx}", ""), vec![]),
        (source("set g c; lappend g hasx", ""), vec![]),
    ]);
}

#[test]
fn w210_constraints_ignore_words_and_values_they_do_not_rest_on_3144() {
    let warns = [
        // A word of the command around it is not a variable.
        "foreach v {x y} {TC c 1}",
        "switch x {x {TC c 1}}",
        "namespace eval x {TC c 1}",
        "if {[string equal x x]} {TC c 1}",
        "foreach item {TC c [info exists x]} {}; TC c 1",
        // A later value replaces it.
        "namespace eval n {TC c [info exists ::x]; TC c 1}",
        "namespace eval n {variable y; set y [info exists ::x]; set y 1; TC c $y}",
        "namespace eval n {variable y 1; TC c $y; set y [info exists ::x]}",
        "TC c [info exists x]; catch {TC c 1}",
        "set y [info exists x]; lassign {1 2} y z; TC c $y",
        "set msg [info exists x]; TC c [expr {![catch {expr 1} msg]}]",
        "foreach n {x y} {if {[info exists $n]} {puts $n}}; foreach n {1} {TC c $n}",
        "set x 1; TC c [info exists x]; catch {unset x}",
        // A removal after the read changes nothing it read.
        "set y [info exists ::x]; namespace eval n {variable y 1; TC c $y; unset y}",
        // Text `subst` is told to leave alone.
        "TC c [string equal [subst -novariables {$x}] {$x}]",
        "TC c [string equal [subst -nocommands {[info exists x]}] {[info exists x]}]",
        // A branch a constant condition selects runs.
        "TC c [info exists x]; if {1} {TC c 1}",
        "set y [info exists ::x]; if {0} {} else {set y 1}; TC c $y",
        // A braced name is not computed.
        "TC c 1; TC {$other} [info exists x]",
        // Blanks are part of a name.
        "TC c 1; TC { c } [info exists x]",
        "TC c [info exists x]; TC \\x63 1",
        // A computed name is another constraint's.
        "TC c 1; foreach v {x y} {TC has$v [info exists $v]}",
        "TC c 1; foreach v {x y} {TC $v [info exists $v]}",
        // A list is not a script.
        "set y 1; foreach i {{set y [info exists x]}} {puts $i}; TC c $y",
    ];
    check_w210(&warns.map(|setup| guarded_after(setup, true)));
}

#[test]
fn w210_constraints_follow_other_constraints_wrappers_and_held_names_3144() {
    let silent = [
        // Another constraint's value.
        "TC a [info exists x]; TC c [::tcltest::testConstraint a]",
        "TC a [info exists x]; TC c [expr {[::tcltest::testConstraint a] && 1}]",
        "TC c 0; TC a [info exists x]; if {[::tcltest::testConstraint a]} {TC c 1}",
        // A procedure that registers what it is given, or runs later.
        "proc reg {n v} {TC $n $v}; reg c [info exists x]",
        "proc reg {} {TC c [info exists ::x]}; TC c 0; reg",
        // A write or registration in a substitution.
        "set r [catch {set y [info exists x]}]; TC c $y",
        "set r [catch {TC c [info exists x]}]",
        // A variable that holds the name.
        "set v x; TC c [info exists $v]",
        "set names {c x}; foreach n $names {TC $n [info exists x]}",
        "set ok 1; foreach v {x y} {if {![info exists $v]} {set ok 0}}; TC c $ok",
        "proc has n {info exists ::$n}; TC c [has x]",
        "foreach {n v} {c x} {TC $n [info exists $v]}",
        "TC c [subst -novariables {[info exists x]}]",
        // A branch that may not run.
        "TC c [info exists x]; if {0} {TC c 1}",
        "TC c [info exists x]; if {[info exists x]} {} elseif {1} {TC c 1}",
        // An arm named like a command.
        "proc have op {switch -- $op {set {info exists ::x} default {return 0}}}; TC c [have set]",
        "set y 0; switch -- set {set {set y [info exists x]}}; TC c $y",
        // A name with a space in it is one name.
        "set {my y} [info exists x]; TC c ${my y}",
    ];
    check_w210(&silent.map(|setup| guarded_after(setup, false)));
}

#[test]
fn w210_guarded_test_bodies_wait_on_their_constraint_3144() {
    let c = "::tcltest::testConstraint";
    let t = "::tcltest::test t d";
    let source = |setup: &str, guard: &str| {
        format!("package require tcltest\n{setup}\n{t} {guard} -body {{\nputs $x\n}}\n")
    };
    let silent = [
        source(&format!("{c} hasx [info exists x]"), "-constraints hasx"),
        source(
            &format!("{c} hasx [info exists x]"),
            "-constraints {unix hasx}",
        ),
        source(
            &format!("{c} hasx [expr {{[info exists x] && 1}}]"),
            "-constraints hasx",
        ),
        source(
            &format!("{c} nox [expr {{![info exists x]}}]"),
            "-constraints {!nox}",
        ),
        source(
            &format!("if {{[info exists x]}} {{{c} hasx 1}}"),
            "-constraints hasx",
        ),
        source(
            &format!("set h [info exists x]\n{c} hasx $h\n"),
            "-constraints hasx",
        ),
        source(
            &format!("proc hx {{}} {{info exists ::x}}\n{c} hasx [hx]"),
            "-constraints hasx",
        ),
        source(&format!("{c} never 0"), "-constraints never"),
        source("", "-constraints {[info exists x]}"),
        format!("package require tcltest\n{c} hasx [info exists x]\n{t} hasx {{puts $x}} {{}}\n"),
    ];
    let warns = [
        source("", "-constraints unix"),
        source(&format!("{c} always 1"), "-constraints always"),
        source(
            &format!("{c} nox [expr {{![info exists x]}}]"),
            "-constraints nox",
        ),
        source(&format!("{c} hasx [info exists x]"), "-constraints {!hasx}"),
        source(&format!("{c} hasy [info exists y]"), "-constraints hasy"),
        source(
            &format!("{c} u2 [string equal $tcl_platform(platform) unix]"),
            "-constraints u2",
        ),
    ];
    // The next test runs whatever the constraint found.
    let later = format!(
        "package require tcltest\n{c} hasx [info exists x]\n{t} -constraints hasx -body {{puts $x}}\n{t} -body {{puts $x}}\n"
    );
    let cases: Vec<_> = silent
        .into_iter()
        .map(|source| (source, vec![]))
        .chain(warns.into_iter().map(|source| (source, vec![(4, 6)])))
        .chain([(later, vec![(4, 33)])])
        .collect();
    check_w210(&cases);
}
