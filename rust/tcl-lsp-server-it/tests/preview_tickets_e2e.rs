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

//! End-to-end LSP tests for analyser / definition preview correctness:
//!
//! * `after 200 {…}` must not raise W001 (an integer time arg is not an
//!   unknown subcommand).
//! * `if {[myCmd [expr {1+1}]]}` must not raise W114 (the nested `[expr]`
//!   is a command argument, not a top-level expression context).
//! * Go-to-definition of a `TclOO` method/constructor parameter must
//!   resolve to the parameter *name*, not the whole method body.
//! * A workspace file that was opened (and showed problems) must keep its
//!   Problems / File-Explorer badge after its editor tab closes: the server
//!   republishes the on-disk file's diagnostics rather than clearing them.
//! * `lassign $point x y z` writes list *elements*, so the targets must
//!   not inherit `lassign`'s `List` return type and fire S100 in `[expr]`.
//! * A member spelling only a workspace pack declares reaches document
//!   symbols, hover and go-to-definition through its row's effect, and the
//!   same row with `-effect configuration` declares nothing.
//!
//! Driven over real JSON-RPC against the `tower-lsp` service.

#![recursion_limit = "256"]

fn install() {
    tcl_registry::install_shipped().expect("install shipped surfaces");
}

use std::time::Duration;

use tcl_lsp_server::Backend;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tower_lsp_server::{LspService, Server};

fn frame(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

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
            break;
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

/// Read a message for the test, answering server requests as they arrive.
async fn read_client_message<R>(
    reader: &mut BufReader<R>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
) -> String
where
    R: tokio::io::AsyncRead + Unpin,
{
    loop {
        let body = read_frame(reader).await;
        let Some(message) = json_rpc_message(&body) else {
            return body;
        };
        let (Some(method), Some(id)) = (message["method"].as_str(), message.get("id")) else {
            return body;
        };
        let response = if method == "workspace/configuration" {
            let items = message["params"]["items"]
                .as_array()
                .expect("workspace/configuration items");
            let settings: Vec<_> = items
                .iter()
                .map(|item| {
                    if item["section"] == "tclLsp" {
                        serde_json::json!({})
                    } else {
                        serde_json::Value::Null
                    }
                })
                .collect();
            serde_json::json!({"jsonrpc":"2.0", "id":id, "result":settings})
        } else {
            serde_json::json!({
                "jsonrpc":"2.0", "id":id,
                "error":{"code":-32601, "message":"Method not found"},
            })
        };
        writer
            .write_all(frame(&response.to_string()).as_bytes())
            .await
            .expect("answering server request");
    }
}

/// Hang guards, never synchronisation. Every wait below ends on the signal it
/// is actually waiting for; the clock is only consulted when the server has
/// stopped talking altogether. Deliberately generous — a CI runner short of
/// CPU must not be mistaken for a wedged server.
const RESPONSE_BACKSTOP: Duration = Duration::from_secs(30);
const ANALYSIS_BACKSTOP: Duration = Duration::from_secs(30);

/// Parse one LSP JSON-RPC message body.
fn json_rpc_message(body: &str) -> Option<serde_json::Value> {
    serde_json::from_str(body).ok()
}

/// Match a response ID from the exact JSON field fragment used by callers.
fn response_has_id(body: &str, id_field: &str) -> bool {
    let Ok(expected_message) =
        serde_json::from_str::<serde_json::Value>(&format!("{{{id_field}}}"))
    else {
        return false;
    };
    let Some(expected_id) = expected_message.get("id") else {
        return false;
    };
    json_rpc_message(body).and_then(|message| message.get("id").cloned())
        == Some(expected_id.clone())
}

/// The response frame carrying `id`, skipping the notifications ahead of it.
///
/// JSON-RPC promises exactly one response per request, so that response *is*
/// the terminal signal and the only thing worth waiting on. How many frames
/// precede it — a `publishDiagnostics` per open document, log messages,
/// refresh requests — is a function of how fast the server happens to be
/// running, so a frame budget is a bet on the server's timing rather than a
/// synchronisation, and a machine short of CPU loses that bet: the reply is
/// still coming, but the budget is already spent. The backstop below only
/// stops a genuinely wedged server from hanging the suite.
async fn read_until_id<R>(
    reader: &mut BufReader<R>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    id: &str,
) -> Option<String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    read_until_id_before(
        reader,
        writer,
        id,
        tokio::time::Instant::now() + RESPONSE_BACKSTOP,
    )
    .await
}

async fn read_until_id_before<R>(
    reader: &mut BufReader<R>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    id: &str,
    deadline: tokio::time::Instant,
) -> Option<String>
where
    R: tokio::io::AsyncRead + Unpin,
{
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match tokio::time::timeout(remaining, read_client_message(reader, writer)).await {
            Ok(body) if response_has_id(&body, id) => return Some(body),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// Wait until the server has published diagnostics for every URI in `uris` —
/// its signal that each `didOpen` has been analysed and indexed.
///
/// This is the barrier a request that depends on an open document needs, and
/// it replaces a fixed settle window. Opening a document always draws exactly
/// one publish for it — `deliver_diagnostics` publishes unconditionally for a
/// push-only client, empty diagnostic set included — so waiting for that
/// publish ends as soon as the work is actually done, where a sleep either
/// wastes the difference or, on a slow machine, expires before the server has
/// finished and hands the next request a document it has not seen.
async fn await_analysed<R>(
    reader: &mut BufReader<R>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    uris: &[&str],
) -> bool
where
    R: tokio::io::AsyncRead + Unpin,
{
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    let mut pending: Vec<&str> = uris.to_vec();
    while !pending.is_empty() {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return false;
        }
        match tokio::time::timeout(remaining, read_client_message(reader, writer)).await {
            Ok(body) => {
                if let Some(message) = json_rpc_message(&body)
                    && message.get("method").and_then(serde_json::Value::as_str)
                        == Some("textDocument/publishDiagnostics")
                    && let Some(uri) = message
                        .pointer("/params/uri")
                        .and_then(serde_json::Value::as_str)
                {
                    pending.retain(|pending_uri| *pending_uri != uri);
                }
            }
            Err(_) => return false,
        }
    }
    true
}

/// Spawn a server, initialize a push-only client, return the reader + writer.
async fn start_session() -> (
    BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    tokio::io::WriteHalf<tokio::io::DuplexStream>,
    tokio::task::JoinHandle<()>,
) {
    let (client_side, server_side) = tokio::io::duplex(32768);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, mut client_write) = tokio::io::split(client_side);
    let (service, socket) = LspService::new(Backend::new);
    let server = tokio::spawn(async move {
        Server::new(server_read, server_write, socket)
            .serve(service)
            .await;
    });
    let mut reader = BufReader::new(client_read);
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
    client_write
        .write_all(frame(init).as_bytes())
        .await
        .unwrap();
    let _ = read_until_id(&mut reader, &mut client_write, "\"id\":1").await;
    let initialized = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    client_write
        .write_all(frame(initialized).as_bytes())
        .await
        .unwrap();
    (reader, client_write, server)
}

async fn did_open(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    uri: &str,
    text: &str,
) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    let msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"tcl","version":1,"text":"{escaped}"}}}}}}"#,
    );
    writer.write_all(frame(&msg).as_bytes()).await.unwrap();
    text.to_owned()
}

async fn did_close(writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>, uri: &str) {
    let msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didClose","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#,
    );
    writer.write_all(frame(&msg).as_bytes()).await.unwrap();
}

