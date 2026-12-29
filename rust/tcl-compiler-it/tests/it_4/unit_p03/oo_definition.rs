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

//! Malformed `TclOO` definitions (#2606): `oo::define` / `oo::objdefine` on
//! a name that is not an object, and definition-script words that are no
//! definition keyword and no command.
//!
//! Every positive fails in tclsh 8.6.18 and 9.0.4 with the quoted error;
//! every negative runs cleanly on both.

use tcl_diagnostics::analyser::Analyser;

/// `(1-based line, 1-based column, message)` for W123, checked identical
/// between the whole-file and per-item paths.
fn w123(src: &str, dialect: &str) -> Vec<(usize, usize, String)> {
    let collect = |result: tcl_diagnostics::analyser::AnalysisResult| {
        let mut out: Vec<(usize, usize, String)> = result
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "W123")
            .map(|d| {
                let off = d.span.start() as usize;
                let before = &src[..off];
                let line = before.matches('\n').count() + 1;
                let col = off - before.rfind('\n').map_or(0, |i| i + 1) + 1;
                (line, col, d.message.clone())
            })
            .collect();
        out.sort();
        out
    };
    let whole = collect(Analyser::new().analyse(src, dialect));
    let per_item = collect(Analyser::new().analyse_per_item(src, dialect));
    assert_eq!(whole, per_item, "whole-file and per-item disagree on {src}");
    whole
}

/// Assert the W123 positions on 8.6 and 9.0, and the name each reports.
fn assert_w123(src: &str, expected: &[(usize, usize, &str)]) {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let got = w123(src, dialect);
        let positions: Vec<(usize, usize)> = got.iter().map(|(l, c, _)| (*l, *c)).collect();
        let want: Vec<(usize, usize)> = expected.iter().map(|(l, c, _)| (*l, *c)).collect();
        assert_eq!(positions, want, "{dialect}\n{src}\n{got:?}");
        for ((_, _, message), (_, _, name)) in got.iter().zip(expected) {
            assert!(
                message.starts_with(&format!("Unresolved command '{name}'")),
                "{dialect}: {message}"
            );
        }
    }
}

#[test]
fn oo_define_on_an_undefined_class_is_w123() {
    crate::install_surfaces();
    // tclsh: Nope does not refer to an object
    assert_w123("oo::define Nope method m {} {}\n", &[(1, 12, "Nope")]);
}

#[test]
fn oo_objdefine_on_an_undefined_object_is_w123() {
    crate::install_surfaces();
    // tclsh: nope does not refer to an object
    assert_w123("oo::objdefine nope method m {} {}\n", &[(1, 15, "nope")]);
}

#[test]
fn repeated_oo_define_on_an_undefined_class_reports_each_site_once() {
    crate::install_surfaces();
    assert_w123(
        "oo::define Nope method m {} {}\noo::define Nope { method n {} {} }\n",
        &[(1, 12, "Nope"), (2, 12, "Nope")],
    );
}

#[test]
fn defined_targets_are_not_reported() {
    crate::install_surfaces();
    let src = "oo::object create obj\n\
               oo::objdefine obj method m {} { return m }\n\
               oo::class create C { method x {} {} }\n\
               C create named\n\
               oo::objdefine named method m {} { return m }\n\
               oo::copy named cp\n\
               oo::objdefine cp method m2 {} { return m2 }\n\
               set o [C new]\n\
               oo::objdefine $o method m3 {} {}\n\
               oo::define C method y {} {}\n\
               oo::define C { method z {} {} }\n\
               oo::objdefine C method cm {} {}\n\
               namespace eval ns { oo::class create K {} }\n\
               oo::define ns::K method k {} {}\n\
               namespace eval ns { oo::define K method k2 {} {} }\n\
               oo::class create ::G {}\n\
               oo::define G method g {} {}\n\
               set cls [oo::class create D]\n\
               oo::define D method d {} {}\n\
               oo::define $cls method d2 {} {}\n";
    assert_w123(src, &[]);
}

