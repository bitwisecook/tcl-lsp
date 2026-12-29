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

//! Methods installed on one object with `oo::objdefine` (issues #2597 and
//! #2683): references, code lens, rename and outline. Every program here
//! prints the same before and after its rename on tclsh 8.6.18 and 9.0.4.

use crate::common::helpers::{rename_edits, start_lines, symbol_names};
use crate::common::{Lsp, unique_uri};
use crate::tcloo_class_references::{apply_edits, lens_title_and_sites, resolve_lens_on_line};

const PING: &str = "oo::class create C {}\nC create one\nC create two\noo::objdefine one {\n    method ping {} { return pong }\n    method go {} { return [my ping] }\n}\nputs [one ping]\nputs [one go]\nputs [catch {two ping}]\n";

const FILTERED: &str = "oo::object create solo\noo::objdefine solo { method trace {} {puts TRACE; next}; method hi {} {puts hi}; filter trace }\nsolo hi\noo::objdefine solo deletemethod trace\nsolo hi\n";

/// The one-call forms. `other` has its own `trace`, which must stay.
const SPREAD: &str = "oo::object create solo\noo::object create other\noo::objdefine solo method trace {args} {puts TRACE; next {*}$args}\noo::objdefine solo method hi {} {puts hi}\noo::objdefine solo forward fw my trace\noo::objdefine other method trace {args} {puts OTHER; next {*}$args}\noo::objdefine other method hi {} {puts ohi}\noo::objdefine other filter trace\noo::objdefine solo filter trace\nsolo hi\nother hi\noo::objdefine solo renamemethod trace trace2\noo::objdefine solo filter\noo::objdefine solo deletemethod trace2\n";

fn renamed(source: &str, line: u32, character: u32, new_name: &str) -> Result<String, String> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    let error = lsp.rename_error(&uri, line, character, new_name);
    if !error.is_null() {
        return Err(error["message"].as_str().unwrap_or_default().to_owned());
    }
    let edits = rename_edits(&lsp.rename(&uri, line, character, new_name));
    Ok(apply_edits(source, &edits, &uri))
}

fn reference_lines(source: &str, line: u32, character: u32) -> Vec<i64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    start_lines(&lsp.references(&uri, line, character, true))
        .into_iter()
        .collect()
}

#[test]
fn references_and_lens_name_only_the_objects_own_calls() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, PING);
    let lines: Vec<_> = start_lines(&lsp.references(&uri, 4, 12, true))
        .into_iter()
        .collect();
    assert_eq!(lines, [4, 5, 7]);
    let (title, sites) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 4));
    assert_eq!(title, "2 references");
    assert_eq!(sites.len(), 2);
}

#[test]
fn the_outline_lists_the_object_and_its_methods() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, PING);
    let symbols = lsp.document_symbols(&uri);
    let names = symbol_names(&symbols);
    for want in ["C", "one", "ping", "go"] {
        assert!(names.contains(want), "{want}: {names:?}");
    }
    let one = symbols
        .as_array()
        .and_then(|symbols| symbols.iter().find(|symbol| symbol["name"] == "one"))
        .expect("the object is a top-level entry");
    assert_eq!(one["children"].as_array().map(Vec::len), Some(2), "{one}");
}

#[test]
fn rename_follows_the_object_and_leaves_another_instance_alone() {
    let expected = PING
        .replace("method ping", "method pang")
        .replace("my ping", "my pang")
        .replace("one ping", "one pang");
    for (line, character) in [(4, 12), (5, 31), (7, 10)] {
        assert_eq!(
            renamed(PING, line, character, "pang").as_ref(),
            Ok(&expected),
            "{line}:{character}"
        );
    }
}

#[test]
fn a_variable_receiver_renames_too() {
    let source = "oo::class create C {}\nset o [C new]\noo::objdefine $o method ping {} { return pong }\nputs [$o ping]\n";
    assert_eq!(
        renamed(source, 2, 25, "pang"),
        Ok(source.replace("ping", "pang"))
    );
}

/// Left behind, the filter stops firing and `deletemethod` fails with
/// `method trace does not exist`.
#[test]
fn filter_and_deletemethod_words_belong_to_the_method_2683() {
    assert_eq!(reference_lines(FILTERED, 1, 29), [1, 3]);
    assert_eq!(
        renamed(FILTERED, 1, 29, "tr"),
        Ok(FILTERED.replace("trace", "tr"))
    );
}

#[test]
fn single_call_definition_words_belong_to_the_method_2683() {
    assert_eq!(reference_lines(SPREAD, 2, 27), [2, 4, 8, 11]);
    let expected = SPREAD
        .replace("solo method trace", "solo method tr")
        .replace("my trace", "my tr")
        .replace("solo filter trace", "solo filter tr")
        .replace("renamemethod trace ", "renamemethod tr ");
    assert_eq!(renamed(SPREAD, 2, 27, "tr"), Ok(expected));
}

#[test]
fn rename_refuses_a_name_the_object_already_answers() {
    let source = "oo::class create C { method old {} { return class } }\nC create one\noo::objdefine one {\n    method ping {} { return 1 }\n    method pong {} { return 2 }\n}\nputs [one ping]\n";
    for (new_name, reason) in [
        ("pong", "already has a method"),
        ("old", "class"),
        ("destroy", "every object has"),
        ("Ping", "exports"),
    ] {
        let refusal = renamed(source, 3, 12, new_name).expect_err(new_name);
        assert!(refusal.contains(reason), "{new_name}: {refusal}");
    }
}

/// #2585: `oo::copy C D` gives `D` the methods of `C`. tclsh 8.6.18 / 9.0.4
/// print `ran` twice, and `own` once `D` defines the method itself.
#[test]
fn a_method_is_referenced_through_a_copied_class_2585() {
    let copied = "oo::class create C {\n    method start {} { return ran }\n}\noo::copy C D\nD create x\nputs [x start]\nset y [D new]\nputs [$y start]\n";
    assert_eq!(reference_lines(copied, 1, 12), [1, 5, 7]);
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, copied);
    let (title, _) = lens_title_and_sites(&resolve_lens_on_line(&mut lsp, &uri, 1));
    assert_eq!(title.trim_start_matches("at least "), "2 references");

    let redefined = copied.replace(
        "D create x",
        "oo::define D method start {} { return own }; D create x",
    );
    assert_eq!(reference_lines(&redefined, 1, 12), [1]);
}

/// `oo::copy C D` gives `D` the methods `C` has at that moment. tclsh 8.6.18 /
/// 9.0.4 print `old`, then `new`.
#[test]
fn a_copied_class_keeps_the_methods_its_source_had_2585() {
    let source = "oo::class create C { method start {} { return old } }\noo::copy C D\noo::define C method start {} { return new }\nD create d\nputs [d start]\nC create c\nputs [c start]\n";
    assert_eq!(reference_lines(source, 2, 20), [2, 6]);
}
