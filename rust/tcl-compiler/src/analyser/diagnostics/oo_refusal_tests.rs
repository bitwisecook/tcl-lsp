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

//! Programs that Tcl refuses for the way they use classes and objects
//! (#3619), and close relatives that run.
//!
//! Every program reported here fails in tclsh 8.6.18 and 9.0.4, or in 9.0.4
//! alone where it is written for 9.0; every silent one runs unless it says so.

use crate::analyser::Analyser;

/// The new codes and W315 with the text each marks, identical on the
/// whole-file and per-item paths.
fn marks(source: &str, dialect: &str) -> Vec<(String, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(String, String)> = result
            .diagnostics
            .iter()
            .filter(|d| ["W127", "W159", "W160", "W315"].contains(&d.code.as_str()))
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
    assert_eq!(
        whole, per_item,
        "whole-file and per-item disagree on {source}"
    );
    whole
}

fn reports(source: &str, dialects: &[&str], code: &str, text: &str) {
    for dialect in dialects {
        assert_eq!(
            marks(source, dialect),
            [(code.to_owned(), text.to_owned())],
            "{dialect}\n{source}"
        );
    }
}

fn silent(source: &str) {
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(marks(source, dialect), [], "{dialect}\n{source}");
    }
}

const BOTH: &[&str] = &["tcl8.6", "tcl9.0"];
const NINE: &[&str] = &["tcl9.0"];

#[test]
fn next_with_nothing_to_call() {
    for (source, text) in [
        (
            "oo::class create A {constructor {} {next}}\nA new\n",
            "next",
        ),
        (
            "oo::class create A {method m {} {next}}\n[A new] m\n",
            "next",
        ),
        (
            "oo::class create A {destructor {next}}\nset a [A new]; $a destroy\n",
            "next",
        ),
        (
            "oo::class create B {}\noo::class create A {superclass B; method m {} {nextto B}}\n[A new] m\n",
            "nextto B",
        ),
        (
            "oo::class create B {method m {} {}}\noo::class create A {method m {} {nextto B}}\n[A new] m\n",
            "nextto B",
        ),
    ] {
        reports(source, BOTH, "W159", text);
    }
}

#[test]
fn next_that_may_find_a_method() {
    for source in [
        // The class is a mixin: the object's own class comes after it.
        "oo::class create M {method m {} {next}}\noo::class create A {method m {} {}}\noo::class create B {superclass A; mixin M}\n[B new] m\n",
        // Nothing here makes an object of it.
        "oo::class create M {method m {} {next}}\n",
        "oo::class create A {method m {} {}}\noo::class create B {superclass A; method m {} {next}}\n[B new] m\n",
        "oo::class create A {method f args {next {*}$args}; method m {} {}; filter f}\n[A new] m\n",
        "oo::class create A {method m {} {if {[self next] ne {}} {next}}}\n[A new] m\n",
        "oo::class create A {method m {} {catch {next}}}\n[A new] m\n",
        "oo::class create A {destructor {puts a}}\noo::class create B {superclass A; destructor {next}}\n[B new] destroy\n",
        // The first `A` has the constructor that the first `B` calls.
        "oo::class create A {constructor {} {puts a}}\noo::class create B {superclass A; constructor {} {next}}\nB new\nA destroy\noo::class create A {}\n",
        "oo::class create A {method destroy {} {next}}\n[A new] destroy\n",
        // No such package here, but a class that this document does not show.
        "package require base\noo::class create A {superclass ::base::C; method m {} {next}}\n[A new] m\n",
    ] {
        silent(source);
    }
}

#[test]
fn a_name_that_is_taken() {
    for (source, text) in [
        ("oo::class create A {}\noo::class create A {}\n", "A"),
        ("proc A {} {}\noo::class create A {}\n", "A"),
        ("oo::class create A {}\nA create b\nA create b\n", "b"),
        (
            "oo::class create A {}\nset x [A create b]\nputs [A create b]\n",
            "b",
        ),
        (
            "namespace eval n {oo::class create A {}}\noo::class create n::A {}\n",
            "n::A",
        ),
        ("oo::class create set {}\n", "set"),
        ("oo::class create A {}\nA create {}\n", "{}"),
    ] {
        reports(source, BOTH, "W160", text);
    }
}

#[test]
fn a_name_that_is_free_again() {
    for source in [
        "oo::class create A {}\nA destroy\noo::class create A {}\n",
        "oo::class create A {}\nA create b\nb destroy\nA create b\n",
        "oo::class create A {}\nrename A B\noo::class create A {}\n",
        "oo::class create A {}\nA create b\nset x b\n$x destroy\nA create b\n",
        "oo::class create A {}\nproc clean {} {A destroy}\nclean\noo::class create A {}\n",
        "oo::class create A {}\ncatch {A destroy}\noo::class create A {}\n",
        "if {[info exists env(X)]} {oo::class create A {}} else {oo::class create A {}}\n",
        "oo::class create A {}\nnamespace eval n {oo::class create A {}}\n",
        "oo::class create A {}\nproc A {} {}\n",
        // Fails, but the walk does not follow `catch`.
        "catch {oo::class create A {}}\noo::class create A {}\n",
        "oo::class create A {}\nA new\nA new\n",
        "oo::class create A {method m {} {my destroy}}\nA create b\nb m\nA create b\n",
    ] {
        silent(source);
    }
}

