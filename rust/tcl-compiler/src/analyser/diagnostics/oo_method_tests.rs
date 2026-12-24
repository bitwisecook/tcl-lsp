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

//! `TclOO` method-dispatch diagnostics: W308 through inheritance and on class
//! objects (#2603), method visibility (#2604) and self-dispatch arity
//! (#2605).
//!
//! Every true positive below fails in tclsh 8.6.18 and 9.0.4 with the error
//! quoted beside it, and every negative runs cleanly on both (or names why
//! the analyser cannot know the method set). Each case runs through the
//! whole-file and the per-item analysis and the two must agree.

use crate::analyser::Analyser;

const DIALECTS: [&str; 2] = ["tcl8.6", "tcl9.0"];

/// `(code, 1-based line, 1-based column, message)` for every diagnostic of
/// one of `codes`, checked identical between the whole-file and per-item
/// paths.
pub(super) fn diags(
    src: &str,
    dialect: &str,
    codes: &[&str],
) -> Vec<(String, usize, usize, String)> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<(String, usize, usize, String)> = result
            .diagnostics
            .iter()
            .filter(|d| codes.contains(&d.code.as_str()))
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

fn w308(src: &str, dialect: &str) -> Vec<(usize, usize, String)> {
    diags(src, dialect, &["W308"])
        .into_iter()
        .map(|(_, line, col, msg)| (line, col, msg))
        .collect()
}

/// Assert W308 fires exactly at `(line1, col1)` on every dialect, with a
/// message containing `needle`.
fn assert_w308_at(src: &str, line: usize, col: usize, needle: &str) {
    for dialect in DIALECTS {
        let got = w308(src, dialect);
        assert!(
            got.len() == 1 && got[0].0 == line && got[0].1 == col && got[0].2.contains(needle),
            "{dialect}: expected one W308 at {line}:{col} containing {needle:?}, got {got:?}\n{src}"
        );
    }
}

fn assert_no_w308(src: &str) {
    for dialect in DIALECTS {
        let got = w308(src, dialect);
        assert!(
            got.is_empty(),
            "{dialect}: expected no W308, got {got:?}\n{src}"
        );
    }
}

// ---- #2603: inherited method sets -----------------------------------------

#[test]
fn w308_2603_superclass_receiver_variable() {
    // tclsh: unknown method "zz": must be a or destroy
    assert_w308_at(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o zz\n",
        4,
        4,
        "Unknown method 'zz' on class '::B'",
    );
}

#[test]
fn w308_2603_superclass_named_instance() {
    assert_w308_at(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A }\n\
         B create o\n\
         o zz\n",
        4,
        3,
        "'zz'",
    );
}

#[test]
fn w308_2603_superclass_inline_constructor() {
    assert_w308_at(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A }\n\
         [B new] zz\n",
        3,
        9,
        "'zz'",
    );
}

#[test]
fn w308_2603_mixin_receiver() {
    // tclsh: unknown method "zz": must be destroy or mm
    assert_w308_at(
        "oo::class create M { method mm {} {} }\n\
         oo::class create C { mixin M }\n\
         set o [C new]\n\
         $o zz\n",
        4,
        4,
        "'zz'",
    );
}

#[test]
fn w308_2603_my_in_a_subclass() {
    // tclsh: unknown method "zz": must be <cloned>, a, destroy, eval, go, ...
    assert_w308_at(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A; method go {} { my zz } }\n\
         [B new] go\n",
        2,
        54,
        "'zz'",
    );
}

#[test]
fn w308_2603_namespaced_superclass() {
    assert_w308_at(
        "namespace eval lib { oo::class create A { method a {} {} } }\n\
         oo::class create B { superclass lib::A }\n\
         set o [B new]\n\
         $o zz\n",
        4,
        4,
        "'zz'",
    );
}

#[test]
fn w308_2603_suggestion_draws_on_the_inherited_methods() {
    assert_w308_at(
        "oo::class create A { method greet {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o gret\n",
        4,
        4,
        "did you mean 'greet'?",
    );
}

#[test]
fn w308_2603_inherited_method_is_found() {
    assert_no_w308(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o a\n\
         $o destroy\n",
    );
}

