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

use serde_json::{Value, json};
use tcl_lsp_server::Backend;
use tokio::io::{
    AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf,
};
use tower_lsp_server::{LspService, Server};

type Reader = BufReader<ReadHalf<DuplexStream>>;
type Writer = WriteHalf<DuplexStream>;

fn install() {
    tcl_registry::install_shipped().expect("install shipped surfaces");
}

async fn send(writer: &mut Writer, message: &Value) {
    let body = message.to_string();
    writer
        .write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
        .await
        .unwrap();
}

async fn read(reader: &mut Reader) -> Value {
    let mut size = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        assert!(!line.is_empty(), "unexpected LSP EOF");
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            size = Some(value.trim().parse::<usize>().unwrap());
        }
    }
    let mut body = vec![0; size.expect("content length")];
    reader.read_exact(&mut body).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn response(reader: &mut Reader, writer: &mut Writer, id: u64, config: &Value) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let message = read(reader).await;
            if message["id"] == id && message.get("method").is_none() {
                return message;
            }
            if message["method"] == "workspace/configuration" {
                let values: Vec<_> = message["params"]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| {
                        if item["section"] != "tclLsp" {
                            return Value::Null;
                        }
                        if let Some(fixture) = config.get("_fixture") {
                            let scope = item["scopeUri"].as_str().unwrap_or("");
                            if scope.trim_end_matches('/') == "file:///proj-a" {
                                return fixture["folder"].clone();
                            }
                            return fixture["global"].clone();
                        }
                        config.clone()
                    })
                    .collect();
                send(
                    writer,
                    &json!({"jsonrpc":"2.0", "id":message["id"], "result":values}),
                )
                .await;
            } else if message.get("method").is_some() && message.get("id").is_some() {
                send(
                    writer,
                    &json!({"jsonrpc":"2.0", "id":message["id"], "result":null}),
                )
                .await;
            }
        }
    })
    .await
    .expect("LSP response")
}

static TRUST_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const TRUST_PACK: &str = r"
speclib folder 1 {
    command folder::strlen {
        arity 1
        arg 0 -role Value
        const_fold -inputs {words} {words ctx} {
            set subject [lindex $words 0]
            if {![string is ascii $subject]} { return }
            fold [string length $subject]
        }
    }
}
";
const TRUST_SOURCE: &str = "proc ::show {} {\n    puts [folder::strlen abcde]\n}\n::show\n";

struct TrustWorkspace(std::path::PathBuf);
impl Drop for TrustWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn trust_workspace(
    initial_trust: Option<&str>,
) -> (
    Reader,
    Writer,
    tokio::task::JoinHandle<()>,
    TrustWorkspace,
    String,
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    install();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-trust-it-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join(".tcl-lsp")).unwrap();
    std::fs::write(root.join(".tcl-lsp/folder.tclspec"), TRUST_PACK).unwrap();
    let file = root.join("app.tcl");
    std::fs::write(&file, TRUST_SOURCE).unwrap();
    let root_uri = tcl_lsp_server::canonical_file_uri(&root)
        .unwrap()
        .to_string();
    let file_uri = tcl_lsp_server::canonical_file_uri(&file)
        .unwrap()
        .to_string();
    let (client, server) = tokio::io::duplex(32768);
    let (server_read, server_write) = tokio::io::split(server);
    let (client_read, mut writer) = tokio::io::split(client);
    let mut reader = BufReader::new(client_read);
    let (service, socket) = LspService::new(Backend::new);
    let task = tokio::spawn(async move {
        Server::new(server_read, server_write, socket)
            .serve(service)
            .await;
    });
    let options = initial_trust.map_or(Value::Null, |trust| json!({"workspaceTrust":trust}));
    let params = json!({"capabilities":{"workspace":{"configuration":true,"workspaceFolders":true}},"rootUri":root_uri,"workspaceFolders":[{"uri":root_uri,"name":"trust"}],"initializationOptions":options});
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":params}),
    )
    .await;
    let _ = response(&mut reader, &mut writer, 1, &json!({})).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
    )
    .await;
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":file_uri,"languageId":"tcl","version":1,"text":TRUST_SOURCE}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "workspace pack did not load"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}})).await;
        let reply = response(&mut reader, &mut writer, id, &json!({})).await;
        if reply["result"]["spec_packs_loaded"]
            .as_array()
            .is_some_and(|packs| packs.iter().any(|pack| pack["name"] == "folder"))
        {
            break;
        }
        id += 1;
        tokio::task::yield_now().await;
    }
    (reader, writer, task, TrustWorkspace(root), file_uri)
}

async fn pack_hook_folds(reader: &mut Reader, writer: &mut Writer, uri: &str, id: u64) -> bool {
    send(writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.optimiseDocument","arguments":[uri,"full"]}})).await;
    let reply = response(reader, writer, id, &json!({})).await;
    assert!(
        reply["result"]["source"].is_string(),
        "optimiser did not answer: {reply}"
    );
    reply["result"]["optimisations"]
        .as_array()
        .is_some_and(|offers| {
            offers
                .iter()
                .any(|offer| offer["code"] == "O129" && offer["replacement"] == "5")
        })
}

async fn await_config_reload(reader: &mut Reader, writer: &mut Writer) {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let message = read(reader).await;
            if message["method"] == "workspace/configuration" {
                let values: Vec<_> = message["params"]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|_| json!({}))
                    .collect();
                send(
                    writer,
                    &json!({"jsonrpc":"2.0","id":message["id"],"result":values}),
                )
                .await;
                break;
            }
            if message.get("method").is_some() && message.get("id").is_some() {
                send(
                    writer,
                    &json!({"jsonrpc":"2.0","id":message["id"],"result":null}),
                )
                .await;
            }
        }
    })
    .await
    .expect("configuration reload");
}

#[tokio::test]
async fn trust_is_granted_by_client_not_synchronised_settings() {
    let _guard = TRUST_TEST_LOCK.lock().await;
    let (mut reader, mut writer, task, _workspace, uri) = trust_workspace(Some("untrusted")).await;
    assert!(!pack_hook_folds(&mut reader, &mut writer, &uri, 200).await);
    for (id, settings) in [
        (201, json!({"tclLsp":{"workspaceTrust":"trusted"}})),
        (202, json!({"tclLsp.workspaceTrust":"trusted"})),
    ] {
        send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":settings}})).await;
        await_config_reload(&mut reader, &mut writer).await;
        assert!(!pack_hook_folds(&mut reader, &mut writer, &uri, id).await);
    }
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{"workspaceTrust":"trusted"}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 203;
    while !pack_hook_folds(&mut reader, &mut writer, &uri, id).await {
        assert!(
            tokio::time::Instant::now() < deadline,
            "trust grant did not activate the hook"
        );
        id += 1;
        tokio::task::yield_now().await;
    }
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{"workspaceTrust":"sometimes"}}})).await;
    await_config_reload(&mut reader, &mut writer).await;
    assert!(pack_hook_folds(&mut reader, &mut writer, &uri, id + 1).await);
    drop(writer);
    task.abort();
}

#[tokio::test]
async fn absent_workspace_trust_is_trusted() {
    let _guard = TRUST_TEST_LOCK.lock().await;
    let (mut reader, mut writer, task, _workspace, uri) = trust_workspace(None).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 200;
    while !pack_hook_folds(&mut reader, &mut writer, &uri, id).await {
        assert!(
            tokio::time::Instant::now() < deadline,
            "default-trusted hook did not activate"
        );
        id += 1;
        tokio::task::yield_now().await;
    }
    drop(writer);
    task.abort();
}
