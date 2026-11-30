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

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use support::Session;

async fn execute(session: &mut Session, command: &str, arguments: Value) -> Value {
    let response = session
        .request(
            "workspace/executeCommand",
            json!({"command": command, "arguments": arguments}),
        )
        .await;
    assert!(response.get("error").is_none(), "{command}: {response}");
    response["result"].clone()
}

async fn current_definition(session: &mut Session, uri: &str, line: u32) -> Value {
    let result = session
        .request(
            "textDocument/definition",
            json!({
                "textDocument": {"uri": uri}, "position": {"line": line, "character": 0}
            }),
        )
        .await;
    assert!(result.get("error").is_none(), "{result}");
    result["result"].clone()
}

#[tokio::test]
async fn current_source_revision_controls_repeated_definition_queries() {
    let uri = "file:///workspace/fresh-cache.tcl";
    let mut session = Session::start().await;
    session.open(uri, "proc a {} {}\na\n", "tcl8.6").await;
    let first = current_definition(&mut session, uri, 1).await;
    assert_eq!(first[0]["uri"], uri, "{first}");
    assert_eq!(first[0]["range"]["start"]["line"], 0, "{first}");
    assert_eq!(current_definition(&mut session, uri, 1).await, first);

    session
        .change(uri, "# current document\nproc b {} {}\nb\na\n", 2)
        .await;
    let updated = current_definition(&mut session, uri, 2).await;
    assert_eq!(updated[0]["uri"], uri, "{updated}");
    assert_eq!(
        updated[0]["range"]["start"],
        json!({"line": 1, "character": 5})
    );
    let retired = current_definition(&mut session, uri, 3).await;
    assert!(
        retired.is_null() || retired.as_array().is_some_and(Vec::is_empty),
        "{retired}"
    );
    session.stop().await;
}

#[tokio::test]
async fn unchanged_source_uses_the_new_requested_dialect() {
    let uri = "file:///workspace/cache-requested-input.tcl";
    let mut session = Session::start().await;
    session.open(uri, "proc p {} {}\np\n", "plaintext").await;
    assert_eq!(
        execute(&mut session, "tcl-lsp.getEffectiveConfig", json!([uri])).await["dialect"],
        "tcl8.6"
    );
    assert_eq!(
        execute(&mut session, "tcl-lsp.setDialect", json!(["tcl9.0"])).await["success"],
        true
    );
    assert_eq!(
        execute(&mut session, "tcl-lsp.getEffectiveConfig", json!([uri])).await["dialect"],
        "tcl9.0"
    );
    let rows = current_definition(&mut session, uri, 1).await;
    assert_eq!(rows[0]["uri"], uri, "{rows}");
    assert_eq!(rows[0]["range"]["start"]["line"], 0);
    session.stop().await;
}

struct SidecarFixture {
    folder: PathBuf,
    sidecar: PathBuf,
    documents: [String; 2],
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

impl SidecarFixture {
    const SOURCE: &str = "old_command\nnew_command\n";

    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let folder =
            std::env::temp_dir().join(format!("tcl-fresh-input-{}-{stamp}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let folder = fs::canonicalize(folder).unwrap();
        let sidecar = folder.join("tcl8.6.tcl.stubs");
        fs::write(&sidecar, "stub old_command {}\n").unwrap();
        let documents = ["first.tcl", "second.tcl"].map(|name| {
            let path = folder.join(name);
            fs::write(&path, Self::SOURCE).unwrap();
            file_uri(&path)
        });
        Self {
            folder,
            sidecar,
            documents,
        }
    }

    async fn set_sidecar(&self, session: &mut Session, command: &str) {
        fs::write(&self.sidecar, format!("stub {command} {{}}\n")).unwrap();
        session
            .notify(
                "workspace/didChangeWatchedFiles",
                json!({
                    "changes": [{"uri": file_uri(&self.sidecar), "type": 2}]
                }),
            )
            .await;
    }
}

impl Drop for SidecarFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

async fn wait_for_unknown_command_lines(session: &mut Session, uri: &str, expected: &[u64]) {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let response = session
                .request(
                    "textDocument/diagnostic",
                    json!({
                        "textDocument": {"uri": uri}
                    }),
                )
                .await;
            if let Some(items) = response.pointer("/result/items").and_then(Value::as_array) {
                let lines: Vec<_> = items
                    .iter()
                    .filter(|item| item["code"] == "W123")
                    .map(|item| item["range"]["start"]["line"].as_u64().unwrap())
                    .collect();
                if lines == expected {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("expected unknown commands at {expected:?} in {uri}"));
}

#[tokio::test]
async fn watched_sidecar_revisions_refresh_unchanged_documents() {
    let fixture = SidecarFixture::new();
    let mut session = Session::start().await;
    for uri in &fixture.documents {
        session.open(uri, SidecarFixture::SOURCE, "tcl8.6").await;
        wait_for_unknown_command_lines(&mut session, uri, &[1]).await;
    }
    fixture.set_sidecar(&mut session, "new_command").await;
    for uri in &fixture.documents {
        wait_for_unknown_command_lines(&mut session, uri, &[0]).await;
        let response = session
            .request(
                "textDocument/semanticTokens/full",
                json!({
                    "textDocument": {"uri": uri}
                }),
            )
            .await;
        let tokens = response
            .pointer("/result/data")
            .and_then(Value::as_array)
            .expect("current semantic token stream");
        assert!(!tokens.is_empty() && tokens.len() % 5 == 0, "{response}");
    }
    fixture.set_sidecar(&mut session, "old_command").await;
    for uri in &fixture.documents {
        wait_for_unknown_command_lines(&mut session, uri, &[1]).await;
    }
    session.stop().await;
}

#[tokio::test]
async fn latest_diagnostic_configuration_controls_existing_reports() {
    let uri = "file:///workspace/cache-diagnostic-policy.tcl";
    let mut session = Session::start().await;
    session.open(uri, "missing_cache_command\n", "tcl8.6").await;
    wait_for_unknown_command_lines(&mut session, uri, &[0]).await;
    for excluded in [false, true] {
        let settings = if excluded {
            json!({"diagnostics": {"exclude": ["*.tcl"]}})
        } else {
            json!({"features": {"diagnostics": false}})
        };
        session
            .notify(
                "workspace/didChangeConfiguration",
                json!({"settings": {"tclLsp": settings}}),
            )
            .await;
        wait_for_unknown_command_lines(&mut session, uri, &[]).await;
        session.notify("workspace/didChangeConfiguration", json!({
            "settings": {"tclLsp": {"features": {"diagnostics": true}, "diagnostics": {"exclude": []}}}
        })).await;
        wait_for_unknown_command_lines(&mut session, uri, &[0]).await;
    }
    session.stop().await;
}