#[test]
fn w308_2603_external_superclass_abstains() {
    // `Ext` is defined nowhere this document can see.
    assert_no_w308(
        "oo::class create B { superclass Ext }\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_external_grandparent_abstains() {
    assert_no_w308(
        "oo::class create A { superclass Ext; method a {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_external_mixin_on_an_ancestor_abstains() {
    assert_no_w308(
        "oo::class create A { mixin ExtM; method a {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_inherited_unknown_handler_abstains() {
    // tclsh: `$o zz` returns "unk zz".
    assert_no_w308(
        "oo::class create A { method unknown {m args} { return \"unk $m\" } }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_filter_on_an_ancestor_abstains() {
    // tclsh: the filter answers without calling `next`, so `$o zz` returns
    // "filtered" — the call never reaches method resolution's error.
    assert_no_w308(
        "oo::class create A { method a {} {}; method f {args} { return filtered }; filter f }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_filter_on_the_receiver_class_abstains() {
    assert_no_w308(
        "oo::class create A { method a {} {}; method f {args} { return filtered }; filter f }\n\
         set o [A new]\n\
         $o zz\n\
         [A new] zz\n",
    );
}

#[test]
fn w308_2603_objdefine_on_the_instance_abstains() {
    assert_no_w308(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A }\n\
         set o [B new]\n\
         oo::objdefine $o method zz {} { return objdef }\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_objdefine_mixin_on_the_instance_abstains() {
    assert_no_w308(
        "oo::class create M { method zz {} {} }\n\
         oo::class create B {}\n\
         B create o\n\
         oo::objdefine o mixin M\n\
         o zz\n",
    );
}

#[test]
fn w308_2603_dynamic_mixin_abstains() {
    assert_no_w308(
        "oo::class create M { method zz {} {} }\n\
         oo::class create B { method b {} {} }\n\
         set x M\n\
         oo::define B mixin $x\n\
         set o [B new]\n\
         $o zz\n",
    );
}

#[test]
fn w308_2603_forwarded_method_is_found() {
    // tclsh: `$o zz x` returns "x".
    assert_no_w308(
        "oo::class create A { method a {} {} }\n\
         oo::class create B { superclass A; forward zz string cat }\n\
         set o [B new]\n\
         $o zz x\n",
    );
}

#[test]
fn w308_2603_metaclass_instance_keeps_the_class_methods() {
    // A class whose superclass is `oo::class` makes classes: its instances
    // answer `new` and `create`.
    assert_no_w308(
        "oo::class create Meta { superclass oo::class }\n\
         set k [Meta new]\n\
         $k new\n",
    );
}

#[test]
fn w308_2603_new_on_an_instance() {
    // tclsh: unknown method "new": must be destroy
    assert_w308_at(
        "oo::class create C {}\n\
         set o [C new]\n\
         $o new\n",
        3,
        4,
        "'new'",
    );
}

#[test]
fn w308_2603_create_on_an_inline_instance() {
    assert_w308_at(
        "oo::class create C { method m {} {} }\n\
         [C new] create x\n",
        2,
        9,
        "'create'",
    );
}

// ---- #2603: class-object dispatch -----------------------------------------

#[test]
fn w308_2603_class_object_method_typo() {
    // tclsh: unknown method "mak": must be create, destroy, make or new
    assert_w308_at(
        "oo::class create C { self method make {} {} }\n\
         C mak\n",
        2,
        3,
        "did you mean 'make'?",
    );
}

#[test]
fn w308_2603_class_object_builtin_typo() {
    // tclsh: unknown method "frobnicate": must be create, destroy or new
    assert_w308_at(
        "oo::class create C {}\n\
         C frobnicate\n",
        2,
        3,
        "'frobnicate'",
    );
}

#[test]
fn w308_2603_class_object_instance_method_is_not_a_class_method() {
    // tclsh: unknown method "m": must be create, destroy or new
    assert_w308_at(
        "oo::class create C { method m {} {} }\n\
         C m\n",
        2,
        3,
        "'m'",
    );
}

#[test]
fn w308_2603_class_object_known_methods_are_silent() {
    assert_no_w308(
        "oo::class create C { self method make {} {} }\n\
         C make\n\
         C new\n\
         C create x\n\
         C destroy\n",
    );
}

#[test]
fn w308_2603_class_object_objdefine_abstains() {
    assert_no_w308(
        "oo::class create C {}\n\
         oo::objdefine C method od {} {}\n\
         C od\n",
    );
}

#[test]
fn w308_2603_class_object_self_mixin_abstains() {
    assert_no_w308(
        "oo::class create M { method mm {} {} }\n\
         oo::class create C { self mixin M }\n\
         C mm\n",
    );
}

#[test]
fn w308_2603_class_object_self_unknown_abstains() {
    assert_no_w308(
        "oo::class create C { self method unknown {args} {} }\n\
         C anything\n",
    );
}

#[test]
fn w308_2603_class_object_self_filter_abstains() {
    assert_no_w308(
        "oo::class create C { self { method f {args} { return f }; filter f } }\n\
         C anything\n",
    );
}

#[test]
fn w308_2603_user_metaclass_methods_reach_the_class_object() {
    // tclsh: `K extra` runs (Meta's instance method).
    assert_no_w308(
        "oo::class create Meta { superclass oo::class; method extra {} {} }\n\
         Meta create K {}\n\
         K extra\n",
    );
}

#[test]
fn w308_2603_user_metaclass_typo_is_reported() {
    // tclsh: unknown method "extr": must be create, destroy, extra or new
    assert_w308_at(
        "oo::class create Meta { superclass oo::class; method extra {} {} }\n\
         Meta create K {}\n\
         K extr\n",
        3,
        3,
        "did you mean 'extra'?",
    );
}

#[test]
fn w308_2603_class_object_shadowed_by_a_proc_abstains() {
    assert_no_w308(
        "oo::class create C {}\n\
         rename C {}\n\
         proc C {args} {}\n\
         C anything\n",
    );
}

#[test]
fn w308_2603_class_object_before_its_creation_abstains() {
    assert_no_w308(
        "proc C {args} {}\n\
         C anything\n\
         rename C {}\n\
         oo::class create C {}\n",
    );
}

#[test]
fn w308_2603_inherited_self_method_is_not_on_the_subclass_object() {
    // tclsh: unknown method "make": must be create, destroy or new — a
    // plain `self method` is not inherited by a subclass's object.
    assert_w308_at(
        "oo::class create A { self method make {} {} }\n\
         oo::class create B { superclass A }\n\
         B make\n",
        3,
        3,
        "'make'",
    );
}

#[test]
fn w308_2603_an_instance_command_rebound_as_a_class_abstains() {
    // `E` starts as an instance of `Cc`, is destroyed, and is re-created as
    // a class; `E create e1` then calls the class. tclsh 8.6 / 9.0: ok.
    assert_no_w308(
        "oo::class create Cc\n\
         Cc create E\n\
         E destroy\n\
         oo::class create E {}\n\
         E create e1\n",
    );
}

#[test]
fn w308_2603_a_call_before_a_class_is_recreated_abstains() {
    // The document keeps the last definition of `C`; the call on line 3 ran
    // against the first one, where `a` exists. tclsh: the script stops only
    // at line 7, `unknown method "a": must be b or destroy`.
    let src = "oo::class create P {}\n\
               oo::class create C { superclass P; method a {} {} }\n\
               [C new] a\n\
               C destroy\n\
               oo::class create C { superclass P; method b {} {} }\n\
               [C new] b\n\
               [C new] a\n";
    for dialect in DIALECTS {
        let got = w308(src, dialect);
        assert!(
            got.len() == 1 && got[0].0 == 7,
            "{dialect}: only line 7 may fire, got {got:?}"
        );
    }
}

// ---- #2604: method visibility ---------------------------------------------

fn assert_w308_at_on(dialects: &[&str], src: &str, line: usize, col: usize, needle: &str) {
    for dialect in dialects {
        let got = w308(src, dialect);
        assert!(
            got.len() == 1 && got[0].0 == line && got[0].1 == col && got[0].2.contains(needle),
            "{dialect}: expected one W308 at {line}:{col} containing {needle:?}, got {got:?}\n{src}"
        );
    }
}

fn assert_no_w308_on(dialects: &[&str], src: &str) {
    for dialect in dialects {
        let got = w308(src, dialect);
        assert!(
            got.is_empty(),
            "{dialect}: expected no W308, got {got:?}\n{src}"
        );
    }
}

#[test]
fn w308_2604_uppercase_method_from_a_variable() {
    // tclsh: unknown method "Hidden": must be destroy
    assert_w308_at(
        "oo::class create C { method Hidden {} {} }\n\
         set o [C new]\n\
         $o Hidden\n",
        3,
        4,
        "'Hidden' of class '::C' is not exported",
    );
}

#[test]
fn w308_2604_uppercase_method_from_a_named_instance() {
    assert_w308_at(
        "oo::class create C { method Hidden {} {} }\n\
         C create o\n\
         o Hidden\n",
        3,
        3,
        "not exported",
    );
}

#[test]
fn w308_2604_uppercase_method_from_an_inline_instance() {
    assert_w308_at(
        "oo::class create C { method Hidden {} {} }\n\
         [C new] Hidden\n",
        2,
        9,
        "not exported",
    );
}

#[test]
fn w308_2604_explicit_unexport() {
    // tclsh: unknown method "m": must be destroy
    assert_w308_at(
        "oo::class create C { method m {} {}\n\
         unexport m }\n\
         set o [C new]\n\
         $o m\n",
        4,
        4,
        "not exported",
    );
}

#[test]
fn w308_2604_self_command_receiver() {
    // tclsh: unknown method "Start": must be destroy or go
    assert_w308_at(
        "oo::class create C {\n\
         \x20   method Start {} {}\n\
         \x20   method go {} { [self] Start }\n\
         }\n\
         [C new] go\n",
        3,
        27,
        "not exported",
    );
}

#[test]
fn w308_2604_unexported_class_side_method() {
    // tclsh: unknown method "Mk": must be create, destroy or new
    assert_w308_at(
        "oo::class create C { self method Mk {} {} }\n\
         C Mk\n",
        2,
        3,
        "not exported",
    );
}

#[test]
fn w308_2604_private_method_from_outside_90() {
    // tclsh 9.0: unknown method "p": must be destroy
    assert_w308_at_on(
        &["tcl9.0"],
        "oo::class create C { private method p {} {} }\n\
         set o [C new]\n\
         $o p\n",
        3,
        4,
        "'p' is private to class '::C'",
    );
}

#[test]
fn w308_2604_private_method_from_a_subclass_my_90() {
    // tclsh 9.0: unknown method "p": must be <cloned>, destroy, eval, go, ...
    assert_w308_at_on(
        &["tcl9.0"],
        "oo::class create A { private method p {} {} }\n\
         oo::class create B { superclass A; method go {} { my p } }\n\
         [B new] go\n",
        2,
        54,
        "private to class '::A'",
    );
}

#[test]
fn w308_2604_a_mixin_export_does_not_reach_the_spine() {
    // tclsh 8.6.18 / 9.0.4: unknown method "Hidden": must be Hidden or
    // destroy — the mixin's body-less `export` decides only its own branch.
    assert_w308_at(
        "oo::class create C { method Hidden {} {} }\n\
         oo::class create M { export Hidden }\n\
         oo::class create D { superclass C; mixin M }\n\
         [D new] Hidden\n",
        4,
        9,
        "not exported",
    );
}

#[test]
fn w308_2604_export_in_the_class_body_is_reachable() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {}; export Hidden }\n\
         [C new] Hidden\n",
    );
}

#[test]
fn w308_2604_spread_export_is_reachable() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {} }\n\
         oo::define C export Hidden\n\
         [C new] Hidden\n",
    );
}

