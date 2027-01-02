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

use crate::analyser::Analyser;

/// `(1-based line, 1-based column, message)` for W123, checked identical
/// between the whole-file and per-item paths.
fn w123(src: &str, dialect: &str) -> Vec<(usize, usize, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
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
                message.starts_with(&format!("Unknown command '{name}'")),
                "{dialect}: {message}"
            );
        }
    }
}

#[test]
fn oo_define_on_an_undefined_class_is_w123() {
    // tclsh: Nope does not refer to an object
    assert_w123("oo::define Nope method m {} {}\n", &[(1, 12, "Nope")]);
}

#[test]
fn oo_objdefine_on_an_undefined_object_is_w123() {
    // tclsh: nope does not refer to an object
    assert_w123("oo::objdefine nope method m {} {}\n", &[(1, 15, "nope")]);
}

#[test]
fn repeated_oo_define_on_an_undefined_class_reports_each_site_once() {
    assert_w123(
        "oo::define Nope method m {} {}\noo::define Nope { method n {} {} }\n",
        &[(1, 12, "Nope"), (2, 12, "Nope")],
    );
}

#[test]
fn defined_targets_are_not_reported() {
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
    // tclsh: invalid command name "methodd"
    assert_w123(
        "oo::class create C { methodd m {} {} }\n",
        &[(1, 22, "methodd")],
    );
}

#[test]
fn unknown_word_in_define_and_objdefine_scripts_is_w123() {
    // tclsh: invalid command name "methodd" / "nosuch" / "methodd"
    let src = "oo::class create D {}\n\
               oo::define D methodd foo {} {}\n\
               oo::define D { nosuch }\n\
               oo::objdefine [D new] { methodd q {} {} }\n";
    assert_w123(
        src,
        &[(2, 14, "methodd"), (3, 16, "nosuch"), (4, 25, "methodd")],
    );
}

#[test]
fn ordinary_commands_in_a_definition_script_are_not_reported() {
    // A definition script falls back to global commands: all run cleanly.
    let src = "oo::class create D { set x 1; puts hi; method m {} {} }\n\
               oo::define D puts hi\n\
               oo::objdefine [D new] puts hi2\n\
               oo::define D {*}{method z {} {}}\n";
    assert_w123(src, &[]);
}

#[test]
fn a_command_added_to_a_definition_namespace_is_not_reported() {
    // `proc ::oo::define::kw` is how a definition keyword is added.
    let src = "proc ::oo::define::kw {args} {}\n\
               oo::class create E { kw 2 }\n";
    assert_w123(src, &[]);
}

#[test]
fn substituted_definition_word_counts_use_the_member_grammar() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, keyword) in [
            ("oo::class create C {}\nset c [oo::define C meth m]", "meth"),
            ("set c [oo::class create C { method m }]", "method"),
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

/// tclsh 8.6.18 and 9.0.5 run `forward go my speak`, and refuse
/// `forward go next`: `next may only be called from inside a method`.
#[test]
fn a_forward_to_my_is_known() {
    let with = |target: &str| {
        format!("oo::class create C {{\n    method speak {{}} {{}}\n    forward go {target}\n}}\n")
    };
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(w123(&with("my speak"), dialect), []);
        assert_eq!(w123(&with("next"), dialect).len(), 1);
        assert_eq!(w123(&with("nosuch"), dialect).len(), 1);
    }
}

/// #3856: an alias, a rename or an import of `oo::define` and `oo::objdefine`
/// reads its script as the command itself does. tclsh 8.6 and 9.0 agree.
#[test]
fn a_definition_through_another_name_of_the_definer_is_read() {
    const C: &str = "oo::class create C\n";
    for setup in [
        "interp alias {} def {} oo::define\n",
        "interp alias {} def {} ::oo::define\n",
        "rename oo::define def\n",
    ] {
        for (script, expected) in [
            ("def C {method f y {return $y}}\n[C new] f 1\n", &[][..]),
            ("def C {self method f {} {return 1}}\nC f\n", &[]),
            ("if 1 {def C {method f {} {}; export f}}\n", &[]),
            ("proc p {} {def C {variable v}}\np\n", &[]),
            ("set r [def C {method f {} {}}]\n", &[]),
            ("foreach k C {def $k {method f {} {}}}\n", &[]),
            ("def C {nosuch y}\n", &[(3, 8, "nosuch")][..]),
            ("def C {method f {} {nosuch}}\n", &[(3, 21, "nosuch")]),
        ] {
            assert_w123(&format!("{setup}{C}{script}"), expected);
        }
    }
    assert_w123(
        &format!("interp alias {{}} od {{}} oo::objdefine\n{C}od C {{method g {{}} {{}}}}\nC g\n"),
        &[],
    );
    assert_w123(
        &format!("namespace import ::oo::*\n{C}define C {{method g {{}} {{}}}}\n"),
        &[],
    );
}

