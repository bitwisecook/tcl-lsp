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

fn scratch_dir(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tcl-lsp-workspace-public-{label}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

async fn folder_event(session: &mut Session, root: &Path, added: bool) {
    let uri = file_uri(root);
    let workspace_folder = json!({"uri": uri, "name": "workspace-public"});
    let event = if added {
        json!({"added": [workspace_folder], "removed": []})
    } else {
        json!({"added": [], "removed": [workspace_folder]})
    };
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": event}),
        )
        .await;
}

async fn workspace_symbols(session: &mut Session, query: &str) -> Vec<Value> {
    let response = session
        .request("workspace/symbol", json!({"query": query}))
        .await;
    assert!(
        response.get("error").is_none(),
        "workspace/symbol: {response}"
    );
    response["result"].as_array().cloned().unwrap_or_default()
}

async fn wait_for_workspace_symbol(session: &mut Session, name: &str, uri: &str, present: bool) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let symbols = workspace_symbols(session, name).await;
        let found = symbols
            .iter()
            .any(|symbol| symbol["name"] == name && symbol["location"]["uri"] == uri);
        if found == present {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "expected {name} at {uri} to have presence {present}: {symbols:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn diagnostics(session: &mut Session, uri: &str) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = session
            .request(
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            )
            .await;
        if response.get("error").is_some_and(|error| {
            matches!(
                error.pointer("/data/reason").and_then(Value::as_str),
                Some("pending" | "cancelled" | "stale")
            )
        }) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostics stayed pending"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            continue;
        }
        assert!(response.get("error").is_none(), "diagnostic: {response}");
        return response["result"]["items"]
            .as_array()
            .expect("diagnostic items")
            .clone();
    }
}

fn has_code(items: &[Value], code: &str) -> bool {
    items.iter().any(|item| item["code"] == code)
}

