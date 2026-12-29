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

//! Issues #2994, #3007 and #3139 over the wire: references, code lenses,
//! definition, rename and prepare-rename name the same method, whatever the
//! receiver is, and a literal body handed to a rebound keyword is not code.
//!
//! What each call reaches was read from tclsh 9.0.4.

use std::time::Duration;

use serde_json::json;

use crate::common::helpers::{completion_labels, hover_text, rename_edits};
use crate::common::{Lsp, unique_uri};
use crate::tcloo_class_references::{
    apply_edits, lens_title_and_sites, resolve_lens_on_line, sites,
};

type Sites = std::collections::BTreeSet<(String, i64, i64)>;

fn at(uri: &str, points: &[(i64, i64)]) -> Sites {
    points
        .iter()
        .map(|&(l, c)| (uri.to_owned(), l, c))
        .collect()
}

/// The reason the server gives for refusing a rename.
fn refusal(lsp: &mut Lsp, uri: &str, line: u32, character: u32, new_name: &str) -> String {
    let response = lsp.request_response(
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri},
            "position": {"line": line, "character": character},
            "newName": new_name,
        }),
        Duration::from_secs(30),
    );
    response["error"]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("not refused: {response}"))
        .to_owned()
}

#[test]
fn an_inherited_call_can_be_renamed_from_the_call_site_2994() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Base {\n    method greet {} { return b }\n}\n\
               oo::class create Kid {\n    superclass Base\n}\n\
               set v [Kid new]\nputs [$v greet]\nputs [[Kid new] greet]\n";
    lsp.open_ready(&uri, src);
    for (line, character) in [(7, 10), (8, 17)] {
        let prepared = lsp.prepare_rename(&uri, line, character);
        assert_eq!(prepared["placeholder"], "greet", "{line}:{character}");
        let edits = rename_edits(&lsp.rename(&uri, line, character, "hi"));
        assert_eq!(
            apply_edits(src, &edits, &uri),
            src.replace("greet", "hi"),
            "{line}:{character}"
        );
    }
}

#[test]
fn an_inherited_call_in_a_consumer_file_reaches_the_declaration_2994() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(
        &a,
        "oo::class create Base {\n    method greet {} { return b }\n}\n\
         oo::class create Kid {\n    superclass Base\n}\n",
    );
    lsp.open_ready(&b, "set k [Kid new]\nputs [$k greet]\n");
    let mut all = at(&a, &[(1, 11)]);
    all.extend(at(&b, &[(1, 9)]));
    assert_eq!(sites(&lsp.references(&a, 1, 12, true)), all);
    assert_eq!(sites(&lsp.references(&b, 1, 10, true)), all);
    assert_eq!(sites(&lsp.definition(&b, 1, 10)), at(&a, &[(1, 11)]));
    assert_eq!(lsp.prepare_rename(&b, 1, 10)["placeholder"], "greet");
    let edits = rename_edits(&lsp.rename(&b, 1, 10, "hi"));
    assert_eq!(edits.values().map(Vec::len).sum::<usize>(), 2, "{edits:?}");
}

#[test]
fn a_nearer_class_in_another_file_takes_the_call_2994() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    let src = "oo::class create Kid {\n    self method make {} { return k }\n}\n\
               puts [Kid make]\nnamespace eval other {\n    puts [Kid make]\n}\n";
    lsp.open_ready(
        &b,
        "namespace eval other {\n    oo::class create Kid {\n        \
         self method make {} { return o }\n    }\n}\n",
    );
    lsp.open_ready(&a, src);
    assert_eq!(
        sites(&lsp.references(&a, 1, 17, true)),
        at(&a, &[(1, 16), (3, 10)])
    );
    assert_eq!(sites(&lsp.definition(&a, 5, 15)), at(&b, &[(2, 20)]));
    let edits = rename_edits(&lsp.rename(&a, 1, 17, "build"));
    assert_eq!(
        apply_edits(src, &edits, &a),
        src.replacen("make", "build", 2)
    );
}