#[test]
fn a_class_word_that_names_something_else() {
    let a = "oo::class create A {}\n";
    for (source, text) in [
        (
            "proc p {} {}\noo::class create E {superclass p}\n".to_owned(),
            "p",
        ),
        (
            format!("{a}A create b\noo::class create E {{superclass b}}\n"),
            "b",
        ),
        (
            format!("{a}A create b\noo::class create E {{mixin b}}\n"),
            "b",
        ),
        (
            "proc p {} {}\noo::define p method x {} {}\n".to_owned(),
            "p",
        ),
        (
            format!("{a}A create b\noo::define b method x {{}} {{}}\n"),
            "b",
        ),
        (format!("{a}oo::define A {{superclass A}}\n"), "A"),
        (format!("{a}oo::define A {{mixin A}}\n"), "A"),
        (
            format!("{a}oo::class create D {{superclass A}}\noo::define A superclass D\n"),
            "D",
        ),
        (format!("{a}oo::class create E {{superclass A A}}\n"), "A"),
        (
            format!(
                "{a}oo::class create M\noo::class create B {{superclass A M}}\n\
                 oo::class create C {{superclass M}}\noo::class create D {{superclass B C}}\n\
                 oo::define A superclass D\n"
            ),
            "D",
        ),
        (
            "proc p {} {}\noo::objdefine p method m {} {}\n".to_owned(),
            "p",
        ),
        (
            format!(
                "{a}oo::class create X\noo::class create B {{superclass A}}\n\
                 oo::define B superclass -append X\noo::define A superclass B\n"
            ),
            "B",
        ),
        ("oo::class create A {variable a::b}\n".to_owned(), "a::b"),
        ("oo::class create A {variable x a(1)}\n".to_owned(), "a(1)"),
    ] {
        reports(&source, BOTH, "W315", text);
    }
    reports(
        "oo::class create A {}\noo::class create E {mixin A A}\n",
        NINE,
        "W315",
        "A",
    );
    assert_eq!(
        marks(
            "oo::class create A {}\noo::class create E {mixin A A}\n",
            "tcl8.6"
        ),
        []
    );
}

#[test]
fn relations_that_tcl_accepts() {
    for source in [
        "oo::class create A {}\noo::class create B {superclass A; mixin -append A}\n",
        "oo::class create A {}\noo::class create B {superclass A}\noo::define B superclass oo::object\noo::define A superclass B\n",
        "oo::class create A {}\nA create b\noo::objdefine b method x {} {}\n",
        "oo::class create A {variable a(b x:y}\n",
        "oo::class create A {}\noo::class create E {superclass A; superclass A}\n",
        "oo::class create A {}\noo::class create M\noo::class create B {superclass M}\noo::class create C {superclass M}\noo::class create D {superclass B C}\noo::define A superclass D\n",
    ] {
        silent(source);
    }
}

#[test]
fn a_removed_superclass_makes_no_circle() {
    let source = "oo::class create A\noo::class create X\noo::class create B {superclass A X}\n\
                  oo::define B superclass -remove A\noo::define A superclass B\n";
    for dialect in NINE {
        assert_eq!(marks(source, dialect), [], "{dialect}");
    }
}

#[test]
fn a_property_that_tcl_refuses() {
    for (words, text) in [
        ("x -kind foo", "foo"),
        ("x -bogus 1", "-bogus"),
        ("-x", "-x"),
        ("x -get", "-get"),
        ("a::b", "a::b"),
        ("x(1)", "x(1)"),
    ] {
        let source = format!("oo::configurable create C {{property {words}}}\n");
        reports(&source, NINE, "W315", text);
    }
    assert_eq!(
        marks(
            "oo::configurable create C {property x -k w y -g {return 1} -set {}}\n",
            "tcl9.0"
        ),
        []
    );
}

#[test]
fn a_wrong_property_of_an_object() {
    let class = "oo::configurable create C {property x xylo; property ro -kind readable -get {return 1}; property wo -kind writable}\n";
    for (words, text) in [
        ("-y 1", "-y"),
        ("-ro 1", "-ro"),
        ("-wo", "-wo"),
        ("x 1", "x"),
        ("-x 1 -y 2", "-y"),
    ] {
        for call in ["set o [C new]\n$o", "C create o\no", "[C new]"] {
            let source = format!("{class}{call} configure {words}\n");
            reports(&source, NINE, "W127", text);
        }
    }
    for words in [
        "-x 1",
        "-xy 1",
        "-r",
        "-x",
        "",
        "{*}$l",
        "-$n 1",
        "-wo 1 -x 2",
    ] {
        let source = format!("{class}set o [C new]\n$o configure {words}\n");
        assert_eq!(marks(&source, "tcl9.0"), [], "{source}");
    }
    let twice = "oo::configurable create C {property y}\n[C new] configure -y 1\nC destroy\noo::configurable create C {property x}\n[C new] configure -x 1\n";
    assert_eq!(marks(twice, "tcl9.0"), []);
    assert_eq!(
        marks(
            "oo::configurable create P {property x}\noo::configurable create Q {superclass P; property y}\nset q [Q new]\n$q configure -x 1 -y 2\n",
            "tcl9.0"
        ),
        []
    );
}