#[tokio::test]
async fn adding_a_folder_refreshes_open_unresolved_command_diagnostics() {
    let root = scratch_dir("add-refresh");
    fs::write(root.join("helper.tcl"), "proc helper {} {}\n").unwrap();
    let caller = "file:///outside-folder-caller.tcl";
    let mut session = Session::start().await;
    session.open(caller, "helper\n", "tcl8.6").await;
    let before = diagnostics(&mut session, caller).await;
    assert!(
        has_code(&before, "W123"),
        "unknown command before folder add: {before:?}"
    );

    folder_event(&mut session, &root, true).await;
    session
        .wait_for_message("diagnostics after folder add", |value| {
            value["method"] == "textDocument/publishDiagnostics" && value["params"]["uri"] == caller
        })
        .await;
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn removing_a_folder_withdraws_its_closed_workspace_symbols() {
    let root = scratch_dir("remove-symbols");
    fs::write(root.join("provider.tcl"), "proc disk_helper {} {}\n").unwrap();
    let uri = file_uri(&root.join("provider.tcl"));
    let mut session = Session::start().await;
    folder_event(&mut session, &root, true).await;
    wait_for_workspace_symbol(&mut session, "disk_helper", &uri, true).await;

    folder_event(&mut session, &root, false).await;
    wait_for_workspace_symbol(&mut session, "disk_helper", &uri, false).await;
    let after = workspace_symbols(&mut session, "disk_helper").await;
    assert!(
        after.iter().all(|symbol| symbol["location"]["uri"] != uri),
        "folder removal removes its closed-file symbol: {after:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn removing_a_provider_folder_refreshes_cross_file_diagnostics() {
    let root = scratch_dir("remove-provider");
    fs::write(root.join("provider.tcl"), "proc helper {one} {}\n").unwrap();
    let caller = "file:///caller-outside-provider.tcl";
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"features": {"crossFileResolution": true}}}}),
        )
        .await;
    session.open(caller, "helper 1 2\n", "tcl8.6").await;
    folder_event(&mut session, &root, true).await;
    let with_provider = diagnostics(&mut session, caller).await;
    assert!(
        !has_code(&with_provider, "E003"),
        "provider fits before removal: {with_provider:?}"
    );

    folder_event(&mut session, &root, false).await;
    let after = diagnostics(&mut session, caller).await;
    assert!(
        has_code(&after, "W123"),
        "command is unresolved after removal: {after:?}"
    );
    assert!(
        !has_code(&after, "E003"),
        "stale arity is removed: {after:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn closing_a_document_reindexes_saved_disk_contents() {
    let root = scratch_dir("close-disk");
    let path = root.join("provider.tcl");
    fs::write(&path, "proc saved_version {} {}\n").unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    folder_event(&mut session, &root, true).await;
    session
        .open(&uri, "proc buffer_version {} {}\n", "tcl8.6")
        .await;
    let open_symbols = workspace_symbols(&mut session, "buffer_version").await;
    assert!(
        open_symbols
            .iter()
            .any(|symbol| symbol["name"] == "buffer_version")
    );

    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let (saved, buffer) = loop {
        let saved = workspace_symbols(&mut session, "saved_version").await;
        let buffer = workspace_symbols(&mut session, "buffer_version").await;
        if saved.iter().any(|symbol| symbol["name"] == "saved_version") && buffer.is_empty() {
            break (saved, buffer);
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "saved: {saved:?}, buffer: {buffer:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert!(
        saved.iter().any(|symbol| symbol["name"] == "saved_version"),
        "{saved:?}"
    );
    assert!(
        buffer.is_empty(),
        "unsaved buffer symbol was withdrawn: {buffer:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn disk_change_does_not_replace_an_open_buffer_and_deleted_close_drops_it() {
    let root = scratch_dir("disk-open-delete");
    let path = root.join("provider.tcl");
    let companion = root.join("companion.tcl");
    fs::write(&path, "proc disk_version {} {}\n").unwrap();
    let uri = file_uri(&path);
    let companion_uri = file_uri(&companion);
    let mut session = Session::start().await;
    folder_event(&mut session, &root, true).await;
    wait_for_workspace_symbol(&mut session, "disk_version", &uri, true).await;
    session
        .open(&uri, "proc buffer_version {} {}\n", "tcl8.6")
        .await;
    wait_for_workspace_symbol(&mut session, "buffer_version", &uri, true).await;

    fs::write(&path, "proc changed_on_disk {} {}\n").unwrap();
    fs::write(&companion, "proc watched_companion {} {}\n").unwrap();
    session
        .notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [
                {"uri": uri, "type": 2},
                {"uri": companion_uri, "type": 1}
            ]}),
        )
        .await;
    // The closed companion's symbol confirms that the watched batch was indexed.
    wait_for_workspace_symbol(&mut session, "watched_companion", &companion_uri, true).await;
    wait_for_workspace_symbol(&mut session, "buffer_version", &uri, true).await;
    let disk = workspace_symbols(&mut session, "changed_on_disk").await;
    assert!(
        disk.is_empty(),
        "open source remains authoritative: {disk:?}"
    );

    fs::remove_file(&path).unwrap();
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    session
        .wait_for_message(
            "diagnostics cleared after closing the deleted file",
            |value| {
                value["method"] == "textDocument/publishDiagnostics"
                    && value["params"]["uri"] == uri
                    && value["params"]["version"].is_null()
                    && value["params"]["diagnostics"] == json!([])
            },
        )
        .await;
    let removed = workspace_symbols(&mut session, "buffer_version").await;
    assert!(
        removed.is_empty(),
        "deleted backing file is no longer indexed: {removed:?}"
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn source_directive_selects_the_open_document_dialect() {
    let root = scratch_dir("source-dialect");
    let path = root.join("app.tcl");
    let source = "# tcl-dialect: f5-irules\nwhen HTTP_REQUEST { }\n";
    fs::write(&path, source).unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    session.open(&uri, source, "tcl").await;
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
    assert_eq!(
        response.pointer("/result/dialect"),
        Some(&json!("f5-irules"))
    );
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
