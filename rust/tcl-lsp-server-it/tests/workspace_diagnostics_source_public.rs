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

/// Item 142: the W156 finding for a signed byte scan compared with an
/// integer data group follows the workspace's declarations. Opening,
/// editing, closing and conflicting declarations of the group move the
/// finding between a hint (unknown or ambiguous group, or no matching key)
/// and a warning (the group declares the key the signed scan can produce).
#[tokio::test]
async fn a_workspace_data_group_promotes_a_standalone_irule_signed_scan_hint() {
    install_surfaces();
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-signed-scan-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    let workspace_uri = format!("file://{}", root.display());
    let config = format!("{workspace_uri}/bigip.conf");
    let duplicate = format!("{workspace_uri}/bigip_local.conf");
    let rule = format!("{workspace_uri}/sample.irule");
    let rule_text = "when CLIENT_DATA {\n binary scan [TCP::payload] c item\n class match -- $item equals int_dg\n}";
    let configuration = |key: u32| {
        format!(
            "ltm data-group internal /Common/int_dg {{ type integer\n records {{ {key} {{ data hit }} }} }}"
        )
    };
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeWorkspaceFolders",
            json!({"event":{"added":[{"uri":workspace_uri,"name":"workspace"}],"removed":[]}}),
        )
        .await;
    session.open(&rule, rule_text, "f5-irules").await;

    // Poll the public current-diagnostics command until the W156 row shows
    // the wanted severity (2 warning, 4 hint) and message.
    async fn expect_w156(session: &mut Session, uri: &str, text: &str, severity: u64, step: &str) {
        let warning = severity == 2;
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            loop {
                let reply = session
                    .request(
                        "workspace/executeCommand",
                        json!({"command":"tcl-lsp.currentDiagnostics","arguments":[{"uri":uri,"version":1,"source":text}]}),
                    )
                    .await;
                let row = reply["result"]["diagnostics"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|row| row["code"] == "W156"));
                if let Some(row) = row
                    && row["severity"] == severity
                    && row["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("Configured key 129") == warning)
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("W156 never reached severity {severity}: {step}"));
    }

    expect_w156(&mut session, &rule, rule_text, 4, "no declaration").await;
    session.open(&config, &configuration(129), "f5-bigip").await;
    expect_w156(&mut session, &rule, rule_text, 2, "key 129 declared").await;
    session
        .open(&duplicate, &configuration(130), "f5-bigip")
        .await;
    expect_w156(&mut session, &rule, rule_text, 4, "conflicting declaration").await;
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument":{"uri":duplicate}}),
        )
        .await;
    expect_w156(&mut session, &rule, rule_text, 2, "conflict closed").await;
    session.change(&config, &configuration(127), 2).await;
    expect_w156(&mut session, &rule, rule_text, 4, "edited to key 127").await;
    session.change(&config, &configuration(129), 3).await;
    expect_w156(&mut session, &rule, rule_text, 2, "edited back to 129").await;
    session
        .notify(
            "textDocument/didClose",
            json!({"textDocument":{"uri":config}}),
        )
        .await;
    expect_w156(&mut session, &rule, rule_text, 4, "declaration closed").await;
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