#[test]
fn w308_2604_objdefine_export_is_reachable() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {} }\n\
         set o [C new]\n\
         oo::objdefine $o export Hidden\n\
         $o Hidden\n",
    );
}

#[test]
fn w308_2604_subclass_export_is_reachable() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {} }\n\
         oo::class create Sub { superclass C; export Hidden }\n\
         [Sub new] Hidden\n",
    );
}

#[test]
fn w308_2604_my_reaches_unexported_methods() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {}; method go {} { my Hidden } }\n\
         oo::class create Sub { superclass C; method go2 {} { my Hidden } }\n\
         [Sub new] go\n\
         [Sub new] go2\n",
    );
}

#[test]
fn w308_2604_my_reaches_a_private_method_in_its_own_class_90() {
    assert_no_w308_on(
        &["tcl9.0"],
        "oo::class create A { private method p {} {}; method go {} { my p } }\n\
         [A new] go\n",
    );
}

#[test]
fn w308_2604_unknown_handler_abstains() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {}; method unknown {args} {} }\n\
         [C new] Hidden\n",
    );
}

#[test]
fn w308_2604_external_ancestor_abstains() {
    assert_no_w308(
        "oo::class create C { superclass Ext; method Hidden {} {} }\n\
         [C new] Hidden\n",
    );
}