/// The next `publishDiagnostics` frame for `uri`.
///
/// Waits for the publish instead of collecting whatever turns up inside a
/// fixed window. The publish is a wake-up signal, not source/config
/// completion: open-document callers also require the exact current report.
/// A missing publish is an error, so negative assertions cannot treat a
/// timeout as an empty diagnostic set. The closed-document caller uses this
/// only to require the post-close publication and still asserts its expected
/// positive diagnostic.
async fn published_codes(
    reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    uri: &str,
) -> Result<String, String> {
    published_codes_before(
        reader,
        writer,
        uri,
        tokio::time::Instant::now() + ANALYSIS_BACKSTOP,
    )
    .await
}

/// Wait for the open document's publish, then query the existing publisher
/// owner for that exact client-authored source and version. A notification is
/// only the wake-up signal; only a complete matching report supplies findings.
async fn current_published_codes(
    reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    uri: &str,
    version: i32,
    source: &str,
) -> Result<String, String> {
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    published_codes_before(reader, writer, uri, deadline).await?;

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "current diagnostics exceeded {ANALYSIS_BACKSTOP:?}: {uri}"
            ));
        }
        let id = "preview-current-diagnostics";
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "workspace/executeCommand",
            "params": {
                "command": "tcl-lsp.currentDiagnostics",
                "arguments": [{"uri": uri, "version": version, "source": source}],
            },
        })
        .to_string();
        writer
            .write_all(frame(&request).as_bytes())
            .await
            .map_err(|error| format!("sending current-diagnostics request failed: {error}"))?;
        let response = read_until_id_before(
            reader,
            writer,
            r#""id":"preview-current-diagnostics""#,
            deadline,
        )
        .await
        .ok_or_else(|| {
            format!("current-diagnostics request exceeded {ANALYSIS_BACKSTOP:?}: {uri}")
        })?;
        let response = json_rpc_message(&response)
            .ok_or_else(|| "current-diagnostics response was not valid JSON-RPC JSON".to_owned())?;
        if let Some(error) = response.get("error") {
            return Err(format!("current-diagnostics request failed: {error}"));
        }
        let report = response
            .get("result")
            .ok_or_else(|| "current-diagnostics response lacked a result".to_owned())?;
        match report.get("status").and_then(serde_json::Value::as_str) {
            Some("complete") => {
                if report.get("uri").and_then(serde_json::Value::as_str) != Some(uri)
                    || report.get("version").and_then(serde_json::Value::as_i64)
                        != Some(i64::from(version))
                    || report.get("source").and_then(serde_json::Value::as_str) != Some(source)
                {
                    return Err(format!(
                        "current-diagnostics response did not match its request: {report}"
                    ));
                }
                for field in ["dialectId", "revision", "inputsEpoch", "resultId"] {
                    if report
                        .get(field)
                        .and_then(serde_json::Value::as_str)
                        .is_none_or(str::is_empty)
                    {
                        return Err(format!(
                            "current-diagnostics response lacks {field}: {report}"
                        ));
                    }
                }
                let diagnostics = report
                    .get("diagnostics")
                    .and_then(serde_json::Value::as_array)
                    .ok_or_else(|| {
                        format!("complete current-diagnostics response lacks diagnostics: {report}")
                    })?;
                let _: Vec<tower_lsp_server::ls_types::Diagnostic> = serde_json::from_value(
                    serde_json::Value::Array(diagnostics.clone()),
                )
                .map_err(|error| {
                    format!("current-diagnostics returned malformed diagnostics: {error}")
                })?;
                return Ok(serde_json::Value::Array(diagnostics.clone()).to_string());
            }
            Some("unavailable")
                if matches!(
                    report.get("reason").and_then(serde_json::Value::as_str),
                    Some("pending" | "stale")
                ) =>
            {
                tokio::time::sleep(
                    Duration::from_millis(2)
                        .min(deadline.saturating_duration_since(tokio::time::Instant::now())),
                )
                .await;
            }
            _ => {
                return Err(format!(
                    "current-diagnostics is unavailable for {uri}: {report}"
                ));
            }
        }
    }
}

async fn published_codes_before(
    reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    uri: &str,
    deadline: tokio::time::Instant,
) -> Result<String, String> {
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "timed out waiting for publishDiagnostics for {uri}"
            ));
        }
        match tokio::time::timeout(remaining, read_client_message(reader, writer)).await {
            Ok(body)
                if json_rpc_message(&body).is_some_and(|message| {
                    message.get("method").and_then(serde_json::Value::as_str)
                        == Some("textDocument/publishDiagnostics")
                        && message
                            .pointer("/params/uri")
                            .and_then(serde_json::Value::as_str)
                            == Some(uri)
                }) =>
            {
                return Ok(body);
            }
            Ok(_) => {}
            Err(_) => {
                return Err(format!(
                    "timed out waiting for publishDiagnostics for {uri}"
                ));
            }
        }
    }
}

