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

async fn check_provider(feature: &str, enabled: bool, method: &str, params: Value) {
    install();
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
    let config = if feature == "willSaveWaitUntil" {
        if enabled {
            json!({"features":{"hover":false,"willSaveWaitUntil":true}})
        } else {
            json!({"features":{"hover":false}})
        }
    } else {
        json!({"features":{(feature):enabled}})
    };
    let source = if feature == "willSaveWaitUntil" {
        "set    x     1\n"
    } else {
        "proc helper {} {}\nhelper\n"
    };
    send(&mut writer, &json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"capabilities":{"workspace":{"configuration":true}}}})).await;
    let _ = response(&mut reader, &mut writer, 1, &config).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0", "method":"initialized", "params":{}}),
    )
    .await;
    send(&mut writer, &json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{"textDocument":{"uri":"file:///toggle.tcl", "languageId":"tcl", "version":1, "text":source}}})).await;
    send(&mut writer, &json!({"jsonrpc":"2.0", "method":"workspace/didChangeConfiguration", "params":{"settings":{}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{feature} did not settle"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0", "id":id, "method":"workspace/executeCommand", "params":{"command":"tcl-lsp.getEffectiveConfig", "arguments":["file:///toggle.tcl"]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        let settled = if feature == "willSaveWaitUntil" {
            reply["result"]["features"]["hover"] == false
        } else {
            reply["result"]["features"][feature] == enabled
        };
        if settled {
            break;
        }
        id += 1;
        tokio::task::yield_now().await;
    }
    id += 1;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}),
    )
    .await;
    let reply = response(&mut reader, &mut writer, id, &config).await;
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(reply["result"].is_null(), !enabled, "{feature}: {reply}");
    if feature == "willSaveWaitUntil" && enabled {
        assert!(!reply["result"].as_array().unwrap().is_empty(), "{reply}");
    }
    drop(writer);
    task.abort();
}

macro_rules! disabled_test {
    ($name:ident, $feature:literal, $method:literal, $params:expr) => {
        #[tokio::test]
        async fn $name() {
            check_provider($feature, false, $method, $params).await;
        }
    };
}

