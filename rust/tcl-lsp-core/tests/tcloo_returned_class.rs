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

//! The class of the object that a procedure or a method returns. Every
//! program here runs in tclsh 8.6.18 and 9.0.5 without an error, so a W308 in
//! one is false; `FACTORY 0` gives a `B` in all of them.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_lsp_core::rename_check::{RenamedDocument, refusal};
use tcl_registry::CommandRegistry;

const CLASSES: &str = "oo::class create A {method ping {} {return a}}
oo::class create B {method ping {} {return b}; method only {} {return b}}
proc setg {} {set ::g [B new]}
proc fill v {upvar 1 $v x; set x [B new]}
proc bail {} {return -code return [B new]}
proc kill x {$x destroy}
";

const USE: &str = "set got [FACTORY 0]
puts [$got ping][$got only]
puts [[FACTORY 0] ping][[FACTORY 0] only]
";

fn analysed(program: &str) -> AnalysisResult {
    Analyser::new().analyse(program, "tcl8.6").clone()
}

fn unknown_methods(analysis: &AnalysisResult) -> Vec<&str> {
    analysis
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.as_str() == "W308")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

/// The places that renaming `ping` of class `B` changes, `None` when the
/// rename is refused.
fn renamed_places(program: &str, analysis: &AnalysisResult) -> Option<usize> {
    let class = program.find("oo::class create B").expect("class B");
    let at = class + program[class..].find("ping").expect("ping");
    let line = u32::try_from(program[..at].matches('\n').count()).unwrap();
    let column = at - program[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let registry = CommandRegistry::build_default();
    let dialect = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let edits = rename_with_diagnosis(
        program,
        dialect,
        line,
        u32::try_from(column).unwrap(),
        "fresh",
        analysis,
        Some(&registry),
    )
    .ok()?;
    let document = RenamedDocument {
        uri: "file:///main.tcl",
        source: program,
        dialect,
        analysis,
        edits: edits.iter().map(|edit| edit.range).collect(),
    };
    refusal(&[document], "fresh")
        .is_none()
        .then_some(edits.len())
}

/// `body` as the body of a procedure, and of a method.
fn factories(body: &str) -> [String; 2] {
    [
        format!(
            "{CLASSES}proc make flag {{\n{body}\n}}\n{}",
            USE.replace("FACTORY", "make")
        ),
        format!(
            "{CLASSES}oo::class create F {{method make flag {{\n{body}\n}}}}\nset f [F new]\n{}",
            USE.replace("FACTORY", "$f make")
        ),
    ]
}

#[track_caller]
fn no_wrong_class(program: &str) {
    let analysis = analysed(program);
    assert_eq!(unknown_methods(&analysis), [""; 0], "{program}");
    let places = renamed_places(program, &analysis);
    assert!(
        places.is_none_or(|places| places == 3),
        "{program}\n{places:?}"
    );
}

/// A body that may return either class gives no W308 and no wrong rename.
#[track_caller]
fn either_class(bodies: &[&str]) {
    for body in bodies {
        for program in factories(body) {
            no_wrong_class(&format!("proc swaps s {{uplevel 1 $s}}\n{program}"));
        }
    }
}

/// A body that returns a `B` on every way out types its call. A rename trusts
/// that only while no other class has a method of that name.
#[track_caller]
fn always_b(bodies: &[&str]) {
    for body in bodies {
        for program in factories(body) {
            let analysis = analysed(&program);
            assert_eq!(renamed_places(&program, &analysis), None, "{program}");
            let one = program.replace("A {method ping", "A {method other");
            let analysis = analysed(&one);
            assert_eq!(renamed_places(&one, &analysis), Some(3), "{one}");
            let wrong = program.replace("] only]", "] onlyx]");
            let analysis = analysed(&wrong);
            assert_eq!(unknown_methods(&analysis).len(), 1, "{wrong}");
        }
    }
}

#[test]
fn a_branch_that_ends_with_another_object() {
    either_class(&[
        "if {$flag} {return [A new]} else {B new}",
        "if {$flag} {A new} elseif {1} {return [B new]}",
        "if {$flag} {return [A new]} else {if 1 {B new} else {A new}}",
        "switch $flag {1 {return [A new]} default {B new}}",
        "switch $flag {1 {return [A new]} 0 - 2 {B new}}",
        "if {$flag} {return [A new]}\ntry {B new} finally {set y 1}",
        "if {$flag} {return [A new]}\ntry {error x} on error {} {B new}",
        "if {$flag} {return [A new]}\ntry {throw X y} trap X {} {B new}",
    ]);
}

#[test]
fn a_last_command_that_computes_its_result() {
    either_class(&[
        "if {$flag} {return [A new]}\nset b [B new]\nexpr {$b}",
        "if {$flag} {return [A new]}\napply {{} {B new}}",
        "if {$flag} {return [A new]}\neval {B new}",
        "if {$flag} {return [A new]}\nuplevel 1 {B new}",
        "if {$flag} {return [A new]}\nnamespace eval :: {B new}",
        "if {$flag} {return [A new]}\nreturn -level 0 [B new]",
        "if {$flag} {return [A new]}\nlindex [list [B new]] 0",
    ]);
}

#[test]
fn a_return_that_the_control_flow_does_not_show() {
    either_class(&[
        "if {!$flag} {tailcall B new}\nreturn [A new]",
        "if {!$flag} {return -code ok [B new]}\nreturn [A new]",
        "if {!$flag} {eval return [list [B new]]}\nreturn [A new]",
        "set s {return [B new]}\nif {!$flag} $s\nreturn [A new]",
        "if {!$flag} {uplevel 1 {return [B new]}}\nreturn [A new]",
        "if {!$flag} {time {return [B new]}}\nreturn [A new]",
        "if {!$flag && [return [B new]]} {}\nreturn [A new]",
        "set x [if {!$flag} {return [B new]}]\nreturn [A new]",
        "if {!$flag} {bail}\nreturn [A new]",
        "set x [expr {$flag ? 0 : [bail]}]\nreturn [A new]",
    ]);
}

#[test]
fn a_returned_variable_that_something_else_writes() {
    either_class(&[
        "set r [A new]\nif {!$flag} {lassign [list [B new]] r}\nreturn $r",
        "set r [A new]\nif {!$flag} {fill r}\nreturn $r",
        "set r [A new]\nif {!$flag} {eval set r [B new]}\nreturn $r",
        "set n r\nset r [A new]\nif {!$flag} {set $n [B new]}\nreturn $r",
        "upvar 0 z r\nset r [A new]\nif {!$flag} {set z [B new]}\nreturn $r",
        "global g\nset g [A new]\nif {!$flag} {setg}\nreturn $g",
        "set ::g [A new]\nif {!$flag} {setg}\nreturn $::g",
        "set v o\nset o [A new]\nif {!$flag} {set n [set $v [B new]]}\nreturn $o",
        "set o [A new]\nif {!$flag} {set n [fill o]}\nreturn $o",
        "set o [A new]\nif {!$flag} {set n [catch {B new} o]}\nreturn $o",
        "set o [A new]\nif {!$flag} {swaps {set o [B new]}}\nreturn $o",
        "set o [A new]\nif {!$flag} {apply {{} {upvar 1 o p; set p [B new]}}}\nreturn $o",
        "set o [A create ::ob[incr ::k]]\nif {!$flag} {$o destroy; B create $o}\nreturn $o",
        "set o [A create ::ob[incr ::k]]\nif {!$flag} {rename $o {}; B create $o}\nreturn $o",
        "set o [A create ::ob[incr ::k]]\nif {!$flag} {set z $o; $z destroy; B create $z}\nreturn $o",
        "set n ::ob[incr ::k]\nset o [A create $n]\nif {!$flag} {kill $o; B create $n}\nreturn $o",
        "upvar #0 g h\nset h [A new]\nif {!$flag} {setg}\nreturn $h",
    ]);
}

#[test]
fn a_parameter_that_is_returned() {
    for (procedure, call) in [
        (
            "proc make {r} {if {$r eq {}} {set r [A new]}; return $r}",
            "make [B new]",
        ),
        (
            "proc make {f s} {if {$f} $s; return [A new]}",
            "make 1 {return [B new]}",
        ),
        (
            "proc make {f s} {if {$f} {eval $s}; return [A new]}",
            "make 1 {return [B new]}",
        ),
    ] {
        let program = format!("{CLASSES}{procedure}\n{}", USE.replace("FACTORY 0", call));
        no_wrong_class(&program);
    }
}

#[test]
fn a_procedure_whose_name_goes_to_another() {
    for change in [
        "rename make old; rename other make",
        "rename make {}; interp alias {} make {} other",
        "interp alias {} make {} other",
        "proc turn {} {rename make {}; rename other make}; turn",
    ] {
        no_wrong_class(&format!(
            "{CLASSES}proc make x {{A new}}\nproc other x {{B new}}\n{change}\n{}",
            USE.replace("FACTORY", "make")
        ));
    }
}

#[test]
fn a_class_that_answers_its_own_constructor() {
    for (members, call) in [
        (
            "self method new {} {return [B new]}; self method make {} {return [my new]}",
            "F make",
        ),
        (
            "self method create n {return [B new]}; self method make {} {return [my create y]}",
            "F make",
        ),
        (
            "self forward new B new; self method make {} {return [my new]}",
            "F make",
        ),
        (
            "self mixin Mx; self method make {} {return [my new]}",
            "F make",
        ),
        (
            "self method make {} {return [my new]}}; oo::objdefine F {mixin Mx",
            "F make",
        ),
        ("self forward new B new", "F new"),
        ("self {unexport new; method unknown args {B new}}", "F new"),
        ("}; oo::objdefine F {forward new B new", "F new"),
        (
            "}; oo::objdefine F {unexport new; method unknown args {B new}",
            "F new",
        ),
    ] {
        no_wrong_class(&format!(
            "{CLASSES}oo::class create Mx {{method new {{}} {{return [B new]}}}}
oo::class create F {{method ping {{}} {{return f}}; {members}}}\n{}",
            USE.replace("FACTORY 0", call)
        ));
    }
}

#[test]
fn a_body_that_returns_one_class_on_every_way_out() {
    always_b(&[
        "return [B new]",
        "if {$flag} {return [B new]} else {B new}",
        "switch $flag {1 {return [B new]} default {B new}}",
        "if {$flag} {return -code error -errorcode X bad}\nB new",
        "if {$flag} {error bad}\nset r [B new]\nreturn $r",
        "try {B new} on error {m} {error $m}",
        "foreach x {1 2} {if {$flag} {return [B new]}}\nB new",
        "if {$flag} {return -code ok [B new]}\ntailcall B new",
        "catch {return [A new]}\nB new",
        "set o [B new]\nlappend log {*}[list a b]\nreturn $o",
    ]);
}

#[test]
fn a_script_without_a_return_keeps_the_class() {
    for body in [
        "if 0 $::script\nreturn [B new]",
        "foreach x 1 $::script\nreturn [B new]",
        "set text {no return}\neval $::script\nreturn [B new]",
        "time {set x 1}\nreturn [B new]",
        "namespace eval ::q {variable x 1}\nreturn [B new]",
        "apply {{} {return 1}}\nreturn [B new]",
        "set o [B new]\nset n [string length o]\n$o ping\nreturn $o",
    ] {
        let [program, _] = factories(body);
        let program = program.replace("] only]", "] onlyx]");
        assert_eq!(unknown_methods(&analysed(&program)).len(), 1, "{program}");
    }
}

/// Every way that an object takes from a return value to a call.
#[test]
fn a_rename_trusts_no_returned_object_where_two_classes_have_the_method() {
    for use_it in [
        "[make] ping",
        "set o [make]; $o ping",
        "set o [make]; set p $o; $p ping",
        "set h(k) [make]; $h(k) ping",
        "foreach o [list [make]] {$o ping}",
        "set l [list [make]]; foreach o $l {$o ping}",
        "proc again {} {return [make]}; [again] ping",
        "proc use o {$o ping}; use [make]",
        "oo::class create F {method get {} {return [make]}}; [[F new] get] ping",
    ] {
        let program = format!("{CLASSES}proc make {{}} {{return [B new]}}\n{use_it}\n");
        let analysis = analysed(&program);
        assert_eq!(renamed_places(&program, &analysis), None, "{program}");
    }
    for use_it in [
        "[B new] ping",
        "set o [B new]; $o ping",
        "set o [B new]; set p $o; $p ping",
        "B create o; o ping",
    ] {
        let program = format!("{CLASSES}proc make {{}} {{return [B new]}}\n{use_it}\n");
        let analysis = analysed(&program);
        assert_eq!(renamed_places(&program, &analysis), Some(2), "{program}");
    }
}
