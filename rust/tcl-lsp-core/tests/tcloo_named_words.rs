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

//! The words of a `TclOO` program that are no call of a declared method:
//! `C new`, `$o destroy`, `my varname`, `self object`, `$o configure -size`,
//! `deletemethod old`, `renamemethod old new`, `classvariable count` and
//! `info object isa class` (#3618).
//!
//! In every program `|` marks the cursor. `«…»` marks where the definition
//! starts and ends.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::{completion, definition, hover, signature_help};
use tcl_registry::CommandRegistry;

struct Cursor {
    source: String,
    line: u32,
    character: u32,
    analysis: AnalysisResult,
}

fn place(text: &str) -> (u32, u32) {
    let line = text.matches('\n').count();
    let character = text.len() - text.rfind('\n').map_or(0, |at| at + 1);
    (
        u32::try_from(line).unwrap(),
        u32::try_from(character).unwrap(),
    )
}

fn at_in(program: &str, dialect: &str) -> Cursor {
    let offset = program.find('|').expect("a cursor");
    let source = program.replacen('|', "", 1);
    let (line, character) = place(&source[..offset]);
    Cursor {
        line,
        character,
        analysis: Analyser::new().analyse(&source, dialect).clone(),
        source,
    }
}

fn at(program: &str) -> Cursor {
    at_in(program, "tcl9.0")
}

impl Cursor {
    fn hover_in(&self, dialect: &str) -> String {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        hover::hover_with_profile(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&CommandRegistry::build_default()),
            profile,
        )
        .map_or_else(String::new, |hover| hover.value)
    }

    fn hover(&self) -> String {
        self.hover_in("tcl9.0")
    }

    fn labels(&self) -> Vec<String> {
        let profile =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        completion::completions(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&CommandRegistry::build_default()),
            None,
            profile,
        )
        .into_iter()
        .map(|item| item.label)
        .collect()
    }

    fn signature(&self) -> Option<String> {
        signature_help::signature_help(
            &self.source,
            self.line,
            self.character,
            &self.analysis,
            Some(&CommandRegistry::build_default()),
        )
        .map(|help| help.signatures[0].label.clone())
    }
}

/// Go to definition at `|` must answer with the text in `«…»`, or with
/// nothing where the program marks none.
fn check_definition(marked: &str) {
    let cursor = at(&marked.replace(['«', '»'], ""));
    let found: Vec<((u32, u32), (u32, u32))> = definition::definition(
        &cursor.source,
        cursor.line,
        cursor.character,
        &cursor.analysis,
    )
    .iter()
    .map(|range| {
        (
            (range.start_line, range.start_character),
            (range.end_line, range.end_character),
        )
    })
    .collect();
    let plain = marked.replacen('|', "", 1);
    let expected: Vec<_> = plain
        .find('«')
        .map(|start| {
            let end = plain.find('»').expect("an end");
            let before = plain[..end].replace('«', "");
            (place(&plain[..start]), place(&before))
        })
        .into_iter()
        .collect();
    assert_eq!(found, expected, "{marked}");
}

#[test]
fn a_construction_goes_to_the_constructor_that_runs() {
    for marked in [
        "oo::class create A {«constructor» {n} {puts $n}}\nA ne|w x\n",
        "oo::class create A {«constructor» {n} {puts $n}}\nset a [A cre|ate b x]\n",
        // The nearest one in the chain.
        "oo::class create A {constructor {n} {puts $n}}\noo::class create B {superclass A; «constructor» {} {next 1}}\noo::class create C {superclass B}\nC n|ew\n",
        "oo::class create A {«constructor» {n} {puts $n}}\noo::class create B {superclass A}\nB n|ew 1\n",
        // An empty body takes the constructor away (tclsh 8.6.18, 9.0.5).
        "oo::class create A {«constructor» {n} {puts $n}}\noo::class create B {superclass A; constructor {a b} {}}\nB n|ew 1\n",
        "oo::class create A {}\noo::define A «constructor» {n} {puts $n}\nA n|ew 1\n",
        "oo::class create A {«constructor» {n} {puts $n}; method m {} {[self class] n|ew 1}}\n",
        // No constructor, or perhaps a nearer one in another file.
        "oo::class create A {method m {} {}}\nA n|ew\n",
        "oo::class create A {constructor {n} {puts $n}}\noo::class create B {superclass Elsewhere A}\nB n|ew 1\n",
        "proc new {} {}\noo::class create A {method m {} {}}\nA n|ew\n",
        // A method of that name is what runs.
        "oo::class create A {constructor {n} {puts $n}; self method «new» {} {return 1}}\nA n|ew\n",
    ] {
        check_definition(marked);
    }
}

