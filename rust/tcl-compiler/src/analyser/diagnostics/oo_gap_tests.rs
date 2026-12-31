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

//! The calls of #3619 that Tcl refuses for one word: a misspelt operation,
//! something that is no class or object, a method or an argument count that
//! the class does not have.
//!
//! Every program reported here fails in the tclsh of each release it names;
//! every silent one runs.

use crate::analyser::Analyser;

const CODES: [&str; 6] = ["E002", "E003", "W001", "W161", "W308", "W315"];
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
    let later = format!("{class}oo::class create A {{mixin -prepend M}}\n");
    reports(&later, &["tcl8.6"], "W315", "-prepend");
    silent(&later, NINE);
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
    silent(
        "oo::define ::oo::Slot {method -twice args {tailcall my -append {*}$args}\nexport -twice}\noo::class create M {}\noo::class create A {mixin -twice M}\n",
        BOTH,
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
    for source in [
        "oo::class create C {forward f list a}\nC f 1\n",
        "oo::class create B {self forward f list a}\noo::class create C {superclass B}\nC f 1\n",
        "oo::class create C {self forward f list a}\n[C new] f\n",
        "oo::class create C {self forward f list a}\nset o [C new]\n$o f\n",
        "oo::class create C {self forward f list a\nmethod m {} {my f}}\n[C new] m\n",
    ] {
        reports(source, BOTH, "W308", "f");
    }
    reports(
        "oo::class create C {self forward F list a}\nC F 1\n",
        BOTH,
        "W308",
        "F",
    );
}
