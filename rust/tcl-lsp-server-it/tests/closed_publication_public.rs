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

use std::{
    fs,
    path::PathBuf,
    sync::OnceLock,
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf},
    task::JoinHandle,
};
use tower_lsp_server::{LspService, Server};

type Stream = tokio::io::DuplexStream;

struct LspClient {
    reader: BufReader<ReadHalf<Stream>>,
    writer: WriteHalf<Stream>,
    server: JoinHandle<()>,
    next_id: u64,
    configuration: Value,
}

fn install_surfaces() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        tcl_registry::install_shipped().expect("install shipped surfaces");
    });
}

fn frame(body: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

async fn read_message(reader: &mut BufReader<ReadHalf<Stream>>) -> Value {
    let mut content_length = None;
    loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).await.expect("read LSP header") > 0);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            content_length = Some(value.trim().parse::<usize>().expect("valid content length"));
        }
    }
    let mut body = vec![0; content_length.expect("Content-Length header")];
    reader.read_exact(&mut body).await.expect("read LSP body");
    serde_json::from_slice(&body).expect("JSON-RPC JSON")
}

impl LspClient {
    async fn start() -> Self {
        install_surfaces();
        let (client, server_stream) = tokio::io::duplex(64 * 1024);
        let (server_read, server_write) = tokio::io::split(server_stream);
        let (client_read, writer) = tokio::io::split(client);
        let (service, socket) = LspService::new(tcl_lsp_server::Backend::new);
        let server = tokio::spawn(async move {
            Server::new(server_read, server_write, socket)
                .serve(service)
                .await;
        });
        let mut client = Self {
            reader: BufReader::new(client_read),
            writer,
            server,
            next_id: 1,
            configuration: json!({}),
        };
        let initialized = client
            .request(
                "initialize",
                json!({"capabilities": {"workspace": {"configuration": true, "workspaceFolders": true}}}),
            )
            .await;
        assert!(
            initialized.get("result").is_some(),
            "initialize: {initialized}"
        );
        client.notify("initialized", json!({})).await;
        client
    }

    async fn send(&mut self, value: Value) {
        self.writer
            .write_all(&frame(&value.to_string()))
            .await
            .expect("write LSP message");
    }

    async fn send_configuration_response(&mut self, request: &Value) {
        let values = request
            .pointer("/params/items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        if item.get("section").and_then(Value::as_str) == Some("tclLsp") {
                            self.configuration.clone()
                        } else {
                            Value::Null
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        self.send(json!({
            "jsonrpc": "2.0",
            "id": request.get("id").cloned().unwrap_or(Value::Null),
            "result": values
        }))
        .await;
    }

    async fn next_message(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(30), read_message(&mut self.reader))
            .await
            .expect("LSP response deadline")
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        loop {
            let response = self.next_message().await;
            if response.get("method").and_then(Value::as_str) == Some("workspace/configuration") {
                self.send_configuration_response(&response).await;
                continue;
            }
            if response.get("id").and_then(Value::as_u64) == Some(id) {
                return response;
            }
        }
    }

    async fn notify(&mut self, method: &str, params: Value) {
        if method == "workspace/didChangeConfiguration" {
            if let Some(settings) = params.get("settings").and_then(Value::as_object) {
                if let Some(tcl_settings) = settings.get("tclLsp") {
                    self.configuration = tcl_settings.clone();
                } else if !settings.is_empty() {
                    self.configuration = Value::Object(settings.clone());
                }
            }
        }
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await;
    }

    async fn published_diagnostics(&mut self, uri: &str) -> Vec<Value> {
        loop {
            let message = self.next_message().await;
            if message.get("method").and_then(Value::as_str) == Some("workspace/configuration") {
                self.send_configuration_response(&message).await;
                continue;
            }
            if message.get("method").and_then(Value::as_str)
                == Some("textDocument/publishDiagnostics")
                && message.pointer("/params/uri").and_then(Value::as_str) == Some(uri)
            {
                return message
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
            }
        }
    }

