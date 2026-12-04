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
use std::fmt::Write as _;
use support::Session;

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn add_folder(session: &mut Session, uri: &str) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": uri, "name": "documents-public"}], "removed": []}}),
        )
        .await;
}

async fn workspace_symbols(session: &mut Session, query: &str) -> Vec<Value> {
    request(session, "workspace/symbol", json!({"query": query}))
        .await
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn contains_symbol(rows: &[Value], name: &str) -> bool {
    rows.iter().any(|row| row["name"] == name)
}

#[tokio::test]
async fn open_document_analysis_normalises_lone_cr_without_changing_lsp_source() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/old-mac.tcl";
    let source = "# note\rproc first {} {}\rproc second {} {}\r";
    session.open(uri, source, "tcl8.6").await;
    let symbols = workspace_symbols(&mut session, "first").await;
    assert!(contains_symbol(&symbols, "first"), "{symbols:?}");
    let local = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        local
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "second")
    );
    session.stop().await;
}

#[tokio::test]
async fn open_document_provider_results_remain_coherent_after_an_edit() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/revision.tcl";
    session.open(uri, "proc before {} {}\n", "tcl8.6").await;
    let initial = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        initial
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "before")
    );
    session
        .change(uri, "# inserted\nproc after {} {}\n", 2)
        .await;
    let current = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        current
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "after")
    );
    assert!(
        !current
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "before")
    );
    session.stop().await;
}

#[tokio::test]
async fn repeated_workspace_symbol_reads_keep_large_document_results_complete() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/large.tcl";
    let source = (0..200).fold(String::new(), |mut source, index| {
        writeln!(source, "proc item{index} {{}} {{ return {index} }}").unwrap();
        source
    });
    session.open(uri, &source, "tcl8.6").await;
    for name in ["item0", "item99", "item199"] {
        let rows = workspace_symbols(&mut session, name).await;
        assert!(contains_symbol(&rows, name), "{name}: {rows:?}");
    }
    session.stop().await;
}

#[tokio::test]
async fn semantic_tokens_are_available_for_a_newly_open_document() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/tokens.tcl";
    session
        .open(uri, "proc ready {} { return 1 }\n", "tcl8.6")
        .await;
    let tokens = request(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(tokens["data"].as_array().is_some(), "{tokens}");
    session.stop().await;
}

#[tokio::test]
async fn diagnostic_and_local_provider_requests_answer_for_open_documents() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/providers.tcl";
    session.open(uri, "proc local {} {}\n", "tcl8.6").await;
    let report = request(
        &mut session,
        "textDocument/diagnostic",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(report["items"].as_array().is_some(), "{report}");
    let symbols = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        symbols
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "local")
    );
    session.stop().await;
}

#[tokio::test]
async fn navigation_resolves_live_source_after_did_open() {
    let uri = "file:///documents-public/navigation-before-index.tcl";
    let declaration = json!({"uri": uri, "range": {
        "start": {"line": 0, "character": 5}, "end": {"line": 0, "character": 10}
    }});
    let usage = json!({"uri": uri, "range": {
        "start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 5}
    }});
    for (method, expected) in [
        ("textDocument/definition", vec![declaration.clone()]),
        ("textDocument/references", vec![declaration, usage]),
    ] {
        let mut session = Session::start().await;
        session
            .notify(
                "textDocument/didOpen",
                json!({"textDocument": {
                    "uri": uri, "languageId": "tcl8.6", "version": 1,
                    "text": "proc ready {} {}\nready\n"
                }}),
            )
            .await;
        let mut params = json!({
            "textDocument": {"uri": uri}, "position": {"line": 1, "character": 2}
        });
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration": true});
        }
        let result = request(&mut session, method, params).await;
        let mut locations = result.as_array().cloned().expect("navigation locations");
        locations.sort_by_key(|location| location["range"]["start"]["line"].as_u64());
        assert_eq!(locations, expected, "{method}");
        session.stop().await;
    }
}

