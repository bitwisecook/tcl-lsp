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

//! `configure` options on a Tcl 9 `oo::configurable` class (#2608).
//!
//! Every true positive fails in tclsh 9.0.4 and 9.1 with the error quoted
//! beside it; every negative runs cleanly there. `oo::configurable` does not
//! exist in 8.6, where nothing here is reported beyond the definer's W002.

use crate::analyser::Analyser;

const TCL9: [&str; 2] = ["tcl9.0", "tcl9.1"];

/// `(code, 1-based line, 1-based column, message)` for W127/W145/W308,
/// checked identical between the whole-file and per-item paths.
fn diags(src: &str, dialect: &str) -> Vec<(String, usize, usize, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(String, usize, usize, String)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W127" | "W145" | "W308"))
            .map(|d| {
                let off = d.span.start() as usize;
                let before = &src[..off];
                let line = before.matches('\n').count() + 1;
                let col = off - before.rfind('\n').map_or(0, |i| i + 1) + 1;
                (d.code.as_str().to_owned(), line, col, d.message.clone())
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

fn assert_on(dialects: &[&str], src: &str, expected: &[(&str, usize, usize, &str)]) {
    for dialect in dialects {
        let got = diags(src, dialect);
        let ok = got.len() == expected.len()
            && got
                .iter()
                .zip(expected)
                .all(|(g, e)| g.0 == e.0 && g.1 == e.1 && g.2 == e.2 && g.3.contains(e.3));
        assert!(ok, "{dialect}: expected {expected:?}, got {got:?}\n{src}");
    }
}

#[test]
fn undeclared_property_is_reported() {
    // tclsh: bad property "-nope": must be -size
    let src = "oo::configurable create P {\n\
               \x20   property size\n\
               }\n\
               set p [P new]\n\
               $p configure -size 3\n\
               $p configure -nope 1\n";
    assert_on(
        &TCL9,
        src,
        &[(
            "W127",
            6,
            14,
            "Unknown property '-nope' for class '::P'; must be -size",
        )],
    );
}

#[test]
fn no_property_check_where_configurable_does_not_exist() {
    let src = "oo::configurable create P { property size }\n\
               set p [P new]\n\
               $p configure -nope 1\n";
    assert_on(&["tcl8.6"], src, &[]);
}

#[test]
fn prefixes_resolve_like_the_interpreter() {
    // tclsh: `-siz` is `-size`; ambiguous property "-si": must be -sit or -size
    let src = "oo::configurable create P { property size; property sit }\n\
               set p [P new]\n\
               $p configure -siz 3\n\
               $p configure -si 1\n\
               $p configure\n";
    assert_on(&TCL9, src, &[("W145", 4, 14, "must be -sit or -size")]);
}

#[test]
fn read_only_and_write_only_properties() {
    // tclsh: property "-a" is read only; property "-b" is write only;
    // bad property "-zz": must be -b or -c (the writable ones, in a write)
    let src = "oo::configurable create R {\n\
               \x20   property a -kind readable\n\
               \x20   property b -kind writable\n\
               \x20   property c\n\
               }\n\
               set r [R new]\n\
               $r configure -a 1\n\
               $r configure -b\n\
               $r configure -c 1 -zz 2\n\
               $r configure -b 1 -c 2\n\
               $r configure -a\n";
    assert_on(
        &TCL9,
        src,
        &[
            ("W127", 7, 14, "'-a' of class '::R' is read only"),
            ("W127", 8, 14, "'-b' of class '::R' is write only"),
            ("W127", 9, 19, "must be -b or -c"),
        ],
    );
}

#[test]
fn options_apply_to_the_name_before_them() {
    // tclsh: `property x y -kind writable` leaves x readwrite, so reading it
    // is fine and reading y is not: property "-y" is write only.
    let src = "oo::configurable create R { property x y -kind writable }\n\
               set r [R new]\n\
               $r configure -x\n\
               $r configure -y\n";
    assert_on(
        &TCL9,
        src,
        &[("W127", 4, 14, "'-y' of class '::R' is write only")],
    );
}

#[test]
fn inherited_mixed_in_and_later_defined_properties_count() {
    // tclsh: bad property "-nope": must be -size or -t; bad property "-zz":
    // must be -mm
    let src = "oo::configurable create P { property size }\n\
               oo::configurable create S { superclass P; property t }\n\
               set s [S new]\n\
               $s configure -size 1 -t 2\n\
               $s configure -nope 2\n\
               oo::configurable create MC { property mm }\n\
               oo::class create T { mixin MC }\n\
               set t [T new]\n\
               $t configure -mm 1\n\
               $t configure -zz 1\n\
               oo::configurable create U {}\n\
               oo::define U property late\n\
               set u [U new]\n\
               $u configure -late 1\n";
    assert_on(
        &TCL9,
        src,
        &[
            ("W127", 5, 14, "must be -size or -t"),
            ("W127", 10, 14, "must be -mm"),
        ],
    );
}

#[test]
fn guards_abstain() {
    // An objdefined receiver may carry its own properties; a `configure` that
    // can run before the generated one, an external ancestor, a substituted
    // option word and the accessor's own wrong-# -args shape are not judged.
    // `cget` is no TclOO built-in and stays W308 (tclsh: unknown method
    // "cget"). tclsh 9.0.5 / 9.1.0: `[M new] configure -zz 1` on each of
    // `Mixed`, `Replaced` and `Cleared` returns the written `configure`'s
    // result — `mixin M` supplies one ahead of the support mixin, `mixin N`
    // replaces the support mixin and `mixin -clear` removes it.
    let src = "oo::configurable create U { property a }\n\
               set u [U new]\n\
               oo::objdefine $u property own\n\
               $u configure -own 1\n\
               oo::class create M { method configure args { return m } }\n\
               oo::class create N { method other {} {} }\n\
               oo::configurable create Mixed { property a; mixin M }\n\
               set w [Mixed new]\n\
               $w configure -zz 1\n\
               oo::configurable create X { superclass ::ext::Base; property a }\n\
               set x [X new]\n\
               $x configure -zz 1\n\
               set v [U new]\n\
               set opt -a\n\
               $v configure $opt 1\n\
               $v configure -a 1 -zz\n\
               $v cget -a\n\
               oo::configurable create Replaced { property a; mixin N; method configure args { return r } }\n\
               set r [Replaced new]\n\
               $r configure -zz 1\n\
               oo::configurable create Cleared { property a; method configure args { return c } }\n\
               oo::define Cleared { mixin -clear }\n\
               set c [Cleared new]\n\
               $c configure -zz 1\n";
    assert_on(&TCL9, src, &[("W308", 17, 4, "cget")]);
}

#[test]
fn a_written_configure_behind_the_support_mixin_is_still_judged() {
    // `oo::configurable` supplies `configure` through the support mixin it
    // installs on each class it creates, and class mixins precede every
    // class's own methods, so a `configure` written on the class, a
    // configurable subclass or a plain subclass never runs. tclsh 9.0.5 /
    // 9.1.0: each call below fails with bad property "-zz": must be -a.
    let src = "oo::configurable create W { property a; method configure args { return c } }\n\
               set w [W new]\n\
               $w configure -zz 1\n\
               oo::configurable create S { superclass W; method configure args { return s } }\n\
               set s [S new]\n\
               $s configure -zz 1\n\
               oo::class create P { superclass W; method configure args { return p } }\n\
               set p [P new]\n\
               $p configure -zz 1\n";
    assert_on(
        &TCL9,
        src,
        &[
            ("W127", 3, 14, "must be -a"),
            ("W127", 6, 14, "must be -a"),
            ("W127", 9, 14, "must be -a"),
        ],
    );
}

#[test]
fn only_a_mixin_that_can_run_first_silences_the_property_check_2993() {
    // tclsh 9.0.5 / 9.1.0: `App`, `AppF` and `Rem` fail with bad property
    // "-zz": must be -p, because the support mixin still comes first. `Pre`
    // answers `f` and `Set` answers `own`.
    let src = "oo::class create M { method other {} {} }\n\
               oo::class create F { method configure args { return f } }\n\
               oo::configurable create App { property p; mixin -append M; method configure args { return own } }\n\
               oo::configurable create AppF { property p; mixin -append F }\n\
               oo::configurable create Pre { property p; mixin -prepend F }\n\
               oo::configurable create Rem { property p; mixin -append M; mixin -remove M; method configure args { return own } }\n\
               oo::configurable create Set { property p; mixin -set M; method configure args { return own } }\n\
               set o0 [App new]\n\
               $o0 configure -zz 1\n\
               set o1 [AppF new]\n\
               $o1 configure -zz 1\n\
               set o2 [Pre new]\n\
               $o2 configure -zz 1\n\
               set o3 [Rem new]\n\
               $o3 configure -zz 1\n\
               set o4 [Set new]\n\
               $o4 configure -zz 1\n";
    assert_on(
        &TCL9,
        src,
        &[
            ("W127", 9, 15, "must be -p"),
            ("W127", 11, 15, "must be -p"),
            ("W127", 15, 15, "must be -p"),
        ],
    );
}

#[test]
fn a_mixin_met_before_the_inherited_support_mixin_silences_the_property_check_2993() {
    // tclsh 9.0.5 / 9.1.0: both calls return `mix`, because the support mixin
    // `K` shares with its superclass runs at its last place, after `M`.
    let src = "oo::class create M {method configure args {return mix}}\n\
               oo::configurable create C {property p}\n\
               oo::class create J {superclass C; mixin M}\n\
               oo::configurable create K {superclass J; property q}\n\
               set k [K new]\n\
               $k configure -zz 1\n\
               oo::configurable create L {superclass C; property q; mixin -append M}\n\
               set l [L new]\n\
               $l configure -zz 1\n";
    assert_on(&TCL9, src, &[]);
}
