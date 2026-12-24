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

//! How the time of an editor request grows with the document.
//!
//! Each case times one request on a document and on one four times as long, so
//! work done once per item takes about four times as long and work repeated for
//! every pair takes sixteen.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::common::{Lsp, unique_uri};

const LIMIT: f64 = 9.0;

fn position(text: &str, word: &str) -> (u32, u32) {
    let start = text.find(word).expect("the word is in the document");
    let line = text[..start].matches('\n').count();
    let column = start - text[..start].rfind('\n').map_or(0, |at| at + 1);
    (
        u32::try_from(line).expect("line"),
        u32::try_from(column).expect("column"),
    )
}

/// The faster of two requests, each on a document of its own that `settle`
/// has prepared.
fn time(
    lsp: &mut Lsp,
    text: &str,
    settle: &impl Fn(&mut Lsp, &str),
    request: &impl Fn(&mut Lsp, &str) -> Value,
) -> Duration {
    (0..2)
        .map(|_| {
            let uri = unique_uri("tcl");
            lsp.open_ready_timeout(&uri, text, Duration::from_mins(2));
            settle(lsp, &uri);
            let start = Instant::now();
            let answer = request(lsp, &uri);
            let elapsed = start.elapsed();
            assert!(!answer.is_null(), "no answer for\n{text}");
            lsp.close_document(&uri);
            elapsed
        })
        .min()
        .unwrap_or_default()
}

fn assert_grows_with(
    lsp: &mut Lsp,
    count: usize,
    source: impl Fn(usize) -> String,
    settle: impl Fn(&mut Lsp, &str),
    request: impl Fn(&mut Lsp, &str) -> Value,
) {
    let small = time(lsp, &source(count), &settle, &request);
    let large = time(lsp, &source(count * 4), &settle, &request);
    // A small answer within the noise of a round trip says nothing about growth.
    let growth = large.as_secs_f64() / small.max(Duration::from_millis(50)).as_secs_f64();
    assert!(
        growth < LIMIT,
        "{small:?} for {count}, {large:?} for {}: {growth:.1} times",
        count * 4
    );
}

fn text_of(count: usize, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect()
}

/// #2966: a stored callback's words are read once for each request.
#[test]
fn method_references_grow_with_a_callback_list() {
    let source = |count: usize| {
        let words: Vec<String> = (0..count).map(|index| format!("w{index}")).collect();
        format!(
            "oo::class create C {{\n method tick {{x}} {{return $x}}\n method go {{}} {{after 10 \
             [list {}]\n my tick 1}}\n}}\nset o [C new]\n$o tick 2\n",
            words.join(" ")
        )
    };
    let (line, column) = position(&source(1), "tick");
    assert_grows_with(
        &mut Lsp::tcl9(),
        200,
        source,
        |_, _| {},
        |lsp, uri| lsp.references(uri, line, column, true),
    );
}

/// #2967: the methods a document calls are found once for all its lenses.
#[test]
fn code_lenses_grow_with_the_classes() {
    let mut lsp = Lsp::tcl9();
    lsp.apply_configuration(json!({ "features": { "codeLens": true } }));
    let source = |count: usize| {
        text_of(count, |index| {
            format!(
                "oo::class create C{index} {{\n method m{index} {{a}} {{return $a}}\n \
                     method k {{}} {{my m{index} 1}}\n}}\n"
            )
        })
    };
    // The first request also waits for the document's own analysis.
    let settle = |lsp: &mut Lsp, uri: &str| drop(lsp.code_lens(uri));
    assert_grows_with(&mut lsp, 16, source, settle, |lsp, uri| {
        let lenses = lsp.code_lens(uri);
        assert!(lenses.as_array().is_some_and(|lenses| !lenses.is_empty()));
        lenses
    });
}

/// #2982: completion reads the document's line index, whatever ends its lines.
#[test]
fn completion_grows_with_the_lines() {
    for ending in ["\n", "\r"] {
        let source = |count: usize| {
            let comments: String = text_of(count, |index| format!("# comment line {index}\n"));
            format!("set abc 1\nputs $ab\n{comments}").replace('\n', ending)
        };
        assert_grows_with(
            &mut Lsp::tcl9(),
            2000,
            source,
            |_, _| {},
            |lsp, uri| lsp.completion(uri, 1, 8),
        );
    }
}

/// #2987: a wildcard import's commands are listed once for all its namespaces.
#[test]
fn highlighting_grows_with_the_wildcard_imports() {
    let source = |count: usize| {
        text_of(count, |index| {
            format!("namespace eval n{index} {{namespace import ::tcl::mathop::*\n + 1 2}}\n")
        })
    };
    assert_grows_with(
        &mut Lsp::tcl9(),
        5,
        source,
        |_, _| {},
        |lsp, uri| lsp.semantic_tokens(uri),
    );
}

/// #2968: the checks behind code actions run once for each version of a
/// document, so a second request at another place costs little.
#[test]
fn later_code_actions_reuse_the_document_checks() {
    let mut lsp = Lsp::tcl9();
    let source: String = text_of(20, |index| {
        format!(
            "proc p{index} {{a}} {{ if {{$a == {index}}} {{ return [expr {{$a+1}}] }} else {{ return 0 }} }}\n"
        )
    });
    let uri = unique_uri("tcl");
    lsp.open_ready_timeout(&uri, &source, Duration::from_mins(2));
    let mut request = |line: u32| {
        let at = json!({ "line": line, "character": 40 });
        let start = Instant::now();
        lsp.code_actions(&uri, json!({ "start": at, "end": at }), json!([]));
        start.elapsed()
    };
    let first = request(0);
    let later = (1..4).map(&mut request).min().unwrap_or_default();
    assert!(later * 2 < first, "{first:?}, then {later:?}");
}
