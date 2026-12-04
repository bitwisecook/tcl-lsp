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
        "tcl-lsp-source-context-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&path).expect("create temporary workspace");
    path
}

fn file_uri(path: &std::path::Path) -> String {
    tcl_lsp_server::canonical_file_uri(path)
        .expect("file URI")
        .to_string()
}

async fn request(session: &mut Session, method: &str, params: Value) -> Value {
    let response = session.request(method, params).await;
    assert!(response.get("error").is_none(), "{method}: {response}");
    response.get("result").cloned().unwrap_or(Value::Null)
}

async fn add_folder(session: &mut Session, root: &std::path::Path) {
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event": {"added": [{"uri": file_uri(root), "name": "source-context"}], "removed": []}}),
        )
        .await;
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
async fn closed_source_directive_controls_workspace_index_dialect() {
    let root = scratch_dir();
    let path = root.join("closed.tcl");
    let first_source = "# tcl-dialect: tcl8.4\nproc closed_proc {} {return 1}\n";
    fs::write(&path, first_source).unwrap();
    let uri = file_uri(&path);
    let mut session = Session::start().await;
    add_folder(&mut session, &root).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let symbols = request(
            &mut session,
            "workspace/symbol",
            json!({"query": "closed_proc"}),
        )
        .await;
        if symbols.as_array().is_some_and(|rows| {
            rows.iter()
                .any(|row| row["name"] == "closed_proc" && row["location"]["uri"] == uri)
        }) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "closed disk source failed to enter the workspace index: {symbols}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let effective = request(
        &mut session,
        "workspace/executeCommand",
        json!({"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]}),
    )
    .await;
    assert_eq!(effective["dialect"], "tcl8.4", "{effective}");
    session.stop().await;
    fs::remove_dir_all(root).ok();
}

#[tokio::test]
async fn cross_document_definition_is_withdrawn_after_caller_source_changes() {
    let provider_uri = "file:///source-context-public/provider.tcl";
    let caller_uri = "file:///source-context-public/caller.tcl";
    let mut session = Session::start().await;
    session
        .open(provider_uri, "proc retained_target {} {}\n", "tcl8.6")
        .await;
    session
        .open(caller_uri, "retained_target\n", "tcl8.6")
        .await;

    let before = definitions(&mut session, caller_uri, 0, 0).await;
    assert!(
        before
            .iter()
            .any(|target| { target["uri"] == provider_uri || target["targetUri"] == provider_uri }),
        "the original caller resolves to the provider: {before:?}"
    );
    session.change(caller_uri, "unrelated_target\n", 2).await;
    let after = definitions(&mut session, caller_uri, 0, 0).await;
    assert!(
        after.is_empty(),
        "a replaced caller source has no stale cross-document target: {after:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn local_method_definition_is_withdrawn_after_member_is_removed() {
    let mut session = Session::start().await;
    let uri = "file:///source-context-public/method.tcl";
    let source =
        "oo::class create C {method member {} {return ok}; method caller {} {my member}}\n";
    session.open(uri, source, "tcl8.6").await;
    let call_character = u64::try_from(source.rfind("member").unwrap()).unwrap();
    let before = definitions(&mut session, uri, 0, call_character).await;
    assert!(
        before
            .iter()
            .any(|target| { target["uri"] == uri || target["targetUri"] == uri }),
        "method call resolves to its declaration: {before:?}"
    );

    let changed = "oo::class create C {method caller {} {my member}}\n";
    session.change(uri, changed, 2).await;
    let changed_character = u64::try_from(changed.rfind("member").unwrap()).unwrap();
    let after = definitions(&mut session, uri, 0, changed_character).await;
    assert!(
        after.is_empty(),
        "the removed method no longer resolves to a stale declaration: {after:?}"
    );
    session.stop().await;
}
