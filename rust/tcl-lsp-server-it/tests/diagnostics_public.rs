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

async fn diagnostics(source: &str, language: &str, config: Value) -> Vec<Value> {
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
    if config["diagnostics"]["IRULE3001"] == false || config["features"]["hover"] == false {
        send(&mut writer, &json!({"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{}}})).await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut config_id = 1000;
        loop {
            assert!(
                tokio::time::Instant::now() < deadline,
                "diagnostic config did not settle"
            );
            send(&mut writer, &json!({"jsonrpc":"2.0","id":config_id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}})).await;
            let reply = response(&mut reader, &mut writer, config_id, &config).await;
            let settled = if config["diagnostics"]["IRULE3001"] == false {
                reply["result"]["disabled_diagnostics"]
                    .as_array()
                    .is_some_and(|codes| codes.iter().any(|code| code == "IRULE3001"))
            } else {
                reply["result"]["features"]["hover"] == false
            };
            if settled {
                break;
            }
            config_id += 1;
            tokio::task::yield_now().await;
        }
    }
    let uri = "file:///diagnostics-public.tcl";
    send(&mut writer, &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":language,"version":1,"text":source}}})).await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut id = 10;
    let result = loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "current diagnostics did not settle"
        );
        send(&mut writer, &json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"tcl-lsp.currentDiagnostics","arguments":[{"uri":uri,"version":1,"source":source}]}})).await;
        let reply = response(&mut reader, &mut writer, id, &config).await;
        if reply["result"]["status"] == "complete" {
            break reply["result"]["diagnostics"]
                .as_array()
                .expect("diagnostics array")
                .clone();
        }
        assert!(
            matches!(
                reply["result"]["reason"].as_str(),
                Some("pending" | "stale")
            ),
            "{reply}"
        );
        id += 1;
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    };
    drop(writer);
    task.abort();
    result
}

fn has_code(diagnostics: &[Value], code: &str) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic["code"] == code)
}

#[tokio::test]
async fn irules_taint_finding_is_suppressed_by_per_check_config() {
    let source = "set u [HTTP::uri]\nHTTP::respond 200 content $u\n";
    let baseline = diagnostics(source, "f5-irules", json!({})).await;
    assert!(has_code(&baseline, "IRULE3001"), "{baseline:?}");
    let filtered = diagnostics(
        source,
        "f5-irules",
        json!({"diagnostics":{"IRULE3001":false}}),
    )
    .await;
    assert!(!has_code(&filtered, "IRULE3001"), "{filtered:?}");
}

#[tokio::test]
async fn style_findings_reach_the_client() {
    let source = format!("{}  \r\nputs ok\r\n", "x".repeat(130));
    let report = diagnostics(&source, "tcl", json!({})).await;
    for code in ["W111", "W112", "W118"] {
        assert!(has_code(&report, code), "{code}: {report:?}");
    }
    assert!(
        report
            .iter()
            .all(|diagnostic| diagnostic["source"] == "tcl-lsp"),
        "{report:?}"
    );
}

#[tokio::test]
async fn expression_hint_and_warning_follow_their_own_configuration() {
    let source = "set y [expr $a + $b]\n";
    let on = diagnostics(source, "tcl", json!({})).await;
    assert!(has_code(&on, "W100") && has_code(&on, "O111"), "{on:?}");
    let no_optimiser = diagnostics(
        source,
        "tcl",
        json!({"features":{"hover":false},"optimiser":{"enabled":false}}),
    )
    .await;
    assert!(
        has_code(&no_optimiser, "W100") && !has_code(&no_optimiser, "O111"),
        "{no_optimiser:?}"
    );
    let no_warning = diagnostics(
        source,
        "tcl",
        json!({"features":{"hover":false},"diagnostics":{"W100":false}}),
    )
    .await;
    assert!(
        !has_code(&no_warning, "W100") && has_code(&no_warning, "O111"),
        "{no_warning:?}"
    );
    let marked = diagnostics("# noqa: W100\nset y [expr $a + $b]\n", "tcl", json!({})).await;
    assert!(
        !has_code(&marked, "W100") && has_code(&marked, "O111"),
        "{marked:?}"
    );
}

#[tokio::test]
async fn xc_diagnostics_are_opt_in_and_limited_to_irules() {
    let source = "when HTTP_REQUEST {\n    pool my_pool\n}";
    let off = diagnostics(source, "f5-irules", json!({})).await;
    assert!(
        !off.iter().any(|diagnostic| diagnostic["code"]
            .as_str()
            .is_some_and(|code| code.starts_with("XC"))),
        "{off:?}"
    );
    let config = json!({"features":{"hover":false,"xcDiagnostics":true}});
    let on = diagnostics(source, "f5-irules", config.clone()).await;
    assert!(has_code(&on, "XC100"), "{on:?}");
    assert!(
        on.iter()
            .all(|diagnostic| diagnostic["source"] == "tcl-lsp"),
        "{on:?}"
    );
    let filtered = diagnostics(
        source,
        "f5-irules",
        json!({"features":{"hover":false,"xcDiagnostics":true},"diagnostics":{"XC100":false}}),
    )
    .await;
    assert!(!has_code(&filtered, "XC100"), "{filtered:?}");
    let tcl_source = format!("# tcl-dialect: tcl9.0\n{source}");
    let tcl = diagnostics(&tcl_source, "tcl", config).await;
    assert!(
        !tcl.iter().any(|diagnostic| diagnostic["code"]
            .as_str()
            .is_some_and(|code| code.starts_with("XC"))),
        "{tcl:?}"
    );
}

#[tokio::test]
async fn lone_cr_terminates_commands_and_preserves_style_line_numbers() {
    let report = diagnostics("# note \rset zz 1\nputs $zz\n", "tcl", json!({})).await;
    assert!(!has_code(&report, "W210"), "{report:?}");
    assert!(has_code(&report, "W118"), "{report:?}");
    let report = diagnostics("set a 1\rset b 2   \rputs \"$a$b\"\r", "tcl", json!({})).await;
    let whitespace = report
        .iter()
        .find(|diagnostic| diagnostic["code"] == "W112")
        .expect("trailing whitespace");
    assert_eq!(whitespace["range"]["start"]["line"], 1, "{whitespace}");
}

#[tokio::test]
async fn style_line_length_changes_w111() {
    let source = "set x 1234567890\n";
    let baseline = diagnostics(source, "tcl", json!({})).await;
    assert!(!has_code(&baseline, "W111"), "{baseline:?}");
    let configured = diagnostics(
        source,
        "tcl",
        json!({"features":{"hover":false},"style":{"lineLength":8}}),
    )
    .await;
    assert!(has_code(&configured, "W111"), "{configured:?}");
}
