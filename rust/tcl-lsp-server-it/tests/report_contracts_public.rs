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

use serde_json::{Value, json};
use support::Session;

async fn pull(session: &mut Session, uri: &str) -> Vec<Value> {
    let reply = session
        .request(
            "textDocument/diagnostic",
            json!({"textDocument":{"uri":uri}}),
        )
        .await;
    reply["result"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .clone()
}

async fn configure(session: &mut Session, settings: Value) {
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings":{"tclLsp":settings}}),
        )
        .await;
    let reply = session
        .request(
            "workspace/executeCommand",
            json!({
                "command":"tcl-lsp.getEffectiveConfig","arguments":[]
            }),
        )
        .await;
    assert!(reply.get("error").is_none(), "{reply}");
}

fn matching<'a>(report: &'a [Value], code: &str) -> Vec<&'a Value> {
    report.iter().filter(|item| item["code"] == code).collect()
}

async fn configure_full_optimiser(session: &mut Session, diagnostics: Value) {
    configure(
        session,
        json!({"optimiser":{"profile":"full"},"diagnostics":diagnostics}),
    )
    .await;
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let reply = session
                .request(
                    "workspace/executeCommand",
                    json!({"command":"tcl-lsp.getEffectiveConfig","arguments":[]}),
                )
                .await;
            assert!(reply.get("error").is_none(), "{reply}");
            if reply["result"]["optimiser_profile"] == "full" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("full optimiser profile");
}

#[tokio::test]
async fn configured_default_off_check_and_compiler_optimisation_reach_reports() {
    let mut session = Session::start().await;
    let while_uri = "file:///report-contracts/w242.tcl";
    let while_source = "proc p {x} {while {$x < 10} {}}";
    session.open(while_uri, while_source, "tcl8.6").await;
    complete_diagnostics(&mut session, while_uri, while_source, 1).await;
    let off = pull(&mut session, while_uri).await;
    assert!(matching(&off, "W242").is_empty(), "{off:?}");
    configure_full_optimiser(&mut session, json!({"W242":true})).await;
    session.change(while_uri, while_source, 2).await;
    complete_diagnostics(&mut session, while_uri, while_source, 2).await;
    let on = pull(&mut session, while_uri).await;
    assert!(!matching(&on, "W242").is_empty(), "{on:?}");

    let compiler_uri = "file:///report-contracts/o100.tcl";
    let compiler_source = "if {1} { set x 1 } else { set y 2 }\n";
    session.open(compiler_uri, compiler_source, "tcl8.6").await;
    complete_diagnostics(&mut session, compiler_uri, compiler_source, 1).await;
    let compiler = pull(&mut session, compiler_uri).await;
    assert!(!matching(&compiler, "O100").is_empty(), "{compiler:?}");
    assert!(
        compiler.iter().all(|item| item["source"] == "tcl-lsp"),
        "{compiler:?}"
    );
    session.stop().await;
}

#[tokio::test]
async fn grouped_optimisation_advertises_only_an_intact_pair() {
    let mut session = Session::start().await;
    configure_full_optimiser(&mut session, json!({})).await;
    let uri = "file:///report-contracts/group.tcl";
    let intact = "proc p {y} {\n    set x [llength $y]\n    puts $x\n}\n";
    session.open(uri, intact, "tcl8.6").await;
    complete_diagnostics(&mut session, uri, intact, 1).await;
    let report = pull(&mut session, uri).await;
    let rows = matching(&report, "O127");
    assert_eq!(rows.len(), 2, "{report:?}");
    assert_eq!(rows[0]["data"], rows[1]["data"]);
    for row in rows {
        let data = &row["data"];
        assert!(
            data.get("replacement").is_none() && !data["group"].is_null(),
            "{data}"
        );
        let edits = data["edits"].as_array().expect("whole optimisation group");
        assert_eq!(edits.len(), 2, "{data}");
        assert!(edits.iter().any(|edit| edit["replacement"] == ""), "{data}");
    }
    let suppressed = "proc p {y} {\n    set x [llength $y]\n    # noqa\n    puts $x\n}\n";
    session.change(uri, suppressed, 2).await;
    complete_diagnostics(&mut session, uri, suppressed, 2).await;
    let report = pull(&mut session, uri).await;
    let rows = matching(&report, "O127");
    assert_eq!(rows.len(), 1, "{report:?}");
    assert!(rows[0]["data"].is_null(), "{rows:?}");
    session.stop().await;
}

