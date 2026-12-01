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

#[tokio::test]
async fn code_action_handler_bigip_conf_offers_partition_rename() {
    let mut session = Session::start().await;
    let uri = "file:///bigip-public.conf";
    session
        .open(
            uri,
            "auth partition Team1 {\n    description test\n}\n",
            "f5-bigip",
        )
        .await;
    let response = session.request("textDocument/codeAction", json!({"textDocument":{"uri":uri},"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"context":{"diagnostics":[]}})).await;
    let actions = response["result"].as_array().expect("code actions");
    let command = actions
        .iter()
        .find_map(|action| {
            let command = if action["command"].is_object() {
                &action["command"]
            } else {
                action
            };
            (command["command"] == "tclLsp.renamePartition").then_some(command)
        })
        .expect("partition rename action");
    assert_eq!(command["arguments"], json!([uri, "Team1", 1]));
    session.stop().await;
}