#[test]
fn a_renamed_method_goes_to_its_declaration() {
    for marked in [
        "oo::class create A {method «old» {} {puts 1}; renamemethod ol|d new}\n",
        "oo::class create A {method «old» {} {puts 1}}\noo::define A renamemethod o|ld new\n",
        "oo::class create A {method old {} {puts 1}; renamemethod old «mid»; renamemethod mi|d new}\n",
        "oo::class create A {method «old» {} {puts 1}; renamemethod o|ld mid; renamemethod mid new}\n",
        "oo::class create A {self {method «old» {} {puts 1}; renamemethod o|ld new}}\n",
        "oo::class create A {method old {} {puts 1}; self {method «old» {} {puts 2}; renamemethod o|ld new}}\n",
        "oo::class create A {renamemethod o|ld new}\n",
        "proc old {} {}\noo::class create A {method «old» {} {old}; renamemethod o|ld new}\n",
    ] {
        check_definition(marked);
    }
}

#[test]
fn a_deleted_method_goes_to_its_declaration() {
    for marked in [
        "oo::class create A {method «old» {q} {}}\noo::define A deletemethod ol|d\n",
        "oo::class create A {method b {} {}; method «old» {} {}}\noo::define A {deletemethod b o|ld}\n",
        "oo::class create A {method «old» {} {}; deletemethod o|ld}\n",
        "oo::class create A {method «old» {} {}; deletemethod o|ld; method old {} {}}\n",
        "oo::class create A {method old {} {}; deletemethod old; method «old» {} {}; deletemethod o|ld}\n",
        "oo::class create A {method old {} {}; self {method «old» {} {}; deletemethod o|ld}}\n",
        "oo::class create A {method old {} {}; renamemethod old «new»; deletemethod n|ew}\n",
        "proc old {} {}\noo::class create A {method b {} {}; deletemethod o|ld}\n",
        "oo::class create A {method b {} {}}\noo::define A deletemethod o|ld\nA create old\n",
    ] {
        check_definition(marked);
    }
}

#[test]
fn an_accessor_option_goes_to_its_property() {
    for marked in [
        "oo::configurable create A {property «size» colour}\nset a [A new]\n$a configure -si|ze 3\n",
        "oo::configurable create A {property size «colour»}\n[A new] configure -size 1 -co|lour red\n",
        "oo::configurable create A {property «size»; method m {} {my configure -si|ze 3}}\n",
        "oo::configurable create A {property «size»}\noo::configurable create B {superclass A}\nB create b\nb configure -|size\n",
        "oo::configurable create A {property size}\nset a [A new]\n$a configure -si|z 3\n",
        "oo::configurable create A {property size}\nset a [A new]\n$a configure -size -si|ze\n",
        "oo::class create A {method configure {args} {}}\nset a [A new]\n$a configure -si|ze 3\n",
    ] {
        check_definition(marked);
    }
}

#[test]
fn a_class_variable_goes_to_the_variable_of_the_class() {
    for marked in [
        "oo::class create A {initialise {variable «count» 0}; method m {} {classvariable co|unt; incr count}}\n",
        "oo::class create A {initialise {variable count 0; variable «other»}; method m {} {classvariable count ot|her}}\n",
        "proc count {} {}\noo::class create A {method m {} {classvariable co|unt}}\n",
    ] {
        check_definition(marked);
    }
}

const DOG: &str = "oo::class create Dog {constructor {n} {puts $n}; method go {} {BODY}}\n";