#[test]
fn a_method_declared_once_for_several_classes_is_one_method_2994() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "foreach c {c1 c2 c3} {\n    oo::class create $c {\n        \
               method m {} { return hit }\n    }\n}\n\
               set a [c1 new]\nputs [$a m]\nputs [[c2 new] m]\nputs [[c3 new] m]\n";
    lsp.open_ready(&uri, src);
    let calls = at(&uri, &[(6, 9), (7, 15), (8, 15)]);
    assert_eq!(sites(&lsp.references(&uri, 2, 15, false)), calls);
    assert_eq!(sites(&lsp.references(&uri, 6, 9, false)), calls);
    let (title, lens) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 2));
    assert_eq!(title, "3 references");
    assert_eq!(lens, calls);
    let edits = rename_edits(&lsp.rename(&uri, 6, 9, "zz"));
    assert_eq!(
        apply_edits(src, &edits, &uri),
        src.replace("method m ", "method zz ")
            .replace(" m]", " zz]")
    );
}

#[test]
fn renaming_a_command_named_by_a_loop_rewrites_the_loop_word_2994() {
    let mut lsp = Lsp::tcl();
    let procs = unique_uri("tcl");
    let src = "foreach n {p1 p2} {\n    proc $n {} { return hit }\n}\nputs [p1]\nputs [p2]\n";
    lsp.open_ready(&procs, src);
    let edits = rename_edits(&lsp.rename(&procs, 3, 6, "zz"));
    assert_eq!(apply_edits(src, &edits, &procs), src.replace("p1", "zz"));

    let classes = unique_uri("tcl");
    let src = "oo::class create class1 {}\noo::class create class2 {}\n\
               foreach class {\n    class1\n    class2\n} {\n    oo::define $class {\n        \
               method myMethod {args} { return hit }\n    }\n}\n\
               puts [[class1 new] myMethod]\n";
    lsp.open_ready(&classes, src);
    let edits = rename_edits(&lsp.rename(&classes, 0, 18, "zz"));
    assert_eq!(
        apply_edits(src, &edits, &classes),
        src.replace("class1", "zz")
    );
}

#[test]
fn a_rename_is_refused_when_the_loop_word_is_only_part_of_the_name_2994() {
    let mut lsp = Lsp::tcl();
    for (src, line, character, why) in [
        (
            "namespace eval a {}\nnamespace eval b {}\n\
             foreach n {a b} {proc ${n}::work {} {return hit}}\nputs [a::work]\n",
            3,
            9,
            "and other text",
        ),
        (
            "foreach n {x y} {proc a-$n {} {return hit}}\nputs [a-x]\n",
            1,
            7,
            "and other text",
        ),
        (
            "foreach n {x y} {\n    proc $n {} {return hit}\n    \
             namespace eval $n {proc in {} {return in}}\n}\nputs [x][x::in]\n",
            4,
            6,
            "also builds another name",
        ),
    ] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, src);
        let reason = refusal(&mut lsp, &uri, line, character, "job");
        assert!(reason.contains(why), "{src}{reason}");
    }

    let uri = unique_uri("tcl");
    let src = "namespace eval app {}\nforeach n {x y} {proc ::app::$n {} {return hit}}\n\
               puts [app::x]\n";
    lsp.open_ready(&uri, src);
    let edits = rename_edits(&lsp.rename(&uri, 2, 11, "job"));
    assert_eq!(apply_edits(src, &edits, &uri), src.replace('x', "job"));
}

#[test]
fn a_rename_that_would_replace_a_class_object_method_is_refused_2994() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "oo::class create C {\n    self method make {} { return self }\n}\n\
         oo::objdefine C method build {} { return obj }\nputs [C make]\nputs [C build]\n",
    );
    for (line, character, new_name) in [
        (3, 23, "make"),
        (5, 8, "make"),
        (1, 16, "build"),
        (4, 8, "build"),
    ] {
        let reason = refusal(&mut lsp, &uri, line, character, new_name);
        assert!(reason.contains("already a method"), "{reason}");
    }
    let edits = rename_edits(&lsp.rename(&uri, 3, 23, "other"));
    assert_eq!(edits[&uri].len(), 2);
}

