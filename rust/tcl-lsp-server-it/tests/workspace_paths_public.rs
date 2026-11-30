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
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

#![recursion_limit = "256"]

#[path = "readonly_reports/support.rs"]
mod support;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use support::Session;

fn scratch_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-workspace-paths-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn add_folder(session: &mut Session, root: &Path) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": file_uri(root), "name": "workspace-paths"}], "removed": []}}),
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

fn has_symbol(rows: &[Value], name: &str, uri: &str) -> bool {
    rows.iter()
        .any(|row| row["name"] == name && row["location"]["uri"] == uri)
}

async fn wait_for_workspace_symbol(session: &mut Session, name: &str, uri: &str, present: bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let rows = workspace_symbols(session, name).await;
        if has_symbol(&rows, name, uri) == present {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "expected {name} at {uri} to have presence {present}: {rows:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn document_symbols(session: &mut Session, uri: &str) -> Vec<Value> {
    request(
        session,
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    )
    .await
    .as_array()
    .cloned()
    .unwrap_or_default()
}

async fn definitions(session: &mut Session, uri: &str, line: u64, character: u64) -> Vec<Value> {
    let result = request(
        session,
        "textDocument/definition",
        json!({
            "textDocument": {"uri": uri},
            "position": {"line": line, "character": character}
        }),
    )
    .await;
    if let Some(rows) = result.as_array() {
        rows.clone()
    } else if result.is_null() {
        Vec::new()
    } else {
        vec![result]
    }
}

#[tokio::test]
async fn workspace_scan_indexes_closed_files_for_workspace_symbols() {
    let root = scratch_dir();
    let path = root.join("library.tcl");
    fs::write(&path, "proc closed_library_command {} {}\n").unwrap();
    let caller_path = root.join("main.tcl");
    fs::write(&caller_path, "closed_library_command\n").unwrap();
    let uri = file_uri(&path);
    let caller_uri = file_uri(&caller_path);
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    session
        .open(&caller_uri, "closed_library_command\n", "tcl8.6")
        .await;

    let symbols = workspace_symbols(&mut session, "closed_library_command").await;
    assert!(
        has_symbol(&symbols, "closed_library_command", &uri),
        "closed workspace files are indexed: {symbols:?}"
    );
    let targets = definitions(&mut session, &caller_uri, 0, 4).await;
    assert!(
        targets
            .iter()
            .any(|target| target["uri"] == uri || target["targetUri"] == uri),
        "the workspace scan also indexes invocations for navigation: {targets:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn workspace_scan_keeps_the_open_buffer_instead_of_disk_contents() {
    let root = scratch_dir();
    let path = root.join("live.tcl");
    fs::write(&path, "proc stale_disk_command {} {}\n").unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    session
        .open(&uri, "proc live_buffer_command {} {}\n", "tcl8.6")
        .await;
    add_folder(&mut session, &root).await;

    let live = workspace_symbols(&mut session, "live_buffer_command").await;
    let stale = workspace_symbols(&mut session, "stale_disk_command").await;
    assert!(has_symbol(&live, "live_buffer_command", &uri), "{live:?}");
    assert!(
        !has_symbol(&stale, "stale_disk_command", &uri),
        "scan must not replace an open document with stale disk contents: {stale:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn watched_delete_withdraws_workspace_symbols_but_keeps_local_buffer_providers() {
    let root = scratch_dir();
    let path = root.join("deleted.tcl");
    fs::write(&path, "proc original_command {} {}\n").unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    session
        .open(&uri, "proc original_command {} {}\n", "tcl")
        .await;
    let indexed = workspace_symbols(&mut session, "original_command").await;
    assert!(
        has_symbol(&indexed, "original_command", &uri),
        "{indexed:?}"
    );

    fs::remove_file(&path).unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 3}]}),
        )
        .await;
    wait_for_workspace_symbol(&mut session, "original_command", &uri, false).await;

    session
        .notify(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri, "version": 2},
                "contentChanges": [{"text": "# tcl-dialect: tcl9.0\nproc edited_after_delete {} {}\n"}]
            }),
        )
        .await;
    session
        .wait_for_message("edited buffer diagnostics", |message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri
                && message["params"]["version"] == 2
        })
        .await;

    let local = document_symbols(&mut session, &uri).await;
    assert!(
        local
            .iter()
            .any(|symbol| symbol["name"] == "edited_after_delete"),
        "the editor buffer remains available to local providers: {local:?}"
    );
    let workspace = workspace_symbols(&mut session, "edited_after_delete").await;
    assert!(
        !has_symbol(&workspace, "edited_after_delete", &uri),
        "an orphaned path is excluded from workspace symbols: {workspace:?}"
    );
    let effective = request(
        &mut session,
        "workspace/executeCommand",
        json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
    )
    .await;
    assert_eq!(effective["dialect"], "tcl9.0");
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn watched_create_does_not_replace_a_live_buffer_with_disk_text() {
    let root = scratch_dir();
    let path = root.join("created.tcl");
    fs::write(&path, "proc stale_created_disk {} {}\n").unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    session
        .open(&uri, "proc live_created_buffer {} {}\n", "tcl8.6")
        .await;

    wait_for_workspace_symbol(&mut session, "live_created_buffer", &uri, true).await;
    fs::remove_file(&path).unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 3}]}),
        )
        .await;
    wait_for_workspace_symbol(&mut session, "live_created_buffer", &uri, false).await;

    fs::write(&path, "proc stale_created_disk {} {}\n").unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri, "type": 1}]}),
        )
        .await;
    wait_for_workspace_symbol(&mut session, "live_created_buffer", &uri, true).await;

    let local = document_symbols(&mut session, &uri).await;
    assert!(
        local
            .iter()
            .any(|symbol| symbol["name"] == "live_created_buffer"),
        "open-buffer symbols remain current: {local:?}"
    );
    assert!(
        local
            .iter()
            .all(|symbol| symbol["name"] != "stale_created_disk"),
        "a watched create cannot replace live editor content: {local:?}"
    );
    let workspace = workspace_symbols(&mut session, "stale_created_disk").await;
    assert!(
        !has_symbol(&workspace, "stale_created_disk", &uri),
        "the created backing path publishes the live buffer: {workspace:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
