// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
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
        "if {$argc} {oo::objdefine C method f {} {}}",
        "set m X\noo::objdefine C mixin $m",
    ] {
        let code = format!("{change}\n[C new] f");
        assert_eq!(unknown_methods(&code), [""; 0], "{code}");
    }
}