#[test]
fn w308_2604_dynamic_method_name_abstains() {
    assert_no_w308(
        "oo::class create C { method Hidden {} {} }\n\
         set m Hidden\n\
         set o [C new]\n\
         $o $m\n",
    );
}

// ---- #2605: arity of `my m …` / `[self] m …` --------------------------------

/// `(code, line, col)` for every E002 / E003 on every dialect, which must
/// all agree.
fn arity(src: &str) -> Vec<(String, usize, usize)> {
    let mut seen: Option<Vec<(String, usize, usize)>> = None;
    for dialect in DIALECTS {
        let got: Vec<(String, usize, usize)> = diags(src, dialect, &["E002", "E003"])
            .into_iter()
            .map(|(code, line, col, _)| (code, line, col))
            .collect();
        if let Some(prev) = &seen {
            assert_eq!(
                prev, &got,
                "{dialect} disagrees with the other dialect\n{src}"
            );
        }
        seen = Some(got);
    }
    seen.unwrap_or_default()
}

fn expect(rows: &[(&str, usize, usize)]) -> Vec<(String, usize, usize)> {
    rows.iter()
        .map(|&(code, line, col)| (code.to_owned(), line, col))
        .collect()
}

#[test]
fn arity_2605_my_and_self_calls_are_checked() {
    // tclsh 8.6.18 / 9.0.4: `wrong # args: should be "my m a"` for line 3,
    // `wrong # args: should be "my m a"` for line 4 and
    // `wrong # args: should be "::oo::Obj12 m a"` for line 5.
    let src = "oo::class create C {\n\
               \x20   method m {a} { return $a }\n\
               \x20   method go1 {} { my m }\n\
               \x20   method go2 {} { my m 1 2 }\n\
               \x20   method go3 {} { [self] m 1 2 }\n\
               }\n\
               set o [C new]\n\
               $o m 1 2\n";
    assert_eq!(
        arity(src),
        expect(&[
            ("E002", 3, 21),
            ("E003", 4, 21),
            ("E003", 5, 21),
            ("E003", 8, 1)
        ])
    );
}