#[test]
fn a_constructor_word_the_class_answers_itself_makes_no_instance_3007() {
    let actual = "oo::class create Actual { method greet {} { return a } }\n";
    let calls = "puts [[Kid new] greet]\nset k [Kid new]\nputs [$k greet]\n";
    for (kid, line) in [
        (
            "oo::class create Kid {\n    self method new {} { return [Actual new] }\n    \
             method greet {} { return k }\n}\n",
            3,
        ),
        (
            "oo::class create Kid {\n    method greet {} { return k }\n}\n\
             oo::objdefine Kid method new {} { return [Actual new] }\n",
            2,
        ),
        (
            "oo::class create M { method new {} { return [Actual new] } }\n\
             oo::class create Kid {\n    self mixin M\n    method greet {} { return k }\n}\n",
            4,
        ),
        (
            "oo::class create Meta {\n    superclass oo::class\n    \
             method new {} { return [Actual new] }\n}\n\
             Meta create Kid {\n    method greet {} { return k }\n}\n",
            6,
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &format!("{actual}{kid}{calls}"));
        assert_eq!(
            sites(&lsp.references(&uri, line, 11, true)),
            at(&uri, &[(i64::from(line), 11)]),
            "{kid}"
        );
    }
}

#[test]
fn a_literal_handed_to_a_rebound_keyword_is_not_code_3007() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc note {} { return 1 }\n\
         namespace eval a {\n    proc run {} {\n        if {[note]} {puts one}\n        \
         proc if {condition body} {return ignored}\n        if {[note]} {puts two}\n        \
         ::if {[note]} {puts three}\n        rename if {}\n        if {[note]} {puts four}\n    }\n    \
         proc other {} { if {[note]} {puts five} }\n}\n",
    );
    assert_eq!(
        sites(&lsp.references(&uri, 0, 6, false)),
        at(&uri, &[(3, 13), (6, 15), (8, 13), (10, 25)])
    );
    assert_eq!(sites(&lsp.definition(&uri, 5, 14)), Sites::new());
    assert_eq!(hover_text(&lsp.hover(&uri, 5, 14)), "");
    assert_eq!(sites(&lsp.definition(&uri, 3, 14)), at(&uri, &[(0, 5)]));
}

#[test]
fn registry_class_methods_complete_and_hover_on_a_subclass_3139() {
    let mut lsp = Lsp::with_config(json!({"dialect": "tcl9.0"}));
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "package require tcl::chan::events\n\
         oo::class create H {superclass ::tcl::chan::events}\n\
         set h [H new]\n$h watch ch read\n$h \n",
    );
    let labels = completion_labels(&lsp.completion(&uri, 4, 3));
    for method in ["watch", "initialize", "finalize"] {
        assert!(labels.iter().any(|l| l == method), "{method}: {labels:?}");
    }
    let hover = hover_text(&lsp.hover(&uri, 3, 5));
    assert!(hover.contains("watch thechannel"), "{hover}");
}

#[test]
fn definition_of_a_registry_class_method_reaches_its_source_3139() {
    let mut lsp = Lsp::tcl();
    let (library, user) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(
        &library,
        "package provide tcl::chan::events 1.1\n\
         oo::class create ::tcl::chan::events {\n    method watch {c mode} {}\n}\n",
    );
    lsp.open_ready(
        &user,
        "package require tcl::chan::events\nset e [tcl::chan::events new]\n$e watch ch read\n",
    );
    assert_eq!(
        sites(&lsp.definition(&user, 2, 4)),
        at(&library, &[(2, 11)])
    );
}

#[test]
fn only_the_word_naming_a_definition_ties_a_loop_to_a_command_2994() {
    // `$m` names a method and `$arg` a parameter list, not the procedure.
    let mut lsp = Lsp::tcl();
    for (src, line, renamed) in [
        (
            "oo::class create Svc {}\nforeach m {start stop} {oo::define Svc method $m {} {}}\n\
             proc start {} {}\nstart\n",
            2,
            "oo::class create Svc {}\nforeach m {start stop} {oo::define Svc method $m {} {}}\n\
             proc begin {} {}\nbegin\n",
        ),
        (
            "proc start {} {}\nforeach arg {start play} {proc h_$arg $arg {}}\nstart\n",
            0,
            "proc begin {} {}\nforeach arg {start play} {proc h_$arg $arg {}}\nbegin\n",
        ),
    ] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, src);
        let edits = rename_edits(&lsp.rename(&uri, line, 6, "begin"));
        assert_eq!(apply_edits(src, &edits, &uri), renamed);
    }
}

#[test]
fn a_loop_named_command_says_why_a_consumer_cannot_rename_it_2994() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(&a, "foreach n {p1 p2} {proc $n {} {return x}}\n");
    lsp.open_ready(&b, "puts [p1]\n");
    let reason = refusal(&mut lsp, &b, 0, 6, "q1");
    assert!(reason.contains("computed name"), "{reason}");
}
