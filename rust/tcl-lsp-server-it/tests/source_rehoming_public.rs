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

fn install_surfaces() {
    support::install_surfaces();
}

async fn open(session: &mut Session, uri: &str, text: &str) {
    session
        .notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "tcl", "version": 1, "text": text}}),
        )
        .await;
}

async fn references(
    session: &mut Session,
    uri: &str,
    line: u32,
    character: u32,
    include_declaration: bool,
) -> Vec<Value> {
    let reply = session.request("textDocument/references", json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}, "context": {"includeDeclaration": include_declaration}})).await;
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].as_array().cloned().unwrap_or_default()
}

async fn wait_for_reference(
    session: &mut Session,
    uri: &str,
    line: u32,
    character: u32,
    include_declaration: bool,
    target: &str,
    target_line: u64,
) -> Vec<Value> {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let rows = references(session, uri, line, character, include_declaration).await;
            if rows
                .iter()
                .any(|row| row["uri"] == target && row["range"]["start"]["line"] == target_line)
            {
                return rows;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("reference publication deadline")
}

async fn sourced_refs(source: &str) {
    let mut session = Session::start().await;
    let a = "file:///proj/a.tcl";
    let b = "file:///proj/b.tcl";
    open(&mut session, b, "proc helper {} {}\nhelper\n").await;
    open(&mut session, a, source).await;
    let rows = wait_for_reference(&mut session, a, 1, 3, true, b, 1).await;
    assert!(
        rows.iter()
            .any(|row| row["uri"] == b && row["range"]["start"]["line"] == 0),
        "{rows:?}"
    );
}

#[tokio::test]
async fn sourced_file_defs_rehome_under_the_source_site_namespace_m9() {
    install_surfaces();
    sourced_refs("namespace eval ::x { source b.tcl }\n::x::helper\n").await;
}

#[tokio::test]
async fn sourced_file_defs_rehome_through_a_same_file_constant_variable_idx_46() {
    install_surfaces();
    sourced_refs("namespace eval ::x { set b \"b.tcl\"; source $b }\n::x::helper\n").await;
}

#[tokio::test]
async fn sourced_file_declaration_finds_qualified_callers_m9() {
    install_surfaces();
    let mut session = Session::start().await;
    let a = "file:///proj/a.tcl";
    let b = "file:///proj/b.tcl";
    open(&mut session, b, "proc helper {} {}\n").await;
    open(
        &mut session,
        a,
        "namespace eval ::x { source b.tcl }\n::x::helper\n",
    )
    .await;
    let _ = wait_for_reference(&mut session, b, 0, 6, false, a, 1).await;
}

#[tokio::test]
async fn multi_seeded_declaration_unions_every_runtime_identity_945() {
    install_surfaces();
    let mut session = Session::start().await;
    let a = "file:///proj/a.tcl";
    let b = "file:///proj/b.tcl";
    open(&mut session, b, "proc helper {} {namespace current}\n").await;
    open(&mut session, a, "namespace eval ::x { source b.tcl }\nnamespace eval ::y { source b.tcl }\n::x::helper\n::y::helper\n").await;
    let rows = wait_for_reference(&mut session, b, 0, 6, false, a, 3).await;
    let lines: std::collections::BTreeSet<_> = rows
        .iter()
        .filter(|row| row["uri"] == a)
        .filter_map(|row| row["range"]["start"]["line"].as_u64())
        .collect();
    assert_eq!(lines, [2, 3].into_iter().collect());
    let reply = session.request("textDocument/rename", json!({"textDocument":{"uri":b},"position":{"line":0,"character":6},"newName":"assist"})).await;
    assert!(reply.get("error").is_none(), "{reply}");
    let changes = reply["result"]["changes"][a]
        .as_array()
        .expect("caller edits");
    let lines: std::collections::BTreeSet<_> = changes
        .iter()
        .filter_map(|edit| edit["range"]["start"]["line"].as_u64())
        .collect();
    assert_eq!(lines, [2, 3].into_iter().collect());
}
