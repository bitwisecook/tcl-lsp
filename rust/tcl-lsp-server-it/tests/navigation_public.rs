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

#![recursion_limit = "256"]

use tcl_lsp_server_it::readonly_reports_support as support;

use serde_json::{Value, json};
use support::Session;

const LIB: &str = "file:///lib.tcl";
const APP: &str = "file:///app.tcl";
const OTHER: &str = "file:///other.tcl";

async fn open(documents: &[(&str, &str)]) -> Session {
    let mut session = Session::start().await;
    for (uri, source) in documents {
        session.open(uri, source, "tcl8.6").await;
    }
    session
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response["result"].clone()
}

fn position(uri: &str, (line, character): (u32, u32)) -> Value {
    json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}})
}

async fn definition(session: &mut Session, uri: &str, cursor: (u32, u32)) -> Vec<Value> {
    let result = request(session, "textDocument/definition", position(uri, cursor)).await;
    match result {
        Value::Array(rows) => rows,
        Value::Object(_) => vec![result],
        Value::Null => Vec::new(),
        _ => panic!("invalid definition response: {result}"),
    }
}

async fn references(
    session: &mut Session,
    uri: &str,
    cursor: (u32, u32),
    declarations: bool,
) -> Vec<Value> {
    let mut params = position(uri, cursor);
    params["context"] = json!({"includeDeclaration": declarations});
    request(session, "textDocument/references", params)
        .await
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn assert_location(row: &Value, uri: &str, line: u32, character: u32) {
    assert_eq!(row["uri"], uri, "{row}");
    assert_eq!(
        row["range"]["start"],
        json!({"line": line, "character": character}),
        "{row}"
    );
}

fn locations_in(rows: &[Value], uri: &str) -> Vec<u64> {
    let mut lines: Vec<_> = rows
        .iter()
        .filter(|row| row["uri"] == uri)
        .map(|row| row["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    lines.sort_unstable();
    lines
}

#[tokio::test]
async fn cross_document_definition_resolves_sibling_proc() {
    let mut session = open(&[
        (LIB, "proc shared_helper {} {}\n"),
        (APP, "shared_helper\n"),
    ])
    .await;
    let rows = definition(&mut session, APP, (0, 0)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_location(&rows[0], LIB, 0, 5);
}

#[tokio::test]
async fn command_head_gate_distinguishes_head_from_argument() {
    let mut session = open(&[
        (LIB, "proc greet {} {}; proc argument {} {}"),
        (APP, "greet argument"),
    ])
    .await;
    let rows = definition(&mut session, APP, (0, 2)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_location(&rows[0], LIB, 0, 5);
    assert_eq!(
        definition(&mut session, APP, (0, 7)).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn command_head_gate_uses_whole_original_words_and_exact_utf16_positions() {
    let mut session = open(&[
        (LIB, "proc greet {} {}; proc 😀greet {} {}"),
        (APP, "\"greet\" arg\ngr\\u0065et arg\n😀greet arg\nset value [greet arg]\nset data {greet arg}\n"),
    ]).await;
    for (cursor, declaration_column) in [
        ((0, 0), 5),
        ((0, 3), 5),
        ((0, 6), 5),
        ((1, 4), 5),
        ((2, 0), 23),
        ((2, 2), 23),
    ] {
        let rows = definition(&mut session, APP, cursor).await;
        assert_eq!(rows.len(), 1, "{cursor:?}: {rows:?}");
        assert_location(&rows[0], LIB, 0, declaration_column);
    }
    for cursor in [(0, 9), (2, 1), (2, 99), (3, 18), (4, 12), (99, 0)] {
        assert!(
            definition(&mut session, APP, cursor).await.is_empty(),
            "{cursor:?}"
        );
    }
    session.change(APP, "\"greet\nmore\" arg\n", 2).await;
    assert_eq!(
        definition(&mut session, APP, (0, 99)).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn command_head_gate_withdraws_stale_inputs_and_nonhead_report_rows() {
    let mut session = open(&[(LIB, "proc greet {} {}"), (APP, "greet arg\n")]).await;
    assert_eq!(definition(&mut session, APP, (0, 2)).await.len(), 1);
    session.change(APP, "other greet\n", 2).await;
    assert_eq!(
        definition(&mut session, APP, (0, 2)).await,
        [] as [serde_json::Value; 0]
    );
    assert_eq!(
        definition(&mut session, APP, (0, 7)).await,
        [] as [serde_json::Value; 0]
    );
}

const EXPORTS: &str = "namespace eval ::Lib {\n    proc bar {} {}\n    proc other {} {}\n    namespace export bar\n}\n";

#[tokio::test]
async fn cross_document_definition_resolves_wildcard_imported_proc() {
    let mut session = open(&[(LIB, EXPORTS), (APP, "namespace import ::Lib::*\nbar\n")]).await;
    let rows = definition(&mut session, APP, (1, 0)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_location(&rows[0], LIB, 1, 9);
}

#[tokio::test]
async fn cross_document_wildcard_import_does_not_resolve_unexported_sibling() {
    let mut session = open(&[(LIB, EXPORTS), (APP, "namespace import ::Lib::*\nother\n")]).await;
    assert_eq!(
        definition(&mut session, APP, (1, 0)).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn cross_document_definition_prefers_class_creation_over_define_stub() {
    let mut session = open(&[
        (LIB, "oo::class create C {}\n"),
        (OTHER, "oo::define C {\n    method foo {} {}\n}\n"),
        (APP, "C new\n"),
    ])
    .await;
    let rows = definition(&mut session, APP, (0, 0)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], LIB);
}

#[tokio::test]
async fn cross_document_definition_skipped_when_local_match_exists() {
    let mut session = open(&[(APP, "proc greet {} {}\ngreet\n")]).await;
    let rows = definition(&mut session, APP, (1, 0)).await;
    assert_eq!(rows.len(), 1);
    assert_location(&rows[0], APP, 0, 5);
}

const PATH_LIBRARY: &str = "namespace eval ::mymod { proc helper {} {} }\n";
const PATH_OTHER: &str = "namespace eval ::other { proc helper {} {} }\n";
const PATH_APP: &str =
    "namespace eval ::app {\n    namespace path ::mymod\n    proc run {} { helper }\n}\n";

#[tokio::test]
async fn cross_document_definition_follows_namespace_path_not_collision() {
    let mut session = open(&[(LIB, PATH_LIBRARY), (OTHER, PATH_OTHER), (APP, PATH_APP)]).await;
    let rows = definition(&mut session, APP, (2, 20)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], LIB);
}

#[tokio::test]
async fn original_variable_queries_keep_opaque_slots_across_documents() {
    let source = r"set ::N::v\uD800 1
set ::N::v\uD801 2
info exists ::N::v\uD800";
    let mut session = open(&[(LIB, source), (APP, source)]).await;
    let rows = references(&mut session, LIB, (2, 14), false).await;
    assert_eq!(locations_in(&rows, LIB), [2]);
    assert_eq!(locations_in(&rows, APP), [2]);
    let definitions = definition(&mut session, LIB, (2, 14)).await;
    assert_ne!(definitions, [] as [serde_json::Value; 0]);
    assert!(
        definitions
            .iter()
            .all(|row| row["range"]["start"]["line"] == 0)
    );
}

#[tokio::test]
async fn original_namespace_queries_keep_opaque_slots_across_documents() {
    let source = r"namespace eval n\uD800 {}
namespace eval n\uD801 {}
namespace exists n\uD800";
    let mut session = open(&[(LIB, source), (APP, source)]).await;
    let rows = references(&mut session, LIB, (0, 16), true).await;
    assert_eq!(locations_in(&rows, LIB), [0, 2]);
    assert_eq!(locations_in(&rows, APP), [0, 2]);
    let hover = request(&mut session, "textDocument/hover", position(LIB, (0, 16))).await;
    assert!(hover.to_string().contains("2 documents"), "{hover}");
}

#[tokio::test]
async fn original_workspace_reference_misses_never_reparse_reporting_names() {
    let mut session = open(&[(LIB, "proc real {} {}\nreal"), (APP, "missing")]).await;
    assert_eq!(
        references(&mut session, APP, (0, 2), true).await,
        [] as [serde_json::Value; 0]
    );
    assert_eq!(
        definition(&mut session, APP, (0, 2)).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn cross_document_references_finds_sibling_call_sites() {
    let mut session = open(&[
        (LIB, "proc helper {} {}\nhelper\n"),
        (APP, "helper\nhelper\n"),
    ])
    .await;
    let rows = references(&mut session, LIB, (0, 5), false).await;
    assert_eq!(locations_in(&rows, APP), [0, 1]);
}

#[tokio::test]
async fn workspace_resolved_references_reaches_the_current_documents_own_calls() {
    let mut session = open(&[
        (LIB, "proc helper {} {}\n"),
        (APP, "source lib.tcl\nhelper\nhelper\n"),
        (OTHER, "helper\n"),
    ])
    .await;
    let rows = references(&mut session, APP, (1, 3), true).await;
    assert_eq!(locations_in(&rows, APP), [1, 2]);
    assert_eq!(locations_in(&rows, LIB), [0]);
    assert_eq!(locations_in(&rows, OTHER), [0]);
}

#[tokio::test]
async fn references_handler_reaches_own_calls_in_a_pure_consumer_document() {
    let mut session = open(&[
        (LIB, "proc helper {} {}\n"),
        (APP, "source lib.tcl\nhelper\nhelper\n"),
    ])
    .await;
    let rows = references(&mut session, APP, (1, 3), true).await;
    assert_eq!(locations_in(&rows, APP), [1, 2]);
    assert_eq!(locations_in(&rows, LIB), [0]);
}

#[tokio::test]
async fn cross_document_references_reach_caller_from_shadowed_duplicate_decl() {
    let mut session = open(&[
        (
            LIB,
            "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\n",
        ),
        (APP, "List2array x\n"),
    ])
    .await;
    let rows = references(&mut session, LIB, (0, 6), false).await;
    assert_eq!(locations_in(&rows, APP), [0]);
}

#[tokio::test]
async fn cross_document_references_reach_caller_from_nested_self_redefinition() {
    let mut session = open(&[
        (
            LIB,
            concat!(
                "namespace eval ticklecharts {}\n",
                "proc ticklecharts::activate {bool} {\n",
                " if {$bool} {\n",
                "  proc activate {bool} {puts \"already activated\"}\n",
                "  puts \"activating for the first time\"\n",
                " }\n}\n",
            ),
        ),
        (APP, "ticklecharts::activate 1\nticklecharts::activate 1\n"),
    ])
    .await;
    for cursor in [(1, 20), (3, 7)] {
        let rows = references(&mut session, LIB, cursor, false).await;
        assert_eq!(locations_in(&rows, APP), [0, 1], "{cursor:?}: {rows:?}");
    }
}

#[tokio::test]
async fn cross_document_references_resolve_namespace_path_collision() {
    let mut session = open(&[(LIB, PATH_LIBRARY), (OTHER, PATH_OTHER), (APP, PATH_APP)]).await;
    let rows = references(&mut session, LIB, (0, 32), false).await;
    assert_eq!(locations_in(&rows, APP), [2]);
}

#[tokio::test]
async fn cross_document_references_do_not_cross_link_colliding_namespace() {
    let mut session = open(&[(LIB, PATH_LIBRARY), (OTHER, PATH_OTHER), (APP, PATH_APP)]).await;
    assert_eq!(
        references(&mut session, OTHER, (0, 32), false).await,
        [] as [serde_json::Value; 0]
    );
}

const IMPORT_LIBRARY: &str =
    "namespace eval ::mymod { proc helper {} {}\n namespace export helper }\n";
const IMPORT_APP: &str =
    "namespace eval ::app {\n    namespace import ::mymod::helper\n    proc run {} { helper }\n}\n";

#[tokio::test]
async fn cross_document_references_follow_namespace_import() {
    let mut session = open(&[(LIB, IMPORT_LIBRARY), (APP, IMPORT_APP)]).await;
    let rows = references(&mut session, LIB, (0, 32), false).await;
    assert_eq!(locations_in(&rows, APP), [1, 2]);
}

#[tokio::test]
async fn cross_document_references_from_imported_call_reach_source() {
    let mut session = open(&[(LIB, IMPORT_LIBRARY), (APP, IMPORT_APP)]).await;
    let rows = references(&mut session, APP, (2, 20), true).await;
    assert_eq!(locations_in(&rows, LIB), [0]);
}

#[tokio::test]
async fn references_handler_merges_local_and_cross_document() {
    let mut session = open(&[(LIB, "proc helper {} {}\nhelper\n"), (APP, "helper\n")]).await;
    let rows = references(&mut session, LIB, (0, 5), true).await;
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(locations_in(&rows, LIB), [0, 1]);
    assert_eq!(locations_in(&rows, APP), [0]);
}

#[tokio::test]
async fn references_handler_bigip_conf_finds_path_occurrences() {
    let uri = "file:///bigip.conf";
    let mut session = Session::start().await;
    session
        .open(
            uri,
            "ltm pool /Common/p {\n}\nltm virtual /Common/v {\n    pool /Common/p\n}\n",
            "f5-bigip",
        )
        .await;
    let rows = references(&mut session, uri, (3, 9), true).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(locations_in(&rows, uri), [0, 3]);
}

fn array(value: Value) -> Vec<Value> {
    match value {
        Value::Array(rows) => rows,
        Value::Null => Vec::new(),
        _ => panic!("expected an array: {value}"),
    }
}

async fn implementations(session: &mut Session, uri: &str, cursor: (u32, u32)) -> Vec<Value> {
    array(
        request(
            session,
            "textDocument/implementation",
            position(uri, cursor),
        )
        .await,
    )
}

const OPAQUE_BASE: &str = r"oo::class create B\uD800 {method m\uD800 {} {}}";
const OPAQUE_CHILD: &str = r"oo::class create Child {superclass B\uD800; method m\uD800 {} {}}";

#[tokio::test]
async fn original_declaration_inventory_excludes_foreign_buffers_and_keeps_unknown_tcl_terminal() {
    let mut session = open(&[(LIB, OPAQUE_BASE), (APP, OPAQUE_CHILD)]).await;
    for (uri, language, source) in [
        ("file:///mixed.js", "javascript", OPAQUE_BASE),
        ("file:///mixed.conf", "f5-bigip", "ltm virtual example {}"),
        ("file:///mixed.apl", "apl", "section test {}"),
    ] {
        session.notify("textDocument/didOpen", json!({
            "textDocument": {"uri": uri, "languageId": language, "version": 1, "text": source}
        })).await;
    }
    let cursor = (
        0,
        u32::try_from(OPAQUE_BASE.find(r"m\uD800").unwrap()).unwrap(),
    );
    let rows = implementations(&mut session, LIB, cursor).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(locations_in(&rows, LIB), [0]);
    assert_eq!(locations_in(&rows, APP), [0]);
}

#[tokio::test]
async fn original_implementation_queries_keep_workspace_method_and_class_owners() {
    let mut session = open(&[
        (LIB, OPAQUE_BASE),
        (APP, OPAQUE_CHILD),
        (OTHER, r"oo::class create Other {method m\uD800 {} {}}"),
    ])
    .await;
    let classes = implementations(&mut session, LIB, (0, 18)).await;
    assert_eq!(classes.len(), 1, "{classes:?}");
    assert_eq!(classes[0]["uri"], APP);
    let cursor = (
        0,
        u32::try_from(OPAQUE_BASE.find(r"m\uD800").unwrap()).unwrap(),
    );
    let methods = implementations(&mut session, LIB, cursor).await;
    assert_eq!(methods.len(), 2, "{methods:?}");
    assert_eq!(locations_in(&methods, LIB), [0]);
    assert_eq!(locations_in(&methods, APP), [0]);
}

#[tokio::test]
async fn original_workspace_references_and_lenses_share_owned_byte_declarations() {
    let source = r"proc p\uD800 {} {}; proc p\uD801 {} {}";
    let sibling = "file:///sibling.tcl";
    let mut session = open(&[
        (LIB, source),
        (APP, r"p\uD800"),
        (OTHER, r"p\uD801"),
        (sibling, r"namespace eval N {proc p\uD800 {} {}; p\uD800}"),
    ])
    .await;
    let rows = references(&mut session, APP, (0, 2), false).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(locations_in(&rows, APP), [0]);
    let rows = references(&mut session, APP, (0, 2), true).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(locations_in(&rows, LIB), [0]);
    let rows = definition(&mut session, APP, (0, 2)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], LIB);
    session
        .open("file:///duplicate.tcl", source, "tcl8.6")
        .await;
    assert_eq!(
        references(&mut session, APP, (0, 2), false).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn original_hierarchy_and_lens_wire_data_require_retained_current_declarations() {
    let mut session = open(&[(LIB, r"proc p\uD800 {} {}; proc p\uD801 {} {}")]).await;
    let lenses = array(
        request(
            &mut session,
            "textDocument/codeLens",
            json!({"textDocument": {"uri": LIB}}),
        )
        .await,
    );
    assert_eq!(lenses.len(), 2, "{lenses:?}");
    assert_ne!(lenses[0]["data"], lenses[1]["data"]);
    assert!(
        lenses
            .iter()
            .all(|lens| lens["command"].is_null()
                && lens["data"].get("originalDeclaration").is_some())
    );
    let mut forged = lenses[0].clone();
    forged["data"]["originalDeclaration"] = json!({"schema": 1, "token": u64::MAX});
    assert!(request(&mut session, "codeLens/resolve", forged).await["command"].is_null());
}

#[tokio::test]
async fn original_indexed_variable_and_namespace_queries_withdraw_stale_foreign_owners() {
    let source = r"namespace eval n\uD800 {}
namespace exists n\uD800
namespace eval N {}
set ::N::v\uD800 1
info exists ::N::v\uD800";
    let mut session = open(&[(LIB, source), (APP, source)]).await;
    let namespace = references(&mut session, LIB, (0, 16), true).await;
    assert_eq!(locations_in(&namespace, APP), [0, 1]);
    let variable = references(&mut session, LIB, (4, 14), true).await;
    assert_eq!(locations_in(&variable, APP), [3, 4]);
    session
        .change(APP, &source.replace("D800", "D802"), 2)
        .await;
    assert_eq!(
        locations_in(&references(&mut session, LIB, (0, 16), true).await, APP),
        [] as [u64; 0]
    );
    assert_eq!(
        locations_in(&references(&mut session, LIB, (4, 14), true).await, APP),
        [] as [u64; 0]
    );
}

async fn first_item(session: &mut Session, method: &str, uri: &str, cursor: (u32, u32)) -> Value {
    let rows = array(request(session, method, position(uri, cursor)).await);
    assert_eq!(rows.len(), 1, "{method}: {rows:?}");
    rows[0].clone()
}

async fn incoming(session: &mut Session, item: &Value) -> Vec<Value> {
    array(
        request(
            session,
            "callHierarchy/incomingCalls",
            json!({"item": item}),
        )
        .await,
    )
}

#[tokio::test]
async fn incoming_calls_span_multiple_documents() {
    let mut session = Session::start().await;
    session.open(LIB, "proc helper {} {}\n", "tcl").await;
    session
        .open(APP, "proc caller {} { helper }\n", "tcl")
        .await;
    let item = first_item(
        &mut session,
        "textDocument/prepareCallHierarchy",
        LIB,
        (0, 5),
    )
    .await;
    let rows = incoming(&mut session, &item).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["from"]["uri"], APP);
    assert_eq!(rows[0]["from"]["name"], "caller");
}

#[tokio::test]
async fn outgoing_calls_resolve_sibling_document_callee() {
    let mut session = Session::start().await;
    session.open(LIB, "proc helper {} {}\n", "tcl").await;
    session
        .open(APP, "proc caller {} { puts hi\n helper }\n", "tcl")
        .await;
    let item = first_item(
        &mut session,
        "textDocument/prepareCallHierarchy",
        APP,
        (0, 5),
    )
    .await;
    let rows = array(
        request(
            &mut session,
            "callHierarchy/outgoingCalls",
            json!({"item": item}),
        )
        .await,
    );
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0]["to"]["name"].as_str().unwrap().ends_with("helper"));
    assert_eq!(rows[0]["to"]["uri"], LIB);
    assert_eq!(rows[0]["fromRanges"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn logical_incoming_source_owner_withdrawal_cannot_be_recovered_from_a_title() {
    let mut session = Session::start().await;
    session.open(LIB, "proc selected {} {}", "tcl").await;
    session.open(APP, "proc caller {} {selected}", "tcl").await;
    let item = first_item(
        &mut session,
        "textDocument/prepareCallHierarchy",
        LIB,
        (0, 6),
    )
    .await;
    assert_eq!(incoming(&mut session, &item).await.len(), 1);
    session.change(LIB, "proc changed {} {}", 2).await;
    assert_eq!(
        incoming(&mut session, &item).await,
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn logical_incoming_target_keeps_procedure_member_side_and_colon_name_separate() {
    let provider = "namespace eval C {}
proc ::C::m {} {}
oo::class create C {
    method m {} {}
    method instanceCaller {} {my m}
    self method m {} {}
    method a::b {} {}
    method colonCaller {} {my a::b}
}";
    let mut session = Session::start().await;
    session.open(LIB, provider, "tcl").await;
    session
        .open(APP, "proc procedureCaller {} {::C::m}", "tcl")
        .await;
    let procedure = first_item(
        &mut session,
        "textDocument/prepareCallHierarchy",
        LIB,
        (1, 5),
    )
    .await;
    let rows = incoming(&mut session, &procedure).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["from"]["uri"], APP);
    assert_eq!(rows[0]["from"]["name"], "procedureCaller");
    assert_eq!(rows[0]["fromRanges"].as_array().unwrap().len(), 1);

    let class_method = first_item(
        &mut session,
        "textDocument/prepareCallHierarchy",
        LIB,
        (5, 16),
    )
    .await;
    assert_eq!(class_method["name"], "::C::m");
    assert_eq!(
        class_method["selectionRange"]["start"],
        json!({"line": 5, "character": 16})
    );
    for (cursor, expected) in [
        ((3, 11), "::C::instanceCaller"),
        ((6, 11), "::C::colonCaller"),
    ] {
        let mut item = first_item(
            &mut session,
            "textDocument/prepareCallHierarchy",
            LIB,
            cursor,
        )
        .await;
        assert_ne!(item["data"], class_method["data"]);
        assert_ne!(item["data"], procedure["data"]);
        item["name"] = json!("copied display label");
        item["detail"] = json!("copied detail");
        let rows = incoming(&mut session, &item).await;
        assert_eq!(rows.len(), 1, "{expected}: {rows:?}");
        assert_eq!(rows[0]["from"]["uri"], LIB);
        assert_eq!(rows[0]["from"]["name"], expected);
        assert_eq!(rows[0]["fromRanges"].as_array().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn original_type_hierarchy_wire_preserves_owner_and_rejects_labels_and_stale_source() {
    let parent = r"oo::class create B\uD800 {}";
    let child = r"source lib.tcl
oo::class create Child {superclass B\uD800}";
    let mut session = open(&[(LIB, parent), (APP, child)]).await;
    let mut item = first_item(
        &mut session,
        "textDocument/prepareTypeHierarchy",
        APP,
        (1, 18),
    )
    .await;
    assert!(item["data"].get("originalDeclaration").is_some());
    item["name"] = json!("unrelated display");
    item["range"] =
        json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}});
    let rows = array(
        request(
            &mut session,
            "typeHierarchy/supertypes",
            json!({"item": item}),
        )
        .await,
    );
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], LIB);
    assert!(!rows[0]["data"].is_null());
    let mut foreign = item.clone();
    foreign["uri"] = json!(LIB);
    assert_eq!(
        array(
            request(
                &mut session,
                "typeHierarchy/supertypes",
                json!({"item": foreign})
            )
            .await
        ),
        [] as [serde_json::Value; 0]
    );
    let mut unissued = item.clone();
    unissued["data"] = Value::Null;
    assert_eq!(
        array(
            request(
                &mut session,
                "typeHierarchy/supertypes",
                json!({"item": unissued})
            )
            .await
        ),
        [] as [serde_json::Value; 0]
    );
    session.change(APP, &format!("# changed\n{child}"), 2).await;
    assert_eq!(
        array(
            request(
                &mut session,
                "typeHierarchy/supertypes",
                json!({"item": item})
            )
            .await
        ),
        [] as [serde_json::Value; 0]
    );
}

#[tokio::test]
async fn original_method_queries_keep_opaque_routes_owners_and_a_second_provider() {
    let provider =
        r"oo::class create C\uD800 {self method m\uD800 {} {}; self method m\uD801 {} {}}";
    let consumer = r"C\uD800 m\uD800";
    let mut session = open(&[(LIB, provider), (APP, consumer)]).await;
    let rows = definition(&mut session, APP, (0, 11)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], LIB);
    let rows = references(&mut session, APP, (0, 11), false).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["uri"], APP);
    let hover = request(&mut session, "textDocument/hover", position(APP, (0, 11))).await;
    assert!(
        hover.to_string().contains("Possible source declaration"),
        "{hover}"
    );
    session.open(OTHER, provider, "tcl8.6").await;
    // Either file can be the one that is loaded, as for any other class name.
    let rows = definition(&mut session, APP, (0, 11)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
}

#[tokio::test]
async fn original_method_queries_preserve_lexical_variable_provider_priority() {
    let mut session = open(&[(LIB, "oo::class create C {self method m {} {}}")]).await;
    for (uri, source, cursor, line) in [
        (
            APP,
            "namespace eval N {}\nset ::N::v VALUE\nunknown $::N::v\n",
            (2, 13),
            1,
        ),
        (OTHER, "set method m\nC $method\n", (1, 4), 0),
    ] {
        session.open(uri, source, "tcl8.6").await;
        let rows = definition(&mut session, uri, cursor).await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(locations_in(&rows, uri), [line]);
    }
}

#[tokio::test]
async fn native_pattern_hover_keeps_first_settled_registry_operand() {
    let mut session = open(&[(APP, "regexp {^(\\d+)\\s+(\\w+)$} $line\n")]).await;
    let hover = request(&mut session, "textDocument/hover", position(APP, (0, 10))).await;
    for expected in ["Regex pattern", "Capture group", "Digit"] {
        assert!(hover.to_string().contains(expected), "{expected}: {hover}");
    }
}

#[tokio::test]
async fn native_pattern_hover_preserves_source_shadows_and_retired_snapshots() {
    let mut session = open(&[(APP, "regexp {^foo.*$} $line\n")]).await;
    let hover = request(&mut session, "textDocument/hover", position(APP, (0, 10))).await;
    assert!(hover.to_string().contains("Regex pattern"), "{hover}");
    for (version, source) in [
        "proc regexp {args} {return 0}\nregexp {^foo.*$} $line\n",
        "rename regexp {}\noo::class create regexp {}\nregexp {^foo.*$} $line\n",
        "rename regexp {}\noo::object create regexp\nregexp {^foo.*$} $line\n",
    ]
    .into_iter()
    .enumerate()
    {
        session
            .change(APP, source, i64::try_from(version).unwrap() + 2)
            .await;
        let line = u32::try_from(source.lines().count() - 1).unwrap();
        let hover = request(
            &mut session,
            "textDocument/hover",
            position(APP, (line, 10)),
        )
        .await;
        assert!(
            !hover.to_string().contains("Regex pattern"),
            "{source}: {hover}"
        );
    }
}

async fn symbols(session: &mut Session, query: &str) -> Vec<Value> {
    array(request(session, "workspace/symbol", json!({"query": query})).await)
}

async fn wait_for_symbols(session: &mut Session, query: &str) -> Vec<Value> {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let rows = symbols(session, query).await;
            if !rows.is_empty() {
                return rows;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("workspace indexing did not publish {query}"))
}

fn scratch_folder() -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("tcl-navigation-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    std::fs::canonicalize(path).unwrap()
}

async fn add_workspace(session: &mut Session, root: &std::path::Path) {
    session.notify("workspace/didChangeWorkspaceFolders", json!({
        "event": {"added": [{"uri": format!("file://{}", root.display()), "name": "navigation"}], "removed": []}
    })).await;
}

#[tokio::test]
async fn workspace_symbol_finds_a_symbol_in_an_unopened_indexed_file() {
    let root = scratch_folder();
    let path = root.join("scanned.tcl");
    let uri = format!("file://{}", path.display());
    std::fs::write(path, "proc scanned_only_helper {} {}\n").unwrap();
    let mut session = Session::start().await;
    add_workspace(&mut session, &root).await;
    let rows = wait_for_symbols(&mut session, "scanned_only").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["name"], "scanned_only_helper");
    assert_eq!(rows[0]["kind"], 12);
    assert_location(&rows[0]["location"], &uri, 0, 5);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn opened_workspace_symbols_use_live_text_1854() {
    let root = scratch_folder();
    let path = root.join("symbols.tcl");
    let uri = format!("file://{}", path.display());
    std::fs::write(path, "proc obsolete_disk_symbol {} {}\n").unwrap();
    let mut session = Session::start().await;
    add_workspace(&mut session, &root).await;
    assert_eq!(
        wait_for_symbols(&mut session, "obsolete_disk").await.len(),
        1
    );
    session
        .open(&uri, "proc current_live_symbol {} {}\n", "tcl8.6")
        .await;
    let rows = symbols(&mut session, "current_live").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["name"], "current_live_symbol");
    assert_location(&rows[0]["location"], &uri, 0, 5);
    assert_eq!(
        symbols(&mut session, "obsolete_disk").await,
        [] as [serde_json::Value; 0]
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn new_untitled_workspace_symbols_use_live_text_1854() {
    let uri = "untitled:pending-symbols-1854";
    let mut session = open(&[(uri, "proc brand_new_live_symbol {} {}\n")]).await;
    let rows = symbols(&mut session, "brand_new").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["name"], "brand_new_live_symbol");
    assert_location(&rows[0]["location"], uri, 0, 5);
}

#[tokio::test]
async fn workspace_symbol_caps_its_answer() {
    use std::fmt::Write as _;

    let mut session = Session::start().await;
    let mut source = String::new();
    for n in 0..41 {
        writeln!(source, "proc capped_{n} {{}} {{}}").unwrap();
    }
    for document in 0..25 {
        session
            .open(&format!("file:///w/many-{document}.tcl"), &source, "tcl8.6")
            .await;
    }
    assert_eq!(symbols(&mut session, "capped_").await.len(), 1000);
}

#[tokio::test]
async fn workspace_symbols_use_changed_source_geometry_1854() {
    let mut session = open(&[(APP, "set pad 1\nproc indexed_snapshot_symbol {} {}\n")]).await;
    let rows = symbols(&mut session, "indexed_snapshot_symbol").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_location(&rows[0]["location"], APP, 1, 5);
    session
        .change(APP, "proc indexed_snapshot_symbol {} {}\n", 2)
        .await;
    let rows = symbols(&mut session, "indexed_snapshot_symbol").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_location(&rows[0]["location"], APP, 0, 5);
}