disabled_test!(
    disabled_semantic_tokens,
    "semanticTokens",
    "textDocument/semanticTokens/full",
    json!({"textDocument":{"uri":"file:///toggle.tcl"}})
);
disabled_test!(
    disabled_code_actions,
    "codeActions",
    "textDocument/codeAction",
    json!({"textDocument":{"uri":"file:///toggle.tcl"},"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"context":{"diagnostics":[]}})
);
disabled_test!(
    disabled_rename,
    "rename",
    "textDocument/rename",
    json!({"textDocument":{"uri":"file:///toggle.tcl"},"position":{"line":0,"character":5},"newName":"do_it"})
);
disabled_test!(
    disabled_document_highlight,
    "documentHighlight",
    "textDocument/documentHighlight",
    json!({"textDocument":{"uri":"file:///toggle.tcl"},"position":{"line":0,"character":5}})
);
disabled_test!(
    disabled_code_lens,
    "codeLens",
    "textDocument/codeLens",
    json!({"textDocument":{"uri":"file:///toggle.tcl"}})
);
disabled_test!(
    disabled_linked_editing,
    "linkedEditingRange",
    "textDocument/linkedEditingRange",
    json!({"textDocument":{"uri":"file:///toggle.tcl"},"position":{"line":0,"character":5}})
);
disabled_test!(
    disabled_call_hierarchy,
    "callHierarchy",
    "textDocument/prepareCallHierarchy",
    json!({"textDocument":{"uri":"file:///toggle.tcl"},"position":{"line":0,"character":5}})
);
disabled_test!(
    disabled_workspace_symbols,
    "workspaceSymbols",
    "workspace/symbol",
    json!({"query":"helper"})
);

#[tokio::test]
async fn enabled_semantic_tokens() {
    check_provider(
        "semanticTokens",
        true,
        "textDocument/semanticTokens/full",
        json!({"textDocument":{"uri":"file:///toggle.tcl"}}),
    )
    .await;
}

async fn effective_features(config: Value, expected: &[(&str, bool)]) -> Value {
    install();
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
    send(&mut writer, &json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"capabilities":{"workspace":{"configuration":true}}}})).await;
    let _ = response(&mut reader, &mut writer, 1, &config).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0", "method":"initialized", "params":{}}),
    )
    .await;
    send(&mut writer, &json!({"jsonrpc":"2.0", "method":"workspace/didChangeConfiguration", "params":{"settings":{}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    let features = loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "configuration did not settle: {config}"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0", "id":id, "method":"workspace/executeCommand", "params":{"command":"tcl-lsp.getEffectiveConfig", "arguments":[""]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        if expected
            .iter()
            .all(|(name, value)| reply["result"]["features"][*name] == *value)
        {
            break reply["result"]["features"].clone();
        }
        id += 1;
        tokio::task::yield_now().await;
    };
    drop(writer);
    task.abort();
    features
}

#[tokio::test]
async fn feature_defaults_and_partial_configuration_are_reported() {
    let features = effective_features(
        json!({"features":{"hover":false,"folding":false}}),
        &[("hover", false), ("folding", false)],
    )
    .await;
    assert_eq!(features["completion"], true);
    assert_eq!(features["inlayTypeHints"], false);
    assert_eq!(features["inlayParameterHints"], false);
    for name in [
        "completion",
        "diagnostics",
        "semanticTokens",
        "codeActions",
        "definition",
        "references",
        "documentSymbols",
        "rename",
        "signatureHelp",
        "workspaceSymbols",
        "callHierarchy",
        "documentLinks",
        "selectionRange",
        "documentHighlight",
        "codeLens",
        "workspaceFileOps",
        "implementation",
        "typeDefinition",
        "declaration",
        "linkedEditingRange",
    ] {
        assert_eq!(features[name], true, "{name}: {features}");
    }
    for name in [
        "inlayTypeHints",
        "inlayParameterHints",
        "xcDiagnostics",
        "crossFileResolution",
    ] {
        assert_eq!(features[name], false, "{name}: {features}");
    }
}

#[tokio::test]
async fn legacy_inlay_alias_and_explicit_override_are_reported() {
    let legacy = effective_features(
        json!({"features":{"inlayHints":true}}),
        &[("inlayTypeHints", true)],
    )
    .await;
    assert_eq!(legacy["inlayParameterHints"], false);
    let explicit = effective_features(
        json!({"features":{"inlayHints":true,"inlayTypeHints":false,"hover":false}}),
        &[("inlayTypeHints", false), ("hover", false)],
    )
    .await;
    assert_eq!(explicit["inlayParameterHints"], false);
}

#[tokio::test]
async fn folder_overlay_controls_effective_features_and_save_formatting() {
    install();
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
    let config = json!({"_fixture":{"global":{"features":{"hover":false,"completion":false}},"folder":{"features":{"hover":true,"selectionRange":false,"willSaveWaitUntil":true},"xcDiagnostics":{"enabled":true}}}});
    send(&mut writer, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"workspace":{"configuration":true,"workspaceFolders":true}},"workspaceFolders":[{"uri":"file:///proj-a","name":"proj-a"}]}})).await;
    let _ = response(&mut reader, &mut writer, 1, &config).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
    )
    .await;
    for uri in ["file:///proj-a/file.tcl", "file:///other/file.tcl"] {
        send(&mut writer, &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"tcl","version":1,"text":"set    x     1\n"}}})).await;
    }
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "folder config did not settle"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.getEffectiveConfig","arguments":["file:///proj-a/file.tcl"]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        let features = &reply["result"]["features"];
        if features["hover"] == true
            && features["completion"] == false
            && features["selectionRange"] == false
            && features["xcDiagnostics"] == true
        {
            assert_eq!(features["definition"], true);
            assert_eq!(features["inlayTypeHints"], false);
            break;
        }
        id += 1;
        tokio::task::yield_now().await;
    }
    for (uri, expected_edits) in [
        ("file:///proj-a/file.tcl", true),
        ("file:///other/file.tcl", false),
    ] {
        id += 1;
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"textDocument/willSaveWaitUntil","params":{"textDocument":{"uri":uri},"reason":1}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        if expected_edits {
            assert!(
                !reply["result"].as_array().expect("format edits").is_empty(),
                "{reply}"
            );
        } else {
            assert!(reply["result"].is_null(), "{reply}");
        }
    }
    drop(writer);
    task.abort();
}

