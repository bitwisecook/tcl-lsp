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

use std::time::Duration;
use tcl_lsp_server::Backend;
use tcl_lsp_server::service::{LspService, Server};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

#[path = "preview_tickets_e2e/definitions.rs"]
mod definitions;
#[path = "preview_tickets_e2e/document_features.rs"]
mod document_features;
#[path = "preview_tickets_e2e/dynamic_targets.rs"]
mod dynamic_targets;
#[path = "preview_tickets_e2e/lenses_and_lifecycle.rs"]
mod lenses_and_lifecycle;

fn install() {
    tcl_catalogue::install().expect("install shipped surfaces");
}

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
    did_open_as(writer, "tcl", uri, text).await
}

async fn did_open_as(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    language: &str,
    uri: &str,
    text: &str,
) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    let msg = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"{language}","version":1,"text":"{escaped}"}}}}}}"#,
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
                let _: Vec<ls_types::Diagnostic> = serde_json::from_value(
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

/// A workspace pack declaring a definer of its own: one `mymethod` member
/// whose row says what it declares (`-effect`), and a `create` manufacturer.
fn member_effect_pack(pack_name: &str, effect: &str) -> String {
    format!(
        "speclib {pack_name} 1 {{\n\
         \x20   command {pack_name}::klass {{\n\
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
    intervening: &str,
) -> (Vec<(String, u64)>, serde_json::Value, serde_json::Value) {
    let pack_name = format!("member_effect_{name}");
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-member-effect-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let _scratch = Scratch(root.clone());
    std::fs::create_dir_all(root.join(".tcl-lsp")).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    std::fs::write(
        root.join(format!(".tcl-lsp/{pack_name}.tclspec")),
        member_effect_pack(&pack_name, effect),
    )
    .unwrap();
    let doc = root.join("app.tcl");
    let source = format!(
        "{pack_name}::klass Dog {{\n    mymethod greet {{name}} {{ return \"hi $name\" }}\n}}\nDog create rex\n{intervening}rex greet you\n"
    );
    let call_line = u32::try_from(source.lines().count() - 1).unwrap();
    let uri = tcl_lsp_server::canonical_file_uri(&doc)
        .expect("document test path must have a canonical file URI")
        .to_string();

    let (mut reader, mut writer, server) = start_session_at(&root).await;
    assert!(
        await_pack_loaded(&mut reader, &mut writer, &pack_name).await,
        "the workspace pack was never reported as loaded",
    );
    did_open(&mut writer, &uri, &source).await;
    current_published_codes(&mut reader, &mut writer, &uri, 1, &source)
        .await
        .expect("pack document was never analysed at its open version");
    let result = document_request(
        &mut reader,
        &mut writer,
        20,
        "textDocument/documentSymbol",
        &uri,
        None,
    )
    .await;
    let mut symbols = Vec::new();
    symbol_names(&result, &mut symbols);
    assert!(symbols.iter().any(|(name, _)| name == "Dog"), "{symbols:?}");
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
    // `greet` in `rex greet you`.
    let definition = document_request(
        &mut reader,
        &mut writer,
        22,
        "textDocument/definition",
        &uri,
        Some((call_line, 6)),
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

async fn resolved_member_commands(source: &str, lines: &[u64]) -> Vec<serde_json::Value> {
    let (mut reader, mut writer, server) = start_session().await;
    let uri = "file:///member-lenses.tcl";
    did_open_as(&mut writer, "tcl9.0", uri, source).await;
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