#[tokio::test]
async fn after_integer_ms_is_not_flagged_w001_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = "after 200 {puts \"Hello world!\"}\n";
    did_open(&mut writer, "file:///after.tcl", source).await;
    let diags = current_published_codes(&mut reader, &mut writer, "file:///after.tcl", 1, source)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W001"),
        "after-integer must not raise W001 (#720): {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// Removes its directory when dropped, including when the test panics.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn closed_on_disk_file_retains_diagnostics_badge_e2e() {
    crate::install();
    // Opening a file surfaces its problems; closing the editor tab must NOT
    // wipe them — the file is still on disk and part of the workspace, so the
    // server republishes its on-disk diagnostics so the File-Explorer badge and
    // Problems entry survive the close.
    let dir = std::env::temp_dir().join(format!("tcl-lsp-865-e2e-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("retain.tcl");
    // `y` is set but never read → W211.
    let src = "proc foo {} { set y 1 }\n";
    std::fs::write(&path, src).unwrap();
    // A canonical file URI so the client's didOpen/didClose and the server's
    // on-disk re-read agree on the same path.
    let uri = tcl_lsp_server::canonical_file_uri(&path)
        .expect("temporary test path must have a canonical file URI")
        .to_string();

    let (mut reader, mut writer, server) = start_session().await;
    did_open(&mut writer, &uri, src).await;
    let opened = current_published_codes(&mut reader, &mut writer, &uri, 1, src)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        opened.contains("W211"),
        "the open file should surface W211 first: {opened}",
    );

    // Close the tab; the file stays on disk.
    did_close(&mut writer, &uri).await;
    let after_close = published_codes(&mut reader, &mut writer, &uri)
        .await
        .expect("server must publish diagnostics before the analysis backstop");
    assert!(
        after_close.contains("publishDiagnostics") && after_close.contains("W211"),
        "#865: a closed on-disk file must retain its W211 badge, not be cleared: {after_close:?}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn nested_expr_in_command_sub_is_not_flagged_w114_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///w114.tcl",
        "proc myCmd {a} {return $a}\nif {[myCmd [expr {1 + 1}]]} {puts hi}\n",
    )
    .await;
    let diags = current_published_codes(&mut reader, &mut writer, "file:///w114.tcl", 1, &source)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W114"),
        "nested [expr] inside a command sub must not raise W114 (#726): {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn lassign_targets_not_flagged_s100_shimmer_e2e() {
    crate::install();
    // `lassign` destructures a list into per-element locals whose intrep is
    // not the `List` the command returns. If the targets were typed LIST,
    // the arithmetic on the last line would fire S100 "variable has list
    // intrep used in arithmetic expression".
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///lassign.tcl",
        "set point [list 1 2 3]\n\
         lassign $point x y z\n\
         set offset [expr {$x + $y + $z}]\n",
    )
    .await;
    let diags =
        current_published_codes(&mut reader, &mut writer, "file:///lassign.tcl", 1, &source)
            .await
            .expect(
                "server must publish complete current diagnostics before the analysis backstop",
            );
    assert!(
        !diags.contains("S100"),
        "lassign targets are list elements, not lists — no S100 shimmer (#867): {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn regexp_capture_not_flagged_s100_shimmer_e2e() {
    crate::install();
    // A `regexp` capture holds a matched substring, not the
    // Int match count the command returns.  Comparing it as a string must not
    // fire S100 "numeric variable used in string comparison".
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///regexp.tcl",
        "set s \"abc\"\n\
         regexp {(.)} $s letter\n\
         if {$letter eq \"a\"} { puts yes }\n",
    )
    .await;
    let diags = current_published_codes(&mut reader, &mut writer, "file:///regexp.tcl", 1, &source)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("S100"),
        "regexp capture is a string, not the Int count — no S100 (#867): {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn method_param_definition_resolves_to_name_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    // Method `m {arg1 arg2}` with `$arg1` used in the body on line 2.
    did_open(
        &mut writer,
        "file:///oo.tcl",
        "oo::class create C {\n    method m {arg1 arg2} {\n        puts $arg1\n    }\n}\n",
    )
    .await;
    // Give diagnostics a moment, then request definition of `$arg1` (line 2,
    // char 15 — inside the `$arg1` usage).
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///oo.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///oo.tcl"},"position":{"line":2,"character":15}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    // The declaration is the parameter name on line 1 (the `method m {arg1 …}`
    // line), not the multi-line body. Assert the result range starts on line 1.
    assert!(
        resp.contains(r#""line":1"#),
        "param definition must point at the name on line 1, not the body (#727): {resp}",
    );
    // And it must NOT be the body span (which would start on line 1 col 25 and
    // end on a later line): the resolved range must be a single-line name span,
    // so the end line is also 1.
    assert!(
        !resp.contains(r#""line":3"#) && !resp.contains(r#""line":2,"character":13"#),
        "param definition must be a name-sized span, not the whole body (#727): {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// Regression for a multi-parameter span bug found by differential audit
/// against real-world code (a `reduce`/`foldl`-style proc): the token-span
/// slice feeding `param_name_spans` was missing the closing `}` a braced
/// param-list token's span never included, so its own outer-brace check
/// silently misfired and swallowed every parameter after the first — only
/// the *first* formal ever got a real declaration span; every later one
/// fell back to whatever span the caller defaulted to.
///
/// The sibling `method_param_definition_resolves_to_name_e2e` test above
/// already used a two-parameter method (`arg1 arg2`) but only ever checked
/// `arg1` — the one parameter this bug never broke — so it passed both
/// before and after the regression was introduced. These tests exist
/// specifically to close that blind spot: every parameter must be checked
/// individually, not just the first.
#[tokio::test]
async fn proc_param_definition_resolves_to_name_for_every_param_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    // `proc reduce {f z xs} { ... }` — 3 formals; check the 2nd and 3rd, each
    // used in the body so go-to-definition has a call site to start from.
    did_open(
        &mut writer,
        "file:///reduce.tcl",
        "proc reduce {f z xs} {\n    puts $z\n    return $xs\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///reduce.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // `$z` usage is on line 1 (`    puts $z`); the 'z' byte (after `$`) is
    // at character 10. 'z' is declared on line 0 at character 15 (`proc
    // reduce {f z xs}`, 0-based: p-r-o-c- -r-e-d-u-c-e- -{-f- -z...). The
    // pre-fix bug resolved this to the *proc name*'s span instead (line 0,
    // character 5, "reduce").
    let req_z = r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///reduce.tcl"},"position":{"line":1,"character":10}}}"#;
    writer.write_all(frame(req_z).as_bytes()).await.unwrap();
    let resp_z = read_until_id(&mut reader, &mut writer, "\"id\":3")
        .await
        .expect("definition response for z");
    assert!(
        resp_z.contains(r#""line":0"#) && resp_z.contains(r#""character":15"#),
        "2nd param 'z' must resolve to its own name (line 0, char 15), \
         not fall back to the proc name: {resp_z}",
    );
    assert!(
        !resp_z.contains(r#""character":5"#),
        "2nd param 'z' must not resolve to the proc name 'reduce' \
         (char 5) — the pre-fix bug's exact wrong answer: {resp_z}",
    );

    // `$xs` usage is on line 2 (`    return $xs`); the 'x' byte (after `$`)
    // is at character 12. 'xs' is declared on line 0 at character 17.
    let req_xs = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///reduce.tcl"},"position":{"line":2,"character":12}}}"#;
    writer.write_all(frame(req_xs).as_bytes()).await.unwrap();
    let resp_xs = read_until_id(&mut reader, &mut writer, "\"id\":4")
        .await
        .expect("definition response for xs");
    assert!(
        resp_xs.contains(r#""line":0"#) && resp_xs.contains(r#""character":17"#),
        "3rd param 'xs' must resolve to its own name (line 0, char 17), \
         not fall back to the proc name or merge with 'z': {resp_xs}",
    );
    assert!(
        !resp_xs.contains(r#""character":15"#) && !resp_xs.contains(r#""character":5"#),
        "3rd param 'xs' must not share 'z's span or fall back to the proc \
         name — before the fix every param past the first collapsed onto \
         the same wrong fallback span: {resp_xs}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn method_param_definition_resolves_to_name_for_second_param_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    // Same source shape as `method_param_definition_resolves_to_name_e2e`,
    // but this time checking `arg2` — the parameter that bug actually broke.
    did_open(
        &mut writer,
        "file:///oo2.tcl",
        "oo::class create C {\n    method m {arg1 arg2} {\n        puts $arg2\n    }\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///oo2.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    // `$arg2` usage is on line 2, character 14 (after `$`).
    let req = r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///oo2.tcl"},"position":{"line":2,"character":14}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":5")
        .await
        .expect("definition response");
    // `arg2` is declared on line 1 (`    method m {arg1 arg2} {`) — the
    // pre-fix bug fell back to `m`'s method-name span instead.
    assert!(
        resp.contains(r#""line":1"#),
        "2nd method param 'arg2' must resolve to its own declaration on \
         line 1, not fall back to the method name or body: {resp}",
    );
    assert!(
        !resp.contains(r#""line":3"#),
        "2nd method param 'arg2' must not resolve to the whole method body: {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn nested_shadow_of_builtin_does_not_leak_across_files_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against tcllib's
    // rest.tcl (`::rest::describe`): a `proc ::set {...}` written *inside*
    // another proc's body — to temporarily intercept `set` calls, then
    // `rename` the builtin back — permanently outranked the real builtin for
    // hover / go-to-definition everywhere in the *workspace*, including an
    // entirely unrelated file that never calls the proc containing the
    // shadow at all.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///shadow_lib.tcl",
        "proc ::demo::describe {} {\n    rename ::set ::_set\n    proc ::set {v val} { ::_set $v $val }\n    rename ::set {}\n    rename ::_set ::set\n}\n",
    )
    .await;
    did_open(
        &mut writer,
        "file:///shadow_main.tcl",
        "set final_check restored\n",
    )
    .await;
    assert!(
        await_analysed(
            &mut reader,
            &mut writer,
            &["file:///shadow_lib.tcl", "file:///shadow_main.tcl"]
        )
        .await,
        "server never published diagnostics for the opened document(s)",
    );

    // `set` in shadow_main.tcl never runs anywhere near `describe` — it is
    // unambiguously the builtin.
    let def_req = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///shadow_main.tcl"},"position":{"line":0,"character":0}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":7")
        .await
        .expect("definition response");
    assert!(
        !def_resp.contains("shadow_lib.tcl"),
        "an unrelated file's nested shadow of `set` must never leak into \
         another file's go-to-definition: {def_resp}",
    );

    let hover_req = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///shadow_main.tcl"},"position":{"line":0,"character":0}}}"#;
    writer.write_all(frame(hover_req).as_bytes()).await.unwrap();
    let hover_resp = read_until_id(&mut reader, &mut writer, "\"id\":8")
        .await
        .expect("hover response");
    assert!(
        hover_resp.contains("built-in") || hover_resp.contains("Built-in"),
        "hover must describe the real `set` builtin, not the unrelated \
         file's shadow proc: {hover_resp}",
    );
    assert!(
        !hover_resp.contains("::_set"),
        "hover must not surface the shadow proc's body: {hover_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// LSP position `(line, character)` compared lexicographically, matching
/// how a `Range` orders `start`/`end`.
fn pos_le(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    let al = a["line"].as_u64().unwrap_or(0);
    let bl = b["line"].as_u64().unwrap_or(0);
    let ac = a["character"].as_u64().unwrap_or(0);
    let bc = b["character"].as_u64().unwrap_or(0);
    (al, ac) <= (bl, bc)
}

/// Recursively assert every `DocumentSymbol`'s `range` contains each of its
/// own `children`'s `range` — the exact structural invariant a merged
/// `ClassDef` from two unrelated `oo::define $class …` call sites violates
/// (a child method's range lying textually outside its claimed parent's).
fn assert_symbol_ranges_well_nested(symbols: &[serde_json::Value], path: &str) {
    for sym in symbols {
        let name = sym["name"].as_str().unwrap_or("<unnamed>");
        let here = format!("{path}/{name}");
        if let Some(range) = sym.get("range") {
            for child in sym["children"].as_array().into_iter().flatten() {
                let Some(crange) = child.get("range") else {
                    continue;
                };
                assert!(
                    pos_le(&range["start"], &crange["start"])
                        && pos_le(&crange["end"], &range["end"]),
                    "{here}: child {:?} range {crange} escapes parent range {range}",
                    child["name"],
                );
            }
        }
        assert_symbol_ranges_well_nested(
            sym["children"].as_array().map_or(&[][..], Vec::as_slice),
            &here,
        );
    }
}

#[tokio::test]
async fn dynamic_oo_define_targets_never_corrupt_the_document_symbol_tree_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against clay.tcl's
    // `current_class`-based Ensemble DSL: two lexically unrelated procs each
    // write `oo::define $class method ...` with a same-named local `class`,
    // each adding their own method. Before the fix, both calls computed the
    // identical raw-text key `$class`, so the second `oo::define` merged its
    // method into the first's `ClassDef` (and vice versa via the
    // dual-registration into the scope tree) — producing a document symbol
    // whose child method range sat outside its own parent's, a
    // self-contradictory structure checkable from the response alone.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///dynclass.tcl",
        "proc addFoo {} {\n    set class ::A\n    oo::define $class method foo {} { return foo }\n}\n\
         proc addBar {} {\n    set class ::B\n    oo::define $class method bar {} { return bar }\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///dynclass.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    let sym_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///dynclass.tcl"}}}"#;
    writer.write_all(frame(sym_req).as_bytes()).await.unwrap();
    let sym_resp = read_until_id(&mut reader, &mut writer, "\"id\":12")
        .await
        .expect("documentSymbol response");
    let parsed: serde_json::Value =
        serde_json::from_str(&sym_resp).expect("valid JSON documentSymbol response");
    let symbols = parsed["result"].as_array().cloned().unwrap_or_default();
    assert_symbol_ranges_well_nested(&symbols, "");

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn dynamic_namespace_eval_targets_never_cross_resolve_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against irc.tcl's
    // per-connection `namespace eval $name { … }` idiom: two lexically
    // unrelated procs each open a dynamic namespace with a same-named local
    // `name`, each defining their own `helper`. Before the fix both blocks'
    // scope shared the literal text `$name`, so a call inside one script
    // could resolve to the *other* proc's unrelated `helper`.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///dynns.tcl",
        "proc setupA {} {\n    set name connA\n    namespace eval $name {\n        proc helper {} { return A }\n    }\n}\n\
         proc setupB {} {\n    set name connB\n    namespace eval $name {\n        proc helper {} { return B }\n        helper\n    }\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///dynns.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // The `helper` call on line 10 (`        helper`), inside setupB's own
    // dynamic namespace body.
    let def_req = r#"{"jsonrpc":"2.0","id":13,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///dynns.tcl"},"position":{"line":10,"character":10}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":13")
        .await
        .expect("definition response");
    // setupB's own `helper` is declared on line 9, not setupA's on line 3.
    assert!(
        def_resp.contains(r#""line":9"#),
        "the call inside setupB's dynamic namespace must resolve to its \
         own helper on line 9, not setupA's on line 3: {def_resp}",
    );
    assert!(
        !def_resp.contains(r#""line":3"#),
        "must never cross-resolve into the other dynamic namespace's helper: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn interp_handle_eval_isolates_from_a_sibling_interpreter_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against
    // docstrip_util.tcl: `NAME eval { … }` (the interpreter's own object
    // command, `interp create sandbox` binds `sandbox` itself as a callable
    // command) is the far more common real-world spelling of `interp eval
    // NAME { … }`, but was only ever recognised in the literal `interp eval`
    // form — the handle form's body was neither isolated nor walked, so a
    // call inside it fell back to a scope-blind, file-wide "any proc
    // anywhere with this bare name" match. With two separate interpreters
    // each defining their own `helper` — one via literal `interp eval`, one
    // via the handle form — a call inside the handle-form script must
    // resolve to *its own* interpreter's helper, never the other's.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///twointerp.tcl",
        "interp create sandboxA\ninterp create sandboxB\n\
         interp eval sandboxA { proc helper {} { return A } }\n\
         sandboxB eval {\n    proc helper {} { return B }\n    helper\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///twointerp.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // The `helper` call on line 5 (`    helper`), inside sandboxB's own
    // script.
    let def_req = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///twointerp.tcl"},"position":{"line":5,"character":5}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":11")
        .await
        .expect("definition response");
    // sandboxB's own `helper` is declared on line 4, not sandboxA's on
    // line 2.
    assert!(
        def_resp.contains(r#""line":4"#),
        "the call inside sandboxB's script must resolve to sandboxB's own \
         helper on line 4, not sandboxA's on line 2: {def_resp}",
    );
    assert!(
        !def_resp.contains(r#""line":2"#),
        "must never cross-resolve into the other interpreter's helper: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn qualified_namespace_var_definition_resolves_from_anywhere_in_the_file_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against tcllib's
    // defer.tcl (`$::defer::idVar`) / uri.tcl: a fully `::`-qualified
    // variable reference never resolved at all — `lookup_var_in_scope_chain`
    // only special-cased bare names; a qualified name fell through to a
    // literal scope-chain key match that could never hit, since `VarDef`
    // entries are keyed by their bare name inside the namespace's own scope,
    // not by the fully qualified string. Both hover and go-to-definition
    // share that one resolver, so both must pick up the fix.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///qualvar.tcl",
        "namespace eval ::simple {\n    variable v \"hello\"\n}\nputs $::simple::v\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///qualvar.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // Cursor on `v` inside `$::simple::v` (line 3, char 16).
    let def_req = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///qualvar.tcl"},"position":{"line":3,"character":16}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":9")
        .await
        .expect("definition response");
    // `v` is declared on line 1 (`    variable v "hello"`), character 13.
    assert!(
        def_resp.contains(r#""line":1"#) && def_resp.contains(r#""character":13"#),
        "a fully-qualified $::simple::v must resolve to the namespace's \
         `variable v` declaration on line 1: {def_resp}",
    );

    let hover_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///qualvar.tcl"},"position":{"line":3,"character":16}}}"#;
    writer.write_all(frame(hover_req).as_bytes()).await.unwrap();
    let hover_resp = read_until_id(&mut reader, &mut writer, "\"id\":10")
        .await
        .expect("hover response");
    assert!(
        hover_resp.contains("Variable"),
        "hover must also resolve the qualified variable, sharing the same \
         resolver as go-to-definition: {hover_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn apply_lambda_param_definition_resolves_to_name_for_second_param_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    // `apply {{a b} {...}} args...` — an inline lambda; the 3rd
    // `param_name_spans` call site the same bug affected. Must be a
    // top-level statement: `apply` is only specially recognised as the head
    // of its own command, not nested inside another command substitution
    // (e.g. `puts [apply ...]` walks `{a b}` as an ordinary nested command
    // instead, per the existing `apply {dir {...}}`-style tests).
    did_open(
        &mut writer,
        "file:///apply.tcl",
        "apply {{a b} {return $b}} 1 2\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///apply.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    // `$b` usage is at line 0, character 22 (after `$`, inside the lambda body).
    let req = r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///apply.tcl"},"position":{"line":0,"character":22}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":6")
        .await
        .expect("definition response");
    // `b` is declared at character 10 (`apply {{a b} ...`, 0-based).
    assert!(
        resp.contains(r#""character":10"#),
        "lambda's 2nd param 'b' must resolve to its own name (char 10): {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `rename OLD NEW` must not treat either argument as unconditionally
/// dynamic (no binding recorded) just because it contains `$`/`[`, when the
/// value is a compile-time constant. `set old ::foo_impl; rename $old
/// ::foo` is the simplest such case; go-to-definition on the resulting
/// `::foo` call must not return an empty result.
#[tokio::test]
async fn dynamic_but_resolvable_rename_definition_follows_the_move_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///rename.tcl",
        "proc ::foo_impl {} { return \"impl body\" }\nset old ::foo_impl\nrename $old ::foo\nputs [::foo]\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///rename.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    // `::foo` in `puts [::foo]` (line 3, char 7) — reached only through a
    // dynamic-but-constant-foldable `rename $old ::foo`.
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///rename.tcl"},"position":{"line":3,"character":7}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        !resp.contains(r#""result":[]"#) && !resp.contains(r#""result":null"#),
        "definition through a resolvable dynamic rename must not be empty: {resp}",
    );
    assert!(
        resp.contains(r#""line":0"#),
        "must resolve to ::foo_impl's declaration on line 0: {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TN: a rename argument that is
/// dynamic and genuinely unresolvable (piped through `gets`, never a
/// tracked compile-time constant) must still abstain — no false
/// go-to-definition claim.
#[tokio::test]
async fn genuinely_dynamic_rename_still_abstains_from_definition_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///rename_dynamic.tcl",
        "proc ::foo_impl {} { return \"impl body\" }\nset old [gets stdin]\nrename $old ::foo\nputs [::foo]\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///rename_dynamic.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///rename_dynamic.tcl"},"position":{"line":3,"character":7}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        resp.contains(r#""result":[]"#) || resp.contains(r#""result":null"#),
        "definition through a genuinely-dynamic rename must abstain, not guess: {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// FP: `namespace eval $ns [list namespace unknown
/// $handler]` (the tcllib `namespacex::hook::Set` idiom) installs a
/// per-namespace unknown-command handler, but the `[...]` body is a
/// `Cmd`-kind token — the analyser's body walk must not skip it just
/// because it isn't a literal `{...}`, or a call the handler chain
/// resolves at runtime draws a false W123.
#[tokio::test]
async fn list_wrapped_namespace_unknown_installer_suppresses_w123_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///nsunknown.tcl",
        "proc handler {args} { puts $args }\nnamespace eval ::target [list namespace unknown handler]\nmystery_cmd 1\n",
    )
    .await;
    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///nsunknown.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123"),
        "a resolvable list-wrapped namespace-unknown installer must suppress W123: {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// FP/TP: a bareword call to a sibling `TclOO`
/// method/classmethod/property inside another method's body only
/// actually dispatches when `oo::Helpers::link` exposed it that way;
/// `lookup_class_member`/`class_member_hover_text` must not match
/// unconditionally. `link foo` (constructor) makes `foo` genuinely
/// bareword-callable; without it, the call errors "invalid command
/// name" in real tclsh and go-to-definition/hover must abstain, not
/// guess.
// `rename::method_target_with_access`'s class-body fallback must apply the
// same gate `definition::lookup_class_member` does: the cursor must be on
// the member's own declaration name, or on a bareword `link` really made
// callable. Without that gate the fallback fires on any member-name-shaped
// word inside a class body span — receiver-less, link-gate-less — handing
// an un-linked bareword like `foo` to `cross_file_method_definition`,
// whose answer then depends on hash iteration order (non-deterministic).
#[tokio::test]
async fn class_member_bareword_call_requires_link_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///link.tcl",
        "# tcl-dialect: tcl9.0\noo::class create Widget {\n    method foo {x} { return \"foo-called:$x\" }\n    method bar {} { return [foo 42] }\n}\n",
    )
    .await;
    // tclsh 8.6.18 has no `link` (oo::Helpers::link is 9.0+), so both
    // documents are pinned to tcl9.0. `foo` inside `bar`'s body —
    // line 3, char 28 lands on the `f` of `foo`.
    let def_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///link.tcl"},"position":{"line":3,"character":28}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""result":[]"#) || def_resp.contains(r#""result":null"#),
        "un-linked bareword sibling call must abstain from definition: {def_resp}",
    );
    let hover_req = r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///link.tcl"},"position":{"line":3,"character":28}}}"#;
    writer.write_all(frame(hover_req).as_bytes()).await.unwrap();
    let hover_resp = read_until_id(&mut reader, &mut writer, "\"id\":3")
        .await
        .expect("hover response");
    assert!(
        hover_resp.contains(r#""result":null"#),
        "un-linked bareword sibling call must abstain from hover: {hover_resp}",
    );

    did_open(
        &mut writer,
        "file:///link2.tcl",
        "# tcl-dialect: tcl9.0\noo::class create Widget {\n    constructor {} { link foo }\n    method foo {x} { return \"foo-called:$x\" }\n    method bar {} { return [foo 42] }\n}\n",
    )
    .await;
    // `foo` inside `bar`'s body — now line 4, char 28 (constructor line
    // shifted everything down by one; same column as above, the body
    // text itself is unchanged).
    let def_req2 = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///link2.tcl"},"position":{"line":4,"character":28}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":4")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""line":3"#),
        "linked bareword sibling call must resolve to foo's declaration on line 3: {def_resp2}",
    );
    let hover_req2 = r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///link2.tcl"},"position":{"line":4,"character":28}}}"#;
    writer
        .write_all(frame(hover_req2).as_bytes())
        .await
        .unwrap();
    let hover_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":5")
        .await
        .expect("hover response");
    assert!(
        hover_resp2.contains("**method**") && hover_resp2.contains("Widget::foo"),
        "linked bareword sibling call must resolve hover to foo's declaration: {hover_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `set VAR [interp create ...]` must bind `VAR` to
/// the interpreter it created, so a later dynamic `interp alias $VAR name {}
/// target` / `interp eval $VAR { ... }` pair is not treated as unresolvable —
/// tclsh 9.0 confirms this idiom (a `-safe` sandbox alias-and-eval, the
/// shape tcllib's doctools.tcl uses) actually runs and prints 42, so a
/// spurious "unknown command" must not suppress the definition location for
/// the aliased call.
#[tokio::test]
async fn dynamic_interp_handle_alias_definition_follows_the_tracked_binding_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///dyninterp.tcl",
        "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset s [interp create -safe]\ninterp alias $s greet {} ::app::Helper\ninterp eval $s { greet }\n",
    )
    .await;

    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///dyninterp.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123") && !diags.contains("W140"),
        "tracked binding must not leave a spurious unknown-command or \
         never-created-interpreter warning: {diags}",
    );

    // `greet` inside `interp eval $s { greet }` (line 4, character 17).
    let def_req = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///dyninterp.tcl"},"position":{"line":4,"character":17}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":7")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "greet must resolve through the tracked $s binding to ::app::Helper \
         on line 1, following the cross-domain alias: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: a class's own bound command name
/// (`ActiveRecord find ...` calling its own `classmethod`, and the same
/// call inherited by a non-overriding subclass's own command,
/// `Table find ...`) must resolve — `receiver_instance_class` must
/// recognise a bare word naming a class directly, not only a
/// `$var`/created-instance-command receiver. tclsh 9.0 confirms: both
/// calls print `::ActiveRecord called with arguments: foo bar`.
#[tokio::test]
async fn classmethod_dispatch_on_class_and_inheriting_subclass_resolves_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///activerecord.tcl",
        "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n",
    )
    .await;

    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///activerecord.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123"),
        "unexpected unknown-command: {diags}"
    );

    // `find` in `Table find foo bar` (line 6, character 6) — inherited via
    // ooutil-style classmethod propagation through the superclass MRO.
    let def_req = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///activerecord.tcl"},"position":{"line":6,"character":6}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":8")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "Table find must resolve to ActiveRecord's classmethod find on line 1: {def_resp}",
    );

    // `find` in `ActiveRecord find foo bar` (line 7, character 13) — the
    // declaring class's own call.
    let def_req2 = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///activerecord.tcl"},"position":{"line":7,"character":13}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":9")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""line":1"#),
        "ActiveRecord find must resolve to its own classmethod find on line 1: {def_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP, the `self method` half: stock
/// `TclOO`'s own spelling of a class-level method (`self method NAME ARGS
/// BODY`) lands in `class_methods` because its row's receiver is the type
/// object, and its body is walked. It is NOT inherited by a subclass with no
/// override the way `ooutil`'s `classmethod` is (tclsh 9.0 confirms:
/// `Gadget make` raises `unknown method "make"`).
#[tokio::test]
async fn self_method_dispatch_resolves_but_is_not_inherited_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///widget.tcl",
        "oo::class create Widget {\n    self method make {n} {\n        string length a b c d\n        return \"made $n\"\n    }\n}\noo::class create Gadget {\n    superclass Widget\n}\nWidget make gadget\nGadget make gadget\n",
    )
    .await;

    let diags = current_published_codes(&mut reader, &mut writer, "file:///widget.tcl", 1, &source)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        diags.contains("E003"),
        "the wrong-arity call inside the self-method body must now be walked: {diags}",
    );

    // `make` in `Widget make gadget` (line 9, character 7) resolves to the
    // declaration.
    let def_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///widget.tcl"},"position":{"line":9,"character":7}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":10")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "Widget make must resolve to its own self-method declaration on line 1: {def_resp}",
    );

    // `make` in `Gadget make gadget` (line 10, character 7) must NOT
    // resolve — a plain `self method` is not inherited.
    let def_req2 = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///widget.tcl"},"position":{"line":10,"character":7}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":11")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""result":[]"#) || def_resp2.contains(r#""result":null"#),
        "Gadget make must NOT resolve — self method is not inherited: {def_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `apply {{params} body ns}` runs `body` in
/// `ns`, not the namespace the `apply` call is lexically written inside.
/// tclsh 9.0/8.6 confirm: `real::cleanup` runs, printing "real done". The
/// bareword `cleanup` inside the apply body must resolve there too, not to
/// whichever same-named proc happens to be lexically nearest
/// (`lexical::cleanup`) — the `Scope` subtree `handle_apply_command` builds
/// for `::real` must be reachable by the span-containment walk.
#[tokio::test]
async fn apply_namespace_override_resolves_bareword_to_the_lambdas_own_namespace_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///apply_ns.tcl",
        "namespace eval real {\n    proc cleanup {tag} { puts \"real $tag\" }\n}\nnamespace eval lexical {\n    proc cleanup {tag} { puts \"lexical $tag\" }\n}\napply {{} {cleanup done} ::real}\n",
    )
    .await;

    let diags =
        current_published_codes(&mut reader, &mut writer, "file:///apply_ns.tcl", 1, &source)
            .await
            .expect(
                "server must publish complete current diagnostics before the analysis backstop",
            );
    assert!(
        !diags.contains("W123"),
        "unexpected unknown-command: {diags}"
    );

    // `cleanup` inside the apply body (line 6, character 11).
    let def_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///apply_ns.tcl"},"position":{"line":6,"character":11}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":12")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "cleanup must resolve to real::cleanup on line 1, not lexical::cleanup on line 4: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// A workspace pack declaring a definer of its own: one `mymethod` member
/// whose row says what it declares (`-effect`), and a `create` manufacturer.
fn member_effect_pack(effect: &str) -> String {
    format!(
        "speclib mydefs 1 {{\n\
         \x20   command mydefs::klass {{\n\
         \x20       arity 2\n\
         \x20       arg 1 -role Body\n\
         \x20       body_kind Structural\n\
         \x20       definition_body {{\n\
         \x20           family Snit\n\
         \x20           member mymethod -roles {{0 Name 1 ParamList 2 Body}} -effect {effect}\n\
         \x20           manufacturer create -names-instance-at 1 -constructor-args-from 2\n\
         \x20       }}\n\
         \x20   }}\n\
         }}\n"
    )
}

/// The document the pack's definer is used in: `greet` declared on line 1,
/// called through an instance on line 4.
const MEMBER_EFFECT_DOC: &str = "mydefs::klass Dog {\n    mymethod greet {name} { return \"hi $name\" }\n}\nDog create rex\nrex greet you\n";

/// Start a server rooted at `root`, so it discovers the workspace packs there.
async fn start_session_at(
    root: &std::path::Path,
) -> (
    BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    tokio::io::WriteHalf<tokio::io::DuplexStream>,
    tokio::task::JoinHandle<()>,
) {
    let (client_side, server_side) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, mut client_write) = tokio::io::split(client_side);
    let (service, socket) = LspService::new(Backend::new);
    let server = tokio::spawn(async move {
        Server::new(server_read, server_write, socket)
            .serve(service)
            .await;
    });
    let mut reader = BufReader::new(client_read);
    let root_uri = tcl_lsp_server::canonical_file_uri(root)
        .expect("workspace test path must have a canonical file URI")
        .to_string();
    let init = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"rootUri":"{root_uri}","workspaceFolders":[{{"uri":"{root_uri}","name":"ws"}}],"capabilities":{{}}}}}}"#
    );
    client_write
        .write_all(frame(&init).as_bytes())
        .await
        .unwrap();
    let _ = read_until_id(&mut reader, &mut client_write, "\"id\":1").await;
    let initialized = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    client_write
        .write_all(frame(initialized).as_bytes())
        .await
        .unwrap();
    (reader, client_write, server)
}

/// Poll `tcl-lsp.getEffectiveConfig` until the server reports the `name`
/// pack as loaded — the settle signal for a workspace pack.
async fn await_pack_loaded(
    reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    name: &str,
) -> bool {
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    let mut id = 100;
    while tokio::time::Instant::now() < deadline {
        id += 1;
        let req = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"workspace/executeCommand","params":{{"command":"tcl-lsp.getEffectiveConfig","arguments":[""]}}}}"#
        );
        writer.write_all(frame(&req).as_bytes()).await.unwrap();
        let Some(resp) = read_until_id(reader, writer, &format!("\"id\":{id}")).await else {
            return false;
        };
        let loaded = serde_json::from_str::<serde_json::Value>(&resp)
            .ok()
            .and_then(|v| v["result"]["spec_packs_loaded"].as_array().cloned())
            .is_some_and(|packs| packs.iter().any(|p| p["name"] == name));
        if loaded {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Send `method` for the document at `uri`, positioned at `line`:`character`
/// when given, and return the response frame.
async fn document_request(
    reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    id: u32,
    method: &str,
    uri: &str,
    position: Option<(u32, u32)>,
) -> serde_json::Value {
    let position = position.map_or(String::new(), |(line, character)| {
        format!(r#","position":{{"line":{line},"character":{character}}}"#)
    });
    let req = format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":"{uri}"}}{position}}}}}"#
    );
    writer.write_all(frame(&req).as_bytes()).await.unwrap();
    let resp = read_until_id(reader, writer, &format!("\"id\":{id}"))
        .await
        .unwrap_or_else(|| panic!("no {method} response"));
    serde_json::from_str::<serde_json::Value>(&resp)
        .unwrap_or_else(|e| panic!("{method} response is not JSON ({e}): {resp}"))["result"]
        .clone()
}

/// Every symbol name in a `documentSymbol` result, depth first, with its kind.
fn symbol_names(node: &serde_json::Value, out: &mut Vec<(String, u64)>) {
    for item in node.as_array().into_iter().flatten() {
        if let (Some(name), Some(kind)) = (item["name"].as_str(), item["kind"].as_u64()) {
            out.push((name.to_owned(), kind));
        }
        symbol_names(&item["children"], out);
    }
}

/// Open the member-effect document in a workspace whose pack declares
/// `mymethod` with `effect`, and answer the three providers: the document's
/// symbols, hover on the declared name, and go-to-definition from the call.
async fn member_effect_providers(
    name: &str,
    effect: &str,
) -> (Vec<(String, u64)>, serde_json::Value, serde_json::Value) {
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-member-effect-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let _scratch = Scratch(root.clone());
    std::fs::create_dir_all(root.join(".tcl-lsp")).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    std::fs::write(
        root.join(".tcl-lsp/mydefs.tclspec"),
        member_effect_pack(effect),
    )
    .unwrap();
    let doc = root.join("app.tcl");
    std::fs::write(&doc, MEMBER_EFFECT_DOC).unwrap();
    let uri = tcl_lsp_server::canonical_file_uri(&doc)
        .expect("document test path must have a canonical file URI")
        .to_string();

    let (mut reader, mut writer, server) = start_session_at(&root).await;
    assert!(
        await_pack_loaded(&mut reader, &mut writer, "mydefs").await,
        "the workspace pack was never reported as loaded",
    );
    did_open(&mut writer, &uri, MEMBER_EFFECT_DOC).await;
    assert!(
        await_analysed(&mut reader, &mut writer, &[uri.as_str()]).await,
        "server never published diagnostics for the opened document",
    );
    let mut symbols = Vec::new();
    symbol_names(
        &document_request(
            &mut reader,
            &mut writer,
            20,
            "textDocument/documentSymbol",
            &uri,
            None,
        )
        .await,
        &mut symbols,
    );
    // `greet` in `mymethod greet {name} …` (line 1).
    let hover = document_request(
        &mut reader,
        &mut writer,
        21,
        "textDocument/hover",
        &uri,
        Some((1, 15)),
    )
    .await;
    // `greet` in `rex greet you` (line 4).
    let definition = document_request(
        &mut reader,
        &mut writer,
        22,
        "textDocument/definition",
        &uri,
        Some((4, 6)),
    )
    .await;
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
    let _ = std::fs::remove_dir_all(&root);
    (symbols, hover, definition)
}

/// TP: a member spelling no consumer names reaches every provider through its
/// row. A workspace pack declares a private definer whose one member,
/// `mymethod`, is a callable on the instances; the class outline lists the
/// method it declares, hover on its declared name describes it, and
/// go-to-definition from a call through an instance lands on it — with no
/// edit to the analyser or the providers.
#[tokio::test]
async fn a_pack_declared_member_spelling_reaches_every_provider() {
    crate::install();
    let (symbols, hover, definition) =
        member_effect_providers("callable", "{callable -receiver instance -role method}").await;
    // `SymbolKind::Method` is 6.
    assert!(
        symbols.contains(&("greet".to_owned(), 6)),
        "the outline lists `greet` as a method: {symbols:?}",
    );
    assert!(
        hover.to_string().contains("greet"),
        "hover on the declared name describes the method: {hover}",
    );
    assert!(
        definition.to_string().contains(r#""line":1"#),
        "`rex greet` resolves to the declaration on line 1: {definition}",
    );
}

/// TN: the same member row with `-effect configuration` declares nothing, so
/// no provider sees a method called `greet`.
#[tokio::test]
async fn a_pack_declared_configuration_member_declares_no_method() {
    crate::install();
    let (symbols, _hover, definition) =
        member_effect_providers("configuration", "configuration").await;
    assert!(
        !symbols.iter().any(|(name, _)| name == "greet"),
        "a configuration member declares no method: {symbols:?}",
    );
    assert!(
        !definition.to_string().contains(r#""line":1"#),
        "`rex greet` resolves to nothing: {definition}",
    );
}

#[tokio::test]
async fn opening_and_changing_a_document_updates_symbols() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///document-update.tcl";
    did_open(&mut writer, uri, "proc before {} {}\n").await;
    let request = |id: u32| {
        serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"textDocument/documentSymbol", "params":{"textDocument":{"uri":uri}}}).to_string()
    };
    writer
        .write_all(frame(&request(90)).as_bytes())
        .await
        .unwrap();
    let opened = read_until_id(&mut reader, &mut writer, "\"id\":90")
        .await
        .expect("open symbols");
    assert!(opened.contains("before"), "{opened}");
    let change = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didChange", "params":{"textDocument":{"uri":uri,"version":2}, "contentChanges":[{"text":"proc after {} {}\n"}]}}).to_string();
    writer.write_all(frame(&change).as_bytes()).await.unwrap();
    writer
        .write_all(frame(&request(91)).as_bytes())
        .await
        .unwrap();
    let updated = read_until_id(&mut reader, &mut writer, "\"id\":91")
        .await
        .expect("updated symbols");
    assert!(updated.contains("after"), "{updated}");
    assert!(!updated.contains("before"), "{updated}");
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn selection_range_answers_every_position() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///selection-range.tcl";
    did_open(&mut writer, uri, "set x 1\n").await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":92, "method":"textDocument/selectionRange", "params":{"textDocument":{"uri":uri}, "positions":[{"line":0,"character":4},{"line":99,"character":0},{"line":0,"character":0}]}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":92")
        .await
        .expect("selection ranges");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(
        reply["result"]
            .as_array()
            .expect("selection range array")
            .len(),
        3
    );
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn bigip_irule_pool_reference_has_a_document_link() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///bigip.conf";
    let source = "ltm pool /Common/web_pool { }\nltm rule /Common/r {\nwhen HTTP_REQUEST { pool /Common/web_pool }\n}\n";
    let open = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{"textDocument":{"uri":uri,"languageId":"f5-bigip","version":1,"text":source}}}).to_string();
    writer.write_all(frame(&open).as_bytes()).await.unwrap();
    let request = serde_json::json!({"jsonrpc":"2.0", "id":93, "method":"textDocument/documentLink", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":93")
        .await
        .expect("document links");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let link = reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["tooltip"] == "Go to /Common/web_pool")
        .expect("pool link");
    assert!(link["target"].as_str().unwrap().contains("#L1"), "{link}");
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn proc_lens_resolves_to_show_references_command() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///refs.tcl";
    did_open(&mut writer, uri, "proc helper {} {}\nhelper\nhelper\n").await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":94, "method":"textDocument/codeLens", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":94")
        .await
        .expect("code lenses");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let lens = reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|lens| lens["range"]["start"]["line"] == 0)
        .expect("proc lens");
    let resolve =
        serde_json::json!({"jsonrpc":"2.0", "id":95, "method":"codeLens/resolve", "params":lens})
            .to_string();
    writer.write_all(frame(&resolve).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":95")
        .await
        .expect("resolved lens");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let command = &reply["result"]["command"];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert!(command["title"].as_str().unwrap().contains("references"));
    assert_eq!(command["arguments"][0], uri);
    assert_eq!(command["arguments"][2].as_array().unwrap().len(), 2);
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn all_rich_document_lenses_resolve_to_a_command() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///rich-lenses.tcl";
    let source = "proc helper {} {}\nhelper\noo::class create Base {\n    variable _options\n    constructor {args} { set _options $args }\n    method get {key} { return [dict get $_options $key] }\n    classmethod make {} { return [Base new] }\n    method unused {} { return 0 }\n}\noo::class create Sub {\n    superclass Base\n}\nset b [Base new]\nputs [$b get foo]\nBase make\nset s [Sub new]\n$s get bar\n";
    did_open(&mut writer, uri, source).await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":97, "method":"textDocument/codeLens", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":97")
        .await
        .expect("code lenses");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let lenses = reply["result"].as_array().expect("lenses");
    assert!(lenses.len() >= 4, "{lenses:?}");
    for (index, lens) in lenses.iter().enumerate() {
        let id = 100 + index;
        let request = serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"codeLens/resolve", "params":lens}).to_string();
        writer.write_all(frame(&request).as_bytes()).await.unwrap();
        let reply = read_until_id(&mut reader, &mut writer, &format!("\"id\":{id}"))
            .await
            .expect("resolved lens");
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        let command = reply["result"]["command"]["command"]
            .as_str()
            .expect("resolved command");
        assert!(!command.is_empty(), "{reply}");
    }
    drop(writer);
    server.abort();
}