#[test]
fn unknown_word_in_a_class_body_is_w123() {
    crate::install_surfaces();
    // tclsh: invalid command name "methodd"
    assert_w123(
        "oo::class create C { methodd m {} {} }\n",
        &[(1, 22, "methodd")],
    );
}

#[test]
fn unknown_word_in_define_and_objdefine_scripts_is_w123() {
    crate::install_surfaces();
    // tclsh: invalid command name "methodd" / "nosuch" / "methodd"
    // Each stops the program, so each needs a program of its own.
    for (definition, column, name) in [
        ("oo::define D methodd foo {} {}", 14, "methodd"),
        ("oo::define D { nosuch }", 16, "nosuch"),
        ("oo::objdefine [D new] { methodd q {} {} }", 25, "methodd"),
    ] {
        let src = format!("oo::class create D {{}}\n{definition}\n");
        assert_w123(&src, &[(2, column, name)]);
    }
}

#[test]
fn ordinary_commands_in_a_definition_script_are_not_reported() {
    crate::install_surfaces();
    // A definition script falls back to global commands: all run cleanly.
    let src = "oo::class create D { set x 1; puts hi; method m {} {} }\n\
               oo::define D puts hi\n\
               oo::objdefine [D new] puts hi2\n\
               oo::define D {*}{method z {} {}}\n";
    assert_w123(src, &[]);
}

#[test]
fn a_command_added_to_a_definition_namespace_is_not_reported() {
    crate::install_surfaces();
    // `proc ::oo::define::kw` is how a definition keyword is added.
    let src = "proc ::oo::define::kw {args} {}\n\
               oo::class create E { kw 2 }\n";
    assert_w123(src, &[]);
}

#[test]
fn substituted_definition_word_counts_use_the_member_grammar() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, keyword) in [
            ("oo::class create C {}\nset c [oo::define C meth m]", "meth"),
            (
                "oo::object create o\nset r [oo::objdefine o { method m }]",
                "method",
            ),
            (
                "oo::object create o\nset r [oo::objdefine o method m]",
                "method",
            ),
            ("oo::object create o\noo::objdefine o method", "method"),
        ] {
            let result = Analyser::new().analyse(source, dialect);
            let hits: Vec<_> = result
                .diagnostics
                .iter()
                .filter(|d| d.code.as_str() == "E002")
                .map(|d| &source[d.span.start() as usize..d.span.end() as usize])
                .collect();
            assert_eq!(hits, [keyword], "{dialect}: {source}");
        }
    }
}

#[test]
fn definition_prefixes_resolve_in_the_selected_namespace() {
    crate::install_surfaces();
    assert_w123(
        "oo::class create C { meth m {} {} }\noo::define C meth n {} {}",
        &[],
    );
    assert_w123(
        "oo::class create C {}\noo::define C m m {} {}",
        &[(2, 14, "m")],
    );
    let source = "oo::class create C {}\noo::define C class m {}";
    assert_eq!(w123(source, "tcl8.6")[0].1, 14);
    let result = Analyser::new().analyse(source, "tcl9.0");
    assert!(result.diagnostics.iter().any(|d| d.code.as_str() == "E005"));
    assert!(w123(source, "tcl9.0").is_empty());
}

#[test]
fn words_the_definition_lookup_accepts_are_not_reported() {
    crate::install_surfaces();
    // tclsh: `pu` runs `puts` inline, `properties` is the configurable alias.
    assert_w123(
        "oo::class create C {}\noo::define C pu hi\noo::define C se meth k {} {}",
        &[],
    );
    let source = "oo::configurable create P { properties x }\n";
    assert!(w123(source, "tcl9.0").is_empty());
    // tclsh 9.0.4: invalid command name "meth"
    let source = "oo::configurable create P { meth x {} {} }\n";
    assert_eq!(w123(source, "tcl9.0").len(), 1);
}
