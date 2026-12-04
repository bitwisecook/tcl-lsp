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

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response["result"].clone()
}

async fn references(session: &mut Session, uri: &str, line: u32) -> Vec<Value> {
    let rows = request(
        session,
        "textDocument/references",
        json!({
            "textDocument": {"uri": uri},
            "position": {"line": line, "character": 3},
            "context": {"includeDeclaration": true}
        }),
    )
    .await;
    rows.as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn computed_source_path_links_a_rehomed_command_but_dynamic_path_does_not() {
    let a = "file:///workspace-links/a.tcl";
    let b = "file:///workspace-links/b.tcl";
    let c = "file:///workspace-links/c.tcl";
    let mut session = Session::start().await;
    session.open(b, "proc helper {} {}\n", "tcl8.6").await;
    session.open(a, "namespace eval ::x {\n    source [file join [file dirname [info script]] b.tcl]\n}\n::x::helper\n", "tcl8.6").await;
    let folded = references(&mut session, a, 3).await;
    assert!(
        folded
            .iter()
            .any(|row| row["uri"] == b && row["range"]["start"]["line"] == 0),
        "{folded:?}"
    );

    session
        .open(
            c,
            "namespace eval ::y { source $dynamic }\n::y::helper\n",
            "tcl8.6",
        )
        .await;
    let dynamic = references(&mut session, c, 1).await;
    assert!(!dynamic.iter().any(|row| row["uri"] == b), "{dynamic:?}");
    let symbols = request(&mut session, "workspace/symbol", json!({"query": "helper"})).await;
    assert!(
        !symbols
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "::y::helper"),
        "{symbols}"
    );
    session.stop().await;
}

#[tokio::test]
async fn rename_from_shadowed_declaration_rewrites_the_other_document() {
    let library = "file:///workspace-links/library.tcl";
    let consumer = "file:///workspace-links/consumer.tcl";
    let mut session = Session::start().await;
    session
        .open(
            library,
            "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\n",
            "tcl8.6",
        )
        .await;
    session.open(consumer, "List2array x\n", "tcl8.6").await;
    let edit = request(
        &mut session,
        "textDocument/rename",
        json!({
            "textDocument": {"uri": library},
            "position": {"line": 0, "character": 6},
            "newName": "ListToArray"
        }),
    )
    .await;
    let consumer_edits = edit["changes"][consumer]
        .as_array()
        .expect("cross-document rename edits");
    assert_eq!(consumer_edits.len(), 1, "{edit}");
    assert_eq!(consumer_edits[0]["newText"], "ListToArray");
    session.stop().await;
}
