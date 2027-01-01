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

//! `TclOO` calls that Tcl refuses for one word, a misspelt operation or an
//! unknown method, and the ones beside them that run (#3619).
//!
//! Every program reported here fails in the tclsh of each release it names;
//! every silent one runs.

use crate::analyser::Analyser;

const CODES: [&str; 8] = [
    "E002", "E003", "W001", "W128", "W161", "W210", "W308", "W315",
];
const BOTH: &[&str] = &["tcl8.6", "tcl9.0", "tcl9.1"];
const NINE: &[&str] = &["tcl9.0", "tcl9.1"];

/// Each report with the text it marks, identical on the whole-file and
/// per-item paths.
fn marks(source: &str, dialect: &str) -> Vec<(String, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(String, String)> = result
            .diagnostics
            .iter()
            .filter(|d| CODES.contains(&d.code.as_str()))
            .map(|d| {
                let text = &source[d.span.start() as usize..d.span.end() as usize];
                (d.code.as_str().to_owned(), text.to_owned())
            })
            .collect();
        out.sort();
        out
    };
    let whole = collect(Analyser::new().analyse(source, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(source, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item: {source}");
    whole
}

fn reports(source: &str, dialects: &[&str], code: &str, text: &str) {
    for dialect in dialects {
        let expected = [(code.to_owned(), text.to_owned())];
        assert_eq!(marks(source, dialect), expected, "{dialect}\n{source}");
    }
}

fn silent(source: &str, dialects: &[&str]) {
    for dialect in dialects {
        assert_eq!(marks(source, dialect), [], "{dialect}\n{source}");
    }
}

#[test]
fn a_misspelt_info_operation() {
    let class = "oo::class create A {method m {} {}}\nset a [A new]\n";
    for (call, word) in [
        ("info class methds A", "methds"),
        ("info object clss $a", "clss"),
        ("puts [info object bogus $a]", "bogus"),
    ] {
        reports(&format!("{class}{call}\n"), BOTH, "W001", word);
    }
    for call in [
        "info class methods A",
        "info class meth A",
        "set op methods; info class $op A",
        "info class {*}{methods A}",
    ] {
        silent(&format!("{class}{call}\n"), BOTH);
    }
    silent(
        "proc ::oo::InfoClass::extra c {}\nnamespace ensemble configure ::oo::InfoClass -map [dict merge [namespace ensemble configure ::oo::InfoClass -map] {extra ::oo::InfoClass::extra}]\ninfo class extra A\n",
        BOTH,
    );
    for extension in [
        "set m [namespace ensemble configure info -map]\ndict set m class list\nnamespace ensemble configure info -map $m",
        "namespace ensemble configure [dict get [namespace ensemble configure info -map] class] -unknown {apply {args {return list}}}",
    ] {
        silent(&format!("{extension}\n{class}info class extra A\n"), BOTH);
    }
}

/// #3752, form 7. Two of these read a file, which Tcl needs beside them.
#[test]
fn an_info_of_the_program_has_its_own_operations() {
    let class = "oo::class create A {}\n";
    let own = "namespace eval w {proc info args {return i}; namespace export info}\n";
    let object = "oo::class create I {method class args {return i}}\n";
    for rest in [
        format!("{own}namespace import -force w::info\nputs [info class extra A]\n"),
        format!("{own}namespace eval q {{namespace path ::w\nputs [info class extra A]}}\n"),
        format!("{object}namespace eval q {{I create info\nputs [info class extra A]}}\n"),
        "source inc.tcl\nputs [info class extra A]\n".to_owned(),
    ] {
        silent(&format!("{class}{rest}"), BOTH);
    }
    for rest in [
        format!("{own}puts [info class extra A]\n"),
        "source inc.tcl\nputs [info class methds A]\n".to_owned(),
    ] {
        let word = if rest.contains("extra") {
            "extra"
        } else {
            "methds"
        };
        reports(&format!("{class}{rest}"), BOTH, "W001", word);
    }
}

/// #3752, form 5: the method is the class's own, so its objects lack it.
#[test]
fn a_method_of_the_class_object_called_on_an_object() {
    let class = "oo::class create C {method k {} {}}\noo::class create X {method f {} {}}\n";
    for definition in [
        "if 1 {oo::objdefine C method f {} {}}",
        "catch {oo::objdefine C {method f {} {}}}",
        "if 1 {oo::objdefine C mixin X}",
    ] {
        reports(
            &format!("{class}{definition}\n[C new] f\n"),
            BOTH,
            "W308",
            "f",
        );
        silent(&format!("{class}{definition}\nC f\n"), BOTH);
        silent(
            &format!("{class}{definition}\nset o [C new]\noo::objdefine $o mixin X\n$o f\n"),
            BOTH,
        );
    }
    reports(
        "oo::class create C0 {method k {} {}}\nrename C0 C\noo::objdefine C method f {} {}\n[C new] f\n",
        BOTH,
        "W308",
        "f",
    );
    for source in [
        // `C` is an object by the time it gets its method.
        "if 1 {C destroy; oo::object create C}\nif 1 {oo::objdefine C method f {} {}}\nset c C\n$c f\n",
        "oo::define C method mk {} {oo::objdefine [self] method f {} {}}\nif 1 {oo::objdefine C method f {} {}}\nset c [C new]\n$c mk\n$c f\n",
    ] {
        silent(&format!("{class}{source}"), BOTH);
    }
}

#[test]
fn an_unknown_slot_operation() {
    let class = "oo::class create M {}\n";
    for word in ["mixin", "superclass", "filter", "variable"] {
        let source = format!("{class}oo::class create A {{{word} -bogus M}}\n");
        reports(&source, BOTH, "W315", "-bogus");
    }
    reports(
        "oo::class create M {}\noo::class create A {}\noo::define A mixin -bogus M\n",
        BOTH,
        "W315",
        "-bogus",
    );
    silent(
        &format!(
            "{class}oo::class create A {{}}\nif {{[package vsatisfies [package provide Tcl] 9.0]}} {{oo::define A mixin -prepend M}}\n"
        ),
        BOTH,
    );
    silent(
        &format!(
            "{class}namespace eval my {{proc mixin args {{}}\nnamespace path ::oo::define}}\noo::class create Meta {{superclass oo::class; definitionnamespace -class ::my}}\nMeta create A {{mixin -twice M}}\n"
        ),
        NINE,
    );
    silent(
        "oo::class create A {}\noo::define A mixin -remove A\n",
        NINE,
    );
    for word in ["-append", "-set"] {
        silent(
            &format!("{class}oo::class create A {{mixin {word} M}}\n"),
            BOTH,
        );
    }
    let twice = "{method -twice args {tailcall my -append {*}$args}\nexport -twice}";
    for extension in [
        format!("oo::define ::oo::Slot {twice}"),
        format!("namespace eval oo {{define Slot {twice}}}"),
        format!("oo::objdefine ::oo::define::mixin {twice}"),
        "rename ::oo::define::mixin ::mixin0\nproc ::oo::define::mixin args {}".to_owned(),
        "namespace eval ::oo::define {proc mixin args {}}".to_owned(),
        "namespace eval oo {namespace eval define {proc mixin args {}}}".to_owned(),
        "set n ::oo::define\nproc ${n}::mixin args {}".to_owned(),
        "rename oo::define od\nproc oo::define args {}\nrename oo::class oc\nproc oo::class args {}".to_owned(),
        format!("set s ::oo::S\nappend s lot\noo::define $s {twice}"),
        "source slots.tcl".to_owned(),
    ] {
        silent(
            &format!("{extension}\n{class}oo::class create A {{mixin -twice M}}\n"),
            BOTH,
        );
    }
}

#[test]
fn a_method_that_self_forward_gives_the_class() {
    for definition in [
        "oo::class create C {self forward f list a}",
        "oo::class create C {self {forward f list a}}",
        "oo::class create C {}\noo::define C self forward f list a",
        "oo::class create C {self forward f list a\nself method g {} {my f; [self] f}}\nC g",
        "oo::class create C {self forward F list a\nself {export F; forward f list}}\nC F",
        "oo::class create B {self method f {x} {}}\noo::class create C {superclass B; self forward f list a}",
    ] {
        silent(&format!("{definition}\nC f 1 2 3\n"), BOTH);
    }
    silent(
        "oo::class create C {self forward f list a\nself renamemethod f Q}\nC Q\n",
        BOTH,
    );
    for source in [
        "oo::class create C {forward f list a}\nC f 1\n",
        "oo::class create C {self forward f list; self deletemethod f}\nC f 1\n",
        "oo::class create C {self forward f list}\noo::define C self deletemethod f\nC f 1\n",
        "oo::class create C {self forward f list; self renamemethod f q}\nC f 1\n",
        "oo::class create B {self forward f list a}\noo::class create C {superclass B}\nC f 1\n",
        "oo::class create C {self forward f list a}\n[C new] f\n",
        "oo::class create C {self forward f list a}\nset o [C new]\n$o f\n",
        "oo::class create C {self forward f list a\nmethod m {} {my f}}\n[C new] m\n",
    ] {
        reports(source, BOTH, "W308", "f");
    }
    for hidden in [
        "oo::class create C {self forward F list 1\nself renamemethod F q}\nputs [C q]\n",
        "oo::class create C {self forward q list 1\nself unexport q}\nputs [C q]\n",
    ] {
        reports(hidden, BOTH, "W308", "q");
    }
    reports(
        "oo::class create C {self forward F list a}\nC F 1\n",
        BOTH,
        "W308",
        "F",
    );
}

#[test]
fn a_singleton_makes_no_named_instance() {
    reports(
        "oo::singleton create S {method m {} {}}\nS create x\n",
        NINE,
        "W308",
        "create",
    );
    for source in [
        "oo::singleton create S {method m {} {}}\n[S new] m\n",
        "oo::singleton create S {classmethod create n {return $n}}\nS create x\n",
        "oo::singleton create S {}\noo::define S {self export create}\nS create x\n",
        "oo::singleton create S {}\noo::class create T {superclass S}\nT create x\n",
    ] {
        silent(source, NINE);
    }
}

#[test]
fn a_name_that_is_no_class_or_object() {
    for (source, text) in [
        ("proc p {} {}\ninfo class methods p\n", "p"),
        ("proc p {} {}\ninfo object class p\n", "p"),
        ("proc p {} {}\noo::copy p r\n", "p"),
        (
            "oo::class create A {}\nA create a\ninfo class methods a\n",
            "a",
        ),
    ] {
        reports(source, BOTH, "W161", text);
    }
    for source in [
        "proc p {} {}\ninfo object isa object p\n",
        "proc p {} {}\ncatch {oo::copy p r}\n",
        "oo::class create A {}\nA create a\ninfo object class a\noo::copy a b\n",
        "oo::class create A {}\noo::class create M {superclass oo::class}\nM create a\ninfo class methods a\n",
        "proc p {} {}\nrename p {}\noo::class create p {}\ninfo class methods p\n",
        "proc p {} {}\nif {[info object isa object p]} {info object class p}\n",
        "proc p {} {}\nif {[info object isa object p]} {oo::copy p r}\n",
    ] {
        silent(source, BOTH);
    }
}

#[test]
fn the_argument_count_of_a_class_method() {
    let class = "oo::class create C {classmethod f {x {y 1}} {}\nclassmethod v args {}}\n";
    reports(&format!("{class}C f\n"), NINE, "E002", "C");
    reports(&format!("{class}C f 1 2 3\n"), NINE, "E003", "C");
    reports(
        &format!("{class}oo::class create D {{superclass C}}\nD f\n"),
        NINE,
        "E002",
        "D",
    );
    for call in [
        "C f 1",
        "C f 1 2",
        "C v",
        "C v 1 2 3",
        "C f {*}{1 2}",
        "oo::define C classmethod f args {}\nC f",
        "oo::define C {self forward f list}\nC f",
        "set k [list oo::define C]\n{*}$k {classmethod f args {}}\nC f",
        "set k oo::define\n$k C {classmethod f args {}}\nC f",
    ] {
        silent(&format!("{class}{call}\n"), NINE);
    }
    reports(
        "oo::class create C {self method f {x} {}}\nC f\n",
        BOTH,
        "E002",
        "C",
    );
}

#[test]
fn the_argument_count_of_a_forward() {
    let class = "proc f {a b} {}\noo::class create C {forward m f 1; forward l string length}\nset o [C new]\n";
    reports(&format!("{class}$o m 2 3\n"), BOTH, "E003", "$o");
    reports(&format!("{class}[C new] m 2 3\n"), BOTH, "E003", "[C new]");
    reports(&format!("{class}$o l a b\n"), BOTH, "E003", "$o");
    reports(&format!("{class}$o l\n"), BOTH, "E002", "$o");
    reports(
        "oo::class create C {method m x {}}\n[C new] m\n",
        BOTH,
        "E002",
        "[C new]",
    );
    silent(
        &format!("{class}oo::objdefine $o method m args {{}}\n$o m 1 2 3\n"),
        BOTH,
    );
    for call in ["$o m 2", "[C new] m 2", "$o l a", "$o m {*}2"] {
        silent(&format!("{class}{call}\n"), BOTH);
    }
}

#[test]
fn a_method_that_a_helper_names() {
    for (body, word) in [
        ("{*}[callback nope]", "nope"),
        ("{*}[mymethod nope 1]", "nope"),
        ("link nope; nope", "nope"),
        ("link m {a nope}; a", "nope"),
        ("myclass nope", "nope"),
    ] {
        let source = format!("oo::class create C {{method m {{}} {{{body}}}}}\n[C new] m\n");
        reports(&source, NINE, "W308", word);
    }
    let known = |body: &str| {
        format!(
            "oo::class create C {{method m {{}} {{{body}}}\nmethod Hidden {{}} {{}}\nclassmethod make {{}} {{}}}}\n[C new] m\n"
        )
    };
    for body in [
        "callback Hidden",
        "callback m",
        "link Hidden",
        "link {h Hidden} m",
        "myclass make",
        "myclass new",
        "set n Hidden; callback $n",
    ] {
        silent(&known(body), NINE);
    }
    for source in [
        "oo::class create C {method m {} {callback nope}\nmethod unknown args {}}\n[C new] m\n",
        "oo::class create B {method m {} {callback Hook}}\noo::class create C {superclass B; method Hook {} {}}\n[C new] m\n",
        "oo::class create B {method m {} {myclass make}}\noo::class create C {superclass B; classmethod make {} {}}\n[C new] m\n",
        "oo::class create B {method m {} {myclass make}\nself method make {} {}}\n[B new] m\n",
        "proc callback args {}\noo::class create C {method m {} {::callback nope}}\n[C new] m\n",
    ] {
        silent(source, NINE);
    }
}

const DESTROYED: &[&str] = &[
    "set o [A new]\n$o destroy\n$o m\n",
    "set o [A new]\n$o m\n$o destroy\nputs [$o m]\n",
    "set o [A create a]\n$o destroy\nset x 1\nputs $x\n$o m\n",
    "set o [A new]\n${o} destroy\n$o m\n",
    "proc p {} {\n  set o [A new]\n  $o destroy\n  return [$o m]\n}\np\n",
    "oo::class create B {method run {} {set o [A new]; $o destroy; $o m}}\n[B new] run\n",
    "set p [A new]\nset o [A new]\n$o destroy\n$p m\nset o [A new]\n$o destroy\n$o m\n",
];

const NOT_DESTROYED: &[&str] = &[
    "set o [A new]\n$o destroy\nset o [A new]\n$o m\n",
    "set o [A new]\n$o destroy\nlassign [list [A new]] o\n$o m\n",
    "set o [A new]\nset q $o\n$o destroy\nproc $q {m} {}\n$o m\n",
    "proc again {} {set ::o [A new]}\nset o [A new]\n$o destroy\nagain\n$o m\n",
    "oo::define A destructor {set ::o [B new]}\noo::class create B {method m {} {}}\nset o [A new]\n$o destroy\n$o m\n",
    "oo::define A destructor {upvar 1 o v; set v [B new]}\noo::class create B {method m {} {}}\nproc p {} {set o [A new]; $o destroy; $o m}\np\n",
    "oo::define A method destroy {} {}\nset o [A new]\n$o destroy\n$o m\n",
    "oo::class create M {method destroy {} {}}\noo::define A mixin M\nset o [A new]\n$o destroy\n$o m\n",
    "set o [A new]\noo::objdefine $o method destroy {} {}\n$o destroy\n$o m\n",
    "oo::define A constructor {} {oo::objdefine [self] method destroy {} {}}\nset o [A new]\n$o destroy\n$o m\n",
    "proc unknown args {}\nset o [A new]\n$o destroy\n$o m\n",
    "trace add variable o read {apply {args {set ::o [A new]}}}\nset o [A new]\n$o destroy\n$o m\n",
    "set o [A new]\nif {[catch {$o destroy}]} {puts x}\n",
    "set o [A new]\n$o destroy\nif {[info commands $o] ne {}} {$o m}\n",
    "set o [A new]\nif {0} {$o destroy}\n$o m\n",
    "set o [A new]\n$o destroy\nputs $o\n",
    "proc p {} {set o [A new]; $o destroy; return; $o m}\np\n",
    "oo::class create B {variable o\nconstructor {} {set o [A new]}\nmethod run {} {$o destroy; my again; $o m}\nmethod again {} {set o [A new]}}\n[B new] run\n",
];

#[test]
fn a_method_after_the_object_was_destroyed() {
    let class = "oo::class create A {method m {} {return 1}}\n";
    for program in DESTROYED {
        reports(&format!("{class}{program}"), BOTH, "W128", "$o");
    }
    for program in NOT_DESTROYED {
        silent(&format!("{class}{program}"), BOTH);
    }
}

#[test]
fn a_destructor_that_gives_the_name_to_another_command() {
    let program = |destructor: &str| {
        format!(
            "proc again {{}} {{proc ::a args {{}}}}\noo::class create A {{method m {{}} {{return 1}}\n\
             method more {{}} {{proc ::a args {{}}}}\ndestructor {{{destructor}}}}}\n\
             set o [A create a]\n$o destroy\n$o m\n"
        )
    };
    reports(&program("puts bye"), BOTH, "W128", "$o");
    reports(
        &program("if {[info exists ::n]} {puts bye}"),
        BOTH,
        "W128",
        "$o",
    );
    for destructor in ["proc ::a args {}", "if 1 {again}", "my more"] {
        silent(&program(destructor), BOTH);
    }
}

const UNSET: &[(&str, &str)] = &[
    (
        "oo::class create C {method m {} {classvariable nope; puts $nope}}\n[C new] m\n",
        "$nope",
    ),
    (
        "oo::class create C {method m {} {classvariable nope; return $nope}}\nset c [C new]\n$c m\n",
        "$nope",
    ),
    (
        "oo::class create C {method m {} {classvariable a nope\nset a 1\nputs \"$a ${nope}\"}}\n[C new] m\n",
        "${nope}",
    ),
    (
        "oo::class create C {method m {} {classvariable nope; puts [string length $nope]}\nmethod n {} {classvariable nope}}\n[C new] m\n",
        "$nope",
    ),
    (
        "oo::configurable create P {property alpha}\nputs [[P new] configure -alpha]\n",
        "-alpha",
    ),
    (
        "oo::configurable create P {property alpha beta}\n[P new] configure -alpha\n",
        "-alpha",
    ),
    (
        "oo::configurable create P {property alpha -kind readable}\nproc p {} {[P new] configure -alpha}\np\n",
        "-alpha",
    ),
];

const SET_SOMEWHERE: &[&str] = &[
    "oo::class create C {method m {} {classvariable nope; set nope 1; puts $nope}}\n[C new] m\n",
    "oo::class create C {initialise {variable nope 1}\nmethod m {} {classvariable nope; puts $nope}}\n[C new] m\n",
    "oo::class create C {constructor {} {classvariable nope; incr nope}\nmethod m {} {classvariable nope; puts $nope}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; if {[info exists nope]} {puts $nope}}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; set n nope; set $n 1; puts $nope}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; set n no; append n pe; set $n 1; puts $nope}}\n[C new] m\n",
    "proc put {n} {upvar 1 $n v; set v 1}\noo::class create C {method m {} {classvariable nope; put nope; puts $nope}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; catch {puts $nope}}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; return; puts $nope}}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; puts $nope}}\nnamespace eval [info object namespace C] {variable nope 1}\n[C new] m\n",
    "oo::class create C {method m {} {classvariable nope; puts $nope}}\nset n no; append n pe\nset [info object namespace C]::$n 1\n[C new] m\n",
    "oo::configurable create P {property alpha\nconstructor {} {my configure -alpha 1}}\n[P new] configure -alpha\n",
    "oo::configurable create P {property alpha\nvariable alpha\nconstructor {} {set alpha 1}}\n[P new] configure -alpha\n",
    "oo::configurable create P {property alpha -get {return 1}}\n[P new] configure -alpha\n",
    "oo::configurable create P {property alpha\nconstructor args {my configure {*}$args}}\n[P new -alpha 1] configure -alpha\n",
    "oo::configurable create P {property alpha\nconstructor {} {foreach n [info class properties P] {set [my varname [string range $n 1 end]] 1}}}\n[P new] configure -alpha\n",
    "oo::configurable create P {property alpha}\nset p [P new]\n$p configure -alpha 1\n$p configure -alpha\n",
];

#[test]
fn a_read_of_a_class_variable_or_property_that_nothing_sets() {
    for (program, text) in UNSET {
        reports(program, NINE, "W210", text);
    }
    for program in SET_SOMEWHERE {
        silent(program, NINE);
    }
}
