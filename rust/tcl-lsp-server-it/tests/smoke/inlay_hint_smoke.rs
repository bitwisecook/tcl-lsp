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

//! End-to-end LSP smoke test for `tcl-lsp-server` inlay hints.
//!
//! Drives the server through `tcl_lsp_server::service::LspService` over an in-memory
//! duplex pipe and verifies the **default-off** contract: inlay hints are
//! opt-in, so a request against a document with hintable content (a proc
//! definition plus a call site) still answers with a well-formed empty
//! list — never an error or `null` — until the `inlayParameterHints`
//! feature is explicitly enabled.

use std::time::Duration;

use tcl_lsp_server::Backend;
use tcl_lsp_server::service::{LspService, Server};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// Frame `body` as an LSP `Content-Length: …\r\n\r\n<body>` packet.
fn frame(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Read one LSP-framed JSON message from `reader`, returning the body.
async fn read_frame<R>(reader: &mut BufReader<R>) -> String
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut header = String::new();
    let mut content_length = 0usize;
    loop {
        header.clear();
        let n = reader
            .read_line(&mut header)
            .await
            .expect("reading LSP header");
        assert!(n > 0, "unexpected EOF reading LSP header");
        let trimmed = header.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break; // header / body separator
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse().expect("parsing Content-Length");
        }
    }
    let mut body = vec![0u8; content_length];
    reader
        .read_exact(&mut body)
        .await
        .expect("reading LSP body");
    String::from_utf8(body).expect("UTF-8 LSP body")
}

#[tokio::test]
async fn inlay_hints_default_off_returns_empty_list() {
    crate::install();
    let (client_side, server_side) = tokio::io::duplex(8192);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, mut client_write) = tokio::io::split(client_side);

    let (service, socket) = LspService::new(Backend::new);
    let server = tokio::spawn(async move {
        Server::new(server_read, server_write, socket)
            .serve(service)
            .await;
    });

    let mut reader = BufReader::new(client_read);

    // 1. initialize (no feature overrides → inlay hints default off).
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
    client_write
        .write_all(frame(init).as_bytes())
        .await
        .unwrap();
    let resp = read_frame(&mut reader).await;
    assert!(resp.contains("\"id\":1"), "initialize response: {resp}");
    assert!(
        resp.contains("\"inlayHintProvider\""),
        "expected inlayHintProvider capability: {resp}",
    );

    // 2. initialized notification (drain the server's log reply).
    let initialized = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    client_write
        .write_all(frame(initialized).as_bytes())
        .await
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_millis(500), read_frame(&mut reader)).await;

    // 3. didOpen with a proc definition + call site — hintable content that
    //    *would* yield parameter-name hints if the feature were enabled.
    let did_open = concat!(
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"#,
        r#""uri":"file:///t.tcl","languageId":"tcl","version":1,"#,
        r#""text":"proc add {a b} { expr {$a + $b} }\nadd 1 2\n"}}}"#,
    );
    client_write
        .write_all(frame(did_open).as_bytes())
        .await
        .unwrap();

    // 4. textDocument/inlayHint over the whole document.
    let inlay_req = concat!(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/inlayHint","params":{"#,
        r#""textDocument":{"uri":"file:///t.tcl"},"#,
        r#""range":{"start":{"line":0,"character":0},"end":{"line":2,"character":0}}}}"#,
    );
    client_write
        .write_all(frame(inlay_req).as_bytes())
        .await
        .unwrap();

    // Drain frames until we see id=2 (toss intervening log messages).
    let mut inlay_resp = String::new();
    // Scan to the id=2 response under a deadline, not a fixed frame count:
    // the server interleaves log and diagnostics notifications on the same
    // channel, and how many arrive first is not a contract.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        let Ok(frame_body) = tokio::time::timeout_at(deadline, read_frame(&mut reader)).await
        else {
            break;
        };
        if frame_body.contains("\"id\":2") {
            inlay_resp = frame_body;
            break;
        }
    }
    assert!(
        !inlay_resp.is_empty(),
        "did not receive id=2 inlay response within the deadline",
    );
    // Default-off contract: an empty list, not `null` and not populated hints.
    assert!(
        inlay_resp.contains("\"result\":[]"),
        "expected an empty inlay-hint list while the feature is off, got {inlay_resp}",
    );

    // 5. shutdown / exit so the server task can wind down cleanly.
    let shutdown = r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#;
    client_write
        .write_all(frame(shutdown).as_bytes())
        .await
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_millis(500), read_frame(&mut reader)).await;

    let exit = r#"{"jsonrpc":"2.0","method":"exit","params":null}"#;
    client_write
        .write_all(frame(exit).as_bytes())
        .await
        .unwrap();
    drop(client_write);

    server.abort();
}
