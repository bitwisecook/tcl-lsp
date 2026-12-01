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
use std::{fs, time::SystemTime};
use support::Session;
use tcl_lsp_server_it::readonly_reports_support as support;

fn install_surfaces() {
    support::install_surfaces();
}

#[tokio::test]
async fn workspace_bigip_configs_promote_only_current_data_group_keys() {
    install_surfaces();
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-data-groups-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    let workspace_uri = format!("file://{}", root.display());
    let config_uri = format!("{workspace_uri}/bigip.conf");
    let uri = format!("{workspace_uri}/check.irule");
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event":{"added":[{"uri":workspace_uri,"name":"workspace"}],"removed":[]}}),
        )
        .await;
    let config =
        "ltm data-group internal /Common/int_dg { type integer\n records { 129 { data hit } } }";
    session.notify("textDocument/didOpen", json!({"textDocument":{"uri":config_uri,"languageId":"f5-bigip","version":1,"text":config}})).await;
    let source = "when CLIENT_DATA {\n binary scan [TCP::payload] c item\n class match -- $item equals int_dg\n}";
    session
        .notify(
            "textDocument/didOpen",
            json!({"textDocument":{"uri":uri,"languageId":"f5-irules","version":1,"text":source}}),
        )
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let reply = session.request("workspace/executeCommand", json!({"command":"tcl-lsp.currentDiagnostics","arguments":[{"uri":uri,"version":1,"source":source}]})).await;
            let diagnostics = reply["result"]["diagnostics"].as_array();
            if let Some(warning) = diagnostics.and_then(|rows| rows.iter().find(|row| row["code"] == "W156" && row["severity"] == 2 && row["message"].as_str().is_some_and(|message| message.contains("Configured key 129")))) {
                assert_eq!(warning["severity"], 2);
                break;
            }
            tokio::task::yield_now().await;
        }
    }).await.expect("configured data-group diagnostic deadline");
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
