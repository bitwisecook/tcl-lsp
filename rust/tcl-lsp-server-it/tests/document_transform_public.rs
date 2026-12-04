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

use std::time::Duration;

use serde_json::{Value, json};
use support::Session;

async fn command(session: &mut Session, name: &str, argument: Value) -> Value {
    session
        .request(
            "workspace/executeCommand",
            json!({"command":name,"arguments":[argument]}),
        )
        .await
}

async fn transform_current(
    session: &mut Session,
    name: &str,
    uri: &str,
    version: i32,
    source: &str,
) -> Value {
    let snapshot = json!({"uri":uri,"version":version,"source":source});
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let diagnostics =
                command(session, "tcl-lsp.currentDiagnostics", snapshot.clone()).await;
            assert!(diagnostics.get("error").is_none(), "{diagnostics}");
            match diagnostics["result"]["status"].as_str() {
                Some("complete") => {
                    let response = command(session, name, snapshot.clone()).await;
                    if response.pointer("/error/code") != Some(&json!(-32801)) {
                        return response;
                    }
                }
                Some("unavailable") => assert!(
                    matches!(
                        diagnostics["result"]["reason"].as_str(),
                        Some("pending" | "stale")
                    ),
                    "{diagnostics}"
                ),
                _ => panic!("expected a completed report for the current source: {diagnostics}"),
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("current {name} snapshot did not settle for {uri}"))
}

#[tokio::test]
async fn original_document_transforms_keep_actual_result_and_refuse_changed_source() {
    let mut session = Session::start().await;
    let uri = "file:///source-bound-transform-public.tcl";
    let source = "# original\r\nputs   hello\r\n";
    session.open(uri, source, "tcl8.6").await;
    let result = transform_current(&mut session, "tcl-lsp.minifyDocument", uri, 1, source).await;
    assert!(result.get("error").is_none(), "{result}");
    let result = &result["result"];
    assert_eq!(result["source"], "puts hello");
    assert_eq!(result["editReceipt"]["source"], source);
    let mut receipt = result["editReceipt"].clone();
    receipt["replacement"] = result["source"].clone();
    assert_eq!(
        command(
            &mut session,
            "tcl-lsp.validateDocumentTransform",
            receipt.clone()
        )
        .await["result"],
        true
    );
    receipt["replacement"] = json!("puts different");
    assert_eq!(
        command(
            &mut session,
            "tcl-lsp.validateDocumentTransform",
            receipt.clone()
        )
        .await["result"],
        false
    );
    receipt["replacement"] = result["source"].clone();
    session.change(uri, "puts newer", 2).await;
    assert_eq!(
        command(&mut session, "tcl-lsp.validateDocumentTransform", receipt).await["result"],
        false
    );
    let stale = command(
        &mut session,
        "tcl-lsp.minifyDocument",
        json!({"uri":uri,"version":1,"source":source}),
    )
    .await;
    assert_eq!(stale["error"]["code"], -32801, "{stale}");
    session.stop().await;
}

#[tokio::test]
async fn original_document_transforms_bind_each_worker_and_leave_legacy_results_unbound() {
    let mut session = Session::start().await;
    let uri = "file:///source-bound-transform-workers-public.tcl";
    let source = "puts hello\n";
    session.open(uri, source, "tcl8.6").await;
    for name in [
        "tcl-lsp.minifyDocument",
        "tcl-lsp.optimiseDocument",
        "tcl-lsp.fixAllSafeIssues",
    ] {
        let response = transform_current(&mut session, name, uri, 1, source).await;
        assert!(response.get("error").is_none(), "{name}: {response}");
        let result = &response["result"];
        let mut receipt = result["editReceipt"].clone();
        receipt["replacement"] = result["source"].clone();
        assert_eq!(
            command(&mut session, "tcl-lsp.validateDocumentTransform", receipt).await["result"],
            true,
            "{name}"
        );
    }
    let legacy = command(&mut session, "tcl-lsp.minifyDocument", json!(uri)).await;
    assert!(legacy.get("error").is_none(), "{legacy}");
    assert!(legacy["result"]["source"].is_string(), "{legacy}");
    assert!(legacy["result"].get("editReceipt").is_none(), "{legacy}");
    session.stop().await;
}

#[tokio::test]
async fn source_context_retains_actual_sync_version_and_distinct_raw_analysis_images() {
    let mut session = Session::start().await;
    let uri = "file:///actual-sync-context-public.tcl";
    let source = "puts café\rputs next\n";
    session.open(uri, source, "tcl8.6").await;
    let capture = |version| json!({"command":"tcl-lsp.captureDocumentSourceContext","arguments":[uri,version,source]});
    let response = session
        .request("workspace/executeCommand", capture(1))
        .await;
    assert!(response.get("error").is_none(), "{response}");
    let context = response["result"].clone();
    assert_eq!(context["version"], 1);
    assert_eq!(context["source"], source);
    assert_eq!(context["analysisSource"], "puts café\nputs next\n");
    let wrong = session
        .request("workspace/executeCommand", capture(2))
        .await;
    assert!(wrong["result"].is_null(), "{wrong}");
    let mut attempted = context;
    attempted["replacement"] = json!("puts changed");
    assert_eq!(
        command(&mut session, "tcl-lsp.validateDocumentTransform", attempted).await["result"],
        false
    );
    session.stop().await;
}