async fn resolved_member_commands(source: &str, lines: &[u64]) -> Vec<serde_json::Value> {
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///member-lenses.tcl";
    did_open(&mut writer, uri, source).await;
    let request = serde_json::json!({"jsonrpc":"2.0", "id":120, "method":"textDocument/codeLens", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":120")
        .await
        .expect("lenses");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let lenses = reply["result"].as_array().expect("lenses");
    let mut commands = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let lens = lenses
            .iter()
            .find(|lens| lens["range"]["start"]["line"] == *line)
            .expect("member lens");
        let id = 121 + index;
        let request = serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"codeLens/resolve", "params":lens}).to_string();
        writer.write_all(frame(&request).as_bytes()).await.unwrap();
        let reply = read_until_id(&mut reader, &mut writer, &format!("\"id\":{id}"))
            .await
            .expect("resolved lens");
        let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
        commands.push(reply["result"]["command"].clone());
    }
    drop(writer);
    server.abort();
    commands
}

#[tokio::test]
async fn method_lens_resolves_external_dispatch() {
    crate::install();
    let source = "oo::class create Bar {\n   variable _options\n    constructor {args} {\n         set _options $args\n    }\n\n    method get {key} {\n        return [dict get $_options $key]\n    }\n\n}\nset b [Bar new]\nputs [$b get foo]\n";
    let command = &resolved_member_commands(source, &[6]).await[0];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert_eq!(command["title"], "at least 1 reference");
    assert_eq!(command["arguments"][2].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn same_named_method_and_classmethod_have_distinct_lenses() {
    crate::install();
    let source = "oo::class create Factory {\n    method make {} { return 1 }\n    classmethod make {} { return [Factory new] }\n}\nset f [Factory new]\n$f make\nFactory make\n";
    let commands = resolved_member_commands(source, &[1, 2]).await;
    for command in &commands {
        assert_eq!(command["title"], "1 reference");
        assert_eq!(command["arguments"][2].as_array().unwrap().len(), 1);
    }
    assert_ne!(commands[0]["arguments"][2], commands[1]["arguments"][2]);
}

#[tokio::test]
async fn unused_method_lens_remains_clickable() {
    crate::install();
    let command = &resolved_member_commands(
        "oo::class create Solo {\n    method ping {} { return pong }\n}\n",
        &[1],
    )
    .await[0];
    assert_eq!(command["command"], "tcl-lsp.showReferences");
    assert_eq!(command["title"], "0 references");
    assert!(command["arguments"][2].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn same_named_methods_on_distinct_classes_have_distinct_counts() {
    crate::install();
    let source = "oo::class create Bar {\n    method get {} { return 1 }\n}\noo::class create Foo {\n    method get {} { return 2 }\n}\nset b [Bar new]\nputs [$b get]\n";
    let commands = resolved_member_commands(source, &[1, 3]).await;
    assert_eq!(commands[0]["title"], "1 reference");
    assert_eq!(commands[1]["title"], "0 references");
}

#[tokio::test]
async fn inherited_method_lens_counts_subclass_dispatch() {
    crate::install();
    let source = "oo::class create Base {\n    method get {key} { return $key }\n}\noo::class create Sub {\n    superclass Base\n}\nset s [Sub new]\n$s get x\n";
    let command = &resolved_member_commands(source, &[1]).await[0];
    assert_eq!(command["title"], "at least 1 reference");
}

#[tokio::test]
async fn change_to_unopened_document_does_not_publish_symbols() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///missing-document.tcl";
    let change = serde_json::json!({"jsonrpc":"2.0", "method":"textDocument/didChange", "params":{"textDocument":{"uri":uri,"version":5}, "contentChanges":[{"text":"proc phantom {} {}\n"}]}}).to_string();
    writer.write_all(frame(&change).as_bytes()).await.unwrap();
    let request = serde_json::json!({"jsonrpc":"2.0", "id":96, "method":"textDocument/documentSymbol", "params":{"textDocument":{"uri":uri}}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":96")
        .await
        .expect("symbol response");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert!(!reply["result"].to_string().contains("phantom"), "{reply}");
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn closing_a_missing_file_clears_its_published_diagnostics() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///closed-missing-document.tcl";
    let source = "proc foo {} { set unused 1 }\n";
    did_open(&mut writer, uri, source).await;
    // A nonempty push proves the client has a badge to clear. The publisher
    // commits the corresponding pull-cache entry before it sends this push.
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    loop {
        let diagnostics = published_codes_before(&mut reader, &mut writer, uri, deadline)
            .await
            .expect("nonempty open diagnostics");
        if diagnostics.contains("W211") {
            break;
        }
    }
    did_close(&mut writer, uri).await;
    let deadline = tokio::time::Instant::now() + ANALYSIS_BACKSTOP;
    loop {
        let publish = published_codes_before(&mut reader, &mut writer, uri, deadline)
            .await
            .expect("empty close diagnostics");
        let publish: serde_json::Value = serde_json::from_str(&publish).unwrap();
        if publish["params"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
        {
            break;
        }
    }
    let request = serde_json::json!({"jsonrpc":"2.0", "id":98, "method":"workspace/diagnostic", "params":{"previousResultIds":[]}}).to_string();
    writer.write_all(frame(&request).as_bytes()).await.unwrap();
    let reply = read_until_id(&mut reader, &mut writer, "\"id\":98")
        .await
        .expect("workspace diagnostics");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    let reports = reply["result"]["items"]
        .as_array()
        .expect("workspace diagnostic reports");
    assert!(reports.iter().all(|report| report["uri"] != uri), "{reply}");
    drop(writer);
    server.abort();
}