#[test]
fn arity_2605_message_names_the_self_call() {
    let src = "oo::class create C {\n\
               \x20   method m {a} {}\n\
               \x20   method go {} { my m 1 2 }\n\
               }\n";
    let got = diags(src, "tcl9.0", &["E003"]);
    assert!(
        got.len() == 1 && got[0].3.contains("'my m'"),
        "expected one E003 naming 'my m', got {got:?}"
    );
}

#[test]
fn arity_2605_inherited_method_is_checked() {
    // tclsh: wrong # args: should be "my m a"
    let src = "oo::class create A { method m {a} {} }\n\
               oo::class create B { superclass A; method go {} { my m } }\n";
    assert_eq!(arity(src), expect(&[("E002", 2, 51)]));
}

#[test]
fn arity_2605_args_and_defaults_are_respected() {
    let src = "oo::class create C {\n\
               \x20   method v {a args} {}\n\
               \x20   method d {a {b 2}} {}\n\
               \x20   method go {} { my v 1 2 3; my d 1; my d 1 2; [self] v 1 2 3 }\n\
               }\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_expanded_call_abstains() {
    let src = "oo::class create C {\n\
               \x20   method m {a} {}\n\
               \x20   method go {l} { my m {*}$l; [self] m {*}$l }\n\
               }\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_objdefine_override_abstains() {
    // tclsh: ok — the per-object `m` takes two arguments.
    let src = "oo::class create C {\n\
               \x20   method m {a} {}\n\
               \x20   method go {} { my m 1 2 }\n\
               }\n\
               set o [C new]\n\
               oo::objdefine $o method m {a b} {}\n\
               $o go\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_subclass_override_abstains() {
    // tclsh: ok — `my m` on a D instance runs D's two-argument `m`.
    let src = "oo::class create C {\n\
               \x20   method m {a} {}\n\
               \x20   method go {} { my m 1 2 }\n\
               }\n\
               oo::class create D { superclass C; method m {a b} {} }\n\
               [D new] go\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_external_ancestor_abstains() {
    // `::ext::Base` is outside the document; it may add a filter or mixin.
    let src = "oo::class create C {\n\
               \x20   superclass ::ext::Base\n\
               \x20   method m {a} {}\n\
               \x20   method go {} { my m 1 2 }\n\
               }\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_filter_abstains() {
    // tclsh: ok — the filter answers without calling `next`.
    let src = "oo::class create C {\n\
               \x20   method f {args} { return f }\n\
               \x20   filter f\n\
               \x20   method m {a} {}\n\
               \x20   method go {} { my m 1 2 }\n\
               }\n\
               [C new] go\n";
    assert_eq!(arity(src), expect(&[]));
}

#[test]
fn arity_2605_class_side_body_is_not_an_instance_call() {
    // Inside a `self method` body `my` is the class object, whose methods
    // are not the instance methods.
    let src = "oo::class create C {\n\
               \x20   method m {a} {}\n\
               \x20   self method mk {} { my m 1 2 }\n\
               }\n";
    assert_eq!(arity(src), expect(&[]));
}