#[test]
fn a_member_that_unread_code_may_define() {
    let class = "oo::class create K {method m {} {return m}}\n";
    for definition in [
        "foreach n {p q} {oo::define K method $n {} {}}",
        "proc add {c n} {oo::define $c method $n {} {}}\nadd K p",
        "proc ext {name body} {oo::define $name $body}\next K {method p {} {}}",
        "interp alias {} defK {} oo::define K\ndefK {method p {} {}}",
        "source more.tcl",
    ] {
        silent(&format!(
            "{class}{definition}\noo::define K deletemethod p\n"
        ));
        silent(&format!(
            "{class}{definition}\noo::define K renamemethod p q2\n"
        ));
    }
    reports(
        &format!("source more.tcl\n{class}oo::define K deletemethod p\n"),
        &["tcl8.6", "tcl9.0"],
        "W315",
        "p",
    );
    let class = "oo::configurable create K {property a}\n";
    for definition in [
        "foreach n {b c} {oo::define K property $n}",
        "proc add {c n} {oo::define $c property $n}\nadd K b",
        "interp alias {} defK {} oo::define K\ndefK {property b}",
    ] {
        assert!(
            marks(
                &format!("{class}{definition}\n[K new] configure -b 1\n"),
                "tcl9.0"
            )
            .is_empty(),
            "{definition}"
        );
    }
    assert!(
        marks(
            "oo::configurable create K {property a; method configure args {next {*}$args}}\n[K new] configure -a 1\n",
            "tcl9.0"
        )
        .is_empty()
    );
}

#[test]
fn a_name_that_a_method_frees() {
    silent("oo::class create K {method done {} {my destroy}}\nK create o\no done\nK create o\n");
    silent(
        "oo::class create K {self method reset {} {foreach o [info class instances [self]] {$o destroy}}}\nK create o\nK reset\nK create o\n",
    );
}

/// A definition body is a script: its commands run with the definition.
#[test]
fn a_definition_body_can_free_a_name() {
    let classes = "oo::class create A {}\noo::class create B {}\nB create b\n";
    for freed in ["A destroy", "rename ::A {}", "puts [A destroy]"] {
        for definition in [
            format!("oo::class create C {{{freed}}}"),
            format!("oo::define B {{{freed}}}"),
            format!("oo::define B {{self {{{freed}}}}}"),
            format!("oo::objdefine b {{{freed}}}"),
        ] {
            silent(&format!("{classes}{definition}\noo::class create A {{}}\n"));
            silent(&format!(
                "{classes}{definition}\nproc A {{}} {{}}\noo::class create D {{superclass B}}\n"
            ));
        }
    }
    for definition in ["oo::define B A destroy", "oo::objdefine b A destroy"] {
        silent(&format!("{classes}{definition}\noo::class create A {{}}\n"));
    }
    // The word names a class by now, and no longer a procedure.
    silent(
        "proc p {} {}\noo::class create C {rename p {}; oo::class create ::p {}}\noo::class create D {superclass p}\n",
    );
}

#[test]
fn a_name_that_only_a_method_would_free() {
    for freed in ["A destroy", "rename ::A {}"] {
        for definition in [
            format!("oo::class create B {{method m {{}} {{{freed}}}}}"),
            format!("oo::class create B {{}}\noo::define B {{method m {{}} {{{freed}}}}}"),
            format!("oo::class create B {{}}\noo::define B method m {{}} {{{freed}}}"),
        ] {
            let source =
                format!("oo::class create A {{}}\n{definition}\noo::class create A {{}}\n");
            reports(&source, BOTH, "W160", "A");
        }
    }
}

/// Only a filter in the program silences W159, not a text with the words.
#[test]
fn next_in_a_filter_of_an_object() {
    let class = "oo::class create A {method m args {next {*}$args}; method n {} {}}\n";
    for text in [
        "# objdefine filter\n",
        "set s {oo::objdefine o filter m}\n",
        "puts \"oo::objdefine filter\"\n",
        "eval {puts a} ;# oo::objdefine o filter m\n",
        "oo::objdefine [A new] {method k {} {}}\n",
    ] {
        reports(
            &format!("{text}{class}[A new] m\n"),
            BOTH,
            "W159",
            "next {*}$args",
        );
    }
    for definition in [
        "oo::objdefine $o filter m",
        "oo::objdefine $o {filter m}",
        "oo::objdefine $o {filter -append m}",
        "oo::objdefine $o $def",
        "uplevel #0 [list oo::objdefine $o filter m]",
        "eval \"oo::objdefine $o filter m\"",
        "set s {oo::objdefine $o filter m}\neval $s",
    ] {
        silent(&format!("{class}set o [A new]\n{definition}\n$o n\n"));
    }
}
