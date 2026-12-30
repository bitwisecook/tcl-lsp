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
//! Completion and go to definition for the words of `TclOO` calls and class
//! definitions (#3618).

use crate::common::helpers::{completion_labels, locations};
use crate::common::{Lsp, unique_uri};

const CLASSES: &str = "oo::class create Base {
    constructor {a} {set x $a}
    method alpha {} {return 1}
    method beta {x} {return $x}
    method Hidden {} {return 2}
    classmethod kind {} {return k}
}
oo::class create Mix {method gamma {} {}}
oo::configurable create Conf {property size colour; method paint {} {}}
";

/// `text` without its `|`, and the place where that was.
fn marked(text: &str) -> (String, u32, u32) {
    let (before, after) = text.split_once('|').expect("a mark");
    let line = before.matches('\n').count();
    let character = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
    (
        format!("{before}{after}"),
        u32::try_from(line).unwrap(),
        u32::try_from(character).unwrap(),
    )
}

/// What completion offers at `|`, with `CLASSES` in the same file or another.
fn offered(text: &str, apart: bool) -> Vec<String> {
    let mut lsp = Lsp::tcl9();
    let uri = unique_uri("tcl");
    let (text, line, character) = if apart {
        let library = unique_uri("tcl");
        lsp.open_ready(&library, CLASSES);
        marked(text)
    } else {
        marked(&format!("{CLASSES}{text}\n"))
    };
    lsp.open_ready(&uri, &text);
    completion_labels(&lsp.completion(&uri, line, character))
}

fn assert_offered(text: &str, wanted: &[&str], apart: bool) {
    let labels = offered(text, apart);
    for word in wanted {
        assert!(
            labels.iter().any(|label| label == word),
            "{text:?}: no {word} in {labels:?}"
        );
    }
    // A class definition also runs ordinary commands.
    let commands = wanted.contains(&"superclass");
    assert_eq!(
        labels.iter().any(|label| label == "puts"),
        commands,
        "{text:?}: {labels:?}"
    );
}

#[test]
fn completion_offers_the_methods_of_a_called_object_3618() {
    for (text, wanted) in [
        ("set o [Base new 1]\nputs [$o |]", &["alpha", "beta"][..]),
        ("set o [Base new 1]\nputs [$o al|]", &["alpha"]),
        (
            "proc get {} {return [Base new 1]}\n[get] |",
            &["alpha", "beta"],
        ),
        ("set arr(x) [Base new 1]\n$arr(x) |", &["alpha", "beta"]),
        ("Base |", &["new", "create", "kind"]),
        ("set c [Conf new]\n$c configure |", &["-size", "-colour"]),
        (
            "info object isa |",
            &["object", "class", "typeof", "metaclass", "mixin"],
        ),
    ] {
        assert_offered(text, wanted, false);
    }
}

#[test]
fn completion_offers_the_methods_of_a_class_in_another_file_3618() {
    for (text, wanted) in [
        (
            "set o [Base new 1]\n$o |",
            &["alpha", "beta", "destroy"][..],
        ),
        ("set o [Base new 1]\nputs [$o al|]", &["alpha"]),
        ("Base |", &["new", "create", "kind"]),
    ] {
        assert_offered(text, wanted, true);
    }
}

#[test]
fn completion_offers_what_a_class_definition_takes_3618() {
    for (text, wanted) in [
        (
            "oo::class create K {\n    |\n}",
            &["method", "superclass", "variable"][..],
        ),
        ("oo::class create K {superclass |}", &["Base", "Mix"]),
        ("oo::class create K {mixin |}", &["Base", "Mix"]),
        (
            "oo::class create K {superclass Base; export |}",
            &["alpha", "Hidden"],
        ),
        (
            "oo::class create K {superclass Base; filter |}",
            &["alpha", "Hidden"],
        ),
        (
            "oo::class create K {superclass Base; method alpha {} {nextto |}}",
            &["Base"],
        ),
        (
            "oo::class create K {superclass Base; method alpha {} {next |}}",
            &[],
        ),
        (
            "oo::class create K {classmethod q {} {}; method z {} {myclass |}}",
            &["q", "new"],
        ),
    ] {
        assert_offered(text, wanted, false);
    }
}

