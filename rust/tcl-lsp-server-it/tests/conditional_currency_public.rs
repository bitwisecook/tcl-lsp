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

use serde_json::json;
use support::Session;
use tcl_lsp_server_it::readonly_reports_support as support;

async fn wait_for_startup(session: &mut Session) {
    // The pack reload can request a folding refresh of its own. The refresh
    // after the reload notification follows the startup workspace scan.
    for method in [
        "tcl-lsp/specPacksReloaded",
        "workspace/foldingRange/refresh",
    ] {
        session
            .wait_for_message(method, |message| message["method"] == method)
            .await;
    }
}

#[tokio::test]
async fn conditional_rename_requires_client_confirmation_and_preserves_version() {
    let uri = "file:///conditional-variable-public.tcl";
    let source = "# tcl-dialect: tcl\nset {x} 1\nputs ${x}\n";
    let mut session = Session::start().await;
    wait_for_startup(&mut session).await;
    session.open_version(uri, source, "tcl", 7).await;
    let params = json!({"textDocument":{"uri":uri},"position":{"line":2,"character":7}});
    let prepare = session
        .request("textDocument/prepareRename", params.clone())
        .await;
    assert_eq!(prepare["error"]["code"], -32602, "{prepare}");
    let mut rename = params.clone();
    rename["newName"] = json!("new");
    let response = session.request("textDocument/rename", rename.clone()).await;
    assert_eq!(response["error"]["code"], -32600, "{response}");
    session.stop().await;

    let mut session = Session::start_with_capabilities(json!({
        "workspace": {
            "configuration": true,
            "workspaceFolders": true,
            "workspaceEdit": {"documentChanges": true, "changeAnnotationSupport": {}}
        },
        "textDocument": {"rename": {"honorsChangeAnnotations": true}}
    }))
    .await;
    wait_for_startup(&mut session).await;
    session.open_version(uri, source, "tcl", 7).await;
    let prepare = session.request("textDocument/prepareRename", params).await;
    assert_eq!(prepare["result"]["placeholder"], "x", "{prepare}");
    let response = session.request("textDocument/rename", rename).await;
    let edit = &response["result"];
    assert_eq!(
        edit["documentChanges"][0]["textDocument"],
        json!({"uri": uri, "version": 7}),
        "{response}"
    );
    let annotation = "conditional-variable-source-alpha";
    assert_eq!(
        edit["documentChanges"][0]["edits"][0]["annotationId"], annotation,
        "{response}"
    );
    assert_eq!(
        edit["changeAnnotations"][annotation]["needsConfirmation"], true,
        "{response}"
    );
    session.stop().await;
}

#[tokio::test]
async fn prepare_rename_reports_missing_source_coverage() {
    let mut session = Session::start().await;
    let uri = "file:///nosource-public.tcl";
    let source = include_str!(
        "../../../docs/work/name-handling/handover/oo-dispatch-probe/editor-actions/workspace/nosource.tcl"
    );
    session.open(uri, source, "tcl").await;
    let response = session
        .request(
            "textDocument/prepareRename",
            json!({"textDocument":{"uri":uri},"position":{"line":1,"character":26}}),
        )
        .await;
    assert!(
        response["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("cannot prove")),
        "{response}"
    );
    session.stop().await;
}