#[tokio::test]
async fn close_and_following_edit_leave_workspace_surface_current() {
    let mut session = Session::start().await;
    let uri = "file:///documents-public/close-edit.tcl";
    session.open(uri, "proc old {} {}\n", "tcl8.6").await;
    session.change(uri, "proc current {} {}\n", 2).await;
    let current = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        current
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "current")
    );
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    let rows = workspace_symbols(&mut session, "current").await;
    assert!(
        !rows.iter().any(|row| row["location"]["uri"] == uri),
        "{rows:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn did_rename_retires_old_source_owner_and_keeps_moved_symbol() {
    let mut session = Session::start().await;
    add_folder(&mut session, "file:///documents-public/rehome/").await;
    let owner = "file:///documents-public/rehome/b.tcl";
    let moved = "file:///documents-public/rehome/c.tcl";
    session.open(owner, "proc helper {} {}\n", "tcl8.6").await;
    let before = workspace_symbols(&mut session, "helper").await;
    assert!(
        before.iter().any(|row| row["location"]["uri"] == owner),
        "{before:?}"
    );
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": owner}}),
        )
        .await;
    session.open(moved, "proc helper {} {}\n", "tcl8.6").await;
    session
        .notify(
            "workspace/didRenameFiles",
            json!({"files": [{"oldUri": owner, "newUri": moved}]}),
        )
        .await;
    let rows = workspace_symbols(&mut session, "helper").await;
    assert!(
        rows.iter().any(|row| row["location"]["uri"] == moved),
        "{rows:?}"
    );
    assert!(
        !rows.iter().any(|row| row["location"]["uri"] == owner),
        "{rows:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn renaming_a_source_pair_drops_old_paths_from_public_symbols() {
    let mut session = Session::start().await;
    add_folder(&mut session, "file:///documents-public/pair/").await;
    let old_a = "file:///documents-public/pair/a.tcl";
    let old_b = "file:///documents-public/pair/b.tcl";
    let new_a = "file:///documents-public/pair-moved/a.tcl";
    let new_b = "file:///documents-public/pair-moved/b.tcl";
    session.open(old_b, "proc helper {} {}\n", "tcl8.6").await;
    session
        .open(old_a, "namespace eval ::ns { source b.tcl }\n", "tcl8.6")
        .await;
    let before = workspace_symbols(&mut session, "helper").await;
    assert!(
        before.iter().any(|row| row["location"]["uri"] == old_b),
        "{before:?}"
    );
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": old_a}}),
        )
        .await;
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": old_b}}),
        )
        .await;
    session.open(new_b, "proc helper {} {}\n", "tcl8.6").await;
    session
        .open(new_a, "namespace eval ::ns { source b.tcl }\n", "tcl8.6")
        .await;
    session
        .notify(
            "workspace/didRenameFiles",
            json!({"files": [
                {"oldUri": old_a, "newUri": new_a},
                {"oldUri": old_b, "newUri": new_b}
            ]}),
        )
        .await;
    let rows = workspace_symbols(&mut session, "helper").await;
    assert!(
        !rows
            .iter()
            .any(|row| row["location"]["uri"] == old_a || row["location"]["uri"] == old_b),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row["location"]["uri"] == new_b),
        "{rows:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn unrelated_file_rename_preserves_other_workspace_source_symbols() {
    let mut session = Session::start().await;
    add_folder(&mut session, "file:///documents-public/unrelated/").await;
    let provider = "file:///documents-public/unrelated/b.tcl";
    let caller = "file:///documents-public/unrelated/a.tcl";
    let unrelated = "file:///documents-public/unrelated/tool.tcl";
    session
        .open(provider, "proc helper {} {}\n", "tcl8.6")
        .await;
    session
        .open(caller, "namespace eval ::ns { source b.tcl }\n", "tcl8.6")
        .await;
    session
        .open(unrelated, "proc standalone {} {}\n", "tcl8.6")
        .await;
    let before = workspace_symbols(&mut session, "helper").await;
    assert!(
        before.iter().any(|row| row["location"]["uri"] == provider),
        "{before:?}"
    );
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": unrelated}}),
        )
        .await;
    session
        .notify(
            "workspace/didRenameFiles",
            json!({"files": [{"oldUri": unrelated, "newUri": "file:///documents-public/unrelated/tool2.tcl"}]}),
        )
        .await;
    let after = workspace_symbols(&mut session, "helper").await;
    assert!(
        after.iter().any(|row| row["location"]["uri"] == provider),
        "{after:?}"
    );
    session.stop().await;
}
