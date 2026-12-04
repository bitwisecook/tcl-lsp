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

async fn diagnostics(session: &mut Session, uri: &str) -> Vec<Value> {
    let response = session
        .request(
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": uri}}),
        )
        .await;
    assert!(
        response.get("error").is_none(),
        "diagnostic request: {response}"
    );
    response["result"]["items"]
        .as_array()
        .expect("diagnostic items")
        .clone()
}

#[tokio::test]
async fn pull_diagnostics_reflect_the_latest_of_queued_document_changes() {
    let mut session = Session::start().await;
    let uri = "file:///diagnostic-delivery-current.tcl";
    session.open(uri, "set value 1  \n", "tcl8.6").await;
    session.change(uri, "set value 1\n", 2).await;
    session.change(uri, "set value 2  \n", 3).await;

    let items = diagnostics(&mut session, uri).await;
    assert!(
        items.iter().any(|item| item["code"] == "W112"),
        "the final version's trailing-whitespace diagnostic is current: {items:?}"
    );
    session.stop().await;
}