#[test]
fn a_method_of_every_object_has_its_own_help() {
    let outside = |call: &str| at(&format!("{DOG}{call}\n")).hover();
    let inside = |call: &str| at(&DOG.replace("BODY", call)).hover();
    for (reach, hover) in [
        ("$d", outside("set d [Dog new rex]\n$d dest|roy")),
        ("[Dog new]", outside("[Dog new rex] dest|roy")),
        ("rex", outside("Dog create rex 1\nrex dest|roy")),
        ("Dog", outside("Dog dest|roy")),
        ("$o", outside("proc p {o} {$o dest|roy}")),
        ("my", inside("my dest|roy")),
        ("[self]", inside("[self] dest|roy")),
    ] {
        assert!(
            hover.starts_with("**`destroy`** — method of every object"),
            "{reach}: {hover}"
        );
        assert!(!hover.contains("Tk"), "{reach}: {hover}");
    }
    for call in ["dest|roy .w", "puts dest|roy"] {
        assert!(outside(call).contains("package require Tk"), "{call}");
    }
    let own = "oo::class create A {method destroy {now} {puts $now}}\nset a [A new]\n$a dest|roy\n";
    assert!(at(own).hover().contains("method destroy {now}"));

    let varname = inside("puts x; my var|name x");
    assert!(varname.starts_with("**`my varname`**"), "{varname}");
    let eval = inside("my ev|al {set x}");
    assert!(
        eval.starts_with("**`eval`** — method of every object"),
        "{eval}"
    );
    // Only `my` reaches these.
    let outside_eval = outside("set d [Dog new rex]\n$d ev|al {set x}");
    assert!(!outside_eval.contains("every object"), "{outside_eval}");
}

#[test]
fn a_word_of_self_has_its_own_help() {
    let inside = |call: &str| at(&DOG.replace("BODY", call)).hover();
    for (call, word) in [
        ("self obj|ect", "object"),
        ("puts [self na|mespace]", "namespace"),
        ("self c|lass", "class"),
        ("puts [self me|t]", "method"),
    ] {
        let hover = inside(call);
        assert!(
            hover.starts_with(&format!("**`self {word}`** — subcommand")),
            "{call}: {hover}"
        );
    }
    assert_eq!(inside("self bog|us"), "");
    assert_eq!(at("self obj|ect\n").hover(), "");
}

#[test]
fn a_command_of_the_release_needs_no_package() {
    let program = DOG.replace("BODY", "classvar|iable n");
    let needs = "package require oo::util";
    let now = at(&program).hover();
    assert!(now.starts_with("**`classvariable`**"), "{now}");
    assert!(!now.contains(needs), "{now}");
    let before = at_in(&program, "tcl8.6").hover_in("tcl8.6");
    assert!(before.contains(needs), "{before}");
}

#[test]
fn info_object_isa_offers_its_categories() {
    let all = ["class", "metaclass", "mixin", "object", "typeof"];
    for program in [
        "info object isa |",
        "puts [info object isa |",
        "if {[info object isa |",
        "proc p {o} {return [info object isa |]}",
    ] {
        assert_eq!(at(program).labels(), all, "{program}");
    }
    assert_eq!(at("info object isa m|").labels(), ["metaclass", "mixin"]);
    for program in ["info object isa class |", "info object class |"] {
        let labels = at(program).labels();
        assert!(labels.len() > 100, "{program}: {labels:?}");
    }
    let own = at("proc info {args} {}\ninfo object isa |").labels();
    assert!(!own.iter().any(|label| label == "metaclass"), "{own:?}");
}

#[test]
fn next_in_a_constructor_shows_the_arguments_of_the_next_one() {
    let program = |body: &str| {
        format!(
            "oo::class create A {{constructor {{n {{b mutt}}}} {{{body}}}}}\noo::class create B {{superclass A; constructor {{n}} {{next |}}}}\n"
        )
    };
    let run = at(&program("puts $n")).signature();
    assert_eq!(run.as_deref(), Some("next n ?b mutt?"));
    // With an empty body there is no constructor to run (tclsh 8.6.18, 9.0.5).
    let gone = at(&program("")).signature();
    assert_eq!(gone.as_deref(), Some("next ?arg ...?"));
}