#[tokio::test]
async fn save_formatting_is_opt_in() {
    let params = json!({"textDocument":{"uri":"file:///toggle.tcl"},"reason":1});
    check_provider(
        "willSaveWaitUntil",
        false,
        "textDocument/willSaveWaitUntil",
        params.clone(),
    )
    .await;
    check_provider(
        "willSaveWaitUntil",
        true,
        "textDocument/willSaveWaitUntil",
        params,
    )
    .await;
}

#[tokio::test]
async fn inline_configuration_reaches_effective_settings() {
    install();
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
    let config = json!({});
    send(&mut writer, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"workspace":{"configuration":true}}}})).await;
    let _ = response(&mut reader, &mut writer, 1, &config).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
    )
    .await;
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{"dialect":"tcl9.0","tclLsp.style.nonAscii":"strict","tclLsp.diagnostics.W211":false}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "inline config did not settle"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        let result = &reply["result"];
        if result["dialect"] == "tcl9.0"
            && result["non_ascii_mode"] == "strict"
            && result["disabled_diagnostics"]
                .as_array()
                .is_some_and(|codes| codes.iter().any(|code| code == "W211"))
        {
            break;
        }
        id += 1;
        tokio::task::yield_now().await;
    }
    drop(writer);
    task.abort();
}

async fn applied_report(config: Value) -> Value {
    install();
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
    send(&mut writer, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"workspace":{"configuration":true}}}})).await;
    let _ = response(&mut reader, &mut writer, 1, &config).await;
    send(
        &mut writer,
        &json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
    )
    .await;
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    let report = loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "config did not settle: {config}"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        if reply["result"]["line_length"] == 101 {
            break reply["result"].clone();
        }
        id += 1;
        tokio::task::yield_now().await;
    };
    drop(writer);
    task.abort();
    report
}

#[tokio::test]
async fn nested_flat_and_colliding_configurations_reach_effective_settings() {
    for (config, expected) in [
        (
            json!({"tclLsp":{"style":{"nonAscii":"common"},"formatting":{"lineLength":101}}}),
            "common",
        ),
        (
            json!({"tclLsp.style.nonAscii":"off","tclLsp.formatting.lineLength":101}),
            "off",
        ),
        (
            json!({"style":{"nonAscii":"confusables"},"formatting":{"lineLength":101}}),
            "confusables",
        ),
        (
            json!({"tclLsp":{"style":"x"},"tclLsp.style.nonAscii":"strict","tclLsp.formatting.lineLength":101}),
            "strict",
        ),
    ] {
        let report = applied_report(config).await;
        assert_eq!(report["non_ascii_mode"], expected, "{report}");
    }
    let report =
        applied_report(json!({"style":{"nonAscii":"bogus"},"formatting":{"lineLength":101}})).await;
    assert!(report["non_ascii_mode"].is_null(), "{report}");
    let report = applied_report(json!({"tclLsp.features":false,"tclLsp.features.semanticTokens":false,"tclLsp.formatting.lineLength":101})).await;
    assert_eq!(report["features"]["semanticTokens"], false, "{report}");
    let report = applied_report(json!({"tclLsp.optimiser":true,"tclLsp.optimiser.enabled":false,"tclLsp.formatting.lineLength":101})).await;
    assert_eq!(report["optimiser_enabled"], false, "{report}");
}

#[tokio::test]
async fn environment_notice_setting_accepts_supported_payload_shapes() {
    for config in [
        json!({"tclLsp":{"notifications":{"environmentKind":false},"formatting":{"lineLength":101}}}),
        json!({"notifications":{"environmentKind":false},"formatting":{"lineLength":101}}),
        json!({"tclLsp.notifications.environmentKind":false,"tclLsp.formatting.lineLength":101}),
    ] {
        let report = applied_report(config).await;
        assert_eq!(report["notifications_environment_kind"], false, "{report}");
    }
    let report = applied_report(
        json!({"notifications":{"environmentKind":"no"},"formatting":{"lineLength":101}}),
    )
    .await;
    assert_eq!(report["notifications_environment_kind"], true, "{report}");
}