    async fn open(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "tcl8.6", "version": 1, "text": text}}),
        )
        .await;
        self.published_diagnostics(uri).await;
    }

    async fn close(&mut self, uri: &str) -> Vec<Value> {
        self.notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
        self.published_diagnostics(uri).await
    }

    async fn change(&mut self, uri: &str, text: &str, version: i64) -> Vec<Value> {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text}]
            }),
        )
        .await;
        self.published_diagnostics(uri).await
    }

    async fn stop(mut self) {
        let _ = self.request("shutdown", json!({})).await;
        self.notify("exit", json!({})).await;
        drop(self.writer);
        let _ = tokio::time::timeout(Duration::from_secs(5), &mut self.server).await;
    }
}

const PROBLEM: &str = "proc foo {} { set unused 1 }\n";
const CLEAN: &str = "proc greet {} { puts hello }\ngreet\n";

fn scratch_file(name: &str, source: &str) -> (PathBuf, String) {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-close-{name}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create temporary workspace");
    let path = root.join("document.tcl");
    fs::write(&path, source).expect("write on-disk Tcl document");
    let uri = format!("file://{}", path.display());
    (path, uri)
}

fn has_code(items: &[Value], code: &str) -> bool {
    items.iter().any(|item| item["code"] == code)
}

#[tokio::test]
async fn closing_an_unsaved_buffer_publishes_current_on_disk_diagnostics() {
    let (path, uri) = scratch_file("disk-content", PROBLEM);
    let mut client = LspClient::start().await;
    client.open(&uri, CLEAN).await;
    let items = client.close(&uri).await;
    assert!(
        has_code(&items, "W211"),
        "on-disk problem survives close: {items:?}"
    );
    client.stop().await;
    fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[tokio::test]
async fn clean_and_deleted_files_publish_no_stale_diagnostics() {
    let (clean_path, clean_uri) = scratch_file("clean", CLEAN);
    let (deleted_path, deleted_uri) = scratch_file("deleted", PROBLEM);
    let mut client = LspClient::start().await;

    client.open(&clean_uri, CLEAN).await;
    let clean_items = client.close(&clean_uri).await;
    assert!(
        clean_items.is_empty(),
        "clean file has no badge: {clean_items:?}"
    );

    client.open(&deleted_uri, PROBLEM).await;
    fs::remove_file(&deleted_path).expect("delete backing file before close");
    let deleted_items = client.close(&deleted_uri).await;
    assert!(
        deleted_items.is_empty(),
        "deleted file has no stale badge: {deleted_items:?}"
    );

    client.stop().await;
    fs::remove_dir_all(clean_path.parent().unwrap()).ok();
    fs::remove_dir_all(deleted_path.parent().unwrap()).ok();
}

#[tokio::test]
async fn turning_diagnostics_off_clears_a_closed_file_badge() {
    let (path, uri) = scratch_file("toggle", PROBLEM);
    let mut client = LspClient::start().await;
    client.open(&uri, PROBLEM).await;
    let before = client.close(&uri).await;
    assert!(
        has_code(&before, "W211"),
        "initial closed badge: {before:?}"
    );

    client
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {"features": {"diagnostics": false}}}}),
        )
        .await;
    let after = client.published_diagnostics(&uri).await;
    assert!(after.is_empty(), "master switch clears badge: {after:?}");
    client.stop().await;
    fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[tokio::test]
async fn current_diagnostic_publication_replaces_the_previous_open_report() {
    let uri = "file:///closed-publication-current.tcl";
    let mut client = LspClient::start().await;
    client.open(uri, PROBLEM).await;
    let after_edit = client.change(uri, CLEAN, 2).await;
    assert!(
        !has_code(&after_edit, "W211"),
        "the new version withdraws the old W211: {after_edit:?}"
    );
    client.stop().await;
}
