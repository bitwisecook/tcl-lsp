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
use support::Session;
use tcl_lsp_server_it::readonly_reports_support as support;

async fn execute(session: &mut Session, name: &str, arguments: Value) -> Value {
    session
        .request(
            "workspace/executeCommand",
            json!({"command":name,"arguments":arguments}),
        )
        .await
}

async fn execute_current_transform(session: &mut Session, arguments: Value) -> Value {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let response = tokio::time::timeout_at(
            deadline,
            execute(session, "tcl-lsp.insertPackageRequire", arguments.clone()),
        )
        .await
        .expect("package transform deadline");
        if response.pointer("/error/code").and_then(Value::as_i64) != Some(-32801) {
            assert!(response.get("error").is_none(), "{response}");
            let mut receipt = response["result"]["editReceipt"].clone();
            receipt["replacement"] = response["result"]["source"].clone();
            let validation = execute(
                session,
                "tcl-lsp.validateDocumentTransform",
                json!([receipt]),
            )
            .await;
            assert!(validation.get("error").is_none(), "{validation}");
            if validation["result"] == true {
                return response;
            }
            assert_eq!(validation["result"], false, "{validation}");
        }
        assert!(tokio::time::Instant::now() < deadline, "{response}");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn package_authoring_requires_snapshot_and_preserves_unicode_value() {
    let mut session = Session::start().await;
    for method in [
        "tcl-lsp/specPacksReloaded",
        "workspace/foldingRange/refresh",
    ] {
        session
            .wait_for_message(method, |message| message["method"] == method)
            .await;
    }
    let uri = "file:///package-authoring-public.tcl";
    let source = "package require {a b}\nputs done\n";
    session.open(uri, source, "tcl8.6").await;
    let snapshot = json!({"uri":uri,"version":1,"source":source});
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let current = execute(
            &mut session,
            "tcl-lsp.currentDiagnostics",
            json!([snapshot]),
        )
        .await;
        assert!(current.get("error").is_none(), "{current}");
        if current["result"]["status"] == "complete" {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{current}");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let duplicate = execute_current_transform(&mut session, json!([snapshot, "a b"])).await;
    assert_eq!(duplicate["result"]["source"], source, "{duplicate}");
    assert_eq!(duplicate["result"]["alreadyRequired"], true);
    let unicode = execute_current_transform(&mut session, json!([snapshot, "café"])).await;
    assert_eq!(
        unicode["result"]["source"], "package require {a b}\npackage require café\nputs done\n",
        "{unicode}"
    );
    let mut forged = unicode["result"]["editReceipt"].clone();
    forged["replacement"] = json!("puts forged");
    let validation = execute(
        &mut session,
        "tcl-lsp.validateDocumentTransform",
        json!([forged]),
    )
    .await;
    assert_eq!(validation["result"], false, "{validation}");
    let legacy = execute(
        &mut session,
        "tcl-lsp.insertPackageRequire",
        json!([uri, "owned"]),
    )
    .await;
    assert!(legacy["result"].is_null(), "{legacy}");
    let stale = execute(
        &mut session,
        "tcl-lsp.insertPackageRequire",
        json!([{"uri":uri,"version":0,"source":source},"owned"]),
    )
    .await;
    assert!(stale.get("error").is_some(), "{stale}");
    session.stop().await;
}

#[tokio::test]
async fn cross_file_navigation_keeps_a_virtual_workspace_scheme() {
    for root in ["vscode-vfs://github/owner/repo", "vscode-test-web://mount"] {
        let mut session = Session::start().await;
        let lib = format!("{root}/lib/crossFileDefLib.tcl");
        let caller = format!("{root}/crossFileCaller.tcl");
        session
            .open(&lib, "proc libtest {a} {\n    return $a\n}\n", "tcl8.6")
            .await;
        session
            .open(&caller, "set x [libtest 1]\nlibtest 2\n", "tcl8.6")
            .await;
        let response = session
            .request(
                "textDocument/definition",
                json!({"textDocument":{"uri":caller},"position":{"line":1,"character":2}}),
            )
            .await;
        let result = &response["result"];
        let location = match result {
            Value::Array(rows) => rows.first().unwrap(),
            Value::Object(_) => result,
            _ => panic!("missing definition: {response}"),
        };
        assert_eq!(location["uri"], lib, "{response}");
        assert_eq!(location["range"]["start"]["line"], 0);
        let refs = session.request("textDocument/references", json!({"textDocument":{"uri":caller},"position":{"line":1,"character":2},"context":{"includeDeclaration":true}})).await;
        let refs = refs["result"].as_array().unwrap();
        assert!(refs.iter().any(|row| row["uri"] == lib));
        assert_eq!(refs.iter().filter(|row| row["uri"] == caller).count(), 2);
        assert!(
            refs.iter()
                .all(|row| !row["uri"].as_str().unwrap().starts_with("file:"))
        );
        session.stop().await;
    }
}

#[tokio::test]
async fn package_authoring_ledger_keeps_actual_result_issuer_and_source_revision() {
    let mut first = Session::start().await;
    let mut second = Session::start().await;
    let uri = "file:///package-authoring-issuer-public.tcl";
    let source = "#! interpreter 😀\nputs café\n";
    first.open(uri, source, "tcl8.6").await;
    second.open(uri, source, "tcl8.6").await;
    let args = json!([{"uri":uri,"version":1,"source":source},"café"]);
    let one = execute(&mut first, "tcl-lsp.insertPackageRequire", args.clone()).await;
    let two = execute(&mut second, "tcl-lsp.insertPackageRequire", args).await;
    assert_eq!(
        one["result"]["source"], "#! interpreter 😀\npackage require café\nputs café\n",
        "{one}"
    );
    for (session, own, foreign) in [(&mut first, &one, &two), (&mut second, &two, &one)] {
        for (result, expected) in [(own, true), (foreign, false)] {
            let mut receipt = result["result"]["editReceipt"].clone();
            receipt["replacement"] = result["result"]["source"].clone();
            assert_eq!(
                execute(
                    session,
                    "tcl-lsp.validateDocumentTransform",
                    json!([receipt])
                )
                .await["result"],
                expected
            );
        }
    }
    let mut forged = one["result"]["editReceipt"].clone();
    forged["replacement"] = json!("package require different\n");
    assert_eq!(
        execute(
            &mut first,
            "tcl-lsp.validateDocumentTransform",
            json!([forged])
        )
        .await["result"],
        false
    );
    first.stop().await;
    second.stop().await;
}