/// Go to definition at `|` in the last file reaches the word at `^`.
fn assert_defined(files: &[&str]) {
    let mut lsp = Lsp::tcl9();
    let mut wanted = None;
    let mut asked = None;
    for text in files {
        let uri = unique_uri("tcl");
        let plain = text.replace('|', "");
        if plain.contains('^') {
            let (_, line, character) = marked(&plain.replacen('^', "|", 1));
            wanted = Some((uri.clone(), line, character));
        }
        if text.contains('|') {
            let (_, line, character) = marked(&text.replace('^', ""));
            asked = Some((uri.clone(), line, character));
        }
        lsp.open_ready(&uri, &plain.replace('^', ""));
    }
    let (uri, line, character) = asked.expect("a cursor");
    let found: Vec<_> = locations(&lsp.definition(&uri, line, character))
        .into_iter()
        .map(|place| {
            let start = &place.range["start"];
            (
                place.uri,
                start["line"].as_u64(),
                start["character"].as_u64(),
            )
        })
        .collect();
    let (uri, line, character) = wanted.expect("a declaration");
    assert_eq!(
        found,
        [(uri, Some(line.into()), Some(character.into()))],
        "{files:?}"
    );
}

#[test]
fn definition_of_a_word_that_names_a_class_member_3618() {
    const A: &str = "oo::class create A {method ^Low {} {return 1}}\n";
    for text in [
        "oo::class create K {superclass A; export |Low}\n",
        "oo::class create K {superclass A; unexport |Low}\n",
        "oo::class create K {superclass A; filter |Low}\n",
        "oo::class create K {superclass A; forward f my |Low}\n",
        "oo::class create K {superclass A}\noo::define K export |Low\n",
        "oo::class create K {superclass A}\noo::define K {export Low; forward g my |Low}\n",
    ] {
        assert_defined(&[&format!("{A}{text}")]);
        assert_defined(&[A, text]);
    }
    for text in [
        "oo::class create K {method ^m {} {return 1}; renamemethod |m n}\n",
        "oo::class create K {method ^m {} {return 1}}\noo::define K renamemethod |m n\n",
        "oo::class create K {method ^m {} {return 1}; deletemethod |m}\n",
        "oo::configurable create K {property ^size}\nset k [K new]\n$k configure -|size 3\n",
        "oo::configurable create K {property ^size -get {return 1}}\nset k [K new]\nputs [$k configure -|size]\n",
        "oo::class create K {\n    initialise {variable ^n 0}\n    method m {} {classvariable |n; incr n}\n}\n[K new] m\n",
        "oo::class create K {\n    classmethod ^make {} {return 1}\n    method m {} {myclass |make}\n}\n[K new] m\n",
    ] {
        assert_defined(&[text]);
    }
}

#[test]
fn definition_in_another_file_of_what_next_and_new_run_3618() {
    const A: &str = "oo::class create A {\n    constructor {a} {set x $a}\n    method ^m {} {return 1}\n    classmethod make {} {return 1}\n}\n";
    let constructor = A.replace('^', "").replace("constructor", "^constructor");
    let make = A.replace('^', "").replace("make", "^make");
    for (library, text) in [
        (
            A,
            "oo::class create B {superclass A; method m {} {|next}}\n",
        ),
        (
            A,
            "oo::class create B {superclass A; method m {} {|nextto A}}\n",
        ),
        (
            &constructor,
            "oo::class create B {superclass A; constructor {} {|next 1}}\n",
        ),
        (
            &constructor,
            "oo::class create B {superclass A}\nB |new 1\n",
        ),
        (&constructor, "A |create a 1\n"),
        (&make, "A |make\n"),
        (
            &make,
            "oo::class create B {superclass A; method z {} {myclass |make}}\n",
        ),
    ] {
        assert_defined(&[library, text]);
    }
}
