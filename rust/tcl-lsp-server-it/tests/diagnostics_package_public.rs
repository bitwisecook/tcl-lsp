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

fn uri(name: &str) -> String {
    format!("file:///diagnostics-package-{name}.tcl")
}

async fn pull(
    session: &mut Session,
    document_uri: &str,
    previous_result_id: Option<&str>,
) -> Value {
    let mut params = json!({"textDocument": {"uri": document_uri}});
    if let Some(result_id) = previous_result_id {
        params["previousResultId"] = json!(result_id);
    }
    let response = session.request("textDocument/diagnostic", params).await;
    assert!(
        response.get("error").is_none(),
        "diagnostic request: {response}"
    );
    response["result"].clone()
}

fn has_code(report: &Value, code: &str) -> bool {
    report["items"]
        .as_array()
        .expect("diagnostic items")
        .iter()
        .any(|item| item["code"] == code)
}

async fn set_settings(session: &mut Session, settings: Value) {
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": settings}),
        )
        .await;
}

#[tokio::test]
async fn declared_package_edges_enable_tk_diagnostics_even_for_recovery_buffers() {
    let mut session = Session::start().await;
    let document = uri("declared-tk");
    set_settings(
        &mut session,
        json!({"tclLsp": {"packages": {"provides": {"myExtension": ["Tk"]}}}}),
    )
    .await;
    session
        .open(
            &document,
            "package require myExtension\nframe .outer.inner\nproc incomplete {} {\n",
            "tcl8.6",
        )
        .await;
    let report = pull(&mut session, &document, None).await;
    assert!(
        has_code(&report, "TK1002"),
        "Tk semantic diagnostic: {report}"
    );
    session.stop().await;
}

#[tokio::test]
async fn source_graph_package_require_suppresses_tk_command_w120() {
    let mut session = Session::start().await;
    let app = "file:///diag-source-app.tcl";
    let util = "file:///diag-source-util.tcl";
    session
        .open(
            app,
            "package require http\nsource diag-source-util.tcl\n",
            "tcl8.6",
        )
        .await;
    session
        .open(util, "http::register foo 80 bar\n", "tcl8.6")
        .await;
    let report = pull(&mut session, util, None).await;
    assert!(!has_code(&report, "W120"), "inherited require: {report}");
    session.stop().await;
}

#[tokio::test]
async fn pull_reports_reuse_result_ids_and_recompute_after_edits() {
    let mut session = Session::start().await;
    let document = uri("result-id");
    session.open(&document, "puts $missing\n", "tcl8.6").await;
    let initial = pull(&mut session, &document, None).await;
    let result_id = initial["resultId"].as_str().expect("pull result id");
    let unchanged = pull(&mut session, &document, Some(result_id)).await;
    assert_eq!(unchanged["kind"], "unchanged");

    session
        .change(&document, "set present 1\nputs $present\n", 2)
        .await;
    let updated = pull(&mut session, &document, Some(result_id)).await;
    assert_eq!(updated["kind"], "full");
    assert_ne!(updated["resultId"], result_id);
    session.stop().await;
}

#[tokio::test]
async fn public_pull_reports_current_diagnostics_for_open_document() {
    let mut session = Session::start().await;
    let document = uri("current-diagnostics");
    session
        .open(&document, "set value 1\nputs $value\n", "tcl8.6")
        .await;
    let report = pull(&mut session, &document, None).await;
    assert_eq!(report["kind"], "full");
    assert!(report["items"].is_array());
    assert!(report["resultId"].is_string());
    session.stop().await;
}