async fn complete_diagnostics(
    session: &mut Session,
    uri: &str,
    source: &str,
    version: i64,
) -> Vec<Value> {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let reply = session
                .request(
                    "workspace/executeCommand",
                    json!({
                        "command":"tcl-lsp.currentDiagnostics",
                        "arguments":[{"uri":uri,"version":version,"source":source}]
                    }),
                )
                .await;
            assert!(reply.get("error").is_none(), "{reply}");
            if reply["result"]["status"] == "complete" {
                break reply["result"]["diagnostics"]
                    .as_array()
                    .expect("complete report")
                    .clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("complete push diagnostics")
}

#[tokio::test]
async fn lone_cr_irule_has_the_same_current_push_report_and_pull_report() {
    let mut session = Session::start().await;
    configure(&mut session, json!({"xcDiagnostics":{"enabled":true}})).await;
    let uri = "file:///report-contracts/oldmac.irul";
    let source = "when HTTP_REQUEST {\n    # note \r    pool my_pool\n}\n";
    session.open(uri, source, "tcl-irule").await;
    let pushed = complete_diagnostics(&mut session, uri, source, 1).await;
    assert!(!matching(&pushed, "XC100").is_empty(), "{pushed:?}");
    assert_eq!(pushed, pull(&mut session, uri).await);
    session.stop().await;
}

#[tokio::test]
async fn xc_diagnostics_follow_current_source() {
    let mut session = Session::start().await;
    configure(&mut session, json!({"xcDiagnostics":{"enabled":true}})).await;
    let uri = "file:///report-contracts/xc-fresh.irul";
    session
        .open(
            uri,
            "when HTTP_REQUEST {\n    pool my_pool\n}\n",
            "tcl-irule",
        )
        .await;
    let before = pull(&mut session, uri).await;
    assert!(!matching(&before, "XC100").is_empty(), "{before:?}");
    session.change(uri, "when HTTP_REQUEST {}\n", 2).await;
    let edited = pull(&mut session, uri).await;
    assert!(matching(&edited, "XC100").is_empty(), "{edited:?}");
    session.stop().await;
}

#[tokio::test]
async fn saved_decode_diagnostic_uses_the_clients_lone_cr_line_model() {
    use std::{fs, time::SystemTime};

    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("tcl-w107-{}-{stamp}.tcl", std::process::id()));
    let bytes = b"set a 1\rset b 2\rputs \"\xff bad\"\n";
    fs::write(&path, bytes).unwrap();
    let path = fs::canonicalize(path).unwrap();
    let uri = format!("file://{}", path.display());
    let mut session = Session::start().await;
    session
        .open(&uri, "set a 1\rset b 2\rputs \"\u{fffd} bad\"\n", "tcl9.0")
        .await;
    let report = pull(&mut session, &uri).await;
    fs::remove_file(path).unwrap();
    let rows = matching(&report, "W107");
    assert_eq!(rows.len(), 1, "{report:?}");
    assert_eq!(
        rows[0]["range"],
        json!({
            "start":{"line":2,"character":6},"end":{"line":2,"character":7}
        })
    );
    session.stop().await;
}

#[tokio::test]
async fn disabling_decode_warning_does_not_enable_bigip_model_diagnostics() {
    use std::{fs, time::SystemTime};

    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("tcl-w109-{}-{stamp}.conf", std::process::id()));
    let input = "ltm rule /Common/r {\n  when HTTP_REQUEST {\n    pool /Common/missing\n  }\n}\n";
    let bytes: Vec<u8> = input.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(&path, &bytes).unwrap();
    let path = fs::canonicalize(path).unwrap();
    let uri = format!("file://{}", path.display());
    let mut session = Session::start().await;
    session
        .open(&uri, std::str::from_utf8(&bytes).unwrap(), "tcl-bigip")
        .await;
    let on = pull(&mut session, &uri).await;
    assert!(!matching(&on, "W109").is_empty(), "{on:?}");
    assert!(matching(&on, "BIGIP6002").is_empty(), "{on:?}");
    configure(&mut session, json!({"diagnostics":{"W109":false}})).await;
    let off = pull(&mut session, &uri).await;
    fs::remove_file(path).unwrap();
    assert!(off.is_empty(), "{off:?}");
    session.stop().await;
}
