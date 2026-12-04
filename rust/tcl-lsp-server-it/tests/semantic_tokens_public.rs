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

use std::{fs, path::Path, path::PathBuf, time::SystemTime};

use serde_json::{Value, json};
use support::Session;

// In-process sessions share registry caches and compete for token worker time.
static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn scratch_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-semantic-tokens-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

async fn request_tokens(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response["result"].clone()
}

fn assert_token_stream(tokens: &Value) {
    let data = tokens["data"]
        .as_array()
        .expect("semantic token data array");
    assert!(!data.is_empty(), "semantic token stream should be served");
    assert_eq!(data.len() % 5, 0, "LSP tokens have five integers each");
    assert!(data.iter().all(Value::is_u64), "token values are integers");
    assert!(
        data.as_chunks::<5>()
            .0
            .iter()
            .all(|token| token[2].as_u64().unwrap() > 0),
        "each token has a positive length"
    );
}

#[tokio::test]
async fn full_semantic_tokens_returns_a_well_formed_stream_for_an_open_document() {
    let _guard = TEST_LOCK.lock().await;
    let mut session = Session::start().await;
    let uri = "file:///semantic-tokens-public/full.tcl";
    session
        .open(
            uri,
            "proc greeting {name} { return \"hello $name\" }\ngreeting Tcl\n",
            "tcl9.0",
        )
        .await;
    let result = request_tokens(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert_token_stream(&result);
    session.stop().await;
}

#[tokio::test]
async fn range_semantic_tokens_match_full_tokens_with_a_workspace_pack_loaded() {
    let _guard = TEST_LOCK.lock().await;
    let root = scratch_dir();
    fs::create_dir_all(root.join(".tcl-lsp")).unwrap();
    fs::write(
        root.join(".tcl-lsp/mylib.tclspec"),
        "speclib mylib 1.0 {\n    command mylib::peek {\n        arity 1\n        arg 0 -role VarRead\n    }\n}\n",
    )
    .unwrap();
    let uri = file_uri(&root.join("viewport.tcl"));
    let root_uri = file_uri(&root);
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": root_uri, "name": "semantic-tokens"}], "removed": []}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "workspace/executeCommand",
                json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
            )
            .await;
        let config = &response["result"];
        let loaded = config["spec_packs_loaded"]
            .as_array()
            .is_some_and(|packs| packs.iter().any(|pack| pack["name"] == "mylib"));
        if loaded && config["spec_pack_publication"]["status"] == "complete" {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "workspace pack publication did not complete: {response}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    // Wait for the document's first diagnostics with the published registry.
    let source = "set pat {^a+$}\nmylib::peek pat\nregexp $pat $s\n";
    session.open(&uri, source, "tcl9.0").await;

    let full = request_tokens(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    let range = request_tokens(
        &mut session,
        "textDocument/semanticTokens/range",
        json!({
            "textDocument": {"uri": uri},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 3, "character": 0}}
        }),
    )
    .await;
    assert_token_stream(&full);
    assert_eq!(range["data"], full["data"]);
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn semantic_tokens_are_unavailable_after_the_document_closes() {
    let _guard = TEST_LOCK.lock().await;
    let mut session = Session::start().await;
    let uri = "file:///semantic-tokens-public/closed.tcl";
    session.open(uri, "set value 1\n", "tcl8.6").await;
    let before = request_tokens(
        &mut session,
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri}}),
    )
    .await;
    assert_token_stream(&before);
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    let response = session
        .request(
            "textDocument/semanticTokens/full",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    assert!(
        response.get("error").is_some() || response["result"].is_null(),
        "closed documents do not retain a semantic token result: {response}"
    );
    session.stop().await;
}