/// tclsh: `unknown method "nope"`, and `can't read "nope"`.
#[test]
fn a_definition_through_an_alias_gives_the_reports_of_the_definer() {
    let codes = |script: &str| {
        let source = format!("interp alias {{}} def {{}} oo::define\noo::class create C\n{script}");
        let whole = Analyser::new().analyse(&source, "tcl9.0");
        let items = Analyser::new().analyse_per_item(&source, "tcl9.0");
        assert_eq!(items, whole, "{source}");
        let mut codes: Vec<String> = (whole.diagnostics.iter())
            .map(|found| found.code.as_str().to_owned())
            .collect();
        codes.sort();
        codes
    };
    assert_eq!(
        codes("def C {self method f args {return $args}}\nC f 1\n"),
        [""; 0]
    );
    assert!(codes("def C {method f {} {}}\n[C new] nope\n").contains(&"W308".to_owned()));
    assert!(codes("def C {method f {} {puts $nope}}\n").contains(&"W210".to_owned()));
}

/// #3866: tclsh 8.6 and 9.0 run each of these.
#[test]
fn a_class_created_under_a_computed_name_is_known() {
    const K: &str = "set k [string toupper c]\n";
    for (create, used) in [
        ("oo::class create $k {method a {} {}}\n", "C"),
        ("oo::class create ::$k {method a {} {}}\n", "C"),
        ("oo::class create $k\nset k d\n", "C"),
        ("set j $k\noo::class create Cls$j {}\n", "ClsC"),
        ("oo::class create [string toupper c] {}\n", "C"),
        (
            "proc mk n {oo::class create $n {}}\nmk [string toupper c]\n",
            "C",
        ),
        ("foreach n [list $k] {oo::class create $n {}}\n", "C"),
        ("foreach {m n} [list A $k] {oo::class create $n {}}\n", "C"),
        ("catch {oo::class create $k {}}\n", "C"),
    ] {
        let source = format!("{K}{create}oo::define {used} {{method m {{}} {{}}}}\n{used} new\n");
        assert_w123(&source, &[]);
    }
    // Nothing but the known value of the name says that `C` exists.
    assert_w123(&format!("{K}oo::class create $k {{}}\nC new\n"), &[]);
    assert_w123(
        &format!("{K}oo::class create $k {{}}\noo::class create D {{superclass C}}\n"),
        &[],
    );
}

/// #3866: tclsh refuses each reported name.
#[test]
fn a_computed_class_name_hides_no_other_unknown_name() {
    const K: &str = "set k [string toupper c]\n";
    const ANY: &str = "set k [gets stdin]\n";
    for (source, expected) in [
        (
            format!("{K}oo::class create $k {{}}\noo::define Nope {{method m {{}} {{}}}}\n"),
            (3, 12, "Nope"),
        ),
        (
            format!("{K}oo::class create $k {{}}\nNope new\n"),
            (3, 1, "Nope"),
        ),
        (
            format!("{K}oo::define C {{method m {{}} {{}}}}\noo::class create $k {{}}\n"),
            (2, 12, "C"),
        ),
        (
            format!("{ANY}oo::class create $k {{}}\nNope new\n"),
            (3, 1, "Nope"),
        ),
        (
            format!("{ANY}oo::class create Cls$k {{}}\noo::define Nope {{method m {{}} {{}}}}\n"),
            (3, 12, "Nope"),
        ),
        (
            format!(
                "{ANY}oo::class create $k {{}}\noo::class create Widget {{}}\noo::define Widgt {{method m {{}} {{}}}}\n"
            ),
            (4, 12, "Widgt"),
        ),
        (
            format!(
                "{K}foreach n [list $k] {{oo::class create $n {{}}}}\noo::define Nope {{method m {{}} {{}}}}\n"
            ),
            (3, 12, "Nope"),
        ),
        (
            format!(
                "{K}catch {{oo::class create $k {{}}}}\noo::define Nope {{method m {{}} {{}}}}\n"
            ),
            (3, 12, "Nope"),
        ),
        (
            format!(
                "{K}proc mk n {{oo::class create $n {{}}}}\nmk $k\noo::define Nope {{method m {{}} {{}}}}\n"
            ),
            (4, 12, "Nope"),
        ),
        (
            format!(
                "{K}oo::class create $k {{}}\nC destroy\noo::define C {{method m {{}} {{}}}}\n"
            ),
            (4, 12, "C"),
        ),
        (
            "foreach k {A B} {oo::class create $k {}}\noo::define C {method m {} {}}\n".to_owned(),
            (2, 12, "C"),
        ),
        (
            "proc mk n {oo::class create $n {}}\nmk A\noo::define C {method m {} {}}\n".to_owned(),
            (3, 12, "C"),
        ),
    ] {
        assert_w123(&source, &[expected]);
    }
}
