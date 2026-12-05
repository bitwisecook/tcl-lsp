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
use std::{
    fs,
    time::{Duration, SystemTime},
};
use support::Session;

async fn command(session: &mut Session, name: &str, arguments: Value) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let response = session
            .request(
                "workspace/executeCommand",
                json!({"command":name,"arguments":[arguments]}),
            )
            .await;
        assert!(response.get("error").is_none(), "{response}");
        if response["result"]["status"] == "complete" {
            return response["result"].clone();
        }
        assert!(tokio::time::Instant::now() < deadline, "{response}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn actual_proposal_command_changes_diagnostics_without_mutating_live_project() {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-current-diagnostics-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("selected.tcl");
    fs::write(&path, "").unwrap();
    let uri = format!("file://{}", path.display());
    let mut session = Session::start().await;
    session.notify("workspace/didChangeWorkspaceFolders", json!({"event":{"added":[{"uri":format!("file://{}",root.display()),"name":"diagnostics"}],"removed":[]}})).await;
    session.open(&uri, "", "tcl8.6").await;
    let args = |proposal| json!({"uri":uri,"version":1,"source":"","proposal":proposal});
    let clean = command(&mut session, "tcl-lsp.proposalDiagnostics", args("")).await;
    assert!(
        clean["diagnostics"].as_array().unwrap().is_empty(),
        "{clean}"
    );
    let invalid = command(&mut session, "tcl-lsp.proposalDiagnostics", args("set\n")).await;
    assert_eq!(invalid["source"], "");
    assert_eq!(invalid["proposal"], "set\n");
    assert!(
        invalid["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "E002"),
        "{invalid}"
    );
    assert_ne!(invalid["resultId"], clean["resultId"]);
    let current = command(
        &mut session,
        "tcl-lsp.currentDiagnostics",
        json!({"uri":uri,"version":1,"source":""}),
    )
    .await;
    assert!(
        current["diagnostics"].as_array().unwrap().is_empty(),
        "{current}"
    );
    let edited = "# edited original source\n";
    session.change(&uri, edited, 2).await;
    let stale = session
        .request(
            "workspace/executeCommand",
            json!({"command":"tcl-lsp.proposalDiagnostics", "arguments":[args("set\n")]}),
        )
        .await;
    assert_eq!(stale["result"]["status"], "unavailable", "{stale}");
    assert_eq!(stale["result"]["reason"], "stale", "{stale}");
    let current = command(
        &mut session,
        "tcl-lsp.proposalDiagnostics",
        json!({"uri":uri,"version":2,"source":edited,"proposal":""}),
    )
    .await;
    assert_eq!(current["status"], "complete", "{current}");
    session.stop().await;
    fs::remove_dir_all(root).ok();
}
