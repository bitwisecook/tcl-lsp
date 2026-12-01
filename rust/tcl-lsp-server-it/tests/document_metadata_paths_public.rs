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

use std::{fs, path::PathBuf, time::SystemTime};

use serde_json::{Value, json};
use support::Session;

fn scratch_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-document-metadata-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn diagnostic_items(session: &mut Session, uri: &str) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            )
            .await;
        if response.get("error").is_some_and(|error| {
            error.pointer("/data/reason").and_then(Value::as_str) == Some("pending")
        }) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostics stayed pending"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            continue;
        }
        assert!(
            response.get("error").is_none(),
            "diagnostic response: {response}"
        );
        return response["result"]["items"]
            .as_array()
            .expect("diagnostic items")
            .clone();
    }
}

async fn workspace_folder(session: &mut Session, root: &std::path::Path) {
    let uri = tcl_lsp_server::canonical_file_uri(root)
        .expect("workspace folder URI")
        .to_string();
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": uri, "name": "metadata-public"}], "removed": []}}),
        )
        .await;
}

async fn wait_for_pack(session: &mut Session, uri: &str) -> Value {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "workspace/executeCommand",
                json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
            )
            .await;
        assert!(
            response.get("error").is_none(),
            "effective config: {response}"
        );
        if response["result"]["spec_packs_loaded"]
            .as_array()
            .is_some_and(|packs| packs.iter().any(|pack| pack["name"] == "metadata"))
        {
            return response["result"].clone();
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "workspace pack did not load: {response}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn workspace_pack_metadata_reaches_open_document_providers() {
    let root = scratch_dir();
    fs::create_dir_all(root.join(".tcl-lsp")).unwrap();
    fs::write(
        root.join(".tcl-lsp/metadata.tclspec"),
        "speclib metadata 1.0 {\n    command metadata::read {\n        arity 1\n        arg 0 -role VarRead\n    }\n}\n",
    )
    .unwrap();
    let path = root.join("app.tcl");
    let uri = tcl_lsp_server::canonical_file_uri(&path)
        .expect("document URI")
        .to_string();
    let source = "proc app {} {\n    set retained {value}\n    metadata::read retained\n}\n";
    let mut session = Session::start().await;
    workspace_folder(&mut session, &root).await;
    session.open(&uri, source, "tcl9.0").await;

    let effective = wait_for_pack(&mut session, &uri).await;
    assert_eq!(effective["dialect"], "tcl9.0");
    let diagnostics = diagnostic_items(&mut session, &uri).await;
    assert!(
        diagnostics.iter().all(|item| item["code"] != "W123"
            || !item["message"]
                .as_str()
                .unwrap_or("")
                .contains("metadata::read")),
        "workspace command metadata is visible to diagnostics: {diagnostics:?}"
    );

    let symbols = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        symbols
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "app")),
        "document providers retain the source: {symbols}"
    );
    let tokens = request(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        tokens["data"]
            .as_array()
            .is_some_and(|data| !data.is_empty()),
        "semantic token provider answers with the loaded metadata: {tokens}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn open_virtual_and_unicode_documents_keep_local_providers() {
    let mut session = Session::start().await;
    let virtual_uri = "untitled:metadata-virtual.tcl";
    session
        .open(virtual_uri, "proc virtual_provider {} {}\n", "tcl8.6")
        .await;
    let virtual_symbols = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": virtual_uri}}),
    )
    .await;
    assert!(
        virtual_symbols
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "virtual_provider")),
        "virtual documents are served by local providers: {virtual_symbols}"
    );

    let root = scratch_dir();
    let path = root.join("unicode-é.tcl");
    let uri = tcl_lsp_server::canonical_file_uri(&path)
        .expect("unicode document URI")
        .to_string();
    session
        .open(&uri, "proc unicode_provider {} {}\n", "tcl8.6")
        .await;
    let unicode_symbols = request(
        &mut session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert!(
        unicode_symbols
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["name"] == "unicode_provider")),
        "unicode file URIs remain usable by local providers: {unicode_symbols}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
