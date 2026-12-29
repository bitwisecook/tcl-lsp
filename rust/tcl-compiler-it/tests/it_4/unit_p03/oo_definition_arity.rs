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

//! Word counts of `TclOO` definition words (#2606): `method m {}` in a class
//! body, `oo::define C method m {}`, `oo::objdefine o class`, and the slot
//! `-clear` operation.
//!
//! Every positive fails in tclsh 8.6.18 and 9.0.4 (or on the one dialect
//! named) with `wrong # args: should be "…"` (9.0's `method m {} {} extra`
//! reads `extra`'s predecessor as the option and fails with `ambiguous
//! export flag ""`); every negative runs cleanly there.

use tcl_diagnostics::analyser::Analyser;

/// `(code, 1-based line, 1-based column)` for E002/E003/E005, checked
/// identical between the whole-file and per-item paths.
fn arity(src: &str, dialect: &str) -> Vec<(String, usize, usize)> {
    let collect = |result: tcl_diagnostics::analyser::AnalysisResult| {
        let mut out: Vec<(String, usize, usize)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "E002" | "E003" | "E005"))
            .map(|d| {
                let off = d.span.start() as usize;
                let before = &src[..off];
                let line = before.matches('\n').count() + 1;
                let col = off - before.rfind('\n').map_or(0, |i| i + 1) + 1;
                (d.code.as_str().to_owned(), line, col)
            })
            .collect();
        out.sort();
        out
    };
    crate::install_surfaces();
    let whole = collect(Analyser::new().analyse(src, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(src, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item disagree on {src}");
    whole
}

fn assert_on(dialects: &[&str], src: &str, expected: &[(&str, usize, usize)]) {
    let expected: Vec<(String, usize, usize)> = expected
        .iter()
        .map(|(c, l, col)| ((*c).to_owned(), *l, *col))
        .collect();
    for dialect in dialects {
        assert_eq!(arity(src, dialect), expected, "{dialect}\n{src}");
    }
}

const BOTH: [&str; 2] = ["tcl8.6", "tcl9.0"];
const TCL9: [&str; 1] = ["tcl9.0"];

#[test]
fn method_missing_body_is_too_few() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create C { method m {} }\n",
        &[("E002", 1, 22)],
    );
}

#[test]
fn method_extra_word_is_too_many() {
    crate::install_surfaces();
    // The surplus word is the anchor, as for a command's E003.
    assert_on(
        &BOTH,
        "oo::class create C { method m {} {} extra }\n",
        &[("E003", 1, 37)],
    );
}

#[test]
fn constructor_and_destructor_counts() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create C { constructor {} {} extra }\n",
        &[("E003", 1, 40)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { constructor {} }\n",
        &[("E002", 1, 22)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { destructor }\n",
        &[("E002", 1, 22)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { destructor {} x }\n",
        &[("E003", 1, 36)],
    );
}

#[test]
fn spread_oo_define_and_objdefine_forms() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create C {}\noo::define C method m {}\n",
        &[("E002", 2, 14)],
    );
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o method m {}\n",
        &[("E002", 2, 17)],
    );
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o forward f\n",
        &[("E002", 2, 17)],
    );
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o class\n",
        &[("E002", 2, 17)],
    );
    assert_on(
        &BOTH,
        "oo::class create A {}\noo::object create o\noo::objdefine o class A A\n",
        &[("E003", 3, 25)],
    );
    assert_on(
        &BOTH,
        "oo::object create o\noo::objdefine o { method m {} }\n",
        &[("E002", 2, 19)],
    );
}

#[test]
fn reference_members_need_their_names() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create C { forward f }\n",
        &[("E002", 1, 22)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { method a {} {}; renamemethod a }\n",
        &[("E002", 1, 38)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { method a {} {}; renamemethod a b c }\n",
        &[("E003", 1, 55)],
    );
    for word in ["deletemethod", "export", "unexport"] {
        assert_on(
            &BOTH,
            &format!("oo::class create C {{ {word} }}\n"),
            &[("E002", 1, 22)],
        );
    }
}

#[test]
fn slot_clear_takes_no_names() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create B {}\noo::class create C { superclass -clear B }\n",
        &[("E003", 2, 40)],
    );
    assert_on(&BOTH, "oo::class create C { variable -clear }\n", &[]);
}

#[test]
fn wrapped_members_are_counted_inside_the_wrapper() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create C { self method m {} }\n",
        &[("E002", 1, 27)],
    );
    assert_on(
        &BOTH,
        "oo::class create C { self { method m {} } }\n",
        &[("E002", 1, 29)],
    );
    assert_on(
        &TCL9,
        "oo::class create C { private method m {} }\n",
        &[("E002", 1, 30)],
    );
}

#[test]
fn tcl9_only_members() {
    crate::install_surfaces();
    assert_on(
        &TCL9,
        "oo::class create C { initialise }\n",
        &[("E002", 1, 22)],
    );
    assert_on(
        &TCL9,
        "oo::class create C { initialise {} x }\n",
        &[("E003", 1, 36)],
    );
    // `classmethod name ?args body?`: one word or three.
    assert_on(
        &TCL9,
        "oo::class create C { classmethod m {} }\n",
        &[("E005", 1, 22)],
    );
    assert_on(
        &TCL9,
        "oo::class create C { method m {} {}; classmethod m }\n",
        &[],
    );
}

#[test]
fn valid_definitions_stay_silent() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "oo::class create B { method bm {} {} }\n\
         oo::class create C {\n\
             superclass B\n\
             variable a b\n\
             variable -clear\n\
             variable -append c\n\
             mixin\n\
             filter\n\
             constructor {} {}\n\
             destructor {}\n\
             method m {} {}\n\
             method n {} {}\n\
             forward f ::list a b\n\
             export m n\n\
             unexport n\n\
             renamemethod n n2\n\
             deletemethod n2\n\
             self method s {} {}\n\
         }\n\
         oo::define C method x {} {}\n\
         oo::object create o\n\
         oo::objdefine o { method m {} {}; forward f ::list }\n\
         oo::objdefine o class C\n",
        &[],
    );
    // 9.0's `?option?` and `definitionnamespace ?kind? namespace`.
    assert_on(
        &TCL9,
        "oo::class create C {\n\
             method m -private {} {}\n\
             method n -export {} {}\n\
             private method p {} {}\n\
             initialise {}\n\
             definitionnamespace -class ::oo::define\n\
         }\n",
        &[],
    );
}

#[test]
fn expanded_words_abstain() {
    crate::install_surfaces();
    assert_on(
        &BOTH,
        "set spec {m {} {}}\noo::class create C {}\noo::define C method {*}$spec\n",
        &[],
    );
    assert_on(
        &BOTH,
        "set spec {m {} {}}\noo::class create C { method {*}$spec }\n",
        &[],
    );
}

#[test]
fn an_optional_word_is_counted_only_beyond_the_base_layout() {
    crate::install_surfaces();
    // tclsh 9.0.4: `method m -private {}` is a method whose one parameter is
    // `-private`, and `definitionnamespace -class` names a namespace
    // `-class`; neither is a wrong # args. One word more, and the option is
    // read as the option.
    assert_on(&BOTH, "oo::class create C { method m -private {} }\n", &[]);
    assert_on(
        &TCL9,
        "oo::class create C { definitionnamespace -class }\n",
        &[],
    );
    assert_on(
        &TCL9,
        "oo::class create C { definitionnamespace -instance ::x ::y }\n",
        &[("E003", 1, 56)],
    );
    assert_on(
        &TCL9,
        "oo::class create C { definitionnamespace }\n",
        &[("E002", 1, 22)],
    );
}
