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

//! W308 on the objects of a class whose own command `oo::objdefine` changes.
//!
//! `oo::objdefine C …` gives the command `C` a member and no object of `C`:
//! every reported call fails with "unknown method" in tclsh 8.6 and 9.0, and
//! every silent one runs, except where a comment says otherwise.

use crate::analyser::Analyser;

const CLASSES: &str = "oo::class create X {method xm {} {}}
oo::class create Y {method ym {} {}}
oo::class create C {method k {} {}}
";

fn unknown_methods(code: &str) -> Vec<String> {
    let source = format!("{CLASSES}{code}\n");
    let collect = |result: crate::analyser::AnalysisResult| -> Vec<String> {
        (result.diagnostics.iter())
            .filter(|found| found.code.as_str() == "W308")
            .map(|found| source[found.span.start() as usize..found.span.end() as usize].to_owned())
            .collect()
    };
    let whole = collect(Analyser::new().analyse(&source, "tcl9.0"));
    let per_item = collect(Analyser::new().analyse_per_item(&source, "tcl9.0"));
    assert_eq!(whole, per_item, "whole-file and per-item: {source}");
    whole
}

#[test]
fn a_member_of_the_class_command_is_none_of_its_objects() {
    for change in [
        "oo::objdefine C method f {} {}",
        "oo::objdefine C forward f list",
        "oo::objdefine ::C {method f {} {}; export f}",
        "oo::objdefine C mixin X",
        "oo::objdefine C {mixin X Y; method f {} {}}",
    ] {
        for call in [
            "[C new] f",
            "set o [C new]\n$o f",
            "C create o\no f",
            "oo::class create D {superclass C}\n[D new] f",
        ] {
            let code = format!("{change}\n{call}");
            assert_eq!(unknown_methods(&code), ["f"], "{code}");
        }
    }
}

#[test]
fn a_class_command_that_makes_other_objects_stays_silent() {
    for change in [
        "oo::objdefine C method new {} {Y new}",
        "if 1 {oo::objdefine C method new {} {Y new}}",
        "oo::class create N {method new {} {Y new}}\nif 1 {oo::objdefine C mixin N}",
        "oo::objdefine C {method f {} {}; forward new Y new}",
        "oo::class create N {method new {} {Y new}}\noo::objdefine C mixin N",
        "oo::class create N {method new {} {Y new}}\noo::objdefine C mixin X N",
        "oo::class create N {method new {} {Y new}}\noo::class create S {superclass N}\n\
         oo::objdefine C mixin S",
        "oo::class create N {method new {} {Y new}}\noo::class create S {mixin N}\n\
         oo::objdefine C mixin S",
        "oo::class create N {}\nset n N\noo::define $n method new {} {Y new}\n\
         oo::objdefine C mixin N",
        "oo::class create N {forward new Y new}\noo::objdefine C mixin N",
        "oo::class create F {method any args {Y new}; filter any}\noo::objdefine C mixin F",
        "oo::objdefine C {method any args {Y new}; filter any}",
        "oo::class create U {method unknown {n args} {Y new}}\n\
         oo::objdefine C {mixin U; unexport new}",
    ] {
        let code = format!("{change}\n[C new] ym");
        assert_eq!(unknown_methods(&code), [""; 0], "{code}");
    }
}

#[test]
fn an_object_that_the_definition_reaches_stays_silent() {
    for code in [
        "set C [C new]\noo::objdefine $C method f {} {}\nset o $C\n$o f",
        "C create o\noo::objdefine o method f {} {}\nset p o\n$p f",
        "oo::class create M {superclass oo::class}\nM create K {}\n\
         oo::objdefine K method f {} {}\nK f",
        "namespace eval n {::C create C\noo::objdefine C method f {} {}}\nset o ::n::C\n$o f",
        "C destroy\nX create C\noo::objdefine C method f {} {}\nC f",
    ] {
        assert_eq!(unknown_methods(code), [""; 0], "{code}");
    }
}

/// These calls fail too. The definition runs in a procedure or a loop, or
/// names its class through a variable, so nothing is said about it.
#[test]
fn an_indirect_definition_stays_silent() {
    for change in [
        "proc h {} {oo::objdefine C method f {} {}}\nh",
        "foreach c {C X} {oo::objdefine $c method f {} {}}",
        "set m X\noo::objdefine C mixin $m",
    ] {
        let code = format!("{change}\n[C new] f");
        assert_eq!(unknown_methods(&code), [""; 0], "{code}");
    }
}

#[test]
fn an_object_that_mixes_a_known_class_into_itself() {
    for (body, call) in [
        (
            "constructor {} {oo::objdefine [self] mixin X}",
            "[A new] nope",
        ),
        (
            "constructor {} {oo::objdefine [self] {mixin X}}",
            "set a [A new]\n$a nope",
        ),
        (
            "method go {} {oo::objdefine [self] mixin X}",
            "set a [A new]\n$a go\n$a nope",
        ),
    ] {
        let code = format!("oo::class create A {{{body}}}\n{call}");
        assert_eq!(unknown_methods(&code), ["nope"], "{code}");
    }
}

#[test]
fn an_object_that_mixes_in_the_method_stays_silent() {
    let classes = "oo::class create N {superclass X}
oo::class create U {method unknown {n args} {}}
oo::class create E {export Hidden}
oo::class create S {method grow {} {oo::objdefine [self] mixin X}}
oo::configurable create P {property xm}
";
    for (mixin, call) in [
        ("X", "xm"),
        ("X Y", "ym"),
        ("N", "xm"),
        ("U", "nope"),
        ("E", "Hidden"),
        ("S", "xm"),
        ("P", "configure -xm 1"),
        ("$other", "xm"),
    ] {
        let code = format!(
            "{classes}oo::class create A {{variable other
constructor {{}} {{set other X; oo::objdefine [self] mixin {mixin}}}
method Hidden {{}} {{}}}}
set a [A new]\ncatch {{$a grow}}\n$a {call}"
        );
        let found: Vec<String> = unknown_methods(&code)
            .into_iter()
            .filter(|name| name != "grow")
            .collect();
        assert_eq!(found, [""; 0], "{code}");
    }
}
