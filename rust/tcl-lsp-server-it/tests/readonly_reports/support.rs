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

use std::{sync::OnceLock, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf},
    task::JoinHandle,
};
use tower_lsp_server::{LspService, Server};

type Stream = tokio::io::DuplexStream;

pub struct Session {
    reader: BufReader<ReadHalf<Stream>>,
    writer: WriteHalf<Stream>,
    server: JoinHandle<()>,
    next_id: u64,
    configuration: serde_json::Value,
}

pub fn install_surfaces() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        tcl_registry::install_shipped().expect("install shipped surfaces");
    });
}

fn frame(body: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

async fn read_frame(reader: &mut BufReader<ReadHalf<Stream>>) -> String {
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
    String::from_utf8(body).expect("JSON-RPC frame is UTF-8")
}

impl Session {
    pub async fn start() -> Self {
        Self::start_with_capabilities(serde_json::json!({
            "workspace": {"configuration": true, "workspaceFolders": true}
        }))
        .await
    }

    pub async fn start_with_capabilities(capabilities: serde_json::Value) -> Self {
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
        let mut session = Self {
            reader: BufReader::new(client_read),
            writer,
            server,
            next_id: 1,
            configuration: serde_json::json!({}),
        };
        let response = session
            .request(
                "initialize",
                serde_json::json!({"capabilities": capabilities}),
            )
            .await;
        assert!(response.get("result").is_some(), "initialize: {response}");
        session.notify("initialized", serde_json::json!({})).await;
        session
    }

    async fn send(&mut self, value: serde_json::Value) {
        self.writer
            .write_all(&frame(&value.to_string()))
            .await
            .expect("write LSP message");
    }

    async fn response(&mut self, id: u64) -> serde_json::Value {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let body = read_frame(&mut self.reader).await;
                let value: serde_json::Value = serde_json::from_str(&body).expect("JSON-RPC JSON");
                if value.get("method").and_then(serde_json::Value::as_str)
                    == Some("workspace/configuration")
                {
                    self.answer_configuration_request(&value).await;
                    continue;
                }
                if value.get("method").is_some() && value.get("id").is_some() {
                    self.reject_unsupported_request(&value).await;
                    continue;
                }
                if value.get("id").and_then(serde_json::Value::as_u64) == Some(id) {
                    return value;
                }
            }
        })
        .await
        .expect("server response deadline")
    }

    pub async fn request(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }))
        .await;
        self.response(id).await
    }

    async fn answer_configuration_request(&mut self, request: &serde_json::Value) {
        let values = request
            .pointer("/params/items")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        if item.get("section").and_then(serde_json::Value::as_str) == Some("tclLsp")
                        {
                            self.configuration.clone()
                        } else {
                            serde_json::Value::Null
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        self.send(serde_json::json!({
            "jsonrpc": "2.0",
            "id": request.get("id").cloned().unwrap_or(serde_json::Value::Null),
            "result": values
        }))
        .await;
    }

    async fn reject_unsupported_request(&mut self, request: &serde_json::Value) {
        self.send(serde_json::json!({
            "jsonrpc": "2.0",
            "id": request["id"],
            "error": {"code": -32601, "message": "Method not found"}
        }))
        .await;
    }

    pub async fn notify(&mut self, method: &str, params: serde_json::Value) {
        if method == "workspace/didChangeConfiguration" {
            if let Some(settings) = params
                .get("settings")
                .and_then(serde_json::Value::as_object)
            {
                if let Some(tcl_settings) = settings.get("tclLsp") {
                    self.configuration = tcl_settings.clone();
                } else if !settings.is_empty() {
                    self.configuration = serde_json::Value::Object(settings.clone());
                }
            }
        }
        self.send(serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }))
            .await;
    }

    pub async fn open(&mut self, uri: &str, text: &str, language_id: &str) {
        self.open_version(uri, text, language_id, 1).await;
    }

    pub async fn open_version(&mut self, uri: &str, text: &str, language_id: &str, version: i64) {
        self.notify(
            "textDocument/didOpen",
            serde_json::json!({"textDocument": {
                "uri": uri, "languageId": language_id, "version": version, "text": text
            }}),
        )
        .await;
        self.wait_for_diagnostics(uri).await;
    }

    pub async fn change(&mut self, uri: &str, text: &str, version: i64) {
        self.notify(
            "textDocument/didChange",
            serde_json::json!({"textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"text": text}]}),
        )
        .await;
        self.wait_for_diagnostics(uri).await;
    }

    async fn wait_for_diagnostics(&mut self, uri: &str) {
        self.wait_for_message("diagnostics publication", |value| {
            value.get("method").and_then(serde_json::Value::as_str)
                == Some("textDocument/publishDiagnostics")
                && value
                    .pointer("/params/uri")
                    .and_then(serde_json::Value::as_str)
                    == Some(uri)
        })
        .await;
    }

    pub async fn wait_for_message(
        &mut self,
        description: &str,
        matches: impl Fn(&serde_json::Value) -> bool,
    ) {
        let result = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let body = read_frame(&mut self.reader).await;
                let value: serde_json::Value = serde_json::from_str(&body).expect("JSON-RPC JSON");
                if value.get("method").and_then(serde_json::Value::as_str)
                    == Some("workspace/configuration")
                {
                    self.answer_configuration_request(&value).await;
                } else if value.get("method").is_some() && value.get("id").is_some() {
                    self.reject_unsupported_request(&value).await;
                }
                if matches(&value) {
                    return;
                }
            }
        })
        .await;
        assert!(result.is_ok(), "{description} deadline");
    }

    pub async fn stop(mut self) {
        let _ = self.request("shutdown", serde_json::json!({})).await;
        self.notify("exit", serde_json::json!({})).await;
        drop(self.writer);
        let _ = tokio::time::timeout(Duration::from_secs(5), &mut self.server).await;
    }
}
